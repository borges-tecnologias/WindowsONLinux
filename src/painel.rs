//! Janela principal: programas, estado do Windows e a engrenagem que leva aos Ajustes.
use crate::ajustes::{self, dialogo, segundo_plano};
use crate::config::{Caminhos, Config, Host, Tema, home};
use crate::{atalhos, rdp, tema, vm};
use adw::prelude::*;
use adw::{gio, glib, gtk};
use anyhow::{Context, Result};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::time::Duration;

/// Interno: mudar faria o Dock perder o app fixado.
pub const ID: &str = "br.janela.Janela";
const TITULO: &str = "Windows";

struct Painel {
    caminhos: Caminhos,
    janela: adw::ApplicationWindow,
    avisos: adw::ToastOverlay,
    pilha: gtk::Stack,
    grade: gtk::FlowBox,
    estado: gtk::Label,
    energia: gtk::Button,
    ocupado: Cell<bool>,
    reparando: Cell<bool>,
    mostrados: RefCell<Vec<atalhos::Atalho>>,
}

type P = Rc<Painel>;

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
        self.avisar(texto);
        self.atualizar();
        let (p, caminhos) = (self.clone(), self.caminhos.clone());
        segundo_plano(
            move || trabalho(Config::carregar(&caminhos)?, caminhos),
            move |resultado| {
                p.ocupado.set(false);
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

    fn atualizar(&self) {
        let ligada = vm::estado(&self.caminhos) == vm::Estado::Ligada;
        let c = Config::carregar(&self.caminhos).ok();
        let instalada = c.as_ref().is_some_and(|c| c.disco.is_file());
        self.estado.set_text(match (self.ocupado.get(), ligada) {
            (true, _) => "Aguarde…",
            (_, true) => "Windows ligado",
            _ => "Windows desligado",
        });
        self.energia
            .set_label(if ligada { "Desligar" } else { "Ligar" });
        self.energia.set_sensitive(instalada && !self.ocupado.get());

        for (nome, ligada) in [("instalar", !instalada), ("reparar", instalada)] {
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
        self.pilha
            .set_visible_child_name(match (instalada, lista.is_empty()) {
                (false, _) => "instalar",
                _ if self.reparando.get() => "reparar",
                (true, true) => "vazia",
                _ => "programas",
            });
        if *self.mostrados.borrow() != lista {
            while let Some(antigo) = self.grade.first_child() {
                self.grade.remove(&antigo);
            }
            for a in &lista {
                self.grade.append(&self.bloco(a));
            }
            self.mostrados.replace(lista);
        }
    }

    fn bloco(&self, a: &atalhos::Atalho) -> gtk::FlowBoxChild {
        let png = self
            .caminhos
            .dados
            .join(format!("icones/{}.png", atalhos::id(&a.nome)));
        let icone = if png.exists() {
            gtk::Image::from_file(png)
        } else {
            gtk::Image::from_icon_name("application-x-executable")
        };
        icone.set_pixel_size(64);
        let nome = gtk::Label::builder()
            .label(&a.nome)
            .wrap(true)
            .lines(2)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .justify(gtk::Justification::Center)
            .max_width_chars(14)
            .build();
        let caixa = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .margin_top(12)
            .margin_bottom(12)
            .margin_start(8)
            .margin_end(8)
            .build();
        caixa.append(&icone);
        caixa.append(&nome);
        let bloco = gtk::FlowBoxChild::builder()
            .child(&caixa)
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
            Some("Salve antes os documentos abertos."),
        );
        dialogo.add_responses(&[("nao", "Cancelar"), ("sim", "Desligar")]);
        dialogo.set_response_appearance("sim", adw::ResponseAppearance::Destructive);
        dialogo.set_default_response(Some("nao"));
        dialogo.set_close_response("nao");
        let p = self.clone();
        dialogo.connect_response(Some("sim"), move |_, _| {
            p.tarefa(
                "Desligando o Windows…",
                |_, p| vm::desligar(&p, Duration::from_secs(120)),
                |p, ()| p.avisar("Windows desligado"),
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

    fn mostrar_reparo(&self, mostrar: bool) {
        self.reparando.set(mostrar);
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

    /// Pede a ISO, faz o trabalho e mostra o que fazer na janela do Windows.
    fn com_iso(
        self: &Rc<Self>,
        texto: &'static str,
        trabalho: fn(&Config, &Caminhos, &Path) -> Result<()>,
        titulo: &'static str,
        ajuda: &'static str,
    ) {
        let filtro = gtk::FileFilter::new();
        filtro.set_name(Some("Imagem de disco (.iso)"));
        filtro.add_suffix("iso");
        let p = self.clone();
        gtk::FileDialog::builder()
            .title("Escolher a ISO do Windows 11")
            .default_filter(&filtro)
            .build()
            .open(
                Some(&self.janela),
                gio::Cancellable::NONE,
                move |resposta| {
                    // Cancelar também chega aqui como erro.
                    let Some(iso) = resposta.ok().and_then(|a| a.path()) else {
                        return;
                    };
                    p.tarefa(
                        texto,
                        move |c, caminhos| trabalho(&c, &caminhos, &iso),
                        move |p, ()| {
                            p.reparando.set(false);
                            let dialogo = dialogo(Some(titulo), Some(ajuda));
                            dialogo.add_response("ok", "Entendi");
                            dialogo.present(Some(&p.janela));
                        },
                    );
                },
            );
    }

    fn abrir_ajustes(&self) {
        if let Some(app) = self.janela.application() {
            app.activate_action("ajustes", None);
        }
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

/// Outro processo, para o programa continuar aberto se esta janela fechar.
fn abrir_separado(argumentos: &[&str]) -> Result<()> {
    let mut filho = Command::new(std::env::current_exe()?)
        .args(argumentos)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("não consegui abrir o programa")?;
    std::thread::spawn(move || filho.wait());
    Ok(())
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
    let grade = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .homogeneous(true)
        .min_children_per_line(2)
        .max_children_per_line(8)
        .valign(gtk::Align::Start)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .build();
    let rolagem = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&grade)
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
    let (reparo, reparar) = pagina_vazia(
        ID,
        "Repare o Windows",
        "Reinstala o Windows e mantém seus programas e documentos. Escolha uma ISO do Windows 11 na mesma edição e no mesmo idioma, de versão igual ou mais nova.\n\nO Windows será desligado: salve antes os documentos abertos. Para poder voltar atrás, crie um snapshot em Ajustes, na página Disco.",
        "Escolher ISO…",
    );
    let voltar = gtk::Button::builder()
        .label("Voltar")
        .halign(gtk::Align::Center)
        .css_classes(["pill"])
        .build();
    let botoes = gtk::Box::builder()
        .spacing(12)
        .halign(gtk::Align::Center)
        .build();
    reparo.set_child(Some(&botoes));
    botoes.append(&voltar);
    botoes.append(&reparar);
    let pilha = gtk::Stack::new();
    pilha.add_named(&reparo, Some("reparar"));
    pilha.add_named(&rolagem, Some("programas"));
    pilha.add_named(&vazia, Some("vazia"));
    pilha.add_named(&sem_vm, Some("instalar"));

    let engrenagem = gtk::Button::builder()
        .icon_name("emblem-system-symbolic")
        .tooltip_text("Ajustes")
        .build();
    let menu = gio::Menu::new();
    menu.append(Some("Atualizar a lista de programas"), Some("win.procurar"));
    menu.append(Some("Mostrar a área de trabalho"), Some("win.tela"));
    for (rotulo, acao) in [
        ("Instalar Windows…", "win.instalar"),
        ("Reparar Windows…", "win.reparar"),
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
    let executar = gtk::Button::builder()
        .label("Executar…")
        .tooltip_text("Executar um programa pelo caminho")
        .build();
    let no_windows = gtk::Button::builder()
        .label("Procurar…")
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
    let rodape = gtk::Box::builder()
        .spacing(12)
        .margin_top(8)
        .margin_bottom(8)
        .margin_start(16)
        .margin_end(16)
        .build();
    rodape.append(&estado);
    rodape.append(&energia);

    let conteudo = adw::ToolbarView::builder().content(&pilha).build();
    conteudo.add_top_bar(&topo);
    conteudo.add_bottom_bar(&rodape);
    let avisos = adw::ToastOverlay::new();
    avisos.set_child(Some(&conteudo));
    let janela = adw::ApplicationWindow::builder()
        .application(app)
        .title(TITULO)
        .icon_name(ID)
        .default_width(760)
        .default_height(600)
        .content(&avisos)
        .build();

    let p = Rc::new(Painel {
        caminhos,
        janela,
        avisos,
        pilha,
        grade,
        estado,
        energia,
        ocupado: Cell::new(false),
        reparando: Cell::new(false),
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
    let f = ao(|p| p.mudar_energia());
    p.energia.connect_clicked(move |_| f());
    let f = ao(|p| p.procurar_programas());
    procurar.connect_clicked(move |_| f());
    let f = ao(|p| p.reparar());
    reparar.connect_clicked(move |_| f());
    let f = ao(|p| p.mostrar_reparo(false));
    voltar.connect_clicked(move |_| f());
    let f = ao(|p| p.instalar());
    instalar.connect_clicked(move |_| f());
    for (nome, f) in [
        ("procurar", ao(|p| p.procurar_programas())),
        ("tela", ao(|p| p.mostrar_area_de_trabalho())),
        ("instalar", ao(|p| p.instalar())),
        ("reparar", ao(|p| p.mostrar_reparo(true))),
    ] {
        let acao = gio::SimpleAction::new(nome, None);
        acao.connect_activate(move |_, _| f());
        p.janela.add_action(&acao);
    }
    p.grade.connect_child_activated({
        let p = p.clone();
        move |_, bloco| {
            let atalho = p.mostrados.borrow().get(bloco.index() as usize).cloned();
            if let Some(atalho) = atalho {
                p.abrir_programa(&atalho);
            }
        }
    });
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

fn achar_janela(app: &adw::Application, titulo: &str) -> Option<gtk::Window> {
    app.windows()
        .into_iter()
        .find(|j| j.title().is_some_and(|t| t == titulo))
}

fn mostrar_painel(app: &adw::Application, caminhos: &Caminhos) {
    match achar_janela(app, TITULO) {
        Some(janela) => janela.present(),
        None => montar(app, caminhos.clone()).janela.present(),
    }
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
