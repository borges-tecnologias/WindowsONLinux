use crate::config::Config;
use anyhow::{Context, Result, bail, ensure};
use std::io::{IsTerminal, Write, stdin};
use std::process::{Child, Command, ExitStatus, Stdio};

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum Cliente {
    Ironrdp,
    Freerdp,
}

pub fn validar(programa: &str, argumentos: &str) -> Result<()> {
    ensure!(!programa.is_empty(), "programa vazio");
    for texto in [programa, argumentos] {
        // O FreeRDP separa subopções por vírgula.
        ensure!(
            !texto.contains(|l: char| l.is_control() || l == ','),
            "programa com vírgula ou caractere inválido"
        );
    }
    Ok(())
}

/// `classe` liga a janela ao atalho de mesmo nome no Dock. A senha nunca vai nos argumentos.
pub fn comando(
    cliente: Cliente,
    c: &Config,
    programa: &str,
    argumentos: &str,
    classe: &str,
) -> Result<Command> {
    ensure!(
        !c.usuario.is_empty(),
        "preencha usuario na configuração com sua conta do Windows"
    );
    validar(programa, argumentos)?;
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
            let mut cmd = Command::new("xfreerdp3");
            // Para diagnosticar: WLOG_LEVEL=INFO janela abrir ...
            if std::env::var_os("WLOG_LEVEL").is_none() {
                cmd.env("WLOG_LEVEL", "FATAL");
            }
            cmd.arg(format!("/v:{servidor}"))
                .arg(format!("/u:{}", c.usuario))
                .arg(if argumentos.is_empty() {
                    format!("/app:program:{programa}")
                } else {
                    format!("/app:program:{programa},cmd:{argumentos}")
                })
                .arg(format!("/wm-class:{classe}"))
                .args(["/cert:tofu", "/from-stdin:force", "+clipboard", "/sound"]);
            for pasta in &c.pastas {
                let caminho = pasta.to_str().context("pasta com nome inválido")?;
                let nome = pasta
                    .file_name()
                    .and_then(|n| n.to_str())
                    .context("pasta sem nome")?;
                ensure!(
                    !caminho.contains(','),
                    "o FreeRDP não aceita vírgula em {caminho}"
                );
                cmd.arg(format!("/drive:{nome},{caminho}"));
            }
            cmd
        }
    })
}

fn senha_salva() -> Option<Vec<u8>> {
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
        .args([
            "store",
            "--label=janela: senha do Windows",
            "aplicativo",
            "janela",
        ])
        .status()
        .context("falta o secret-tool. Instale com: sudo apt install libsecret-tools")?;
    ensure!(status.success(), "a senha não foi salva");
    Ok(())
}

pub fn abrir(cliente: Cliente, mut comando: Command) -> Result<Child> {
    let senha = match cliente {
        Cliente::Freerdp => senha_salva(),
        Cliente::Ironrdp => None,
    };
    ensure!(
        senha.is_some() || stdin().is_terminal(),
        "senha do Windows não salva. Rode no terminal: janela senha"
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
        Some(132 | 134) => {
            bail!("o Windows recusou o usuário ou a senha. Para trocar a senha: janela senha")
        }
        _ => bail!("o cliente RDP terminou com erro ({status})"),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::config::testes::cfg;

    const WORD: &str = r"C:\Program Files\Microsoft Office\root\Office16\WINWORD.EXE";

    fn com_usuario() -> Config {
        Config {
            usuario: "ana".into(),
            ..cfg()
        }
    }
    fn args(cliente: Cliente, programa: &str) -> Vec<String> {
        let cmd = comando(cliente, &com_usuario(), programa, "", "janela-x").unwrap();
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
            "janela-a",
        )
        .unwrap();
        let a: Vec<_> = cmd.get_args().map(|a| a.to_str().unwrap()).collect();
        assert!(a.contains(&"/app:program:a.exe,cmd:/x y") && a.contains(&"/wm-class:janela-a"));
    }
    #[test]
    fn fechar_nao_e_erro_e_senha_errada_e() {
        use std::os::unix::process::ExitStatusExt;
        let saiu = |codigo: i32| conferir(ExitStatus::from_raw(codigo << 8));
        assert!(saiu(0).is_ok() && saiu(12).is_ok());
        assert!(saiu(134).unwrap_err().to_string().contains("janela senha"));
        assert!(saiu(131).is_err());
    }
    #[test]
    fn recusa_entradas_ruins() {
        assert!(comando(Cliente::Ironrdp, &com_usuario(), "a\nb", "", "x").is_err());
        assert!(comando(Cliente::Freerdp, &com_usuario(), "a,b", "", "x").is_err());
        assert!(comando(Cliente::Freerdp, &cfg(), "x", "", "x").is_err());
    }
}
