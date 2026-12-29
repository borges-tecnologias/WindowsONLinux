//! Janela principal: programas, estado do Windows e a engrenagem que leva aos Ajustes.
use crate::ajustes::{self, dialogo, segundo_plano};
use crate::aparencia::Aparencia;
use crate::backup::{Andamento, Avisar, Cancelado};
use crate::config::{Caminhos, Config, Host, Tema, home};
use crate::{atalhos, atualizacao, cartoes, rdp, tema, vm};
use adw::prelude::*;
use adw::{gdk, gio, glib, gtk};
use anyhow::{Context, Result};
use gtk::gdk_pixbuf::Pixbuf;
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Interno: mudar faria o Dock perder o app fixado.
pub const ID: &str = "br.janela.Janela";
const TITULO: &str = "Windows";

struct Painel {
    caminhos: Caminhos,
    janela: adw::ApplicationWindow,
    avisos: adw::ToastOverlay,
    pilha: gtk::Stack,
    /// As ferramentas do Windows e os programas, cada grupo com o seu título.
    grupos: [(gtk::Label, gtk::FlowBox); 2],
    luz: gtk::Box,
    estado: gtk::Label,
    energia: gtk::Button,
    /// Vermelho, e só aparece com o Windows ligado.
    cortar: gtk::Button,
    ocupado: Cell<bool>,
    /// Página aberta pelo menu, no lugar dos programas.
    pagina: Cell<Option<&'static str>>,
    tarefa_atual: RefCell<String>,
    barra: gtk::ProgressBar,
    cancelar: gtk::Button,
    cancelado: Arc<AtomicBool>,
    /// Escrito pela tarefa em segundo plano, com a hora em que a etapa começou.
    andamento: Arc<Mutex<Option<(Andamento, Instant)>>>,
    mostrados: RefCell<Vec<atalhos::Atalho>>,
}

type P = Rc<Painel>;
/// Nome, título, texto, botão e o que ele faz.
type Pagina = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    fn(&P),
);

impl Painel {
    fn avisar(&self, texto: &str) {
        let aviso = adw::Toast::new(&glib::markup_escape_text(texto));
        aviso.set_timeout(6);
        self.avisos.add_toast(aviso);
    }

    fn tarefa<R: Send + 'static>(
        self: &Rc<Self>,
        texto: &str,
        trabalho: impl FnOnce(Config, Caminhos) -> Result<R> + Send + 'static,
        depois: impl FnOnce(&P, R) + 'static,
    ) {
        if self.ocupado.replace(true) {
            return self.avisar("Espere a operação atual terminar");
        }
        self.tarefa_atual.replace(texto.to_owned());
        self.cancelado.store(false, Ordering::Relaxed);
        self.atualizar();
        let (p, caminhos) = (self.clone(), self.caminhos.clone());
        segundo_plano(
            move || trabalho(Config::carregar(&caminhos)?, caminhos),
            move |resultado| {
                p.ocupado.set(false);
                p.andamento.lock().unwrap_or_else(|e| e.into_inner()).take();
                p.mostrar_andamento();
                match resultado {
                    Ok(valor) => depois(&p, valor),
                    Err(erro) => p.avisar(&format!("{erro:#}")),
                }
                p.atualizar();
                if !p.janela.is_visible() {
                    p.janela.destroy();
                }
            },
        );
    }

    fn mostrar_andamento(&self) {
        let atual = *self.andamento.lock().unwrap_or_else(|e| e.into_inner());
        self.barra.set_visible(atual.is_some());
        self.cancelar.set_visible(atual.is_some());
        self.energia.set_visible(atual.is_none());
        let cancelado = self.cancelado.load(Ordering::Relaxed);
        self.cancelar.set_sensitive(!cancelado);
        if atual.is_some() && cancelado {
            self.estado.set_text("Cancelando…");
            return self.barra.pulse();
        }
        let Some((a, inicio)) = atual else { return };
        self.estado.set_text(&a.descrever(inicio.elapsed()));
        match a.fracao() {
            Some(fracao) => self.barra.set_fraction(fracao),
            None => self.barra.pulse(),
        }
    }

    fn atualizar(&self) {
        let ligada = vm::estado(&self.caminhos) == vm::Estado::Ligada;
        let c = Config::carregar(&self.caminhos).ok();
        let instalada = c.as_ref().is_some_and(|c| c.disco.is_file());
        let tarefa = match *self.andamento.lock().unwrap_or_else(|e| e.into_inner()) {
            Some((a, inicio)) => a.descrever(inicio.elapsed()),
            None => self.tarefa_atual.borrow().clone(),
        };
        self.estado.set_text(match (self.ocupado.get(), ligada) {
            (true, _) => &tarefa,
            (_, true) => "Windows ligado",
            _ => "Windows desligado",
        });
        if ligada {
            self.luz.add_css_class("ligada");
        } else {
            self.luz.remove_css_class("ligada");
        }
        self.cortar.set_visible(ligada);
        self.energia
            .set_label(if ligada { "Desligar" } else { "Ligar" });
        self.energia.set_sensitive(instalada && !self.ocupado.get());

        for (nome, ligada) in [
            ("instalar", !instalada),
            ("reparar", instalada),
            ("exportar", instalada),
            ("live", instalada),
            ("live-cheia", instalada),
            ("barra", instalada),
        ] {
            if let Some(acao) = self
                .janela
                .lookup_action(nome)
                .and_downcast::<gio::SimpleAction>()
            {
                acao.set_enabled(ligada);
            }
        }

        let mut lista = atalhos::salvos(&self.caminhos);
        lista.retain(|a| {
            let id = atalhos::id(&a.nome);
            c.as_ref().is_none_or(|c| !c.ocultos.contains(&id))
        });
        let padrao = match (instalada, lista.is_empty()) {
            (false, _) => "instalar",
            (true, true) => "vazia",
            _ => "programas",
        };
        self.pilha
            .set_visible_child_name(self.pagina.get().unwrap_or(padrao));
        if *self.mostrados.borrow() != lista {
            for (i, (titulo, grade)) in self.grupos.iter().enumerate() {
                while let Some(antigo) = grade.first_child() {
                    grade.remove(&antigo);
                }
                let do_grupo = lista.iter().filter(|a| a.fixo.is_some() == (i == 0));
                do_grupo.for_each(|a| grade.append(&self.bloco(a)));
                let tem = grade.first_child().is_some();
                titulo.set_visible(tem);
                grade.set_visible(tem);
            }
            self.mostrados.replace(lista);
        }
        self.mostrar_andamento();
    }

    fn bloco(&self, a: &atalhos::Atalho) -> gtk::FlowBoxChild {
        let png = self
            .caminhos
            .dados
            .join(format!("icones/{}.png", atalhos::id(&a.nome)));
        let compacto = a.fixo.is_some();
        let icone = match Pixbuf::from_file(&png) {
            Ok(imagem) => {
                gtk::Image::from_paintable(Some(&gdk::Texture::for_pixbuf(&sem_moldura(imagem))))
            }
            Err(_) => gtk::Image::from_icon_name(a.icone_do_tema()),
        };
        icone.set_pixel_size(if compacto { 32 } else { 64 });
        let nome = gtk::Label::builder()
            .label(&a.nome)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build();
        let caixa = gtk::Box::builder().spacing(12).build();
        if compacto {
            nome.set_xalign(0.0);
        } else {
            caixa.set_orientation(gtk::Orientation::Vertical);
            nome.set_wrap(true);
            nome.set_lines(2);
            nome.set_justify(gtk::Justification::Center);
            nome.set_max_width_chars(12);
        }
        caixa.append(&icone);
        caixa.append(&nome);
        let bloco = gtk::FlowBoxChild::builder()
            .child(&caixa)
            .name(atalhos::id(&a.nome))
            .tooltip_text(&a.nome)
            .build();
        bloco.update_property(&[gtk::accessible::Property::Label(&a.nome)]);
        bloco
    }

    fn abrir_programa(&self, a: &atalhos::Atalho) {
        match abrir_separado(&["abrir", &atalhos::id(&a.nome)]) {
            Ok(()) => self.avisar(&format!("Abrindo {}…", a.nome)),
            Err(erro) => self.avisar(&format!("{erro:#}")),
        }
    }

    fn trocar_tema(&self, botao: &gtk::Button) {
        let salvo = Config::carregar(&self.caminhos).and_then(|mut c| {
            c.tema = match c.tema {
                Tema::Preto => Tema::Branco,
                Tema::Branco => Tema::Preto,
            };
            c.salvar(&self.caminhos)?;
            Ok(c.tema)
        });
        match salvo {
            Ok(tema) => {
                tema::aplicar(tema);
                mostrar_tema(botao, tema);
            }
            Err(erro) => self.avisar(&format!("{erro:#}")),
        }
    }

    fn live(&self, argumentos: &[&str]) {
        match abrir_separado(argumentos) {
            Ok(()) => self.avisar("Abrindo o Modo Live… Ctrl+Alt+Enter alterna a tela cheia"),
            Err(erro) => self.avisar(&format!("{erro:#}")),
        }
    }

    fn abrir_barra(&self) {
        if let Err(erro) = abrir_separado(&["barra"]) {
            self.avisar(&format!("{erro:#}"));
        }
    }

    fn procurar_no_windows(&self) {
        match abrir_separado(&["procurar"]) {
            Ok(()) => self.avisar("Abrindo as pastas do Windows…"),
            Err(erro) => self.avisar(&format!("{erro:#}")),
        }
    }

    fn executar(self: &Rc<Self>) {
        let alvo = adw::EntryRow::builder()
            .title("Programa ou caminho")
            .activates_default(true)
            .build();
        let argumentos = adw::EntryRow::builder()
            .title("Argumentos (opcional)")
            .activates_default(true)
            .build();
        let escolher = gtk::Button::builder()
            .icon_name("document-open-symbolic")
            .tooltip_text("Escolher um arquivo do Ubuntu")
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .build();
        alvo.add_suffix(&escolher);
        let campos = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .build();
        campos.append(&alvo);
        campos.append(&argumentos);

        let dialogo = dialogo(
            Some("Executar"),
            Some(
                "Digite um programa do Windows, como C:\\Pasta\\programa.exe, ou escolha um arquivo do Ubuntu que esteja numa pasta compartilhada.",
            ),
        );
        dialogo.set_extra_child(Some(&campos));
        dialogo.add_responses(&[("nao", "Cancelar"), ("sim", "Executar")]);
        dialogo.set_response_appearance("sim", adw::ResponseAppearance::Suggested);
        dialogo.set_response_enabled("sim", false);
        dialogo.set_default_response(Some("sim"));
        dialogo.set_close_response("nao");
        alvo.connect_changed({
            let dialogo = dialogo.clone();
            move |alvo| dialogo.set_response_enabled("sim", !alvo.text().trim().is_empty())
        });
        escolher.connect_clicked({
            let (p, alvo) = (self.clone(), alvo.clone());
            move |_| {
                let alvo = alvo.clone();
                gtk::FileDialog::builder()
                    .title("Escolher o arquivo")
                    .build()
                    .open(Some(&p.janela), gio::Cancellable::NONE, move |resposta| {
                        // Cancelar também chega aqui como erro.
                        if let Some(arquivo) = resposta.ok().and_then(|a| a.path()) {
                            alvo.set_text(&arquivo.to_string_lossy());
                        }
                    });
            }
        });
        let (p, campo) = (self.clone(), alvo.clone());
        dialogo.connect_response(Some("sim"), move |_, _| {
            let (alvo, argumentos) = (campo.text(), argumentos.text());
            let resultado = Config::carregar(&p.caminhos)
                .and_then(|c| rdp::executar(&c, &alvo, &argumentos))
                .and_then(|_| {
                    let argumentos = format!("--argumentos={argumentos}");
                    abrir_separado(&["executar", &argumentos, "--", &alvo])
                });
            match resultado {
                Ok(()) => p.avisar("Executando no Windows…"),
                Err(erro) => p.avisar(&format!("{erro:#}")),
            }
        });
        dialogo.present(Some(&self.janela));
        alvo.grab_focus();
    }

    fn mudar_energia(self: &Rc<Self>) {
        if vm::estado(&self.caminhos) == vm::Estado::Desligada {
            return self.tarefa(
                "Ligando o Windows…",
                |c, p| vm::iniciar(&c, &p, &Default::default(), false),
                |_, ()| {},
            );
        }
        let dialogo = dialogo(
            Some("Desligar o Windows?"),
            Some(
                "Se algum programa perguntar, salve seu documento. O que ficou aberto no Modo Live será fechado sem salvar.",
            ),
        );
        dialogo.add_responses(&[("nao", "Cancelar"), ("sim", "Desligar")]);
        dialogo.set_response_appearance("sim", adw::ResponseAppearance::Destructive);
        dialogo.set_default_response(Some("nao"));
        dialogo.set_close_response("nao");
        let p = self.clone();
        dialogo.connect_response(Some("sim"), move |_, _| {
            p.tarefa(
                "Desligando o Windows…",
                |c, p| crate::desligar(&c, &p, true),
                |p, ()| p.avisar("Windows desligado"),
            );
        });
        dialogo.present(Some(&self.janela));
    }

    /// Não passa por `tarefa`: precisa funcionar enquanto o desligamento normal espera.
    fn cortar_energia(self: &Rc<Self>) {
        let dialogo = dialogo(
            Some("Forçar o desligamento?"),
            Some(
                "É como tirar da tomada: o que não foi salvo será perdido, e o Windows pode ser danificado. Nunca use durante uma atualização.\n\nUse só se o botão Desligar não funcionar.",
            ),
        );
        dialogo.add_responses(&[("nao", "Cancelar"), ("sim", "Forçar")]);
        dialogo.set_response_appearance("sim", adw::ResponseAppearance::Destructive);
        dialogo.set_default_response(Some("nao"));
        dialogo.set_close_response("nao");
        let p = self.clone();
        dialogo.connect_response(Some("sim"), move |_, _| {
            let (p, caminhos) = (p.clone(), p.caminhos.clone());
            segundo_plano(
                move || vm::cortar_energia(&caminhos),
                move |resultado| {
                    match resultado {
                        Ok(()) => p.avisar("Windows desligado à força"),
                        Err(erro) => p.avisar(&format!("{erro:#}")),
                    }
                    p.atualizar();
                },
            );
        });
        dialogo.present(Some(&self.janela));
    }

    fn procurar_programas(self: &Rc<Self>) {
        self.tarefa(
            "Lendo os programas do Windows…",
            |c, p| atalhos::procurar(&c, &p),
            |p, nomes| p.avisar(&format!("{} programas encontrados", nomes.len())),
        );
    }

    fn mostrar_area_de_trabalho(self: &Rc<Self>) {
        self.tarefa(
            "Abrindo a área de trabalho…",
            |c, p| {
                anyhow::ensure!(
                    vm::estado(&p) == vm::Estado::Desligada,
                    "desligue o Windows antes de abrir a área de trabalho"
                );
                crate::iniciar_com_tela(&c, &p, None)
            },
            |_, ()| {},
        );
    }

    fn instalar(self: &Rc<Self>) {
        self.com_iso(
            "Criando a máquina virtual…",
            crate::instalar,
            "Instalação do Windows",
            crate::AJUDA_INSTALACAO,
        );
    }

    fn mostrar_pagina(&self, pagina: Option<&'static str>) {
        self.pagina.set(pagina);
        self.atualizar();
    }

    fn reparar(self: &Rc<Self>) {
        self.com_iso(
            "Reiniciando o Windows com a ISO…",
            crate::reparar,
            "Reparo do Windows",
            crate::AJUDA_REPARO,
        );
    }

    fn com_iso(
        self: &Rc<Self>,
        texto: &'static str,
        trabalho: fn(&Config, &Caminhos, &Path) -> Result<()>,
        titulo: &'static str,
        ajuda: &'static str,
    ) {
        let p = self.clone();
        seletor(
            "Escolher a ISO do Windows 11",
            "Imagem de disco (.iso)",
            "iso",
        )
        .open(
            Some(&self.janela),
            gio::Cancellable::NONE,
            move |resposta| {
                p.com_arquivo(resposta, texto, titulo, move |c, p, iso, _| {
                    trabalho(c, p, iso).map(|()| ajuda.to_owned())
                });
            },
        );
    }

    fn exportar(self: &Rc<Self>) {
        let hoje = glib::DateTime::now_local().and_then(|d| d.format("%Y-%m-%d"));
        let nome = format!("Windows {}.tar.zst", hoje.unwrap_or_default());
        let escolha = seletor(
            "Salvar o backup do Windows",
            "Backup do Windows (.tar.zst)",
            "tar.zst",
        );
        escolha.set_initial_name(Some(&nome));
        let p = self.clone();
        escolha.save(
            Some(&self.janela),
            gio::Cancellable::NONE,
            move |resposta| {
                let texto = "Exportando o Windows… pode levar vários minutos";
                p.com_arquivo(resposta, texto, "Windows exportado", crate::exportar);
            },
        );
    }

    fn importar(self: &Rc<Self>) {
        let p = self.clone();
        seletor(
            "Escolher o backup do Windows",
            "Backup do Windows (.tar.zst)",
            "tar.zst",
        )
        .open(
            Some(&self.janela),
            gio::Cancellable::NONE,
            move |resposta| {
                let texto = "Importando o Windows… pode levar vários minutos";
                p.com_arquivo(resposta, texto, "Windows importado", crate::importar);
            },
        );
    }

    /// Faz o trabalho com o arquivo escolhido e mostra o texto que ele devolver.
    /// Baixa e instala a versão nova e troca este processo por ela.
    fn atualizar_app(self: &Rc<Self>) {
        if let Some(app) = self.janela.application().and_downcast::<adw::Application>()
            && let Some(ajustes) = achar_janela(&app, ajustes::TITULO)
        {
            ajustes.close();
            // Não fecha durante uma operação no disco, e reiniciar o app a interromperia.
            if achar_janela(&app, ajustes::TITULO).is_some() {
                return self.avisar("Espere a operação nos Ajustes terminar");
            }
        }
        self.tarefa(
            "Baixando e instalando a versão nova…",
            |_, p| atualizacao::instalar(&p),
            |p, ()| {
                use std::os::unix::process::CommandExt;
                // Só volta se falhar.
                let erro = Command::new("/usr/bin/windows").exec();
                p.avisar(&format!("Atualizado. Feche e abra o app ({erro})"));
            },
        );
    }

    fn com_arquivo(
        self: &Rc<Self>,
        resposta: Result<gio::File, glib::Error>,
        texto: &str,
        titulo: &'static str,
        trabalho: impl FnOnce(&Config, &Caminhos, &Path, Avisar) -> Result<String> + Send + 'static,
    ) {
        // Cancelar também chega aqui como erro.
        let Some(arquivo) = resposta.ok().and_then(|a| a.path()) else {
            return;
        };
        // Os Ajustes abertos mostrariam dados do Windows anterior.
        if let Some(ajustes) = self
            .janela
            .application()
            .and_downcast::<adw::Application>()
            .and_then(|app| achar_janela(&app, ajustes::TITULO))
        {
            ajustes.close();
        }
        let (andamento, cancelado) = (self.andamento.clone(), self.cancelado.clone());
        self.tarefa(
            texto,
            move |c, caminhos| {
                let avisar = |novo: Andamento| {
                    anyhow::ensure!(!cancelado.load(Ordering::Relaxed), Cancelado);
                    let mut atual = andamento.lock().unwrap_or_else(|e| e.into_inner());
                    let inicio = match *atual {
                        Some((a, inicio)) if a.etapa == novo.etapa => inicio,
                        _ => Instant::now(),
                    };
                    *atual = Some((novo, inicio));
                    Ok(())
                };
                trabalho(&c, &caminhos, &arquivo, &avisar)
            },
            move |p, ajuda| {
                p.pagina.set(None);
                let dialogo = dialogo(Some(titulo), Some(&ajuda));
                dialogo.add_response("ok", "Entendi");
                dialogo.present(Some(&p.janela));
            },
        );
    }

    fn abrir_ajustes(&self) {
        if let Some(app) = self.janela.application() {
            app.activate_action("ajustes", None);
        }
    }
}

/// Sem um ícone grande, o Windows manda um de 48 pixels perdido no meio de uma moldura de 256.
fn sem_moldura(imagem: Pixbuf) -> Pixbuf {
    const MEIO: std::ops::Range<usize> = 100..156;
    if (imagem.width(), imagem.height(), imagem.n_channels()) != (256, 256, 4) {
        return imagem;
    }
    let (bytes, linha) = (imagem.read_pixel_bytes(), imagem.rowstride() as usize);
    // A moldura fica nos primeiros pixels de cada lado.
    let vazio = (6..250).all(|y| {
        (6..250)
            .all(|x| MEIO.contains(&x) && MEIO.contains(&y) || bytes[y * linha + x * 4 + 3] == 0)
    });
    if vazio {
        imagem.new_subpixbuf(100, 100, 56, 56)
    } else {
        imagem
    }
}

/// O ícone mostra para qual tema o clique leva.
fn mostrar_tema(botao: &gtk::Button, atual: Tema) {
    let (icone, texto) = match atual {
        Tema::Preto => ("weather-clear-symbolic", "Mudar para o tema branco"),
        Tema::Branco => ("weather-clear-night-symbolic", "Mudar para o tema preto"),
    };
    botao.set_icon_name(icone);
    botao.set_tooltip_text(Some(texto));
}

pub fn seletor(titulo: &str, tipo: &str, extensao: &str) -> gtk::FileDialog {
    let filtro = gtk::FileFilter::new();
    filtro.set_name(Some(tipo));
    filtro.add_suffix(extensao);
    gtk::FileDialog::builder()
        .title(titulo)
        .default_filter(&filtro)
        .build()
}

/// Outro processo, para o programa continuar aberto se esta janela fechar.
pub fn abrir_separado(argumentos: &[&str]) -> Result<()> {
    let mut filho = Command::new(crate::config::programa()?)
        .args(argumentos)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("não consegui abrir o programa")?;
    std::thread::spawn(move || filho.wait());
    Ok(())
}

fn com_icone(icone: &str, rotulo: &str) -> adw::ButtonContent {
    adw::ButtonContent::builder()
        .icon_name(icone)
        .label(rotulo)
        .build()
}

fn pagina_vazia(
    icone: &str,
    titulo: &str,
    texto: &str,
    rotulo: &str,
) -> (adw::StatusPage, gtk::Button) {
    let botao = gtk::Button::builder()
        .label(rotulo)
        .halign(gtk::Align::Center)
        .css_classes(["pill", "suggested-action"])
        .build();
    let pagina = adw::StatusPage::builder()
        .icon_name(icone)
        .title(titulo)
        .description(texto)
        .child(&botao)
        .build();
    (pagina, botao)
}

fn montar(app: &adw::Application, caminhos: Caminhos) -> P {
    let lista = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .margin_top(12)
        .margin_bottom(24)
        .margin_start(24)
        .margin_end(24)
        .build();
    lista.append(&cartoes::criar(&caminhos));
    let grupos = [("Windows", "ferramentas", 3), ("Programas", "programas", 8)].map(
        |(titulo, classe, colunas)| {
            let titulo = gtk::Label::builder()
                .label(titulo)
                .xalign(0.0)
                .accessible_role(gtk::AccessibleRole::Heading)
                .css_classes(["grupo"])
                .build();
            let grade = gtk::FlowBox::builder()
                .selection_mode(gtk::SelectionMode::None)
                .homogeneous(true)
                .min_children_per_line(2)
                .max_children_per_line(colunas)
                .row_spacing(8)
                .column_spacing(8)
                .css_classes([classe])
                .build();
            lista.append(&titulo);
            lista.append(&grade);
            (titulo, grade)
        },
    );
    let largura = adw::Clamp::builder()
        .maximum_size(1160)
        .tightening_threshold(1160)
        .child(&lista)
        .build();
    let rolagem = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&largura)
        .build();
    let (vazia, procurar) = pagina_vazia(
        "view-app-grid-symbolic",
        "Nenhum programa ainda",
        "Preencha o usuário e a senha do Windows nos Ajustes, na página Integração. Depois procure os programas.",
        "Procurar programas",
    );
    let (sem_vm, instalar) = pagina_vazia(
        ID,
        "Instale o Windows",
        "Escolha a ISO do Windows 11 Pro. São necessários 80 GB livres e uma licença sua.",
        "Escolher ISO…",
    );
    let pilha = gtk::Stack::new();
    pilha.add_named(&rolagem, Some("programas"));
    pilha.add_named(&vazia, Some("vazia"));
    pilha.add_named(&sem_vm, Some("instalar"));

    let engrenagem = gtk::Button::builder()
        .icon_name("emblem-system-symbolic")
        .tooltip_text("Ajustes")
        .build();
    let menu = gio::Menu::new();
    menu.append(Some("Atualizar a lista de programas"), Some("win.procurar"));
    let live = gio::Menu::new();
    live.append(Some("Em janela"), Some("win.live"));
    live.append(Some("Em tela cheia"), Some("win.live-cheia"));
    menu.append_submenu(Some("Modo Live"), &live);
    menu.append(Some("Barra flutuante"), Some("win.barra"));
    menu.append(Some("Mostrar a área de trabalho"), Some("win.tela"));
    for (rotulo, acao) in [
        ("Instalar Windows…", "win.instalar"),
        ("Reparar Windows…", "win.reparar"),
        ("Exportar Windows (backup)…", "win.exportar"),
        ("Importar Windows (backup)…", "win.importar"),
    ] {
        let item = gio::MenuItem::new(Some(rotulo), Some(acao));
        item.set_attribute_value("hidden-when", Some(&"action-disabled".to_variant()));
        menu.append_item(&item);
    }
    let mais = gtk::MenuButton::builder()
        .icon_name("view-more-symbolic")
        .tooltip_text("Mais opções")
        .menu_model(&menu)
        .build();
    let topo = adw::HeaderBar::new();
    let titulo = format!("{TITULO} {}", atualizacao::INSTALADA);
    topo.set_title_widget(Some(&adw::WindowTitle::new(&titulo, "")));
    let executar = gtk::Button::builder()
        .child(&com_icone("system-run-symbolic", "Executar…"))
        .css_classes(["flat"])
        .tooltip_text("Executar um programa pelo caminho")
        .build();
    let no_windows = gtk::Button::builder()
        .child(&com_icone("folder-open-symbolic", "Procurar…"))
        .css_classes(["flat"])
        .tooltip_text("Escolher um programa dentro do Windows")
        .build();
    topo.pack_start(&executar);
    topo.pack_start(&no_windows);
    topo.pack_end(&engrenagem);
    topo.pack_end(&mais);
    let tema = gtk::Button::new();
    let atual = Config::carregar(&caminhos).map_or_else(|_| Tema::default(), |c| c.tema);
    mostrar_tema(&tema, atual);
    topo.pack_end(&tema);

    let estado = gtk::Label::builder().hexpand(true).xalign(0.0).build();
    let energia = gtk::Button::new();
    let cortar = gtk::Button::builder()
        .icon_name("system-shutdown-symbolic")
        .tooltip_text("Forçar o desligamento")
        .css_classes(["flat", "cortar"])
        .build();
    let rodape = gtk::Box::builder()
        .spacing(10)
        .margin_top(10)
        .margin_bottom(10)
        .margin_start(24)
        .margin_end(24)
        .build();
    let luz = gtk::Box::builder()
        .valign(gtk::Align::Center)
        .css_classes(["luz"])
        .build();
    rodape.append(&luz);
    rodape.append(&estado);
    let cancelar = gtk::Button::builder()
        .label("Cancelar")
        .visible(false)
        .build();
    rodape.append(&energia);
    rodape.append(&cortar);
    rodape.append(&cancelar);

    let conteudo = adw::ToolbarView::builder().content(&pilha).build();
    conteudo.add_top_bar(&topo);
    let faixa = adw::Banner::builder()
        .button_label("Atualizar")
        .action_name("win.atualizar")
        .build();
    conteudo.add_top_bar(&faixa);
    // Sem internet, abre normalmente e sem aviso; os Ajustes mostram o erro.
    segundo_plano(atualizacao::consultar, move |resposta| {
        if let Ok(publicada) = resposta
            && publicada.atualiza(atualizacao::INSTALADA)
        {
            faixa.set_title(&publicada.descrever(atualizacao::INSTALADA));
            faixa.set_revealed(true);
        }
    });
    let barra = gtk::ProgressBar::builder()
        .visible(false)
        .margin_top(12)
        .margin_start(24)
        .margin_end(24)
        .build();
    barra.update_property(&[gtk::accessible::Property::Label("Andamento")]);
    let base = gtk::Box::new(gtk::Orientation::Vertical, 0);
    base.append(&barra);
    base.append(&rodape);
    conteudo.add_bottom_bar(&base);
    let avisos = adw::ToastOverlay::new();
    avisos.set_child(Some(&conteudo));
    // Num monitor menor, sobra uma margem. Quem centraliza é o GNOME.
    let (largura, altura) = gdk::Display::default()
        .and_then(|tela| tela.monitors().item(0).and_downcast::<gdk::Monitor>())
        .map_or((1280, 880), |m| {
            let area = m.geometry();
            (
                (area.width() * 9 / 10).min(1280),
                (area.height() * 8 / 10).min(880),
            )
        });
    let janela = adw::ApplicationWindow::builder()
        .application(app)
        .title(TITULO)
        .icon_name(ID)
        .default_width(largura)
        .default_height(altura)
        // A primeira é a padrão, que esta lista substituiria.
        .css_classes(["background", "painel"])
        .content(&avisos)
        .build();

    let p = Rc::new(Painel {
        caminhos,
        janela,
        avisos,
        pilha,
        grupos,
        luz,
        estado,
        energia,
        cortar,
        ocupado: Cell::new(false),
        pagina: Cell::new(None),
        tarefa_atual: RefCell::default(),
        barra,
        cancelar,
        cancelado: Arc::default(),
        andamento: Arc::default(),
        mostrados: RefCell::default(),
    });
    let ao = |f: fn(&P)| {
        let p = p.clone();
        move || f(&p)
    };
    let f = ao(|p| p.abrir_ajustes());
    engrenagem.connect_clicked(move |_| f());
    tema.connect_clicked({
        let p = p.clone();
        move |botao| p.trocar_tema(botao)
    });
    let f = ao(|p| p.procurar_no_windows());
    no_windows.connect_clicked(move |_| f());
    let f = ao(|p| p.executar());
    executar.connect_clicked(move |_| f());
    let f = ao(|p| {
        p.cancelado.store(true, Ordering::Relaxed);
        p.mostrar_andamento();
    });
    p.cancelar.connect_clicked(move |_| f());
    let f = ao(|p| p.mudar_energia());
    p.energia.connect_clicked(move |_| f());
    let f = ao(|p| p.cortar_energia());
    p.cortar.connect_clicked(move |_| f());
    let f = ao(|p| p.procurar_programas());
    procurar.connect_clicked(move |_| f());
    let paginas: [Pagina; 3] = [
        (
            "reparar",
            "Repare o Windows",
            "Reinstala o Windows e mantém seus programas e documentos. Escolha uma ISO do Windows 11 na mesma edição e no mesmo idioma, de versão igual ou mais nova.\n\nO Windows será desligado: salve antes os documentos abertos. Para poder voltar atrás, exporte o Windows antes.",
            "Escolher ISO…",
            |p| p.reparar(),
        ),
        (
            "exportar",
            "Exporte o Windows",
            "Faz um backup completo num arquivo só: Windows, programas, documentos e ativação. Prefira um disco externo.\n\nO Windows será desligado: salve antes os documentos abertos. Qualquer pessoa com o arquivo consegue ler o que há nele.",
            "Escolher onde salvar…",
            |p| p.exportar(),
        ),
        (
            "importar",
            "Importe o Windows",
            "Restaura um backup feito em Exportar Windows. O Windows atual, se houver, é guardado numa pasta ao lado e não é apagado.\n\nO Windows será desligado: salve antes os documentos abertos. Só importe backups feitos por você.",
            "Escolher backup…",
            |p| p.importar(),
        ),
    ];
    for (nome, titulo, texto, rotulo, f) in paginas {
        let (pagina, confirmar) = pagina_vazia(ID, titulo, texto, rotulo);
        let voltar = gtk::Button::builder()
            .label("Voltar")
            .halign(gtk::Align::Center)
            .css_classes(["pill"])
            .build();
        let botoes = gtk::Box::builder()
            .spacing(12)
            .halign(gtk::Align::Center)
            .build();
        pagina.set_child(Some(&botoes));
        botoes.append(&voltar);
        botoes.append(&confirmar);
        p.pilha.add_named(&pagina, Some(nome));
        let f = ao(f);
        confirmar.connect_clicked(move |_| f());
        let f = ao(|p| p.mostrar_pagina(None));
        voltar.connect_clicked(move |_| f());
    }
    let f = ao(|p| p.instalar());
    instalar.connect_clicked(move |_| f());
    for (nome, f) in [
        ("procurar", ao(|p| p.procurar_programas())),
        ("atualizar", ao(|p| p.atualizar_app())),
        ("live", ao(|p| p.live(&["live"]))),
        ("live-cheia", ao(|p| p.live(&["live", "--tela-cheia"]))),
        ("barra", ao(|p| p.abrir_barra())),
        ("tela", ao(|p| p.mostrar_area_de_trabalho())),
        ("instalar", ao(|p| p.instalar())),
        ("reparar", ao(|p| p.mostrar_pagina(Some("reparar")))),
        ("exportar", ao(|p| p.mostrar_pagina(Some("exportar")))),
        ("importar", ao(|p| p.mostrar_pagina(Some("importar")))),
    ] {
        let acao = gio::SimpleAction::new(nome, None);
        acao.connect_activate(move |_, _| f());
        p.janela.add_action(&acao);
    }
    for (_, grade) in &p.grupos {
        let p = p.clone();
        grade.connect_child_activated(move |_, bloco| {
            let id = bloco.widget_name();
            let achado = |a: &&atalhos::Atalho| atalhos::id(&a.nome) == id;
            let atalho = p.mostrados.borrow().iter().find(achado).cloned();
            if let Some(atalho) = atalho {
                p.abrir_programa(&atalho);
            }
        });
    }
    p.janela.connect_close_request({
        let p = p.clone();
        move |janela| {
            // Some na hora, mas só termina quando a operação em andamento acabar.
            if p.ocupado.get() {
                janela.set_visible(false);
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        }
    });
    p.atualizar();
    let fraco = Rc::downgrade(&p);
    let vivo = fraco.clone();
    glib::timeout_add_local(Duration::from_millis(500), move || match vivo.upgrade() {
        Some(p) if p.janela.application().is_some() => {
            p.mostrar_andamento();
            glib::ControlFlow::Continue
        }
        _ => glib::ControlFlow::Break,
    });
    glib::timeout_add_seconds_local(3, move || match fraco.upgrade() {
        Some(p) if p.janela.application().is_some() => {
            if p.janela.is_visible() {
                p.atualizar();
            }
            glib::ControlFlow::Continue
        }
        _ => glib::ControlFlow::Break,
    });
    p
}

pub fn achar_janela(app: &adw::Application, titulo: &str) -> Option<gtk::Window> {
    app.windows()
        .into_iter()
        .find(|j| j.title().is_some_and(|t| t == titulo))
}

fn mostrar_painel(app: &adw::Application, caminhos: &Caminhos) {
    match achar_janela(app, TITULO) {
        Some(janela) => janela.present(),
        None => {
            let painel = montar(app, caminhos.clone());
            painel.janela.present();
            let quer = Aparencia::carregar(caminhos).com_o_app;
            let instalado = Config::carregar(caminhos).is_ok_and(|c| c.disco.is_file());
            if quer && instalado && !barra_aberta(app) {
                painel.abrir_barra();
            }
        }
    }
}

/// Abrir de novo mostraria uma barra que a pessoa ocultou.
fn barra_aberta(app: &adw::Application) -> bool {
    let resposta = app.dbus_connection().and_then(|barramento| {
        barramento
            .call_sync(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                "NameHasOwner",
                Some(&(format!("{ID}.Barra"),).to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                1000,
                gio::Cancellable::NONE,
            )
            .ok()
    });
    resposta
        .and_then(|r| r.get::<(bool,)>())
        .is_some_and(|(aberta,)| aberta)
}

fn mostrar_ajustes(app: &adw::Application, caminhos: &Caminhos) {
    if let Some(janela) = achar_janela(app, ajustes::TITULO) {
        return janela.present();
    }
    let aberta = Host::detectar().and_then(|host| {
        Ok(ajustes::janela(
            app,
            Config::carregar(caminhos)?,
            caminhos.clone(),
            host,
        ))
    });
    match aberta {
        Ok(janela) => janela.present(),
        Err(erro) => crate::notificar(&erro),
    }
}

/// Uma instância só: abrir de novo traz para a frente a janela que já existe.
pub fn abrir(caminhos: Caminhos, direto_nos_ajustes: bool) -> Result<()> {
    if !atalhos::salvos(&caminhos).is_empty() {
        atalhos::aplicar(&Config::carregar(&caminhos)?, &caminhos, &home()?)?;
    }
    // O comando pode ter mudado de lugar ou de nome.
    let inicio = home()?.join(".config/autostart/janela.desktop");
    if inicio.exists() {
        ajustes::ligar_com_ubuntu(&inicio, true)?;
    }
    let app = adw::Application::builder().application_id(ID).build();
    // Antes de `register`, que é quem dispara o `startup`.
    let tema = Config::carregar(&caminhos).map_or_else(|_| Default::default(), |c| c.tema);
    app.connect_startup(move |_| tema::aplicar(tema));
    let acao = gio::SimpleAction::new("ajustes", None);
    acao.connect_activate({
        let (app, caminhos) = (app.downgrade(), caminhos.clone());
        move |_, _| {
            if let Some(app) = app.upgrade() {
                mostrar_ajustes(&app, &caminhos);
            }
        }
    });
    app.add_action(&acao);
    // Pedido pelos Ajustes: a janela principal mostra o andamento e sabe se há outra operação.
    let acao = gio::SimpleAction::new("atualizar", None);
    acao.connect_activate({
        let (app, caminhos) = (app.downgrade(), caminhos.clone());
        move |_, _| {
            if let Some(app) = app.upgrade() {
                mostrar_painel(&app, &caminhos);
                if let Some(janela) = achar_janela(&app, TITULO) {
                    let _ =
                        gtk::prelude::WidgetExt::activate_action(&janela, "win.atualizar", None);
                }
            }
        }
    });
    app.add_action(&acao);
    app.register(gio::Cancellable::NONE)?;
    if app.is_remote() && direto_nos_ajustes {
        app.activate_action("ajustes", None);
        if let Some(barramento) = app.dbus_connection() {
            barramento.flush_sync(gio::Cancellable::NONE)?;
        }
        return Ok(());
    }
    let primeira = Cell::new(direto_nos_ajustes);
    app.connect_activate(move |app| {
        if primeira.replace(false) {
            mostrar_ajustes(app, &caminhos);
        } else {
            mostrar_painel(app, &caminhos);
        }
    });
    app.run_with_args::<&str>(&[]);
    Ok(())
}

/// Onde o ícone do app fica quando ele roda sem o pacote instalado.
pub fn icone_local(home: &Path) -> PathBuf {
    home.join(format!(".local/share/icons/hicolor/scalable/apps/{ID}.svg"))
}

#[cfg(test)]
mod testes {
    use super::*;
    use gtk::gdk_pixbuf::Colorspace;

    #[test]
    fn so_o_icone_pequeno_perde_a_moldura() {
        let icone = |x, lado| {
            let i = Pixbuf::new(Colorspace::Rgb, true, 8, 256, 256).unwrap();
            i.fill(0);
            i.new_subpixbuf(0, 0, 256, 1).fill(0x26);
            i.new_subpixbuf(x, x, lado, lado).fill(0xff0000ff);
            sem_moldura(i).width()
        };
        assert_eq!(icone(104, 48), 56);
        assert_eq!(icone(20, 216), 256);
    }
}
