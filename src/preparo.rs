use crate::config::{Caminhos, Config};
use anyhow::{Context, Result, ensure};
use std::fs::{self, File};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const PACOTES: &str =
    "sudo apt install qemu-system-x86 qemu-utils swtpm ovmf freerdp3-x11 libsecret-tools";

pub fn verificar_espaco(livre_gb: u64, disco_gb: u32) -> Result<()> {
    ensure!(
        livre_gb >= u64::from(disco_gb),
        "faltam {} GB: há {livre_gb} GB livres e o disco da VM pode ocupar {disco_gb} GB",
        u64::from(disco_gb) - livre_gb
    );
    Ok(())
}

pub fn livre_gb(pasta: &Path) -> Result<u64> {
    let saida = Command::new("df")
        .args(["--output=avail", "-B1"])
        .arg(pasta)
        .output()?;
    ensure!(
        saida.status.success(),
        "não consegui medir o espaço em {}",
        pasta.display()
    );
    let texto = String::from_utf8(saida.stdout)?;
    let bytes: u64 = texto
        .lines()
        .nth(1)
        .context("resposta inesperada do df")?
        .trim()
        .parse()?;
    Ok(bytes >> 30)
}

pub fn pasta_privada(pasta: &Path) -> Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(pasta)
        .with_context(|| format!("não consegui criar {}", pasta.display()))
}

pub fn criar_vm(c: &Config, p: &Caminhos) -> Result<()> {
    let vars = p.dados.join("uefi-vars.fd");
    for existente in [&c.disco, &vars] {
        ensure!(
            !existente.try_exists()?,
            "{} já existe e não será alterado. Para continuar uma instalação: windows iniciar --tela --iso <ISO>",
            existente.display()
        );
    }
    let pasta = c.disco.parent().context("caminho do disco inválido")?;
    fs::create_dir_all(pasta)?;
    verificar_espaco(livre_gb(pasta)?, c.disco_gb)?;
    pasta_privada(&p.dados)?;

    // create_new garante que só apagamos, em caso de falha, o que foi criado aqui.
    File::create_new(&c.disco)?;
    let resultado = criar_arquivos(c, &vars);
    if resultado.is_err() {
        let _ = fs::remove_file(&c.disco);
        let _ = fs::remove_file(&vars);
    }
    resultado
}

fn criar_arquivos(c: &Config, vars: &Path) -> Result<()> {
    let modelo = if c.secure_boot {
        "OVMF_VARS_4M.ms.fd"
    } else {
        "OVMF_VARS_4M.fd"
    };
    let modelo = Path::new("/usr/share/OVMF").join(modelo);
    fs::write(
        vars,
        fs::read(&modelo)
            .with_context(|| format!("falta {}. Instale com: {PACOTES}", modelo.display()))?,
    )?;
    let status = Command::new("qemu-img")
        .args(["create", "-q", "-f", "qcow2"])
        .arg(&c.disco)
        .arg(format!("{}G", c.disco_gb))
        .status()
        .with_context(|| format!("não consegui executar o qemu-img. Instale com: {PACOTES}"))?;
    ensure!(status.success(), "o qemu-img não conseguiu criar o disco");
    Ok(())
}

pub fn criar_iso_preparo(p: &Caminhos) -> Result<PathBuf> {
    let origem = p.dados.join("preparo");
    pasta_privada(&origem)?;
    // O PowerShell 5 só lê acentos em UTF-8 quando há BOM.
    let script = format!("\u{feff}{}", include_str!("../windows/preparar.ps1"));
    fs::write(origem.join("preparar.ps1"), script)?;
    fs::write(
        origem.join("preparar.cmd"),
        "@echo off\r\npowershell -NoProfile -ExecutionPolicy Bypass -File \"%~dp0preparar.ps1\"\r\npause\r\n",
    )?;
    let iso = p.dados.join("preparo.iso");
    let saida = Command::new("xorriso")
        .args([
            "-as", "mkisofs", "-quiet", "-V", "PREPARAR", "-J", "-r", "-o",
        ])
        .arg(&iso)
        .arg(&origem)
        .output()
        .context("não consegui executar o xorriso. Instale com: sudo apt install xorriso")?;
    ensure!(
        saida.status.success(),
        "o xorriso falhou: {}",
        String::from_utf8_lossy(&saida.stderr)
    );
    Ok(iso)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::config::testes::{caminhos, cfg};

    #[test]
    fn recusa_pouco_espaco() {
        assert!(verificar_espaco(33, 80).is_err());
        assert!(verificar_espaco(80, 80).is_ok());
    }

    #[test]
    fn nunca_sobrescreve_disco() {
        let d = tempfile::tempdir().unwrap();
        let c = Config {
            disco: d.path().join("w.qcow2"),
            ..cfg()
        };
        fs::write(&c.disco, b"dados").unwrap();
        assert!(criar_vm(&c, &caminhos(d.path())).is_err());
        assert_eq!(fs::read(&c.disco).unwrap(), b"dados");
    }

    #[test]
    fn sem_espaco_nao_deixa_arquivos() {
        let d = tempfile::tempdir().unwrap();
        let p = caminhos(d.path());
        let c = Config {
            disco: d.path().join("w.qcow2"),
            disco_gb: u32::MAX,
            ..cfg()
        };
        assert!(criar_vm(&c, &p).unwrap_err().to_string().contains("faltam"));
        assert!(!c.disco.exists() && !p.dados.join("uefi-vars.fd").exists());
    }

    #[test]
    fn iso_leva_os_dois_scripts() {
        let d = tempfile::tempdir().unwrap();
        let iso = criar_iso_preparo(&caminhos(d.path())).unwrap();
        let s = Command::new("xorriso")
            .arg("-indev")
            .arg(iso)
            .args(["-find", "/"])
            .output()
            .unwrap();
        let lista = String::from_utf8_lossy(&s.stdout).into_owned();
        assert!(
            lista.contains("preparar.ps1") && lista.contains("preparar.cmd"),
            "{lista}"
        );
    }
}
