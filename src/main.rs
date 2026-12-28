mod ajustes;
mod aparencia;
mod atalhos;
mod atualizacao;
mod backup;
mod bandeja;
mod barra;
mod cartoes;
mod config;
mod disco;
mod dock;
mod medidas;
mod painel;
mod preparo;
mod qemu;
mod rdp;
mod tema;
mod vm;

use anyhow::{Context, Result, ensure};
use atalhos::Modo;
use clap::{Parser, Subcommand};
use config::{Caminhos, Config, Host};
use qemu::Midia;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Programas do Windows como janelas do Ubuntu. Sem comando, abre o app.
#[derive(Parser)]
#[command(name = "windows", version)]
struct Cli {
    #[command(subcommand)]
    comando: Option<Comando>,
}

#[derive(Subcommand)]
enum Comando {
    /// Cria a VM e abre o instalador do Windows
    Instalar { iso: PathBuf },
    /// Faz backup do Windows inteiro num arquivo
    Exportar { arquivo: PathBuf },
    /// Restaura um backup; o Windows atual é guardado, não apagado
    Importar { arquivo: PathBuf },
    /// Reinicia o Windows com a ISO conectada, para reparar sem perder programas
    Reparar { iso: PathBuf },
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
    /// Executa um arquivo do Ubuntu (./setup.exe) ou um programa do Windows (C:\\...\\app.exe)
    Executar {
        alvo: String,
        /// Argumentos do programa, num texto só
        #[arg(long, default_value = "", allow_hyphen_values = true)]
        argumentos: String,
    },
    /// Mostra a área de trabalho do Windows sem desligar nada
    Live {
        #[arg(long)]
        tela_cheia: bool,
    },
    /// Mostra a barra flutuante, com o uso do Windows e os controles
    Barra,
    /// Escolhe um programa navegando pelas pastas do Windows
    Procurar,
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

pub const AJUDA_INSTALACAO: &str = "\
Pressione uma tecla na janela para iniciar o instalador. Nos reinícios seguintes, não pressione nada.\n
Crie uma conta com senha: só o PIN não serve para a conexão.\n
No fim, abra a unidade PREPARAR e execute preparar.cmd como administrador.";

pub fn instalar(c: &Config, p: &Caminhos, iso: &Path) -> Result<()> {
    let iso = achar_iso(iso)?;
    c.validar(&Host::detectar()?)?;
    preparo::criar_vm(c, p)?;
    if !p.config.exists() {
        c.salvar(p)?;
    }
    iniciar_com_tela(c, p, Some(&iso))
}

/// Desliga por dentro do Windows. O botão da VM fica de reserva, porque o Windows pode só suspender com ele.
pub fn desligar(c: &Config, p: &Caminhos, fechar_live: bool) -> Result<()> {
    if vm::acordar(p).is_ok()
        && let Ok(mut filho) = pedir_desligamento(c, fechar_live, false)
    {
        let fim = Instant::now() + Duration::from_secs(80);
        while Instant::now() < fim {
            if vm::estado(p) == vm::Estado::Desligada {
                let _ = filho.kill();
                filho.wait()?;
                return Ok(());
            }
            // Conexão recusada: o pedido não chegou ao Windows.
            if let Some(status) = filho.try_wait()?
                && rdp::conferir(status).is_err()
            {
                return vm::desligar(p, Duration::from_secs(120));
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        // A conexão continua: é nela que está o programa à espera de resposta.
        std::thread::spawn(move || filho.wait());
        anyhow::bail!(PROGRAMA_ABERTO);
    }
    vm::desligar(p, Duration::from_secs(120))
}

const PROGRAMA_ABERTO: &str =
    "o Windows não desligou: há um programa aberto. Salve, feche e tente de novo";

/// Fecha os programas como `desligar` e volta quando o Windows ligar de novo.
pub fn reiniciar(c: &Config, p: &Caminhos) -> Result<()> {
    vm::acordar(p)?;
    let mut filho = pedir_desligamento(c, true, true)?;
    let fim = Instant::now() + Duration::from_secs(80);
    let status = loop {
        if let Some(status) = filho.try_wait()? {
            break status;
        }
        if Instant::now() >= fim {
            std::thread::spawn(move || filho.wait());
            anyhow::bail!(PROGRAMA_ABERTO);
        }
        std::thread::sleep(Duration::from_millis(500));
    };
    rdp::conferir(status)?;
    // A conexão cai antes de o Windows parar de responder.
    std::thread::sleep(Duration::from_secs(5));
    vm::esperar_rdp(c.rdp_porta, Duration::from_secs(180))
}

/// Os programas continuam abertos no Windows, e as janelas voltam com o primeiro que for aberto.
pub fn hibernar(p: &Caminhos) -> Result<()> {
    vm::acordar(p)?;
    vm::agente_responde(p)?;
    rdp::desconectar(rdp::Modo::Programas)?;
    rdp::desconectar(rdp::Modo::Live)?;
    vm::hibernar(p)
}

fn pedir_desligamento(
    c: &Config,
    fechar_live: bool,
    reiniciar: bool,
) -> Result<std::process::Child> {
    anyhow::ensure!(rdp::senha_salva().is_some(), "senha não salva");
    vm::esperar_rdp(c.rdp_porta, Duration::from_secs(10))?;
    let cliente = rdp::Cliente::Freerdp;
    let pedido = rdp::desligar(fechar_live, reiniciar);
    let comando = rdp::comando(cliente, c, "conhost.exe", &pedido, None, "janela-arquivo")?;
    rdp::abrir(cliente, comando)
}

pub const AJUDA_REPARO: &str = "\
Espere o Windows ligar sem pressionar nada e entre na sua conta. No Explorador, abra a unidade de DVD da ISO \
e execute setup.exe.\n
Na tela \"Pronto para instalar\", confira se está escrito \"Manter arquivos pessoais e aplicativos\". \
Se não estiver, cancele: seus programas seriam apagados.\n
Se o Windows não ligar mais, pressione uma tecla quando a ISO pedir e escolha Reparar o computador. \
Não escolha instalar nem formatar, porque isso apaga tudo.";

/// Liga o Windows já instalado com a ISO conectada. O disco não é recriado.
pub fn reparar(c: &Config, p: &Caminhos, iso: &Path) -> Result<()> {
    let iso = achar_iso(iso)?;
    anyhow::ensure!(c.disco.is_file(), "o Windows ainda não foi instalado");
    if vm::estado(p) == vm::Estado::Ligada {
        desligar(c, p, true)?;
    }
    iniciar_com_tela(c, p, Some(&iso))
}

const DESLIGANDO: backup::Andamento = backup::Andamento {
    etapa: "Desligando o Windows",
    feito: 0,
    total: 0,
};

/// Mostra o andamento numa linha só do terminal.
fn andamento_no_terminal() -> impl Fn(backup::Andamento) -> Result<()> {
    let ultimo = std::cell::Cell::new(("", Instant::now(), Instant::now()));
    move |a| {
        let (etapa, inicio, mostrado) = ultimo.get();
        let inicio = if etapa == a.etapa {
            inicio
        } else {
            Instant::now()
        };
        if etapa != a.etapa || mostrado.elapsed().as_millis() > 500 {
            eprint!("\r\x1b[K{}", a.descrever(inicio.elapsed()));
            ultimo.set((a.etapa, inicio, Instant::now()));
        }
        Ok(())
    }
}

/// Desliga o Windows, se preciso, e grava tudo num arquivo.
pub fn exportar(
    c: &Config,
    p: &Caminhos,
    arquivo: &Path,
    avisar: backup::Avisar,
) -> Result<String> {
    if vm::estado(p) == vm::Estado::Ligada {
        avisar(DESLIGANDO)?;
        desligar(c, p, true)?;
    }
    backup::exportar(c, p, arquivo, avisar)?;
    let gb = std::fs::metadata(arquivo)?.len() as f64 / 1e9;
    Ok(format!(
        "Backup gravado e conferido: {} ({gb:.1} GB).\n\nEle contém tudo o que está no seu Windows, sem criptografia. Guarde-o num lugar seguro. O Windows ficou desligado; abra qualquer programa para ligá-lo.",
        arquivo.display()
    ))
}

pub fn importar(
    c: &Config,
    p: &Caminhos,
    arquivo: &Path,
    avisar: backup::Avisar,
) -> Result<String> {
    if vm::estado(p) == vm::Estado::Ligada {
        avisar(DESLIGANDO)?;
        desligar(c, p, true)?;
    }
    let (nova, anterior) = backup::importar(c, p, &Host::detectar()?, arquivo, avisar)?;
    atalhos::aplicar(&nova, p, &config::home()?)?;
    let mut texto = "Windows importado. Abra um programa para testar. Se este computador for outro, salve a senha do Windows em Ajustes, na página Integração.".to_owned();
    if let Some(anterior) = anterior {
        texto += &format!(
            "\n\nO Windows que estava aqui foi guardado em {}. Quando o importado estiver funcionando, apague essa pasta para liberar espaço.",
            anterior.display()
        );
    }
    Ok(texto)
}

/// Mostra a área de trabalho, com as ISOs de preparação e de drivers conectadas.
pub fn iniciar_com_tela(c: &Config, p: &Caminhos, iso: Option<&Path>) -> Result<()> {
    let preparo = preparo::criar_iso_preparo(p)?;
    vm::iniciar(
        c,
        p,
        &Midia {
            windows: iso,
            preparo: Some(&preparo),
            // Uma ISO apagada depois de usada não pode impedir o Windows de ligar.
            drivers: c.drivers.as_deref().filter(|d| d.is_file()),
        },
        true,
    )
}

fn garantir_windows(c: &Config, p: &Caminhos) -> Result<()> {
    println!("Esperando o Windows...");
    vm::garantir(c, p)?;
    println!("Windows pronto.");
    Ok(())
}

/// Para reconectar: os programas continuam abertos no Windows, mas a conexão precisa de algum comando.
const NADA: &str = "--headless cmd.exe /c exit";

/// Conecta, mostra o programa e só volta quando a conexão terminar.
fn abrir_janela(
    c: &Config,
    p: &Caminhos,
    cliente: rdp::Cliente,
    comando: std::process::Command,
    classe: &str,
) -> Result<()> {
    let nomes: Vec<_> = atalhos::salvos(p)
        .iter()
        .map(|a| atalhos::id(&a.nome))
        .collect();
    let uso = vm::Uso::iniciar(p)?;
    garantir_windows(c, p)?;
    let mut filho = rdp::abrir(cliente, comando)?;
    let status = loop {
        match dock::acompanhar(&mut filho, &nomes) {
            Ok(dock::Fim::Fechou(status)) => break Ok(status),
            Ok(dock::Fim::Reconectar) => {}
            Err(erro) => break Err(erro),
        }
        let _ = filho.kill();
        filho.wait()?;
        let comando = rdp::comando(cliente, c, "conhost.exe", NADA, None, classe)?;
        filho = rdp::abrir(cliente, comando)?;
    };
    drop(uso);
    vigiar_ociosidade()?;
    rdp::conferir(status?)
}

pub fn notificar(erro: &anyhow::Error) {
    let _ = std::process::Command::new("notify-send")
        .args(["--app-name=Windows", "--", "Windows"])
        .arg(format!("{erro:#}"))
        .status();
}

/// Segue contando depois que este processo termina.
fn vigiar_ociosidade() -> Result<()> {
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    Command::new(crate::config::programa()?)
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
        notificar(erro);
    }
    resultado
}

fn executar(cli: Cli) -> Result<()> {
    let p = Caminhos::do_ambiente()?;
    let Some(comando) = cli.comando else {
        return painel::abrir(p, false);
    };
    let c = Config::carregar(&p)?;
    match comando {
        Comando::Instalar { iso } => {
            instalar(&c, &p, &iso)?;
            println!("{AJUDA_INSTALACAO}");
        }
        Comando::Exportar { arquivo } => {
            anyhow::ensure!(!arquivo.exists(), "{} já existe", arquivo.display());
            let texto = exportar(&c, &p, &arquivo, &andamento_no_terminal());
            eprintln!();
            println!("{}", texto?);
        }
        Comando::Importar { arquivo } => {
            let texto = importar(&c, &p, &arquivo, &andamento_no_terminal());
            eprintln!();
            println!("{}", texto?);
        }
        Comando::Reparar { iso } => {
            reparar(&c, &p, &iso)?;
            println!("{AJUDA_REPARO}");
        }
        Comando::Iniciar { tela: true, iso } => {
            let iso = iso.as_deref().map(achar_iso).transpose()?;
            iniciar_com_tela(&c, &p, iso.as_deref())?;
        }
        Comando::Iniciar { .. } => {
            vm::iniciar(&c, &p, &Midia::default(), false)?;
            garantir_windows(&c, &p)?;
        }
        Comando::Abrir {
            cliente,
            programa,
            arquivo,
        } => {
            let arquivo = arquivo.map(|a| rdp::caminho_windows(&c, &a)).transpose()?;
            let salvos = atalhos::salvos(&p);
            let atalho = salvos.iter().find(|a| atalhos::id(&a.nome) == programa);
            let script;
            let (alvo, argumentos) = match atalho {
                Some(a) if a.fixo.is_some_and(|f| f.modo == Modo::Admin) => {
                    script = rdp::abrir_uma_vez(&a.programa, &a.argumentos, true)?;
                    ("conhost.exe", script.as_str())
                }
                Some(a) if a.fixo.is_some_and(|f| f.modo == Modo::WinR) => {
                    script = rdp::win_r()?;
                    ("conhost.exe", script.as_str())
                }
                Some(a) => (a.programa.as_str(), a.argumentos.as_str()),
                None => (programa.as_str(), ""),
            };
            let classe = format!("janela-{}", atalhos::id(&programa));
            let comando = rdp::comando(cliente, &c, alvo, argumentos, arquivo.as_deref(), &classe)?;
            abrir_janela(&c, &p, cliente, comando, &classe)?;
        }
        Comando::Executar { alvo, argumentos } => {
            let e = rdp::executar(&c, &alvo, &argumentos)?;
            let argumentos = [e.argumentos, e.arquivo.unwrap_or_default()].join(" ");
            let cliente = rdp::Cliente::Freerdp;
            let comando = rdp::comando(
                cliente,
                &c,
                "conhost.exe",
                // Instaladores costumam pedir administrador.
                &rdp::abrir_uma_vez(&e.programa, &argumentos, false)?,
                None,
                "janela-arquivo",
            )?;
            abrir_janela(&c, &p, cliente, comando, "janela-arquivo")?;
        }
        Comando::Live { tela_cheia } => {
            let uso = vm::Uso::iniciar(&p)?;
            garantir_windows(&c, &p)?;
            let cliente = rdp::Cliente::Freerdp;
            let havia_programas = !rdp::conectados(rdp::Modo::Programas).is_empty();
            let status = rdp::abrir(cliente, rdp::live(&c, tela_cheia)?)?.wait()?;
            drop(uso);
            // Só 0 é fechar a janela; nos outros, o Windows desligou ou um programa tomou o lugar.
            if havia_programas && status.code() == Some(0) {
                let classe = "janela-arquivo";
                let comando = rdp::comando(cliente, &c, "conhost.exe", NADA, None, classe)?;
                return abrir_janela(&c, &p, cliente, comando, classe);
            }
            vigiar_ociosidade()?;
            rdp::conferir(status)?;
        }
        Comando::Barra => barra::abrir(p)?,
        Comando::Procurar => {
            let cliente = rdp::Cliente::Freerdp;
            let comando = rdp::comando(
                cliente,
                &c,
                "conhost.exe",
                &rdp::procurar(),
                None,
                "janela-arquivo",
            )?;
            abrir_janela(&c, &p, cliente, comando, "janela-arquivo")?;
        }
        Comando::Atalhos => {
            println!("Lendo os programas do Windows...");
            let nomes = atalhos::procurar(&c, &p)?;
            println!("{} atalhos criados: {}", nomes.len(), nomes.join(", "));
        }
        Comando::Senha => {
            rdp::salvar_senha()?;
            println!("Senha salva no chaveiro.");
        }
        Comando::Desligar => {
            println!("Desligando o Windows...");
            desligar(&c, &p, true)?;
            println!("VM desligada.");
        }
        Comando::Ajustes => painel::abrir(p, true)?,
        Comando::Ocioso => {
            if c.ocioso_min > 0 {
                let prazo = Duration::from_secs(u64::from(c.ocioso_min) * 60);
                std::thread::sleep(prazo);
                if vm::Uso::parado_ha(&p, prazo)? && vm::sem_tela(&p) {
                    // Ninguém está olhando: o Modo Live pode ter ficado com um documento.
                    desligar(&c, &p, false)?;
                }
            }
        }
        Comando::Estado => println!("{:?}", vm::estado(&p)),
    }
    Ok(())
}
