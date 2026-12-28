//! Consulta a última Release no GitHub e instala o pacote dela.
use crate::config::Caminhos;
use crate::preparo::pasta_privada;
use anyhow::{Context, Result, anyhow, ensure};
use serde::Deserialize;
use std::fs::File;
use std::path::Path;
use std::process::{Command, Stdio};

pub const INSTALADA: &str = env!("CARGO_PKG_VERSION");
const ULTIMA: &str =
    "https://api.github.com/repos/borges-tecnologias/WindowsONLinux/releases/latest";
const DOWNLOADS: &str = "https://github.com/borges-tecnologias/WindowsONLinux/releases/download/";

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    digest: Option<String>,
}

#[derive(Debug, PartialEq)]
struct Pacote {
    url: String,
    sha256: String,
}

#[derive(Debug)]
pub struct Publicada {
    pub versao: String,
    /// Ausente quando a Release não tem um `.deb` conferível para este processador.
    pacote: Option<Pacote>,
}

fn numeros(versao: &str) -> Option<[u32; 3]> {
    let partes: Vec<u32> = versao
        .split('.')
        .map(|n| n.parse().ok())
        .collect::<Option<_>>()?;
    partes.try_into().ok()
}

fn arquitetura() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        outra => outra,
    }
}

fn ler(json: &[u8]) -> Result<Publicada> {
    let release: Release =
        serde_json::from_slice(json).context("não entendi a resposta do GitHub")?;
    let versao = release.tag_name.trim_start_matches('v');
    let numeros = numeros(versao).context("a versão no GitHub não tem o formato vX.Y.Z")?;
    // Refeita a partir dos números: vai para um nome de arquivo.
    let versao = numeros.map(|n| n.to_string()).join(".");
    let nome = format!("windows_{versao}_{}.deb", arquitetura());
    let pacote = release
        .assets
        .into_iter()
        .find(|a| a.name == nome)
        .and_then(|a| {
            let sha256 = a.digest?.strip_prefix("sha256:")?.to_ascii_lowercase();
            let valido = sha256.len() == 64 && sha256.bytes().all(|b| b.is_ascii_hexdigit());
            (valido && a.browser_download_url.starts_with(DOWNLOADS)).then_some(Pacote {
                url: a.browser_download_url,
                sha256,
            })
        });
    Ok(Publicada { versao, pacote })
}

impl Publicada {
    /// Só é possível atualizar para uma versão maior e com pacote para este computador.
    pub fn atualiza(&self, instalada: &str) -> bool {
        self.pacote.is_some() && numeros(&self.versao) > numeros(instalada)
    }

    pub fn descrever(&self, instalada: &str) -> String {
        if self.versao == instalada {
            format!("Você está na versão {instalada}, a mesma versão que está no GitHub")
        } else {
            format!(
                "Você está na versão {instalada} e no GitHub está a versão {}",
                self.versao
            )
        }
    }
}

fn curl(url: &str) -> Command {
    let mut curl = Command::new("curl");
    curl.args(["-q", "--fail", "--silent", "--show-error", "--location"])
        .args(["--proto", "=https", "--proto-redir", "=https"])
        .args(["--connect-timeout", "10", "--max-time", "120"])
        .args(["--user-agent", "windows", "--url", url])
        .stdin(Stdio::null());
    curl
}

fn executar(comando: &mut Command, falha: &str) -> Result<Vec<u8>> {
    let saida = comando
        .output()
        .with_context(|| format!("não consegui executar {:?}", comando.get_program()))?;
    let erro = String::from_utf8_lossy(&saida.stderr);
    ensure!(saida.status.success(), "{falha}: {}", erro.trim());
    Ok(saida.stdout)
}

pub fn consultar() -> Result<Publicada> {
    let resposta = executar(&mut curl(ULTIMA), "não consegui consultar o GitHub");
    ler(&resposta.map_err(explicar)?)
}

/// Sem login, o GitHub aceita 60 consultas por hora de cada internet; depois responde 403 ou 429.
fn explicar(erro: anyhow::Error) -> anyhow::Error {
    let texto = erro.to_string();
    if texto.ends_with("error: 403") || texto.ends_with("error: 429") {
        return anyhow!(
            "o GitHub limitou as consultas desta internet por enquanto. Tente de novo em até uma hora"
        );
    }
    erro
}

fn conferir(arquivo: &Path, sha256: &str) -> Result<()> {
    let saida = executar(
        Command::new("sha256sum").stdin(File::open(arquivo)?),
        "não consegui conferir o pacote",
    )?;
    ensure!(
        saida.starts_with(sha256.as_bytes()),
        "o pacote baixado não confere com o do GitHub e não foi instalado"
    );
    Ok(())
}

/// Baixa, confere e instala. O Ubuntu pede a senha de administrador.
pub fn instalar(p: &Caminhos) -> Result<()> {
    let publicada = consultar()?;
    ensure!(
        publicada.atualiza(INSTALADA),
        "{}",
        publicada.descrever(INSTALADA)
    );
    let pacote = publicada.pacote.context("sem pacote")?;
    pasta_privada(&p.runtime)?;
    let arquivo = p.runtime.join("atualizacao.deb");
    executar(
        curl(&pacote.url).arg("--output").arg(&arquivo),
        "não consegui baixar a atualização",
    )?;
    let resultado = conferir(&arquivo, &pacote.sha256).and_then(|()| {
        let saida = Command::new("pkexec")
            .args(["/usr/bin/apt-get", "install", "--yes"])
            .args(["-o", "DPkg::Lock::Timeout=60"])
            .arg(&arquivo)
            .stdin(Stdio::null())
            .output()
            .context("não consegui executar o pkexec")?;
        // 126: a pessoa fechou o pedido de senha; 127: não autorizada.
        ensure!(
            !matches!(saida.status.code(), Some(126 | 127)),
            "atualização cancelada: o Ubuntu não recebeu a autorização"
        );
        let erro = String::from_utf8_lossy(&saida.stderr);
        ensure!(
            saida.status.success(),
            "a instalação falhou: {}",
            erro.trim()
        );
        Ok(())
    });
    let _ = std::fs::remove_file(&arquivo);
    resultado
}

#[cfg(test)]
mod testes {
    use super::*;

    fn json(tag: &str, nome: &str, url: &str, digest: &str) -> Vec<u8> {
        format!(
            r#"{{"tag_name":"{tag}","assets":[{{"name":"{nome}","browser_download_url":"{url}","digest":{digest}}}]}}"#
        )
        .into_bytes()
    }

    #[test]
    fn so_oferece_versao_maior_com_pacote_conferivel() {
        let nome = format!("windows_0.10.0_{}.deb", arquitetura());
        let url = format!("{DOWNLOADS}v0.10.0/{nome}");
        let sha = format!("\"sha256:{}\"", "a".repeat(64));
        let boa = ler(&json("v0.10.0", &nome, &url, &sha)).unwrap();
        // 0.10 é maior que 0.9, embora como texto venha antes.
        assert!(boa.atualiza("0.9.9"));
        assert!(!boa.atualiza("0.10.0") && !boa.atualiza("0.11.0"));

        for (nome, url, sha) in [
            ("windows_0.10.0_outra.deb", url.as_str(), sha.as_str()),
            (&nome, "https://exemplo.com/w.deb", &sha),
            (&nome, &url, "null"),
            (&nome, &url, "\"sha256:abc\""),
        ] {
            let ruim = ler(&json("v0.10.0", nome, url, sha)).unwrap();
            assert!(!ruim.atualiza("0.9.9"), "{nome} {url} {sha}");
        }
        for tag in ["v1", "v1.2.3.4", "v../../x", "v1.2.x"] {
            assert!(ler(&json(tag, &nome, &url, &sha)).is_err(), "{tag}");
        }
        assert!(ler(b"<html>").is_err());
    }

    #[test]
    fn limite_do_github_vira_uma_explicacao() {
        let erro = |codigo| {
            let curl =
                "não consegui consultar o GitHub: curl: (22) The requested URL returned error: ";
            explicar(anyhow!("{curl}{codigo}")).to_string()
        };
        assert!(erro(403).contains("até uma hora") && erro(429).contains("até uma hora"));
        assert!(erro(404).ends_with("404"));
    }

    #[test]
    fn resposta_mostra_as_duas_versoes() {
        let p = Publicada {
            versao: "0.8.0".into(),
            pacote: None,
        };
        assert_eq!(
            p.descrever("0.8.0"),
            "Você está na versão 0.8.0, a mesma versão que está no GitHub"
        );
        assert_eq!(
            p.descrever("0.7.1"),
            "Você está na versão 0.7.1 e no GitHub está a versão 0.8.0"
        );
    }

    #[test]
    fn pacote_adulterado_e_recusado() {
        let d = tempfile::tempdir().unwrap();
        let arquivo = d.path().join("p");
        std::fs::write(&arquivo, "abc").unwrap();
        let certo = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        conferir(&arquivo, certo).unwrap();
        std::fs::write(&arquivo, "abd").unwrap();
        assert!(conferir(&arquivo, certo).is_err());
    }
}
