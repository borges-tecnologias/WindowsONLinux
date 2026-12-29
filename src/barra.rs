//! Barra flutuante: uso do Windows e controles da máquina, sempre por cima das outras janelas.
use crate::ajustes::{dialogo, segundo_plano};
use crate::aparencia::{Aparencia, Modo, TAMANHOS, TRANSPARENCIAS};
use crate::config::{Caminhos, Config, Tema};
use crate::medidas::{INTERVALO, Medidas, Situacao, grafico, medir, tamanho};
use crate::painel::{ID, abrir_separado, achar_janela};
use crate::{bandeja, dock, tema, vm};
use adw::prelude::*;
use adw::{gdk, gio, glib, gtk};
use anyhow::Result;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// Identifica a janela para `dock`.
const TITULO: &str = "Windows — Barra";
const AJUSTES: &str = "Ajustes da barra";
/// Quanto da borda direita, em pixels, serve para puxar.
const BORDA: f64 = 14.0;
const EXTENSAO: &str = "barra@janela";
/// De quanto em quanto tempo a barra pergunta ao GNOME se deve se ocultar.
const VIGIA: Duration = Duration::from_millis(200);
/// Perguntas seguidas com a mesma resposta: passar o mouse depressa não faz a barra piscar.
const FIRMEZA: i32 = 2;
/// Perguntas em que ela continua na tela depois de aberta pelo ícone: 3 segundos.
const FOLGA: i32 = 15;
struct Barra {
    caminhos: Caminhos,
    janela: gtk::ApplicationWindow,
    corpo: gtk::Box,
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
    aparencia: Cell<Aparencia>,
    /// Escondida por um instante; o mouse ou o fim da outra janela a traz de volta.
    recolhida: Cell<bool>,
    /// Quantas perguntas seguidas pediram para mudar `recolhida`.
    pedidos: Cell<i32>,
    esmaecer: adw::TimedAnimation,
    /// O último nível pedido ao GNOME.
    nivel: Cell<Option<dock::Nivel>>,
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

    fn recolher(&self, recolhida: bool) {
        self.pedidos.set(0);
        if self.recolhida.replace(recolhida) == recolhida {
            return;
        }
        // Recolhida, ela deixa os cliques passarem para a janela que está embaixo.
        if let Some(superficie) = self.janela.surface() {
            let nada = gtk::cairo::Region::create();
            superficie.set_input_region(recolhida.then_some(&nada));
        }
        self.esmaecer.set_value_from(self.janela.opacity());
        self.esmaecer
            .set_value_to(if recolhida { 0.0 } else { 1.0 });
        self.esmaecer.play();
    }

    fn nivelar(&self, no_topo: bool) {
        let nivel = dock::Nivel {
            no_topo,
            em_todas_as_areas: self.aparencia.get().em_todas_as_areas,
        };
        if self.nivel.replace(Some(nivel)) != Some(nivel) {
            let _ = dock::flutuar(TITULO, None, nivel);
        }
    }

    fn outra_janela(&self) -> bool {
        let app = self.janela.application();
        app.is_some_and(|app| app.windows().iter().filter(|j| j.is_visible()).count() > 1)
    }

    /// Depois de uma atualização, troca este processo pela versão nova. Oculta, espera voltar à tela, porque
    /// começar de novo a mostraria.
    fn renovar(&self) {
        if !self.janela.is_visible() || self.ocupada.get() || self.outra_janela() {
            return;
        }
        let (Ok(atual), Ok(programa)) = (std::env::current_exe(), crate::config::programa()) else {
            return;
        };
        if atual != programa && programa.is_file() {
            use std::os::unix::process::CommandExt;
            self.guardar();
            // Só volta se falhar.
            let erro = std::process::Command::new(programa).arg("barra").exec();
            eprintln!("a barra continua na versão antiga: {erro}");
        }
    }

    async fn vigiar(&self) {
        let modo = self.aparencia.get().modo;
        let estado = match modo {
            Modo::Topo => None,
            _ => estado_no_gnome().await,
        };
        // Sem a extensão, o GNOME não responde: a barra deixa as janelas passarem por cima dela.
        self.nivelar(modo == Modo::Topo || estado.is_some());
        // Com os Ajustes ou uma pergunta na tela, a barra precisa ser vista.
        let exibir =
            self.outra_janela() || estado.is_none_or(|(coberta, mouse)| modo.exibe(coberta, mouse));
        let pedidos = self.pedidos.get() + 1;
        if exibir != self.recolhida.get() {
            self.pedidos.set(pedidos.min(0));
        } else if pedidos < FIRMEZA {
            self.pedidos.set(pedidos);
        } else {
            self.recolher(!exibir);
        }
    }

    /// Passa pelo topo para sair de trás das outras janelas; depois vale o que está nos Ajustes.
    fn nivel_ao_abrir(&self) -> dock::Nivel {
        dock::Nivel {
            no_topo: true,
            em_todas_as_areas: self.aparencia.get().em_todas_as_areas,
        }
    }

    fn aparecer(self: &B) {
        self.recolher(false);
        self.pedidos.set(-FOLGA);
        if !self.janela.is_visible() {
            // Invisível até chegar ao lugar, para não aparecer pulando pela tela.
            self.janela.set_opacity(0.0);
            self.janela.set_visible(true);
            let (b, tentativas) = (self.clone(), Cell::new(0));
            glib::timeout_add_local(Duration::from_millis(50), move || {
                tentativas.set(tentativas.get() + 1);
                let lugar = b.lugar.get().or_else(|| b.lugar_inicial());
                let pronto = dock::flutuar(TITULO, lugar, b.nivel_ao_abrir()).unwrap_or(false);
                if !pronto && tentativas.get() < 40 {
                    return glib::ControlFlow::Continue;
                }
                b.nivel.set(None);
                b.janela.set_opacity(1.0);
                glib::ControlFlow::Break
            });
        } else {
            let _ = dock::flutuar(TITULO, None, self.nivel_ao_abrir());
            self.nivel.set(None);
        }
        self.janela.present();
        self.medir();
    }

    fn vestir(&self, nova: Aparencia) {
        let nova = nova.dentro_dos_limites();
        self.aparencia.set(nova);
        tema::aplicar_na_barra(&nova.css());
        let escala = nova.escala();
        self.grafico.set_content_width((110.0 * escala) as i32);
        self.grafico.set_content_height((24.0 * escala) as i32);
        self.corpo
            .set_size_request((nova.largura * escala) as i32, -1);
    }

    fn guardar(&self) {
        if let Err(erro) = self.aparencia.get().salvar(&self.caminhos) {
            std::thread::spawn(move || crate::notificar(&erro));
        }
    }

    /// Puxar a borda direita muda a largura.
    fn permitir_puxar(self: &B) {
        let na_borda = |b: &Barra, x: f64| {
            b.aparencia.get().redimensionar && x > f64::from(b.janela.width()) - BORDA
        };
        let ponteiro = gtk::EventControllerMotion::new();
        ponteiro.connect_motion({
            let b = self.clone();
            move |_, x, _| {
                let cursor = na_borda(&b, x).then_some("ew-resize");
                b.janela.set_cursor_from_name(cursor);
            }
        });
        self.janela.add_controller(ponteiro);

        let puxar = gtk::GestureDrag::new();
        // Antes dos botões e do arrastar da barra inteira.
        puxar.set_propagation_phase(gtk::PropagationPhase::Capture);
        let inicial = Rc::new(Cell::new(0.0));
        puxar.connect_drag_begin({
            let (b, inicial) = (self.clone(), inicial.clone());
            move |gesto, x, _| {
                let puxando = na_borda(&b, x);
                gesto.set_state(if puxando {
                    gtk::EventSequenceState::Claimed
                } else {
                    gtk::EventSequenceState::Denied
                });
                inicial.set(f64::from(b.janela.width()));
            }
        });
        puxar.connect_drag_update({
            let b = self.clone();
            move |_, dx, _| {
                let mut nova = b.aparencia.get();
                nova.largura = (inicial.get() + dx) / nova.escala();
                b.vestir(nova);
            }
        });
        puxar.connect_drag_end({
            let b = self.clone();
            move |_, _, _| b.guardar()
        });
        self.janela.add_controller(puxar);
    }

    fn abrir_ajustes(self: &B) {
        let Some(app) = self.janela.application().and_downcast::<adw::Application>() else {
            return;
        };
        match achar_janela(&app, AJUSTES) {
            Some(aberta) => aberta.present(),
            None => janela_de_ajustes(self, &app).present(),
        }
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

async fn estado_no_gnome() -> Option<(bool, bool)> {
    let barramento = gio::bus_get_future(gio::BusType::Session).await.ok()?;
    barramento
        .call_future(
            Some("org.gnome.Shell"),
            "/br/janela/Barra",
            "br.janela.Barra",
            "Estado",
            None,
            None,
            gio::DBusCallFlags::NO_AUTO_START,
            1000,
        )
        .await
        .ok()?
        .get()
}

/// O GNOME só carrega uma extensão recém-instalada na próxima vez que a pessoa entra no Ubuntu.
fn ativar_extensao() {
    let existe = gio::SettingsSchemaSource::default()
        .is_some_and(|fonte| fonte.lookup("org.gnome.shell", true).is_some());
    if !existe {
        return;
    }
    let gnome = gio::Settings::new("org.gnome.shell");
    let mut ativas: Vec<String> = gnome
        .strv("enabled-extensions")
        .iter()
        .map(|e| e.to_string())
        .collect();
    if !ativas.iter().any(|e| e == EXTENSAO) {
        ativas.push(EXTENSAO.into());
        let _ = gnome.set_strv("enabled-extensions", ativas);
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
    coluna.set_hexpand(true);
    coluna
}

fn regua(titulo: &str, (menor, maior): (f64, f64), valor: f64) -> (adw::ActionRow, gtk::Scale) {
    let regua = gtk::Scale::with_range(gtk::Orientation::Horizontal, menor, maior, 1.0);
    regua.set_value(valor);
    regua.set_width_request(260);
    regua.set_valign(gtk::Align::Center);
    regua.set_draw_value(true);
    regua.set_value_pos(gtk::PositionType::Right);
    regua.set_format_value_func(|_, v| format!("{v:.0}%"));
    regua.update_property(&[gtk::accessible::Property::Label(titulo)]);
    let linha = adw::ActionRow::builder().title(titulo).build();
    linha.add_suffix(&regua);
    (linha, regua)
}

fn explicar_modo(linha: &adw::ComboRow, modo: Modo) {
    linha.set_subtitle(match modo {
        Modo::Topo => "Fica por cima de todas as janelas",
        Modo::Janela => "Some quando há uma janela no lugar dela; passe o mouse ali para vê-la",
        Modo::Mouse => "Passe o mouse no lugar dela para vê-la",
    });
    if modo == Modo::Topo {
        return;
    }
    let linha = linha.downgrade();
    glib::spawn_future_local(async move {
        if estado_no_gnome().await.is_none()
            && let Some(linha) = linha.upgrade()
        {
            linha.set_subtitle(match modo {
                Modo::Janela => "As janelas já ficam por cima dela. Para ela voltar com o mouse, saia da sua conta do Ubuntu e entre de novo",
                _ => "Para começar a valer, saia da sua conta do Ubuntu e entre de novo",
            });
        }
    });
}

/// Janela separada: precisa funcionar com a barra oculta.
fn janela_de_ajustes(b: &B, app: &adw::Application) -> adw::ApplicationWindow {
    let atual = b.aparencia.get();
    let exibir = adw::SwitchRow::builder()
        .title("Exibir a barra")
        .subtitle("Desligada, fica só o ícone na barra superior do Ubuntu")
        .active(b.janela.is_visible())
        .build();
    let (linha_tamanho, tamanho) = regua("Tamanho", TAMANHOS, atual.tamanho);
    let (linha_transparencia, transparencia) =
        regua("Transparência", TRANSPARENCIAS, atual.transparencia);
    let redimensionar = adw::SwitchRow::builder()
        .title("Permitir redimensionar")
        .subtitle("Puxe a borda direita da barra para mudar a largura")
        .active(atual.redimensionar)
        .build();
    let com_o_app = adw::SwitchRow::builder()
        .title("Abrir junto com o aplicativo")
        .active(atual.com_o_app)
        .build();
    let areas = adw::SwitchRow::builder()
        .title("Em todas as áreas de trabalho")
        .active(atual.em_todas_as_areas)
        .build();
    let nomes: Vec<&str> = Modo::TODOS.iter().map(|(_, nome)| *nome).collect();
    let qual = |modo| Modo::TODOS.iter().position(|(m, _)| *m == modo);
    let modo = adw::ComboRow::builder()
        .title("Comportamento")
        .model(&gtk::StringList::new(&nomes))
        .selected(qual(atual.modo).unwrap_or(0) as u32)
        .build();
    explicar_modo(&modo, atual.modo);
    let grupo = adw::PreferencesGroup::new();
    grupo.add(&exibir);
    grupo.add(&com_o_app);
    grupo.add(&modo);
    grupo.add(&areas);
    grupo.add(&linha_tamanho);
    grupo.add(&linha_transparencia);
    grupo.add(&redimensionar);
    let zerar = gtk::Button::builder()
        .label("Zerar configuração")
        .tooltip_text("Volta ao tamanho, à transparência, à largura e ao lugar originais")
        .build();
    let do_app = gtk::Button::builder().label("Ajustes do Windows…").build();
    let botoes = gtk::Box::builder()
        .spacing(12)
        .halign(gtk::Align::Center)
        .build();
    botoes.append(&zerar);
    botoes.append(&do_app);
    let rodape = adw::PreferencesGroup::new();
    rodape.add(&botoes);
    let pagina = adw::PreferencesPage::new();
    pagina.add(&grupo);
    pagina.add(&rodape);
    let conteudo = adw::ToolbarView::builder().content(&pagina).build();
    conteudo.add_top_bar(&adw::HeaderBar::new());
    let janela = adw::ApplicationWindow::builder()
        .application(app)
        .title(AJUSTES)
        .icon_name(ID)
        .default_width(620)
        .default_height(610)
        .content(&conteudo)
        .build();

    exibir.connect_active_notify({
        let b = b.clone();
        move |exibir| match (exibir.is_active(), b.janela.is_visible()) {
            (true, false) => b.aparecer(),
            (false, true) => b.ocultar(),
            _ => {}
        }
    });
    // A barra também pode ser ocultada pelo botão dela ou pelo ícone.
    let ouvinte = b.janela.connect_visible_notify({
        let exibir = exibir.downgrade();
        move |barra| {
            if let Some(exibir) = exibir.upgrade() {
                exibir.set_active(barra.is_visible());
            }
        }
    });
    let mudar = |f: fn(&mut Aparencia, f64)| {
        let b = b.clone();
        move |regua: &gtk::Scale| {
            let mut nova = b.aparencia.get();
            f(&mut nova, regua.value());
            b.vestir(nova);
        }
    };
    tamanho.connect_value_changed(mudar(|a, v| a.tamanho = v));
    transparencia.connect_value_changed(mudar(|a, v| a.transparencia = v));
    redimensionar.connect_active_notify({
        let b = b.clone();
        move |linha| {
            let mut nova = b.aparencia.get();
            nova.redimensionar = linha.is_active();
            b.vestir(nova);
        }
    });
    areas.connect_active_notify({
        let b = b.clone();
        move |linha| {
            let mut nova = b.aparencia.get();
            nova.em_todas_as_areas = linha.is_active();
            b.vestir(nova);
        }
    });
    com_o_app.connect_active_notify({
        let b = b.clone();
        move |linha| {
            let mut nova = b.aparencia.get();
            nova.com_o_app = linha.is_active();
            b.vestir(nova);
        }
    });
    modo.connect_selected_notify({
        let b = b.clone();
        move |linha| {
            let mut nova = b.aparencia.get();
            nova.modo = Modo::TODOS[linha.selected() as usize].0;
            b.vestir(nova);
            if nova.modo != Modo::Topo {
                ativar_extensao();
            }
            explicar_modo(linha, nova.modo);
        }
    });
    zerar.connect_clicked({
        let b = b.clone();
        move |_| {
            let padrao = Aparencia::default();
            tamanho.set_value(padrao.tamanho);
            transparencia.set_value(padrao.transparencia);
            redimensionar.set_active(padrao.redimensionar);
            modo.set_selected(0);
            com_o_app.set_active(padrao.com_o_app);
            areas.set_active(padrao.em_todas_as_areas);
            // Por último, porque a largura não tem controle nesta janela.
            b.vestir(padrao);
            b.guardar();
            b.lugar.set(None);
            // Espera a janela assumir a largura nova, que entra na conta do centro.
            let b = b.clone();
            glib::timeout_add_local_once(Duration::from_millis(200), move || {
                let _ = dock::flutuar(TITULO, b.lugar_inicial(), b.nivel_ao_abrir());
                b.nivel.set(None);
            });
        }
    });
    do_app.connect_clicked(|_| {
        if let Err(erro) = abrir_separado(&["ajustes"]) {
            std::thread::spawn(move || crate::notificar(&erro));
        }
    });
    let (b, ouvinte) = (b.clone(), Cell::new(Some(ouvinte)));
    janela.connect_close_request(move |_| {
        b.guardar();
        if let Some(ouvinte) = ouvinte.take() {
            b.janela.disconnect(ouvinte);
        }
        glib::Propagation::Proceed
    });
    janela
}

fn montar(app: &adw::Application, caminhos: &Caminhos) -> B {
    let corpo = gtk::Box::builder().css_classes(["corpo"]).build();
    let luz = gtk::Box::builder()
        .css_classes(["luz"])
        .valign(gtk::Align::Center)
        .build();
    let situacao = gtk::Label::builder().xalign(0.0).build();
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
    let (cpu, grafico) = (gtk::Label::new(None), grafico(&medidas, 0, 0));
    let ram = (gtk::Label::builder().width_chars(16).build(), nivel());
    let disco = (gtk::Label::builder().width_chars(32).build(), nivel());
    grafico.set_hexpand(true);
    grafico.set_overflow(gtk::Overflow::Hidden);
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
    let ajustes = botao("emblem-system-symbolic", "Ajustes");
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
    ajustes.set_tooltip_text(Some("Tamanho, transparência e largura da barra"));
    for botao in [
        &pausar, &hibernar, &reiniciar, &desligar, &live, &ajustes, &ocultar,
    ] {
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
    let opacidade = adw::PropertyAnimationTarget::new(&janela, "opacity");
    let esmaecer = adw::TimedAnimation::new(&janela, 1.0, 0.0, 200, opacidade);
    let b = Rc::new(Barra {
        caminhos: caminhos.clone(),
        janela,
        corpo,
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
        aparencia: Cell::default(),
        recolhida: Cell::default(),
        pedidos: Cell::default(),
        esmaecer,
        nivel: Cell::default(),
    });
    b.vestir(Aparencia::carregar(caminhos));
    b.permitir_puxar();
    // No lugar do menu do GNOME, que mudaria o nível da barra sem os Ajustes saberem.
    let direito = gtk::GestureClick::builder()
        .button(gdk::BUTTON_SECONDARY)
        .propagation_phase(gtk::PropagationPhase::Capture)
        .build();
    direito.connect_pressed({
        let b = b.clone();
        move |gesto, _, _, _| {
            gesto.set_state(gtk::EventSequenceState::Claimed);
            b.abrir_ajustes();
        }
    });
    b.janela.add_controller(direito);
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
    ao(&ajustes, |b| b.abrir_ajustes());
    ao(&ocultar, |b| b.ocultar());
    b.janela.connect_close_request({
        let b = b.clone();
        move |_| {
            b.ocultar();
            glib::Propagation::Stop
        }
    });
    // Fechada pelo ícone, a janela de Ajustes não chega a gravar.
    app.connect_shutdown({
        let b = b.clone();
        move |_| b.guardar()
    });
    glib::timeout_add_local(INTERVALO, {
        let b = b.clone();
        move || {
            b.renovar();
            b.medir();
            glib::ControlFlow::Continue
        }
    });
    glib::spawn_future_local({
        let b = b.clone();
        async move {
            loop {
                glib::timeout_future(VIGIA).await;
                if b.janela.is_visible() {
                    b.vigiar().await;
                }
            }
        }
    });
    if let Some(barramento) = app.dbus_connection() {
        let (dona, app) = (b.clone(), app.downgrade());
        let escolher = move |item| match (item, app.upgrade()) {
            (0, _) => dona.aparecer(),
            (1, _) => dona.abrir_ajustes(),
            (2, _) => dona.live(),
            (_, Some(app)) => app.quit(),
            _ => {}
        };
        let itens = &[
            "Mostrar a barra",
            "Ajustes",
            "Ir para o Modo Live",
            "Fechar a barra",
        ];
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
