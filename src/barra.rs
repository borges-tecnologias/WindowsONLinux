//! Barra flutuante: uso do Windows e controles da máquina, sempre por cima das outras janelas.
use crate::ajustes::{dialogo, segundo_plano};
use crate::config::{Caminhos, Config, Tema};
use crate::medidas::{INTERVALO, Medidas, Situacao, grafico, medir, tamanho};
use crate::painel::{ID, abrir_separado};
use crate::{bandeja, dock, tema, vm};
use adw::prelude::*;
use adw::{gdk, glib, gtk};
use anyhow::Result;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// Identifica a janela para `dock`.
const TITULO: &str = "Windows — Barra";
struct Barra {
    caminhos: Caminhos,
    janela: gtk::ApplicationWindow,
    luz: gtk::Box,
    situacao: gtk::Label,
    cpu: gtk::Label,
    grafico: gtk::DrawingArea,
    ram: (gtk::Label, gtk::ProgressBar),
    disco: (gtk::Label, gtk::ProgressBar),
    pausar: gtk::Button,
    /// Só servem com o Windows ligado.
    energia: Vec<gtk::Button>,
    medidas: Rc<RefCell<Medidas>>,
    medindo: Cell<bool>,
    ocupada: Cell<bool>,
    /// Onde a barra estava ao ser ocultada.
    lugar: Cell<Option<(i32, i32)>>,
    icone_visivel: Rc<Cell<bool>>,
}

type B = Rc<Barra>;

impl Barra {
    fn medir(self: &B) {
        if !self.janela.is_visible() || self.medindo.replace(true) {
            return;
        }
        let (b, p) = (self.clone(), self.caminhos.clone());
        let antes = self.medidas.borrow().clone();
        segundo_plano(
            move || Ok(medir(&p, antes)),
            move |m| {
                b.medindo.set(false);
                if let Ok(m) = m {
                    b.medidas.replace(m);
                }
                b.mostrar();
            },
        );
    }

    fn mostrar(&self) {
        let m = self.medidas.borrow();
        let ligado = m.situacao != Situacao::Desligado;
        let pausado = m.situacao == Situacao::Pausado;
        if !self.ocupada.get() {
            self.situacao.set_text(match m.situacao {
                Situacao::Desligado => "Desligado",
                Situacao::Ligado => "Ligado",
                Situacao::Pausado => "Pausado",
            });
        }
        self.luz.set_css_classes(match m.situacao {
            Situacao::Desligado => &["luz"],
            Situacao::Ligado => &["luz", "ligada"],
            Situacao::Pausado => &["luz", "pausada"],
        });
        for botao in &self.energia {
            botao.set_sensitive(ligado && !self.ocupada.get());
        }
        let (icone, rotulo) = if pausado {
            ("media-playback-start-symbolic", "Continuar")
        } else {
            ("media-playback-pause-symbolic", "Pausar")
        };
        self.pausar.set_child(Some(&icone_e_nome(icone, rotulo)));

        self.grafico.queue_draw();
        let cpu = m.cpu.map(|c| format!("{:.0}%", c * 100.0));
        self.cpu.set_text(cpu.as_deref().unwrap_or("—"));
        let uso = |(texto, nivel): &(gtk::Label, gtk::ProgressBar),
                   medida: Option<(u64, u64)>,
                   escrever: fn(u64, u64) -> String| {
            let escrito = medida.map(|(usado, total)| escrever(usado, total));
            texto.set_text(escrito.as_deref().unwrap_or("—"));
            let (usado, total) = medida.unwrap_or((0, 1));
            nivel.set_fraction(usado as f64 / total as f64);
        };
        uso(&self.ram, m.ram, |usado, total| {
            format!("{} de {}", tamanho(usado), tamanho(total))
        });
        uso(&self.disco, m.disco, |usado, total| {
            format!(
                "{} de {} · {} livres",
                tamanho(usado),
                tamanho(total),
                tamanho(total.saturating_sub(usado))
            )
        });
    }

    fn fazer(
        self: &B,
        texto: &str,
        trabalho: impl FnOnce(&Config, &Caminhos) -> Result<()> + Send + 'static,
    ) {
        if self.ocupada.replace(true) {
            return;
        }
        self.situacao.set_text(texto);
        self.mostrar();
        let (b, p) = (self.clone(), self.caminhos.clone());
        segundo_plano(
            move || {
                let resultado = Config::carregar(&p).and_then(|c| trabalho(&c, &p));
                if let Err(erro) = &resultado {
                    crate::notificar(erro);
                }
                resultado
            },
            move |_| {
                b.ocupada.set(false);
                b.mostrar();
                b.medir();
            },
        );
    }

    fn confirmar(self: &B, titulo: &str, sim: &str, fazer: impl Fn(&B) + 'static) {
        let dialogo = dialogo(
            Some(titulo),
            Some(
                "Se algum programa perguntar, salve seu documento. O que ficou aberto no Modo Live será fechado sem salvar.",
            ),
        );
        dialogo.add_responses(&[("nao", "Cancelar"), ("sim", sim)]);
        dialogo.set_response_appearance("sim", adw::ResponseAppearance::Destructive);
        dialogo.set_default_response(Some("nao"));
        dialogo.set_close_response("nao");
        let b = self.clone();
        dialogo.connect_response(Some("sim"), move |_, _| fazer(&b));
        dialogo.present(Some(&self.janela));
    }

    fn live(&self) {
        if let Err(erro) = abrir_separado(&["live"]) {
            std::thread::spawn(move || crate::notificar(&erro));
        }
    }

    fn ocultar(&self) {
        self.lugar.set(dock::lugar(TITULO).ok().flatten());
        self.janela.set_visible(false);
        if !self.icone_visivel.get() {
            // Sem o ícone, não haveria como trazer a barra de volta.
            if let Some(app) = self.janela.application() {
                app.quit();
            }
        }
    }

    fn aparecer(self: &B) {
        if !self.janela.is_visible() {
            // Invisível até chegar ao lugar, para não aparecer pulando pela tela.
            self.janela.set_opacity(0.0);
            self.janela.set_visible(true);
            let (b, tentativas) = (self.clone(), Cell::new(0));
            glib::timeout_add_local(Duration::from_millis(50), move || {
                tentativas.set(tentativas.get() + 1);
                let lugar = b.lugar.get().or_else(|| b.lugar_inicial());
                let pronto = dock::flutuar(TITULO, lugar).unwrap_or(false);
                if !pronto && tentativas.get() < 40 {
                    return glib::ControlFlow::Continue;
                }
                b.janela.set_opacity(1.0);
                glib::ControlFlow::Break
            });
        }
        self.janela.present();
        self.medir();
    }

    /// No alto e no meio do primeiro monitor.
    fn lugar_inicial(&self) -> Option<(i32, i32)> {
        let monitor = gdk::Display::default()?
            .monitors()
            .item(0)
            .and_downcast::<gdk::Monitor>()?;
        let (area, escala) = (monitor.geometry(), self.janela.scale_factor());
        let x = area.x() + (area.width() - self.janela.width()) / 2;
        Some((x * escala, (area.y() + 48) * escala))
    }
}

fn icone_e_nome(icone: &str, nome: &str) -> gtk::Box {
    let caixa = gtk::Box::new(gtk::Orientation::Vertical, 4);
    caixa.append(&gtk::Image::from_icon_name(icone));
    caixa.append(&gtk::Label::new(Some(nome)));
    caixa
}

fn botao(icone: &str, nome: &str) -> gtk::Button {
    gtk::Button::builder()
        .child(&icone_e_nome(icone, nome))
        .valign(gtk::Align::Center)
        .css_classes(["flat"])
        .build()
}

fn coluna(titulo: &str, valor: &gtk::Label, medidor: &impl IsA<gtk::Widget>) -> gtk::Box {
    let alto = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    let titulo = gtk::Label::builder()
        .label(titulo)
        .css_classes(["titulo"])
        .build();
    valor.set_hexpand(true);
    valor.set_xalign(1.0);
    valor.add_css_class("numeric");
    alto.append(&titulo);
    alto.append(valor);
    let coluna = gtk::Box::new(gtk::Orientation::Vertical, 6);
    coluna.append(&alto);
    coluna.append(medidor);
    coluna
}

fn montar(app: &adw::Application, caminhos: &Caminhos) -> B {
    let corpo = gtk::Box::builder()
        .spacing(24)
        .css_classes(["corpo"])
        .build();
    let luz = gtk::Box::builder()
        .css_classes(["luz"])
        .valign(gtk::Align::Center)
        .build();
    let situacao = gtk::Label::builder().xalign(0.0).width_chars(12).build();
    let nome = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    nome.append(&luz);
    nome.append(&situacao);
    corpo.append(&nome);

    let nivel = || {
        gtk::ProgressBar::builder()
            .vexpand(true)
            .valign(gtk::Align::Center)
            .build()
    };
    let medidas = Rc::new(RefCell::new(Medidas::default()));
    let (cpu, grafico) = (gtk::Label::new(None), grafico(&medidas, 170, 24));
    let ram = (gtk::Label::builder().width_chars(16).build(), nivel());
    let disco = (gtk::Label::builder().width_chars(32).build(), nivel());
    cpu.add_css_class("numeric");
    let no_centro = gtk::Overlay::builder().child(&grafico).build();
    no_centro.add_overlay(&cpu);
    let processador = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let titulo = gtk::Label::builder()
        .label("Processador")
        .css_classes(["titulo"])
        .build();
    processador.append(&titulo);
    processador.append(&no_centro);
    corpo.append(&processador);
    corpo.append(&coluna("Memória", &ram.0, &ram.1));
    corpo.append(&coluna("Disco C:", &disco.0, &disco.1));

    let pausar = botao("media-playback-pause-symbolic", "Pausar");
    let hibernar = botao("weather-clear-night-symbolic", "Hibernar");
    let reiniciar = botao("view-refresh-symbolic", "Reiniciar");
    let desligar = botao("system-shutdown-symbolic", "Desligar");
    let live = botao("video-display-symbolic", "Modo Live");
    let ocultar = botao("go-up-symbolic", "Ocultar");
    pausar.set_tooltip_text(Some(
        "Congela o Windows; a memória continua ocupada. Abrir um programa continua sozinho",
    ));
    hibernar.set_tooltip_text(Some(
        "Desliga guardando tudo o que está aberto, que volta quando o Windows ligar",
    ));
    live.set_tooltip_text(Some("Mostra a área de trabalho do Windows"));
    ocultar.set_tooltip_text(Some("Deixa só o ícone na barra superior"));
    let botoes = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    for botao in [&pausar, &hibernar, &reiniciar, &desligar, &live, &ocultar] {
        botoes.append(botao);
    }
    corpo.append(&botoes);

    let janela = gtk::ApplicationWindow::builder()
        .application(app)
        .title(TITULO)
        .decorated(false)
        .resizable(false)
        .css_classes(["barra"])
        .child(&gtk::WindowHandle::builder().child(&corpo).build())
        .build();
    let b = Rc::new(Barra {
        caminhos: caminhos.clone(),
        janela,
        luz,
        situacao,
        cpu,
        grafico,
        ram,
        disco,
        pausar: pausar.clone(),
        energia: vec![
            pausar.clone(),
            hibernar.clone(),
            reiniciar.clone(),
            desligar.clone(),
        ],
        medidas,
        medindo: Cell::default(),
        ocupada: Cell::default(),
        lugar: Cell::default(),
        icone_visivel: Rc::default(),
    });
    b.mostrar();

    let ao = |botao: &gtk::Button, f: fn(&B)| {
        let b = b.clone();
        botao.connect_clicked(move |_| f(&b));
    };
    ao(&pausar, |b| {
        if b.medidas.borrow().situacao == Situacao::Pausado {
            b.fazer("Continuando…", |_, p| vm::acordar(p));
        } else {
            b.fazer("Pausando…", |_, p| vm::pausar(p));
        }
    });
    ao(&hibernar, |b| {
        b.fazer("Hibernando…", |_, p| crate::hibernar(p))
    });
    ao(&reiniciar, |b| {
        b.confirmar("Reiniciar o Windows?", "Reiniciar", |b| {
            b.fazer("Reiniciando…", crate::reiniciar)
        })
    });
    ao(&desligar, |b| {
        b.confirmar("Desligar o Windows?", "Desligar", |b| {
            b.fazer("Desligando…", |c, p| crate::desligar(c, p, true))
        })
    });
    ao(&live, |b| b.live());
    ao(&ocultar, |b| b.ocultar());
    b.janela.connect_close_request({
        let b = b.clone();
        move |_| {
            b.ocultar();
            glib::Propagation::Stop
        }
    });
    glib::timeout_add_local(INTERVALO, {
        let b = b.clone();
        move || {
            b.medir();
            glib::ControlFlow::Continue
        }
    });
    if let Some(barramento) = app.dbus_connection() {
        let (dona, app) = (b.clone(), app.downgrade());
        let escolher = move |item| match (item, app.upgrade()) {
            (0, _) => dona.aparecer(),
            (1, _) => dona.live(),
            (_, Some(app)) => app.quit(),
            _ => {}
        };
        let itens = &["Mostrar a barra", "Ir para o Modo Live", "Fechar a barra"];
        if let Err(erro) = bandeja::criar(&barramento, itens, escolher, b.icone_visivel.clone()) {
            eprintln!("sem ícone na barra superior: {erro:#}");
        }
    }
    b
}

pub fn abrir(caminhos: Caminhos) -> Result<()> {
    // No Wayland, o GNOME não deixa um programa ficar por cima nem escolher onde aparece.
    gdk::set_allowed_backends("x11,*");
    let app = adw::Application::builder()
        .application_id(format!("{ID}.Barra"))
        .build();
    app.connect_startup(|_| tema::aplicar(Tema::Preto));
    let barra = RefCell::new(None);
    // Abrir de novo só mostra a barra que já existe.
    app.connect_activate(move |app| {
        barra
            .borrow_mut()
            .get_or_insert_with(|| montar(app, &caminhos))
            .aparecer();
    });
    app.run_with_args::<&str>(&[]);
    Ok(())
}
