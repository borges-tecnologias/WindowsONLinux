//! O Windows Pro mantém uma conexão por usuário: ao abrir outro programa, a conexão nova assume
//! todas as janelas e lhes dá a mesma classe. Aqui cada uma volta a apontar para seu atalho.
use anyhow::{Context, Result};
use std::process::{Child, ExitStatus};
use std::thread::sleep;
use std::time::Duration;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt, PropMode, Window};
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

    fn corrigir(&self, nomes: &[String]) -> Result<()> {
        let janelas = self
            .x
            .get_property(false, self.raiz, self.lista, AtomEnum::WINDOW, 0, 4096)?
            .reply()?;
        for janela in janelas.value32().into_iter().flatten() {
            // A janela pode fechar durante a leitura.
            let _ = self.corrigir_janela(janela, nomes);
        }
        self.x.flush()?;
        Ok(())
    }

    fn corrigir_janela(&self, janela: Window, nomes: &[String]) -> Result<()> {
        let atual = self.ler(janela, AtomEnum::WM_CLASS.into(), AtomEnum::STRING.into())?;
        if !atual.starts_with(b"RAIL\0janela-") {
            return Ok(());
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
        Ok(())
    }
}

/// Espera o cliente RDP fechar, mantendo os ícones certos enquanto isso.
pub fn acompanhar(filho: &mut Child, nomes: &[String]) -> Result<ExitStatus> {
    let Ok(dock) = Dock::conectar() else {
        return Ok(filho.wait()?);
    };
    loop {
        if let Some(status) = filho.try_wait()? {
            return Ok(status);
        }
        if dock.corrigir(nomes).is_err() {
            return Ok(filho.wait()?);
        }
        sleep(Duration::from_millis(500));
    }
}

#[cfg(test)]
mod testes {
    use super::*;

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
