//! Aparência da barra flutuante, num arquivo só dela: a janela de Ajustes do app regrava a configuração inteira.
use crate::config::{Caminhos, Tema};
use crate::tema::paleta;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

/// Em porcentagem.
pub const TAMANHOS: (f64, f64) = (70.0, 200.0);
/// Em porcentagem. Mais que isso, os textos somem sobre um fundo claro.
pub const TRANSPARENCIAS: (f64, f64) = (0.0, 90.0);
/// Em pixels, no tamanho de 100%.
const LARGURAS: (f64, f64) = (1100.0, 3000.0);

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Modo {
    #[default]
    Topo,
    Janela,
    Mouse,
}

impl Modo {
    /// Na ordem em que aparecem nos Ajustes.
    pub const TODOS: [(Self, &str); 3] = [
        (Self::Topo, "Sempre no topo"),
        (Self::Janela, "Ocultar sob janelas"),
        (Self::Mouse, "Exibir só com o mouse"),
    ];

    pub fn exibe(self, coberta: bool, mouse: bool) -> bool {
        match self {
            Self::Topo => true,
            Self::Janela => mouse || !coberta,
            Self::Mouse => mouse,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Aparencia {
    pub tamanho: f64,
    pub transparencia: f64,
    pub largura: f64,
    pub redimensionar: bool,
    pub modo: Modo,
    /// Abrir a barra quando a janela principal abre.
    pub com_o_app: bool,
    pub em_todas_as_areas: bool,
}

impl Default for Aparencia {
    fn default() -> Self {
        Self {
            tamanho: 100.0,
            transparencia: 18.0,
            largura: 1280.0,
            redimensionar: true,
            modo: Modo::Topo,
            com_o_app: true,
            em_todas_as_areas: true,
        }
    }
}

fn arquivo(p: &Caminhos) -> PathBuf {
    p.config.with_file_name("barra.toml")
}

impl Aparencia {
    /// Sem o arquivo, ou com ele estragado, vale o padrão: a barra sempre abre.
    pub fn carregar(p: &Caminhos) -> Self {
        let texto = fs::read_to_string(arquivo(p)).unwrap_or_default();
        toml::from_str::<Self>(&texto)
            .unwrap_or_default()
            .dentro_dos_limites()
    }

    pub fn salvar(&self, p: &Caminhos) -> Result<()> {
        let arquivo = arquivo(p);
        fs::create_dir_all(arquivo.parent().context("sem pasta de configuração")?)?;
        fs::write(&arquivo, toml::to_string(self)?)
            .with_context(|| format!("não consegui gravar {}", arquivo.display()))
    }

    pub fn dentro_dos_limites(mut self) -> Self {
        let padrao = Self::default();
        for (valor, (menor, maior), padrao) in [
            (&mut self.tamanho, TAMANHOS, padrao.tamanho),
            (
                &mut self.transparencia,
                TRANSPARENCIAS,
                padrao.transparencia,
            ),
            (&mut self.largura, LARGURAS, padrao.largura),
        ] {
            *valor = if valor.is_finite() {
                valor.clamp(menor, maior)
            } else {
                padrao
            };
        }
        self
    }

    pub fn escala(&self) -> f64 {
        self.tamanho / 100.0
    }

    pub fn css(&self) -> String {
        let [fundo, _, _, _, texto, _, ligado, ..] = paleta(Tema::Preto);
        let px = |valor: f64| format!("{:.1}px", valor * self.escala());
        let opaco = 1.0 - self.transparencia / 100.0;
        format!(
            "window.barra {{ background: transparent; }}
            .barra .corpo {{
                padding: {p10} {p14} {p10} {p20}; border-radius: {p18}; border-spacing: {p24};
                background: alpha({fundo}, {opaco:.2}); border: 1px solid alpha({texto}, 0.14);
            }}
            .barra label {{ color: {texto}; font-size: {p13}; }}
            .barra image {{ -gtk-icon-size: {p16}; }}
            .barra .titulo {{ opacity: 0.7; }}
            .barra .grafico {{
                color: {ligado}; background: alpha({texto}, 0.08); border-radius: {p6};
            }}
            .barra progressbar trough {{
                min-height: {p4}; border-radius: {p2}; background: alpha({texto}, 0.18);
            }}
            .barra progressbar progress {{
                min-height: {p4}; border-radius: {p2}; background: {ligado};
            }}
            .barra .luz {{
                min-width: {p8}; min-height: {p8}; border-radius: {p4};
                background: alpha({texto}, 0.4);
            }}
            .barra .luz.ligada {{ background: {ligado}; }}
            .barra .luz.pausada {{ background: #e5a50a; }}
            .barra button {{ padding: {p6} {p8}; border-radius: {p10}; color: {texto}; }}
            .barra button label {{ font-size: {p11}; }}",
            p2 = px(2.0),
            p4 = px(4.0),
            p6 = px(6.0),
            p8 = px(8.0),
            p10 = px(10.0),
            p11 = px(11.0),
            p13 = px(13.0),
            p14 = px(14.0),
            p16 = px(16.0),
            p18 = px(18.0),
            p20 = px(20.0),
            p24 = px(24.0),
        )
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn guarda_e_corrige_valores_fora_do_limite() {
        let d = tempfile::tempdir().unwrap();
        let p = crate::config::testes::caminhos(d.path());
        assert_eq!(Aparencia::carregar(&p), Aparencia::default());
        let nova = Aparencia {
            tamanho: 140.0,
            redimensionar: false,
            modo: Modo::Janela,
            ..Aparencia::default()
        };
        nova.salvar(&p).unwrap();
        assert_eq!(Aparencia::carregar(&p), nova);
        fs::write(arquivo(&p), "tamanho = 9000.0\nlargura = nan").unwrap();
        let lida = Aparencia::carregar(&p);
        assert_eq!((lida.tamanho, lida.largura), (200.0, 1280.0));
        fs::write(arquivo(&p), "isto não é toml").unwrap();
        assert_eq!(Aparencia::carregar(&p), Aparencia::default());
    }

    #[test]
    fn cada_modo_exibe_na_hora_certa() {
        assert!(Modo::Topo.exibe(true, false));
        assert!(!Modo::Janela.exibe(true, false));
        assert!(Modo::Janela.exibe(true, true) && Modo::Janela.exibe(false, false));
        assert!(!Modo::Mouse.exibe(false, false) && Modo::Mouse.exibe(true, true));
    }

    #[test]
    fn css_segue_o_tamanho_e_a_transparencia() {
        let css = Aparencia {
            tamanho: 200.0,
            transparencia: 40.0,
            ..Aparencia::default()
        }
        .css();
        assert!(css.contains("font-size: 26.0px") && css.contains(", 0.60)"));
    }
}
