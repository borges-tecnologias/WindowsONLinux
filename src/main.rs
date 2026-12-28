mod config;
mod preparo;
mod qemu;
mod vm;

use anyhow::{Context, Result, ensure};
use clap::{Parser, Subcommand};
use config::{Caminhos, Config, Host};
use qemu::Midia;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Programas do Windows como janelas do Ubuntu.
#[derive(Parser)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    comando: Comando,
}

#[derive(Subcommand)]
enum Comando {
    /// Cria a VM e abre o instalador do Windows
    Instalar { iso: PathBuf },
    /// Liga a VM
    Iniciar {
        /// Mostra a área de trabalho do Windows
        #[arg(long)]
        tela: bool,
        /// Inicia por esta ISO, para continuar uma instalação
        #[arg(long, requires = "tela")]
        iso: Option<PathBuf>,
    },
    /// Pede ao Windows que desligue
    Desligar,
    /// Diz se a VM está ligada
    Estado,
}

fn achar_iso(iso: &Path) -> Result<PathBuf> {
    let iso = iso
        .canonicalize()
        .with_context(|| format!("não achei a ISO {}", iso.display()))?;
    ensure!(iso.is_file(), "{} não é um arquivo", iso.display());
    Ok(iso)
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let p = Caminhos::do_ambiente()?;
    let c = Config::carregar(&p)?;
    match cli.comando {
        Comando::Instalar { iso } => {
            let iso = achar_iso(&iso)?;
            c.validar(&Host::detectar()?)?;
            preparo::criar_vm(&c, &p)?;
            if !p.config.exists() {
                c.salvar(&p)?;
            }
            let preparo = preparo::criar_iso_preparo(&p)?;
            vm::iniciar(
                &c,
                &p,
                &Midia {
                    windows: Some(&iso),
                    preparo: Some(&preparo),
                },
                true,
            )?;
            println!("Pressione uma tecla na janela para iniciar o instalador.");
            println!("Nos reinícios seguintes, não pressione nada.");
            println!("No fim, abra a unidade JANELA e execute preparar.cmd como administrador.");
        }
        Comando::Iniciar { tela, iso } => {
            let iso = iso.as_deref().map(achar_iso).transpose()?;
            let preparo = if tela {
                Some(preparo::criar_iso_preparo(&p)?)
            } else {
                None
            };
            let midia = Midia {
                windows: iso.as_deref(),
                preparo: preparo.as_deref(),
            };
            vm::iniciar(&c, &p, &midia, tela)?;
            if !tela {
                println!("VM ligada. Esperando o Windows...");
                vm::esperar_rdp(c.rdp_porta, Duration::from_secs(180)).context(
                    "a VM está ligada; para ver a tela, desligue e use: janela iniciar --tela",
                )?;
                println!("Windows pronto.");
            }
        }
        Comando::Desligar => {
            println!("Desligando o Windows...");
            vm::desligar(&p, Duration::from_secs(120))?;
            println!("VM desligada.");
        }
        Comando::Estado => println!("{:?}", vm::estado(&p)),
    }
    Ok(())
}
