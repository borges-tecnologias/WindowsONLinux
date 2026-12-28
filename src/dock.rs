//! O Windows Pro mantém uma conexão por usuário: ao abrir outro programa, a conexão nova assume
//! todas as janelas e lhes dá a mesma classe. Aqui cada uma volta a apontar para seu atalho.
use anyhow::{Context, Result};
use std::process::{Child, ExitStatus};
use std::thread::sleep;
use std::time::Duration;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ClientMessageEvent, ConfigureWindowAux, ConnectionExt, EventMask, PropMode, Window,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use crate::atalhos::id;

/// Os títulos terminam com o programa: "Documento1 - Word".
// shortcut: caixas de diálogo sem esse final ficam com a classe da conexão; trocar quando o
// cliente RDP informar o programa de cada janela.
pub fn classe<'a>(titulo: &str, nomes: &'a [String]) -> Option<&'a str> {
    let titulo = id(titulo);
    nomes
        .iter()
        .map(String::as_str)
        .filter(|n| titulo == **n || titulo.ends_with(&format!("-{n}")))
        .max_by_key(|n| n.len())
}

struct Dock {
    x: RustConnection,
    raiz: Window,
    lista: u32,
    titulo: u32,
    utf8: u32,
}

impl Dock {
    fn conectar() -> Result<Self> {
        let (x, tela) = x11rb::connect(None)?;
        let raiz = x.setup().roots.get(tela).context("tela X11 ausente")?.root;
        let atomo = |nome: &[u8]| Ok::<_, anyhow::Error>(x.intern_atom(false, nome)?.reply()?.atom);
        let lista = atomo(b"_NET_CLIENT_LIST")?;
        let titulo = atomo(b"_NET_WM_NAME")?;
        let utf8 = atomo(b"UTF8_STRING")?;
        Ok(Self {
            x,
            raiz,
            lista,
            titulo,
            utf8,
        })
    }

    fn ler(&self, janela: Window, propriedade: u32, tipo: u32) -> Result<Vec<u8>> {
        Ok(self
            .x
            .get_property(false, janela, propriedade, tipo, 0, 1024)?
            .reply()?
            .value)
    }

    fn janelas(&self) -> Result<Vec<Window>> {
        let lista = self
            .x
            .get_property(false, self.raiz, self.lista, AtomEnum::WINDOW, 0, 4096)?
            .reply()?;
        Ok(lista.value32().into_iter().flatten().collect())
    }

    fn achar(&self, titulo: &str) -> Result<Option<Window>> {
        let tem = |j: &Window| {
            self.ler(*j, self.titulo, self.utf8)
                .is_ok_and(|t| t == titulo.as_bytes())
        };
        Ok(self.janelas()?.into_iter().find(tem))
    }

    /// Devolve se há uma janela de tela inteira, fora do modo de janelas separadas.
    fn corrigir(&self, nomes: &[String]) -> Result<bool> {
        let mut tela_inteira = false;
        for janela in self.janelas()? {
            // A janela pode fechar durante a leitura.
            tela_inteira |= self.corrigir_janela(janela, nomes).unwrap_or(false);
        }
        self.x.flush()?;
        Ok(tela_inteira)
    }

    fn corrigir_janela(&self, janela: Window, nomes: &[String]) -> Result<bool> {
        let atual = self.ler(janela, AtomEnum::WM_CLASS.into(), AtomEnum::STRING.into())?;
        if !atual.starts_with(b"RAIL\0janela-") {
            return Ok(atual.starts_with(b"xfreerdp\0janela-"));
        }
        let titulo = self.ler(janela, self.titulo, self.utf8)?;
        if let Some(nome) = classe(&String::from_utf8_lossy(&titulo), nomes) {
            let nova = format!("RAIL\0janela-{nome}\0");
            if nova.as_bytes() != atual {
                self.x.change_property8(
                    PropMode::REPLACE,
                    janela,
                    AtomEnum::WM_CLASS,
                    AtomEnum::STRING,
                    nova.as_bytes(),
                )?;
            }
        }
        Ok(false)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Nivel {
    pub no_topo: bool,
    pub em_todas_as_areas: bool,
}

/// Põe a janela no nível pedido e fora do Dock. `false` se ela ainda não apareceu.
pub fn flutuar(titulo: &str, lugar: Option<(i32, i32)>, nivel: Nivel) -> Result<bool> {
    let dock = Dock::conectar()?;
    let Some(janela) = dock.achar(titulo)? else {
        return Ok(false);
    };
    let atomo = |nome: &str| {
        let pedido = dock.x.intern_atom(false, nome.as_bytes())?;
        Ok::<_, anyhow::Error>(pedido.reply()?.atom)
    };
    let estado = atomo("_NET_WM_STATE")?;
    for (nome, quer) in [
        ("ABOVE", nivel.no_topo),
        ("STICKY", nivel.em_todas_as_areas),
        ("SKIP_TASKBAR", true),
        ("SKIP_PAGER", true),
    ] {
        let nome = atomo(&format!("_NET_WM_STATE_{nome}"))?;
        // 1 acrescenta e 0 tira; o último 1 diz que o pedido vem de um programa comum.
        let pedido = ClientMessageEvent::new(32, janela, estado, [quer.into(), nome, 0, 1, 0]);
        let mascara = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        dock.x.send_event(false, dock.raiz, mascara, pedido)?;
    }
    if let Some((x, y)) = lugar {
        let lugar = ConfigureWindowAux::new().x(x).y(y);
        dock.x.configure_window(janela, &lugar)?;
    }
    // Espera o servidor receber tudo antes de fechar a conexão.
    dock.x.get_input_focus()?.reply()?;
    Ok(true)
}

/// Onde a janela está na tela.
pub fn lugar(titulo: &str) -> Result<Option<(i32, i32)>> {
    let dock = Dock::conectar()?;
    let Some(janela) = dock.achar(titulo)? else {
        return Ok(None);
    };
    let canto = dock
        .x
        .translate_coordinates(janela, dock.raiz, 0, 0)?
        .reply()?;
    Ok(Some((canto.dst_x.into(), canto.dst_y.into())))
}

/// Percebe o fim de um pedido de administrador, que ocupa a tela inteira.
#[derive(Default)]
struct Pedido(u32);

impl Pedido {
    fn terminou(&mut self, tela_inteira: bool) -> bool {
        if tela_inteira {
            self.0 += 1;
            return false;
        }
        // Uma vez só pode ser a janela que o FreeRDP mostra de passagem ao conectar.
        std::mem::take(&mut self.0) >= 2
    }
}

pub enum Fim {
    Fechou(ExitStatus),
    /// Depois de um pedido de administrador, o FreeRDP deixa as janelas pretas: é preciso reconectar.
    Reconectar,
}

/// Espera o cliente RDP fechar, mantendo os ícones certos enquanto isso.
pub fn acompanhar(filho: &mut Child, nomes: &[String]) -> Result<Fim> {
    let Ok(dock) = Dock::conectar() else {
        return Ok(Fim::Fechou(filho.wait()?));
    };
    let mut pedido = Pedido::default();
    loop {
        if let Some(status) = filho.try_wait()? {
            return Ok(Fim::Fechou(status));
        }
        let Ok(tela_inteira) = dock.corrigir(nomes) else {
            return Ok(Fim::Fechou(filho.wait()?));
        };
        if pedido.terminou(tela_inteira) {
            return Ok(Fim::Reconectar);
        }
        sleep(Duration::from_millis(500));
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn reconecta_uma_vez_quando_o_pedido_termina() {
        let mut p = Pedido::default();
        let visto = [false, true, false, true, true, true, false, false];
        let fim = visto.map(|tela| p.terminou(tela));
        assert_eq!(fim, [false, false, false, false, false, false, true, false]);
    }

    #[test]
    fn titulo_indica_o_atalho() {
        let nomes = ["word", "bloco-de-notas", "microsoft-edge", "edge"].map(String::from);
        assert_eq!(
            classe(" Sem título - Bloco de notas", &nomes),
            Some("bloco-de-notas")
        );
        assert_eq!(classe("Documento1 - Word", &nomes), Some("word"));
        assert_eq!(
            classe("Início — Microsoft\u{200b} Edge", &nomes),
            Some("microsoft-edge")
        );
        assert_eq!(classe("Word", &nomes), Some("word"));
        assert_eq!(classe("Password", &nomes), None);
        assert_eq!(classe("Salvar como", &nomes), None);
    }
}
