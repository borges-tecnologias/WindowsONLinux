use crate::config::{Config, nome_pasta};
use adw::prelude::*;
use adw::{gio, glib};
use anyhow::{Context, Result, bail, ensure};
use std::io::{IsTerminal, Write, stdin};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum Cliente {
    Ironrdp,
    Freerdp,
}

/// O FreeRDP separa subopções por vírgula e não tem como escapar aspas simples.
pub fn validar(programa: &str, argumentos: &str) -> Result<()> {
    ensure!(!programa.is_empty(), "programa vazio");
    ensure!(
        !programa.contains([',', '"']) && !argumentos.contains(','),
        "programa com vírgula ou aspas"
    );
    sem_invalidos(programa)?;
    sem_invalidos(argumentos)
}

fn sem_invalidos(texto: &str) -> Result<()> {
    ensure!(
        !texto.contains(|l: char| l.is_control() || l == '\''),
        "o FreeRDP não aceita apóstrofo (') no nome: {texto}"
    );
    Ok(())
}

/// Onde o Windows enxerga um arquivo do Ubuntu, já entre aspas.
pub fn caminho_windows(c: &Config, arquivo: &Path) -> Result<String> {
    let real = arquivo
        .canonicalize()
        .with_context(|| format!("não achei o arquivo {}", arquivo.display()))?;
    for pasta in &c.pastas {
        let Ok(base) = pasta.canonicalize() else {
            continue;
        };
        let Ok(resto) = real.strip_prefix(&base) else {
            continue;
        };
        let resto = resto.to_str().context("arquivo com nome inválido")?;
        ensure!(
            !resto.contains(['"', '\\', ':', '*', '?', '<', '>', '|']),
            "o Windows não aceita o nome deste arquivo: {resto}"
        );
        sem_invalidos(resto)?;
        return Ok(format!(
            r#""\\tsclient\{}\{}""#,
            nome_pasta(pasta)?,
            resto.replace('/', r"\")
        ));
    }
    bail!(
        "{} está fora das pastas compartilhadas. Adicione a pasta dele nos Ajustes do Windows",
        real.display()
    )
}

/// Argumentos do `conhost.exe` para um script. O PowerShell direto mostraria um terminal.
/// Em base64 porque o `/app:` do FreeRDP não aceita apóstrofo nem vírgula.
fn powershell(script: &str) -> String {
    let utf16: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    format!(
        "--headless powershell.exe -NoProfile -EncodedCommand {}",
        glib::base64_encode(&utf16)
    )
}

pub fn procurar() -> String {
    powershell(include_str!("../windows/procurar.ps1"))
}

/// Argumentos do `conhost.exe` para abrir um programa que pode pedir administrador.
pub fn abrir_uma_vez(programa: &str, argumentos: &str, admin: bool) -> Result<String> {
    Ok(powershell(&script_abrir(
        &codigo()?,
        programa,
        argumentos,
        admin,
    )))
}

/// Argumentos do `conhost.exe` para mostrar o Executar do Windows.
pub fn win_r() -> Result<String> {
    let script = include_str!("../windows/win_r.ps1");
    Ok(powershell(&script.replace("CODIGO", &codigo()?)))
}

/// Argumentos do `conhost.exe` para desligar ou reiniciar o Windows. Sem `fechar_live`, desiste se o Modo Live
/// foi usado.
pub fn desligar(fechar_live: bool, reiniciar: bool) -> String {
    let script = include_str!("../windows/desligar.ps1");
    let valor = if fechar_live { "$true" } else { "$false" };
    let acao = if reiniciar { "/r" } else { "/s" };
    powershell(&script.replace("$FECHAR_LIVE", valor).replace("$ACAO", acao))
}

/// Diferente a cada abertura: é como o Windows reconhece uma repetição.
fn codigo() -> Result<String> {
    let agora = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?;
    Ok(format!("{:x}-{:x}", agora.as_nanos(), std::process::id()))
}

fn script_abrir(codigo: &str, programa: &str, argumentos: &str, admin: bool) -> String {
    // Dentro de apóstrofos o PowerShell só interpreta o próprio apóstrofo, e aceita os curvos como iguais.
    let texto = |t: &str| {
        t.chars()
            .flat_map(|l| {
                let vezes = if matches!(l, '\'' | '‘' | '’' | '‚' | '‛') {
                    2
                } else {
                    1
                };
                std::iter::repeat_n(l, vezes)
            })
            .collect::<String>()
    };
    // Os textos de fora entram por último, para não serem lidos como marcadores.
    include_str!("../windows/abrir.ps1")
        .replace("CODIGO", codigo)
        .replace("VERBO", if admin { "runas" } else { "" })
        .replace(
            "'PROGRAMA', 'ARGUMENTOS'",
            &format!("'{}', '{}'", texto(programa), texto(argumentos)),
        )
}

#[derive(Debug, PartialEq)]
pub struct Execucao {
    pub programa: String,
    pub argumentos: String,
    /// Entre aspas, como `comando` espera.
    pub arquivo: Option<String>,
}

/// Decide como o Windows abre `alvo`: um arquivo do Ubuntu ou um programa do próprio Windows.
pub fn executar(c: &Config, alvo: &str, argumentos: &str) -> Result<Execucao> {
    // "Copiar como caminho", no Windows, põe aspas em volta.
    let alvo = alvo.trim().trim_matches('"');
    ensure!(!alvo.is_empty(), "informe o programa");
    let entre_aspas = if alvo.contains('/') {
        caminho_windows(c, Path::new(alvo))?
    } else {
        sem_invalidos(alvo)?;
        format!("\"{alvo}\"")
    };
    let caminho = entre_aspas.trim_matches('"');
    let nome = caminho.rsplit('\\').next().unwrap_or_default();
    let extensao = nome.rsplit_once('.').map(|(_, e)| e.to_lowercase());
    match extensao.as_deref() {
        Some("msi") => Ok(Execucao {
            programa: "msiexec.exe".into(),
            argumentos: format!("{argumentos} /i").trim_start().into(),
            arquivo: Some(entre_aspas),
        }),
        None | Some("exe" | "com") if !caminho.contains(',') => Ok(Execucao {
            programa: caminho.into(),
            argumentos: argumentos.into(),
            arquivo: None,
        }),
        // O Explorador escolhe o programa certo para os outros tipos.
        _ => {
            ensure!(
                argumentos.is_empty(),
                "este tipo de arquivo não aceita argumentos"
            );
            Ok(Execucao {
                programa: "explorer.exe".into(),
                argumentos: String::new(),
                arquivo: Some(entre_aspas),
            })
        }
    }
}

/// No Wayland o FreeRDP vê sempre o teclado americano; o certo está na configuração do GNOME.
/// shortcut: só o brasileiro, os outros seguem a detecção do FreeRDP; ampliar quando alguém precisar.
fn teclado() -> Option<&'static str> {
    let fontes = "org.gnome.desktop.input-sources";
    gio::SettingsSchemaSource::default()?.lookup(fontes, true)?;
    let fontes: Vec<(String, String)> = gio::Settings::new(fontes).value("sources").get()?;
    codigo_teclado(&fontes.first()?.1)
}

fn codigo_teclado(layout: &str) -> Option<&'static str> {
    (layout.split('+').next() == Some("br")).then_some("0x00010416")
}

/// `classe` liga a janela ao atalho de mesmo nome no Dock. A senha nunca vai nos argumentos.
pub fn comando(
    cliente: Cliente,
    c: &Config,
    programa: &str,
    argumentos: &str,
    arquivo: Option<&str>,
    classe: &str,
) -> Result<Command> {
    conferir_usuario(c)?;
    validar(programa, argumentos)?;
    // Entre aspas, o nome do arquivo pode ter vírgula.
    let argumentos = match arquivo {
        Some(arquivo) => format!("{argumentos} {arquivo}").trim_start().to_owned(),
        None => argumentos.to_owned(),
    };
    let servidor = format!("127.0.0.1:{}", c.rdp_porta);
    Ok(match cliente {
        Cliente::Ironrdp => {
            ensure!(
                argumentos.is_empty(),
                "o IronRDP não aceita argumentos do programa"
            );
            let mut cmd = Command::new("ironrdp-viewer");
            cmd.arg(servidor)
                .arg(format!("--username={}", c.usuario))
                .arg(format!("--remote-app={programa}"));
            cmd
        }
        Cliente::Freerdp => {
            let mut cmd = freerdp(c, classe)?;
            cmd.arg(if argumentos.is_empty() {
                format!("/app:program:{programa}")
            } else {
                format!("/app:program:{programa},cmd:{argumentos}")
            });
            cmd
        }
    })
}

/// O Windows dá uma sessão à área de trabalho e outra aos programas, e só deixa uma conectada.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Modo {
    Programas,
    Live,
}

/// `None` se os argumentos não são de uma conexão nossa.
fn modo<T: AsRef<str>>(args: &[T]) -> Option<Modo> {
    let tem = |inicio: &str| args.iter().any(|a| a.as_ref().starts_with(inicio));
    let live = format!("/wm-class:{}", crate::painel::ID);
    match (tem("/v:127.0.0.1:"), tem(&live), tem("/app:program:")) {
        (true, true, false) => Some(Modo::Live),
        (true, false, true) => Some(Modo::Programas),
        _ => None,
    }
}

/// Os clientes abertos neste modo.
pub fn conectados(procurado: Modo) -> Vec<PathBuf> {
    let processos = std::fs::read_dir("/proc").into_iter().flatten().flatten();
    processos
        .map(|p| p.path())
        .filter(|p| {
            let linha = std::fs::read(p.join("cmdline")).unwrap_or_default();
            let linha = String::from_utf8_lossy(&linha);
            let args: Vec<_> = linha.split('\0').collect();
            args[0].ends_with("xfreerdp3") && modo(&args) == Some(procurado)
        })
        .collect()
}

/// Senão o Windows pergunta se pode desconectar "outro usuário".
fn soltar(novo: Modo) -> Result<()> {
    let outro = match novo {
        Modo::Programas => Modo::Live,
        Modo::Live => Modo::Programas,
    };
    desconectar(outro)
}

/// Fecha as conexões deste modo, sem fechar nada no Windows.
pub fn desconectar(modo: Modo) -> Result<()> {
    let clientes = conectados(modo);
    if clientes.is_empty() {
        return Ok(());
    }
    let pids = clientes.iter().filter_map(|p| p.file_name());
    // KILL, porque com TERM ele sairia como se a pessoa tivesse fechado a janela.
    Command::new("kill").arg("-KILL").args(pids).status()?;
    let fim = Instant::now() + Duration::from_secs(5);
    while !conectados(modo).is_empty() && Instant::now() < fim {
        sleep(Duration::from_millis(100));
    }
    // O Windows leva um instante para notar.
    sleep(Duration::from_secs(1));
    Ok(())
}

fn conferir_usuario(c: &Config) -> Result<()> {
    ensure!(
        !c.usuario.is_empty(),
        "preencha usuario na configuração com sua conta do Windows"
    );
    Ok(())
}

/// O que vale para qualquer conexão do FreeRDP: a dos programas e a da área de trabalho.
fn freerdp(c: &Config, classe: &str) -> Result<Command> {
    conferir_usuario(c)?;
    let mut cmd = Command::new("xfreerdp3");
    // Para diagnosticar: WLOG_LEVEL=INFO janela abrir ...
    if std::env::var_os("WLOG_LEVEL").is_none() {
        cmd.env("WLOG_LEVEL", "FATAL");
    }
    cmd.arg(format!("/v:127.0.0.1:{}", c.rdp_porta))
        .arg(format!("/u:{}", c.usuario))
        .arg(format!("/wm-class:{classe}"))
        .args(["/cert:tofu", "/from-stdin:force"]);
    if let Some(teclado) = teclado() {
        cmd.arg(format!("/kbd:layout:{teclado}"));
    }
    cmd.arg(if c.area_transferencia {
        "+clipboard"
    } else {
        "-clipboard"
    });
    if c.escala != 100 {
        cmd.arg(format!("/scale:{}", c.escala));
    }
    for (ligado, opcao) in [
        (c.som, "/sound"),
        (c.microfone, "/microphone"),
        (c.impressoras, "/printer"),
    ] {
        if ligado {
            cmd.arg(opcao);
        }
    }
    for pasta in &c.pastas {
        cmd.arg(format!("/drive:{},{}", nome_pasta(pasta)?, pasta.display()));
    }
    Ok(cmd)
}

/// A área de trabalho inteira. Ctrl+Alt+Enter alterna entre janela e tela cheia.
pub fn live(c: &Config, tela_cheia: bool) -> Result<Command> {
    let mut cmd = freerdp(c, crate::painel::ID)?;
    cmd.args(["/t:Windows — Modo Live", "+dynamic-resolution"])
        .arg("/floatbar:sticky:off,default:visible,show:fullscreen")
        .arg(if tela_cheia { "+f" } else { "/size:80%" });
    Ok(cmd)
}

pub fn senha_salva() -> Option<Vec<u8>> {
    let saida = Command::new("secret-tool")
        .args(["lookup", "aplicativo", "janela"])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    (saida.status.success() && !saida.stdout.is_empty()).then_some(saida.stdout)
}

/// Guarda a senha no chaveiro do GNOME; o secret-tool a pede no terminal.
pub fn salvar_senha() -> Result<()> {
    let status = Command::new("secret-tool")
        .args(["store", "--label=Senha do Windows", "aplicativo", "janela"])
        .status()
        .context("falta o secret-tool. Instale com: sudo apt install libsecret-tools")?;
    ensure!(status.success(), "a senha não foi salva");
    Ok(())
}

/// O mesmo que `salvar_senha`, para a janela de Ajustes.
pub fn salvar_senha_texto(senha: &str) -> Result<()> {
    ensure!(
        !senha.is_empty() && !senha.contains('\n'),
        "senha vazia ou inválida"
    );
    let mut filho = Command::new("secret-tool")
        .args(["store", "--label=Senha do Windows", "aplicativo", "janela"])
        .stdin(Stdio::piped())
        .spawn()
        .context("falta o secret-tool. Instale com: sudo apt install libsecret-tools")?;
    filho
        .stdin
        .take()
        .context("sem entrada")?
        .write_all(senha.as_bytes())?;
    ensure!(filho.wait()?.success(), "a senha não foi salva");
    Ok(())
}

pub fn abrir(cliente: Cliente, mut comando: Command) -> Result<Child> {
    let args: Vec<_> = comando.get_args().map(|a| a.to_string_lossy()).collect();
    if let Some(novo) = modo(&args) {
        soltar(novo)?;
    }
    let senha = match cliente {
        Cliente::Freerdp => senha_salva(),
        Cliente::Ironrdp => None,
    };
    ensure!(
        senha.is_some() || stdin().is_terminal(),
        "senha do Windows não salva. Rode no terminal: windows senha"
    );
    if senha.is_some() {
        comando.stdin(Stdio::piped());
    }
    let mut filho = comando
        .spawn()
        .context("não consegui executar o cliente RDP")?;
    if let (Some(mut senha), Some(mut entrada)) = (senha, filho.stdin.take()) {
        senha.push(b'\n');
        // Se o cliente já saiu, o código de saída dele explica melhor que este erro.
        let _ = entrada.write_all(&senha);
    }
    Ok(filho)
}

/// Fechar o programa ou sair do Windows também devolve códigos diferentes de zero no FreeRDP.
pub fn conferir(status: ExitStatus) -> Result<()> {
    match status.code() {
        Some(0 | 1 | 2 | 11 | 12) => Ok(()),
        None if status.signal() == Some(9) => Ok(()), // Encerrado por `soltar`.
        Some(132 | 134) => {
            bail!("o Windows recusou o usuário ou a senha. Para trocar a senha: windows senha")
        }
        Some(131) => bail!(
            "o Windows não aceitou a conexão. Ele pode estar se atualizando: espere alguns \
             minutos sem desligar a VM e tente de novo"
        ),
        _ => bail!("o cliente RDP terminou com erro ({status})"),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn script_de_abrir_nao_deixa_texto_virar_comando() {
        let s = script_abrir("7f", r"C:\a'; calc; '.exe", "x’VERBO", false);
        assert!(s.contains(r"'C:\a''; calc; ''.exe', 'x’’VERBO'"), "{s}");
        assert!(s.contains(r"janela-7f") && s.contains("Verb = ''"));
        assert!(script_abrir("7f", "cmd.exe", "", true).contains("Verb = 'runas'"));
    }
    use crate::config::testes::cfg;

    const WORD: &str = r"C:\Program Files\Microsoft Office\root\Office16\WINWORD.EXE";

    fn com_usuario() -> Config {
        Config {
            usuario: "ana".into(),
            ..cfg()
        }
    }
    fn args(cliente: Cliente, programa: &str) -> Vec<String> {
        let cmd = comando(cliente, &com_usuario(), programa, "", None, "janela-x").unwrap();
        cmd.get_args()
            .map(|a| a.to_str().unwrap().to_owned())
            .collect()
    }

    #[test]
    fn programa_com_espaco_e_um_argumento_so() {
        for c in [Cliente::Ironrdp, Cliente::Freerdp] {
            assert_eq!(args(c, WORD).iter().filter(|a| a.contains(WORD)).count(), 1);
        }
    }
    #[test]
    fn conecta_so_no_localhost() {
        for c in [Cliente::Ironrdp, Cliente::Freerdp] {
            assert!(
                args(c, "notepad.exe")
                    .iter()
                    .any(|a| a.contains("127.0.0.1:33890"))
            );
        }
    }
    #[test]
    fn freerdp_recebe_as_pastas() {
        assert!(
            args(Cliente::Freerdp, WORD).contains(&"/drive:Documentos,/home/u/Documentos".into())
        );
    }
    #[test]
    fn freerdp_recebe_classe_e_argumentos() {
        let cmd = comando(
            Cliente::Freerdp,
            &com_usuario(),
            "a.exe",
            "/x y",
            None,
            "janela-a",
        )
        .unwrap();
        let a: Vec<_> = cmd.get_args().map(|a| a.to_str().unwrap()).collect();
        assert!(a.contains(&"/app:program:a.exe,cmd:/x y") && a.contains(&"/wm-class:janela-a"));
    }
    #[test]
    fn live_mostra_a_area_de_trabalho_e_nao_um_programa() {
        let do_live = |cheia| {
            let cmd = live(&com_usuario(), cheia).unwrap();
            cmd.get_args()
                .map(|a| a.to_str().unwrap().to_owned())
                .collect::<Vec<_>>()
        };
        let (janela, cheia) = (do_live(false), do_live(true));
        assert!(!janela.iter().any(|a| a.starts_with("/app") || a == "+f"));
        assert_eq!(modo(&janela), Some(Modo::Live));
        assert_eq!(
            modo(&args(Cliente::Freerdp, "a.exe")),
            Some(Modo::Programas)
        );
        assert_eq!(modo(&["/v:192.168.0.2", "/app:program:a"]), None);
        assert!(janela[0].starts_with("/v:127.0.0.1:") && cheia.contains(&"+f".to_owned()));
        assert!(live(&cfg(), false).is_err());
    }

    #[test]
    fn fechar_nao_e_erro_e_senha_errada_e() {
        let saiu = |codigo: i32| conferir(ExitStatus::from_raw(codigo << 8));
        assert!(saiu(0).is_ok() && saiu(12).is_ok());
        assert!(saiu(134).unwrap_err().to_string().contains("windows senha"));
        assert!(saiu(131).unwrap_err().to_string().contains("atualizando"));
    }
    #[test]
    fn recusa_entradas_ruins() {
        assert!(comando(Cliente::Ironrdp, &com_usuario(), "a\nb", "", None, "x").is_err());
        assert!(comando(Cliente::Freerdp, &com_usuario(), "a,b", "", None, "x").is_err());
        assert!(comando(Cliente::Freerdp, &cfg(), "x", "", None, "x").is_err());
    }

    #[test]
    fn arquivo_vira_caminho_do_windows() {
        let d = tempfile::tempdir().unwrap();
        let docs = d.path().join("Documentos");
        std::fs::create_dir_all(docs.join("sub")).unwrap();
        let c = Config {
            pastas: vec![docs.clone()],
            ..com_usuario()
        };
        let criar = |p: &Path| std::fs::write(p, "").unwrap();
        let bom = docs.join("sub/ação, 1.docx");
        criar(&bom);
        let windows = caminho_windows(&c, &bom).unwrap();
        assert_eq!(windows, r#""\\tsclient\Documentos\sub\ação, 1.docx""#);
        let cmd = comando(Cliente::Freerdp, &c, WORD, "", Some(&windows), "x").unwrap();
        let esperado = format!("/app:program:{WORD},cmd:{windows}");
        assert!(cmd.get_args().any(|a| a == esperado.as_str()));

        for ruim in [
            docs.join("d'agua.docx"),
            docs.join("a\"b.docx"),
            d.path().join("fora.docx"),
        ] {
            criar(&ruim);
            assert!(caminho_windows(&c, &ruim).is_err(), "{ruim:?}");
        }
        // Um link dentro da pasta não expõe o que está fora dela.
        let link = docs.join("link.docx");
        std::os::unix::fs::symlink(d.path().join("fora.docx"), &link).unwrap();
        assert!(caminho_windows(&c, &link).is_err());
    }

    #[test]
    fn integracao_segue_os_ajustes() {
        let c = Config {
            som: false,
            area_transferencia: false,
            microfone: true,
            escala: 140,
            ..com_usuario()
        };
        let cmd = comando(Cliente::Freerdp, &c, "a.exe", "", None, "x").unwrap();
        let a: Vec<_> = cmd.get_args().map(|a| a.to_str().unwrap()).collect();
        assert!(
            a.contains(&"-clipboard") && a.contains(&"/microphone") && a.contains(&"/scale:140")
        );
        assert!(!a.contains(&"/sound") && !a.contains(&"/printer"));
    }

    #[test]
    fn teclado_brasileiro_e_abnt2() {
        assert_eq!(codigo_teclado("br"), Some("0x00010416"));
        assert_eq!(codigo_teclado("br+nodeadkeys"), Some("0x00010416"));
        assert_eq!(codigo_teclado("us"), None);
    }

    #[test]
    fn procurar_cabe_no_app_do_freerdp() {
        let argumentos = procurar();
        // O protocolo limita os argumentos a 8000 caracteres.
        assert!(argumentos.len() < 8000);
        let freerdp = Cliente::Freerdp;
        comando(
            freerdp,
            &com_usuario(),
            "conhost.exe",
            &argumentos,
            None,
            "x",
        )
        .unwrap();
    }

    #[test]
    fn executar_escolhe_como_abrir() {
        let d = tempfile::tempdir().unwrap();
        let baixados = d.path().join("Downloads");
        std::fs::create_dir(&baixados).unwrap();
        let c = Config {
            pastas: vec![baixados.clone()],
            ..com_usuario()
        };
        let no_ubuntu = |nome: &str| {
            std::fs::write(baixados.join(nome), "").unwrap();
            executar(&c, baixados.join(nome).to_str().unwrap(), "").unwrap()
        };
        assert_eq!(
            no_ubuntu("meu setup.EXE").programa,
            r"\\tsclient\Downloads\meu setup.EXE"
        );
        let msi = no_ubuntu("a, b.msi");
        assert_eq!(
            (msi.programa.as_str(), msi.argumentos.as_str()),
            ("msiexec.exe", "/i")
        );
        assert_eq!(msi.arquivo.unwrap(), r#""\\tsclient\Downloads\a, b.msi""#);
        assert_eq!(no_ubuntu("x.bat").programa, "explorer.exe");
        assert_eq!(no_ubuntu("a,b.exe").programa, "explorer.exe");

        let windows = executar(&c, r#" "C:\Program Files\App 1.5\app" "#, "/x").unwrap();
        assert_eq!(windows.programa, r"C:\Program Files\App 1.5\app");
        assert_eq!(windows.argumentos, "/x");
        assert_eq!(
            executar(&c, "notepad.exe", "").unwrap().programa,
            "notepad.exe"
        );
        assert!(executar(&c, "  ", "").is_err());
        assert!(executar(&c, "a\nb", "").is_err());
        assert!(executar(&c, "/fora/x.exe", "").is_err());
    }
}
