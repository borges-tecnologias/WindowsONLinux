//! Cartões da janela principal com o uso e os detalhes da máquina virtual.
use crate::ajustes::segundo_plano;
use crate::config::{Caminhos, Config, Rede};
use crate::medidas::{INTERVALO, Medidas, Situacao, grafico, medir, tamanho};
use adw::prelude::*;
use adw::{glib, gtk};
use std::cell::{Cell, RefCell};
use std::os::unix::fs::MetadataExt;
use std::rc::Rc;
use std::time::Duration;

struct Cartao {
    valor: gtk::Label,
    /// Ao lado do valor, na mesma linha.
    percentual: gtk::Label,
    detalhes: [gtk::Label; 2],
}

impl Cartao {
    fn escrever(&self, valor: &str, detalhes: [&str; 2]) {
        self.valor.set_text(valor);
        for (rotulo, texto) in self.detalhes.iter().zip(detalhes) {
            rotulo.set_text(texto);
            rotulo.set_tooltip_text(Some(texto));
        }
    }

    fn escrever_uso(&self, usado: u64, total: u64) {
        let livre = total.saturating_sub(usado);
        self.escrever(
            &tamanho(usado),
            [
                &format!("em uso, de {}", tamanho(total)),
                &format!("{} livres ({})", tamanho(livre), por_cento(livre, total)),
            ],
        );
        self.percentual.set_text(&por_cento(usado, total));
    }
}

struct Cartoes {
    caminhos: Caminhos,
    grade: gtk::Box,
    medidas: Rc<RefCell<Medidas>>,
    medindo: Cell<bool>,
    processador: Cartao,
    memoria: Cartao,
    disco: Cartao,
    sistema: Cartao,
    grafico: gtk::DrawingArea,
    niveis: [gtk::ProgressBar; 2],
    modelo: String,
}

/// O Windows vê o mesmo processador deste computador.
fn modelo(cpuinfo: &str) -> Option<String> {
    let linha = cpuinfo.lines().find(|l| l.starts_with("model name"))?;
    let nome = linha
        .split_once(':')?
        .1
        .replace("(R)", "")
        .replace("(TM)", "");
    let nome = nome.split(" CPU").next()?.split(" @").next()?;
    Some(nome.trim().to_owned())
}

fn por_cento(parte: u64, total: u64) -> String {
    format!("{:.0}%", parte as f64 * 100.0 / total.max(1) as f64)
}

fn duracao(tempo: Duration) -> String {
    let minutos = tempo.as_secs() / 60;
    match (minutos / 1440, minutos / 60 % 24, minutos % 60) {
        (0, 0, m) => format!("{m} min"),
        (0, h, m) => format!("{h} h {m} min"),
        (d, h, _) => format!("{d} d {h} h"),
    }
}

impl Cartoes {
    fn medir(self: &Rc<Self>) {
        // Com a janela fechada, minimizada ou em outra página, ninguém está olhando.
        if !self.grade.is_mapped() || self.medindo.replace(true) {
            return;
        }
        let (c, p) = (self.clone(), self.caminhos.clone());
        let antes = self.medidas.borrow().clone();
        segundo_plano(
            move || Ok(medir(&p, antes)),
            move |m| {
                c.medindo.set(false);
                if let Ok(m) = m {
                    c.medidas.replace(m);
                }
                c.mostrar();
            },
        );
    }

    fn mostrar(&self) {
        let Ok(c) = Config::carregar(&self.caminhos) else {
            return;
        };
        let m = self.medidas.borrow();
        let ligado = m.situacao != Situacao::Desligado;

        let uso = m.cpu.map(|c| format!("{:.0}%", c * 100.0));
        self.processador.escrever(
            uso.as_deref().unwrap_or("—"),
            [&format!("{} núcleos virtuais", c.cpus), &self.modelo],
        );
        self.grafico.queue_draw();

        self.memoria.percentual.set_text("");
        self.disco.percentual.set_text("");
        let sem_dados = if crate::qemu::socket_agente(&self.caminhos).exists() {
            ["Esperando o Windows informar", "Precisa dos drivers VirtIO"]
        } else {
            ["Desligue e ligue o Windows", "para ver estes dados"]
        };
        let memoria = tamanho(u64::from(c.ram_mb) << 20);
        match m.ram {
            Some((usado, total)) => self.memoria.escrever_uso(usado, total),
            None if ligado => self.memoria.escrever("—", sem_dados),
            None => self
                .memoria
                .escrever("—", [&format!("{memoria} ao ligar"), "Nada em uso agora"]),
        }

        // Só os blocos gravados: o arquivo cresce conforme o uso.
        let ocupa = std::fs::metadata(&c.disco).map_or(0, |d| d.blocks() * 512);
        let ocupa = format!("Ocupa {} no Ubuntu", tamanho(ocupa));
        match m.disco {
            Some((usado, total)) => self.disco.escrever_uso(usado, total),
            None if ligado => self.disco.escrever("—", sem_dados),
            None => self
                .disco
                .escrever("—", [&format!("Limite de {} GB", c.disco_gb), &ocupa]),
        }
        self.disco.valor.set_tooltip_text(Some(&ocupa));
        for (nivel, medida) in self.niveis.iter().zip([m.ram, m.disco]) {
            let (usado, total) = medida.unwrap_or((0, 1));
            nivel.set_fraction(usado as f64 / total as f64);
        }

        let tempo = std::fs::metadata(self.caminhos.runtime.join("qemu.pid"))
            .and_then(|pid| pid.modified())
            .ok()
            .and_then(|inicio| inicio.elapsed().ok())
            .filter(|_| ligado)
            .map(|t| format!("há {}", duracao(t)));
        let situacao = match m.situacao {
            Situacao::Desligado => "Desligado",
            Situacao::Ligado => "Ligado",
            Situacao::Pausado => "Pausado",
        };
        let partes = [tempo, m.versao.clone()];
        let sobre = partes.into_iter().flatten().collect::<Vec<_>>().join(" · ");
        let rede = match c.rede {
            Rede::Nat => "Com internet",
            Rede::Isolada => "Sem internet",
        };
        let mut seguranca = vec![rede];
        seguranca.extend(c.tpm.then_some("TPM"));
        seguranca.extend(c.secure_boot.then_some("Secure Boot"));
        let sobre = if ligado { &sobre } else { "Pronto para ligar" };
        self.sistema
            .escrever(situacao, [sobre, &seguranca.join(" · ")]);
    }
}

fn cartao(
    grade: &gtk::Box,
    classe: &str,
    icone: &str,
    nome: &str,
    medidor: Option<&gtk::Widget>,
) -> Cartao {
    let topo = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let simbolo = gtk::Image::builder()
        .icon_name(icone)
        .css_classes(["simbolo"])
        .build();
    topo.append(&simbolo);
    let titulo = gtk::Label::builder()
        .label(nome)
        .css_classes(["nome"])
        .build();
    topo.append(&titulo);
    let rotulo = |classe: &str| {
        gtk::Label::builder()
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes([classe, "numeric"])
            .build()
    };
    let valor = rotulo("valor");
    let detalhes = [rotulo("detalhe"), rotulo("detalhe")];
    let caixa = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(4)
        .css_classes(["cartao", classe])
        .accessible_role(gtk::AccessibleRole::Group)
        .build();
    caixa.append(&topo);
    valor.set_hexpand(true);
    let percentual = rotulo("percentual");
    let linha = gtk::Box::builder().margin_top(8).spacing(8).build();
    linha.append(&valor);
    linha.append(&percentual);
    caixa.append(&linha);
    // O mesmo espaço em todos, para os textos ficarem na mesma linha.
    let meio = gtk::Box::builder().height_request(36).build();
    if let Some(medidor) = medidor {
        medidor.set_hexpand(true);
        meio.append(medidor);
    }
    caixa.append(&meio);
    detalhes.iter().for_each(|d| caixa.append(d));
    caixa.update_property(&[gtk::accessible::Property::Label(nome)]);
    grade.append(&caixa);
    Cartao {
        valor,
        percentual,
        detalhes,
    }
}

pub fn criar(caminhos: &Caminhos) -> gtk::Box {
    let grade = gtk::Box::builder()
        .homogeneous(true)
        .spacing(12)
        .margin_top(8)
        .build();
    let medidas = Rc::new(RefCell::new(Medidas::default()));
    let grafico = grafico(&medidas, 120, 36);
    let nivel = || {
        gtk::ProgressBar::builder()
            .valign(gtk::Align::Center)
            .build()
    };
    let niveis = [nivel(), nivel()];
    let cpuinfo = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    let c = Rc::new(Cartoes {
        caminhos: caminhos.clone(),
        processador: cartao(
            &grade,
            "processador",
            "power-profile-performance-symbolic",
            "Processador",
            Some(grafico.upcast_ref()),
        ),
        memoria: cartao(
            &grade,
            "memoria",
            "media-flash-symbolic",
            "Memória",
            Some(niveis[0].upcast_ref()),
        ),
        disco: cartao(
            &grade,
            "disco",
            "drive-harddisk-symbolic",
            "Disco C:",
            Some(niveis[1].upcast_ref()),
        ),
        sistema: cartao(&grade, "sistema", "computer-symbolic", "Sistema", None),
        grade: grade.clone(),
        medidas,
        medindo: Cell::default(),
        grafico,
        niveis,
        modelo: modelo(&cpuinfo).unwrap_or_default(),
    });
    c.mostrar();
    grade.connect_map({
        let c = Rc::downgrade(&c);
        move |_| {
            if let Some(c) = c.upgrade() {
                c.medir();
            }
        }
    });
    let janela_viva = grade.downgrade();
    glib::timeout_add_local(INTERVALO, move || {
        // Fora da janela, a grade foi descartada.
        if janela_viva.upgrade().is_none_or(|g| g.root().is_none()) {
            return glib::ControlFlow::Break;
        }
        c.medir();
        glib::ControlFlow::Continue
    });
    grade
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn por_cento_arredonda_e_aceita_zero() {
        assert_eq!(por_cento(38, 79), "48%");
        assert_eq!(por_cento(0, 0), "0%");
    }

    #[test]
    fn duracao_em_texto() {
        let texto = |minutos: u64| duracao(Duration::from_secs(minutos * 60));
        assert_eq!(texto(5), "5 min");
        assert_eq!(texto(134), "2 h 14 min");
        assert_eq!(texto(1440 * 3 + 125), "3 d 2 h");
    }

    #[test]
    fn modelo_do_processador() {
        let info = "processor\t: 0\nmodel name\t: AMD Ryzen 5 5600 6-Core\nflags\t: a";
        assert_eq!(modelo(info).unwrap(), "AMD Ryzen 5 5600 6-Core");
        let info = "model name\t: Intel(R) Core(TM) i5-10600K CPU @ 4.10GHz";
        assert_eq!(modelo(info).unwrap(), "Intel Core i5-10600K");
        assert_eq!(modelo(""), None);
    }
}
