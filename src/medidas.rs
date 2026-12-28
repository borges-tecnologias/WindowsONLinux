//! Uso do Windows: processador, memória e disco, para a barra e para os cartões da janela principal.
use crate::config::Caminhos;
use crate::vm;
use adw::gtk;
use adw::prelude::*;
use serde_json::json;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::{Duration, Instant};

pub const INTERVALO: Duration = Duration::from_secs(2);
/// Dois minutos de gráfico.
const PONTOS: usize = 60;

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub enum Situacao {
    #[default]
    Desligado,
    Ligado,
    Pausado,
}

#[derive(Default, Clone)]
pub struct Medidas {
    pub situacao: Situacao,
    /// De 0 a 1.
    pub cpu: Option<f64>,
    /// Usado e total, em bytes.
    pub ram: Option<(u64, u64)>,
    pub disco: Option<(u64, u64)>,
    /// Tempo de processador gasto pelo QEMU até um instante.
    gasto: Option<(u64, Instant)>,
    disco_lido: Option<Instant>,
    /// Versão do Windows, lida uma vez.
    pub versao: Option<String>,
    /// O processador nas últimas medidas.
    pontos: VecDeque<f64>,
}

impl Medidas {
    fn anotar(&mut self) {
        self.pontos.extend(self.cpu);
        if self.pontos.len() > PONTOS {
            self.pontos.pop_front();
        }
    }
}

/// Centésimos de segundo de processador, de `/proc/<pid>/stat`. O nome do processo pode ter espaços.
fn gasto(stat: &str) -> Option<u64> {
    let mut campos = stat.rsplit_once(')')?.1.split_whitespace().skip(11);
    let mut campo = || campos.next()?.parse::<u64>().ok();
    Some(campo()? + campo()?)
}

pub fn medir(p: &Caminhos, antes: Medidas) -> Medidas {
    if vm::estado(p) == vm::Estado::Desligada {
        return Medidas::default();
    }
    let comandos = [
        "query-status",
        "query-cpus-fast",
        "query-memory-size-summary",
    ]
    .map(|c| json!({ "execute": c }));
    // Ocupado com outro pedido, o QEMU responde na próxima vez.
    let Ok(r) = vm::qmp(p, &comandos) else {
        return antes;
    };
    let mut m = antes;
    if r[0]["status"] == "paused" {
        m.situacao = Situacao::Pausado;
        m.cpu = Some(0.0);
        m.gasto = None;
        m.anotar();
        return m;
    }
    m.situacao = Situacao::Ligado;

    let agora = Instant::now();
    let novo = std::fs::read_to_string(p.runtime.join("qemu.pid"))
        .and_then(|pid| std::fs::read_to_string(format!("/proc/{}/stat", pid.trim())))
        .ok()
        .and_then(|stat| gasto(&stat));
    m.cpu = novo.zip(m.gasto).map(|(novo, (velho, quando))| {
        let cpus = r[1].as_array().map_or(1, Vec::len) as f64;
        let segundos = novo.saturating_sub(velho) as f64 / 100.0;
        (segundos / (agora - quando).as_secs_f64() / cpus).min(1.0)
    });
    m.gasto = novo.map(|n| (n, agora));
    m.anotar();

    let balao = "/machine/peripheral/balao";
    let memoria = [
        json!({ "execute": "qom-set", "arguments":
            { "path": balao, "property": "guest-stats-polling-interval", "value": 2 } }),
        json!({ "execute": "qom-get", "arguments": { "path": balao, "property": "guest-stats" } }),
    ];
    m.ram = vm::qmp(p, &memoria).ok().and_then(|b| {
        let total = r[2]["base-memory"].as_u64()?;
        // Antes da primeira leitura, vem o maior número possível.
        let livre = b[1]["stats"]["stat-available-memory"].as_u64()?;
        Some((total.checked_sub(livre)?, total))
    });

    if m.disco_lido.is_none_or(|d| d.elapsed().as_secs() >= 15) {
        m.disco = vm::disco_do_windows(p)
            .ok()
            .map(|(t, u)| (u, t))
            .or(m.disco);
        m.versao = m.versao.or_else(|| vm::versao_do_windows(p).ok());
        m.disco_lido = Some(Instant::now());
    }
    m
}

/// Na mesma conta do Windows, em que 1 GB são 1024 MB.
pub fn tamanho(bytes: u64) -> String {
    let gb = bytes as f64 / f64::from(1 << 30);
    let (valor, unidade) = if gb >= 1024.0 {
        (gb / 1024.0, "TB")
    } else {
        (gb, "GB")
    };
    let valor = format!("{valor:.1}").replace('.', ",");
    format!("{} {unidade}", valor.trim_end_matches(",0"))
}

/// O processador nos últimos dois minutos, na cor do texto do elemento.
pub fn grafico(medidas: &Rc<RefCell<Medidas>>, largura: i32, altura: i32) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .content_width(largura)
        .content_height(altura)
        .css_classes(["grafico"])
        .build();
    let medidas = medidas.clone();
    area.set_draw_func(move |area, c, largura, altura| {
        let pontos = &medidas.borrow().pontos;
        let (largura, altura) = (f64::from(largura), f64::from(altura));
        let passo = largura / (PONTOS - 1) as f64;
        // O mais novo fica na direita. A folga deixa a linha inteira visível em 0% e em 100%.
        let inicio = largura - passo * pontos.len().saturating_sub(1) as f64;
        for (i, cpu) in pontos.iter().enumerate() {
            c.line_to(
                inicio + passo * i as f64,
                1.0 + (altura - 2.0) * (1.0 - cpu),
            );
        }
        let cor = area.color();
        let (r, g, b) = (cor.red().into(), cor.green().into(), cor.blue().into());
        c.set_source_rgb(r, g, b);
        c.set_line_width(1.5);
        let _ = c.stroke_preserve();
        c.line_to(largura, altura);
        c.line_to(inicio, altura);
        c.set_source_rgba(r, g, b, 0.2);
        let _ = c.fill();
    });
    area
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn tamanho_como_o_windows_mostra() {
        assert_eq!(tamanho(84_638_953_472), "78,8 GB");
        assert_eq!(tamanho(24 << 30), "24 GB");
        assert_eq!(tamanho(3 << 39), "1,5 TB");
        assert_eq!(tamanho(0), "0 GB");
    }

    #[test]
    fn gasto_soma_programa_e_sistema() {
        let stat = "12 (qemu (x) y) S 1 2 3 4 5 6 7 8 9 10 700 30 0 0 20";
        assert_eq!(gasto(stat), Some(730));
        assert_eq!(gasto("12 (qemu) S 1"), None);
    }

    #[test]
    fn grafico_guarda_so_os_ultimos_pontos() {
        let mut m = Medidas::default();
        m.anotar();
        assert!(m.pontos.is_empty());
        m.cpu = Some(0.5);
        (0..PONTOS + 5).for_each(|_| m.anotar());
        assert_eq!(m.pontos.len(), PONTOS);
    }

    #[test]
    fn desligado_nao_tem_medidas() {
        let d = tempfile::tempdir().unwrap();
        let p = crate::config::testes::caminhos(d.path());
        let antes = Medidas {
            situacao: Situacao::Ligado,
            ram: Some((1, 2)),
            ..Medidas::default()
        };
        let m = medir(&p, antes);
        assert_eq!((m.situacao, m.ram), (Situacao::Desligado, None));
    }
}
