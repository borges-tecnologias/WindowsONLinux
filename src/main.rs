mod ajustes;
mod atalhos;
mod config;
mod disco;
mod dock;
mod preparo;
mod qemu;
mod rdp;
mod vm;

use anyhow::{Context, Result, ensure};
use clap::{Parser, Subcommand};
use config::{Caminhos, Config, Host};
use qemu::Midia;
use std::io::IsTerminal;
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
    /// Abre um programa do Windows como janela
    Abrir {
        #[arg(long, value_enum, default_value = "freerdp")]
        cliente: rdp::Cliente,
        /// Nome de um atalho (word) ou programa do Windows (notepad.exe)
        programa: String,
        /// Documento do Ubuntu para abrir no programa
        arquivo: Option<PathBuf>,
    },
    /// Cria no Ubuntu os atalhos dos programas do Windows
    Atalhos,
    /// Guarda a senha do Windows no chaveiro do GNOME
    Senha,
    /// Pede ao Windows que desligue
    Desligar,
    /// Abre a janela de Ajustes
    Ajustes,
    /// Desliga a VM se ela ficar sem uso pelo tempo dos Ajustes
    #[command(hide = true)]
    Ocioso,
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

fn esperar_windows(c: &Config) -> Result<()> {
    println!("Esperando o Windows...");
    vm::esperar_rdp(c.rdp_porta, Duration::from_secs(180))
        .context("a VM está ligada; para ver a tela, desligue e use: janela iniciar --tela")?;
    println!("Windows pronto.");
    Ok(())
}

fn garantir_windows(c: &Config, p: &Caminhos) -> Result<()> {
    if vm::estado(p) == vm::Estado::Desligada {
        vm::iniciar(c, p, &Midia::default(), false)?;
    }
    esperar_windows(c)
}

/// Segue contando depois que este processo termina.
fn vigiar_ociosidade() -> Result<()> {
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    Command::new(std::env::current_exe()?)
        .arg("ocioso")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()?;
    Ok(())
}

fn main() -> Result<()> {
    let resultado = executar(Cli::parse());
    // Aberto pelo Dock não há terminal para mostrar o erro.
    if let Err(erro) = &resultado
        && !std::io::stderr().is_terminal()
    {
        let _ = std::process::Command::new("notify-send")
            .args(["--app-name=janela", "--", "janela"])
            .arg(format!("{erro:#}"))
            .status();
    }
    resultado
}

fn executar(cli: Cli) -> Result<()> {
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
                esperar_windows(&c)?;
            }
        }
        Comando::Abrir {
            cliente,
            programa,
            arquivo,
        } => {
            let arquivo = arquivo.map(|a| rdp::caminho_windows(&c, &a)).transpose()?;
            let salvos = atalhos::salvos(&p);
            let nomes: Vec<_> = salvos.iter().map(|a| atalhos::id(&a.nome)).collect();
            let atalho = salvos.iter().find(|a| atalhos::id(&a.nome) == programa);
            let (alvo, argumentos) = match atalho {
                Some(a) => (a.programa.as_str(), a.argumentos.as_str()),
                None => (programa.as_str(), ""),
            };
            let classe = format!("janela-{}", atalhos::id(&programa));
            let comando = rdp::comando(cliente, &c, alvo, argumentos, arquivo.as_deref(), &classe)?;
            let uso = vm::Uso::iniciar(&p)?;
            garantir_windows(&c, &p)?;
            let mut filho = rdp::abrir(cliente, comando)?;
            let status = dock::acompanhar(&mut filho, &nomes);
            drop(uso);
            vigiar_ociosidade()?;
            rdp::conferir(status?)?;
        }
        Comando::Atalhos => {
            let _uso = vm::Uso::iniciar(&p)?;
            garantir_windows(&c, &p)?;
            println!("Lendo os programas do Windows...");
            let nomes = atalhos::atualizar(&c, &p, &config::home()?)?;
            println!("{} atalhos criados: {}", nomes.len(), nomes.join(", "));
        }
        Comando::Senha => {
            rdp::salvar_senha()?;
            println!("Senha salva no chaveiro.");
        }
        Comando::Desligar => {
            println!("Desligando o Windows...");
            vm::desligar(&p, Duration::from_secs(120))?;
            println!("VM desligada.");
        }
        Comando::Ajustes => ajustes::abrir(c, p)?,
        Comando::Ocioso => {
            if c.ocioso_min > 0 {
                let prazo = Duration::from_secs(u64::from(c.ocioso_min) * 60);
                std::thread::sleep(prazo);
                if vm::Uso::parado_ha(&p, prazo)? && vm::sem_tela(&p) {
                    vm::desligar(&p, Duration::from_secs(120))?;
                }
            }
        }
        Comando::Estado => println!("{:?}", vm::estado(&p)),
    }
    Ok(())
}
