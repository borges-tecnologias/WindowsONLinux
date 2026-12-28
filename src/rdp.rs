use crate::config::Config;
use anyhow::{Context, Result, ensure};
use std::process::Command;

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum Cliente {
    Ironrdp,
    Freerdp,
}

/// A senha fica de fora: o próprio cliente a pede no terminal.
pub fn comando(cliente: Cliente, c: &Config, programa: &str) -> Result<Command> {
    ensure!(
        !c.usuario.is_empty(),
        "preencha usuario na configuração com sua conta do Windows"
    );
    ensure!(
        !programa.is_empty() && !programa.contains(|l: char| l.is_control()),
        "nome de programa inválido"
    );
    let servidor = format!("127.0.0.1:{}", c.rdp_porta);
    Ok(match cliente {
        Cliente::Ironrdp => {
            let mut cmd = Command::new("ironrdp-viewer");
            cmd.arg(servidor)
                .arg(format!("--username={}", c.usuario))
                .arg(format!("--remote-app={programa}"));
            cmd
        }
        Cliente::Freerdp => {
            // O FreeRDP separa subopções por vírgula.
            ensure!(
                !programa.contains(','),
                "o FreeRDP não aceita vírgula no programa"
            );
            let mut cmd = Command::new("xfreerdp3");
            cmd.arg(format!("/v:{servidor}"))
                .arg(format!("/u:{}", c.usuario))
                .arg(format!("/app:program:{programa}"))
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
        let cmd = comando(cliente, &com_usuario(), programa).unwrap();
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
    fn recusa_entradas_ruins() {
        assert!(comando(Cliente::Ironrdp, &com_usuario(), "a\nb").is_err());
        assert!(comando(Cliente::Freerdp, &com_usuario(), "a,b").is_err());
        assert!(comando(Cliente::Freerdp, &cfg(), "x").is_err());
    }
}
