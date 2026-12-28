//! Operações no disco da VM. Todas exigem a VM desligada, e nenhuma apaga o disco.
use crate::config::{Caminhos, Config};
use crate::vm::{Estado, estado};
use anyhow::{Context, Result, bail, ensure};
use std::fs::{self, File};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;

fn qemu_img(args: &[&str], disco: &Path) -> Result<Vec<u8>> {
    let saida = Command::new("qemu-img")
        .args(args)
        .arg(disco)
        .output()
        .context("não consegui executar o qemu-img")?;
    ensure!(
        saida.status.success(),
        "o qemu-img falhou: {}",
        String::from_utf8_lossy(&saida.stderr).trim()
    );
    Ok(saida.stdout)
}

fn exigir_desligada(p: &Caminhos) -> Result<()> {
    ensure!(estado(p) == Estado::Desligada, "desligue o Windows antes");
    Ok(())
}

pub fn aumentar(c: &Config, p: &Caminhos, gb: u32) -> Result<()> {
    exigir_desligada(p)?;
    ensure!(gb > c.disco_gb, "o disco só pode crescer");
    let status = Command::new("qemu-img")
        .args(["resize", "-q", "-f", "qcow2"])
        .arg(&c.disco)
        .arg(format!("{gb}G"))
        .status()?;
    ensure!(
        status.success(),
        "o qemu-img não conseguiu aumentar o disco"
    );
    Ok(())
}

pub fn snapshots(c: &Config) -> Result<Vec<String>> {
    // -U permite ler com a VM ligada.
    let json = qemu_img(&["info", "-U", "--output=json"], &c.disco)?;
    let info: serde_json::Value = serde_json::from_slice(&json)?;
    let lista = info["snapshots"].as_array().cloned().unwrap_or_default();
    Ok(lista
        .iter()
        .filter_map(|s| s["name"].as_str().map(str::to_owned))
        .collect())
}

pub enum Acao {
    Criar,
    Restaurar,
    Apagar,
}

pub fn snapshot(c: &Config, p: &Caminhos, acao: Acao, nome: &str) -> Result<()> {
    exigir_desligada(p)?;
    let existe = snapshots(c)?.iter().any(|s| s == nome);
    let opcao = match acao {
        Acao::Criar if existe => bail!("já existe um snapshot chamado {nome}"),
        Acao::Criar => "-c",
        _ if !existe => bail!("não achei o snapshot {nome}"),
        Acao::Restaurar => "-a",
        Acao::Apagar => "-d",
    };
    qemu_img(&["snapshot", opcao, nome], &c.disco)?;
    Ok(())
}

/// Copia o disco para outra pasta e devolve o caminho novo. O original fica onde está.
pub fn copiar(c: &Config, p: &Caminhos, pasta: &Path) -> Result<PathBuf> {
    exigir_desligada(p)?;
    let novo = pasta.join("windows.qcow2");
    let ocupado = fs::metadata(&c.disco)?.blocks() * 512;
    let livre = crate::preparo::livre_gb(pasta)?;
    ensure!(
        livre > ocupado >> 30,
        "não há espaço em {}",
        pasta.display()
    );
    File::create_new(&novo).with_context(|| format!("não consegui criar {}", novo.display()))?;
    let copia = Command::new("cp")
        .arg("--sparse=always")
        .arg("--")
        .arg(&c.disco)
        .arg(&novo)
        .status()
        .map_err(anyhow::Error::from)
        .and_then(|s| {
            ensure!(s.success(), "a cópia do disco falhou");
            File::open(&novo)?.sync_all()?;
            Ok(())
        });
    if let Err(erro) = copia {
        let _ = fs::remove_file(&novo);
        return Err(erro);
    }
    Ok(novo)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::config::testes::{caminhos, cfg};

    #[test]
    fn cresce_copia_e_guarda_snapshots() {
        let d = tempfile::tempdir().unwrap();
        let p = caminhos(d.path());
        let c = Config {
            disco: d.path().join("w.qcow2"),
            ..cfg()
        };
        qemu_img(&["create", "-q", "-f", "qcow2", "-o", "size=80G"], &c.disco).unwrap();

        snapshot(&c, &p, Acao::Criar, "antes").unwrap();
        assert!(snapshot(&c, &p, Acao::Criar, "antes").is_err());
        assert_eq!(snapshots(&c).unwrap(), ["antes"]);
        aumentar(&c, &p, 90).unwrap();
        assert!(aumentar(&c, &p, 70).is_err());
        snapshot(&c, &p, Acao::Restaurar, "antes").unwrap();
        snapshot(&c, &p, Acao::Apagar, "antes").unwrap();
        assert!(snapshot(&c, &p, Acao::Restaurar, "antes").is_err());

        let destino = d.path().join("outra");
        fs::create_dir(&destino).unwrap();
        let novo = copiar(&c, &p, &destino).unwrap();
        assert_eq!(fs::read(&novo).unwrap(), fs::read(&c.disco).unwrap());
        assert!(copiar(&c, &p, &destino).is_err(), "não pode sobrescrever");
    }
}
