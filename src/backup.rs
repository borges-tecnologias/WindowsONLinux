//! Exporta o Windows inteiro para um arquivo e importa de volta, sem apagar o que já existe.
use crate::config::{Caminhos, Config, Host};
use crate::preparo::{livre_gb, pasta_privada};
use crate::vm;
use anyhow::{Context, Result, bail, ensure};
use std::fs::{self, File, Permissions};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

/// Primeiro item do arquivo: diz quanto espaço a importação precisa e que o arquivo é nosso.
const TAMANHO: &str = "tamanho-janela";

fn executar(comando: &mut Command, falha: &str) -> Result<Vec<u8>> {
    let saida = comando
        .stdin(Stdio::null())
        .output()
        .with_context(|| format!("não consegui executar {:?}", comando.get_program()))?;
    let erro = String::from_utf8_lossy(&saida.stderr);
    ensure!(saida.status.success(), "{falha}: {}", erro.trim());
    Ok(saida.stdout)
}

/// O `./` impede que um nome comece com `-` e vire opção do tar.
fn item(nome: &Path) -> PathBuf {
    Path::new(".").join(nome)
}

pub fn exportar(c: &Config, p: &Caminhos, destino: &Path) -> Result<()> {
    let _reserva = vm::reservar(p)?;
    ensure!(c.disco.is_file(), "o Windows ainda não foi instalado");
    // Sem -U, falha se algum programa ainda usa o disco.
    executar(
        Command::new("qemu-img")
            .args(["info", "-f", "qcow2"])
            .arg(&c.disco),
        "o disco do Windows não pode ser lido agora",
    )?;
    let pasta = destino
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let ocupado = fs::metadata(&c.disco)?.blocks() * 512;
    let livre = livre_gb(pasta)?;
    ensure!(
        livre > ocupado >> 30,
        "não há espaço em {}: há {livre} GB livres e o backup pode ocupar {} GB",
        pasta.display(),
        (ocupado >> 30) + 1
    );
    if !p.config.exists() {
        c.salvar(p)?;
    }
    fs::write(p.runtime.join(TAMANHO), ocupado.to_string())?;

    let mut parcial = destino.as_os_str().to_owned();
    parcial.push(".parcial");
    let parcial = PathBuf::from(parcial);
    // O arquivo guarda as chaves do TPM, então só o dono pode ler.
    let saida = File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&parcial)
        .with_context(|| format!("não consegui criar {}", parcial.display()))?;
    let resultado = compactar(c, p, saida)
        .and_then(|()| {
            executar(
                Command::new("zstd").args(["-tq", "--"]).arg(&parcial),
                "o backup gravado não passou na conferência",
            )
        })
        .and_then(|_| Ok(fs::rename(&parcial, destino)?));
    if resultado.is_err() {
        let _ = fs::remove_file(&parcial);
    }
    let _ = fs::remove_file(p.runtime.join(TAMANHO));
    resultado
}

fn compactar(c: &Config, p: &Caminhos, saida: File) -> Result<()> {
    let copia = saida.try_clone()?;
    let mut tar = Command::new("tar");
    tar.args(["-c", "--sparse", "-I", "zstd -T0 -3"]);
    let mut juntar = |caminho: &Path| -> Result<()> {
        let pasta = caminho.parent().context("caminho inválido")?;
        let nome = caminho.file_name().context("caminho inválido")?;
        tar.arg("-C").arg(pasta).arg(item(Path::new(nome)));
        Ok(())
    };
    juntar(&p.runtime.join(TAMANHO))?;
    juntar(&p.config)?;
    juntar(&p.dados.join("uefi-vars.fd"))?;
    for opcional in ["tpm", "atalhos.json", "icones"] {
        let caminho = p.dados.join(opcional);
        if caminho.exists() {
            juntar(&caminho)?;
        }
    }
    juntar(&c.disco)?;
    let filho = tar
        .stdin(Stdio::null())
        .stdout(saida)
        .stderr(Stdio::piped())
        .spawn()
        .context("não consegui executar o tar")?;
    let fim = filho.wait_with_output()?;
    let erro = String::from_utf8_lossy(&fim.stderr);
    ensure!(fim.status.success(), "a exportação falhou: {}", erro.trim());
    copia.sync_all().context("não consegui gravar o backup")
}

/// Troca o Windows atual pelo do backup. Devolve onde ficou o anterior, se havia um.
pub fn importar(
    c: &Config,
    p: &Caminhos,
    host: &Host,
    arquivo: &Path,
) -> Result<(Config, Option<PathBuf>)> {
    let _reserva = vm::reservar(p)?;
    let arquivo = arquivo
        .canonicalize()
        .with_context(|| format!("não achei o backup {}", arquivo.display()))?;
    let tamanho = executar(
        Command::new("tar")
            .args(["-x", "-O", "--occurrence=1", "-I", "zstd", "-f"])
            .arg(&arquivo)
            .arg(item(Path::new(TAMANHO))),
        "este arquivo não é um backup do Windows",
    )?;
    let tamanho: u64 = String::from_utf8_lossy(&tamanho)
        .parse()
        .context("este arquivo não é um backup do Windows")?;
    let pasta = p.dados.parent().context("caminho inválido")?;
    fs::create_dir_all(pasta)?;
    let livre = livre_gb(pasta)?;
    ensure!(
        livre > tamanho >> 30,
        "falta espaço no computador: há {livre} GB livres e o Windows do backup ocupa {} GB",
        (tamanho >> 30) + 1
    );

    // Na mesma partição de `dados`, para a troca ser só mudar nomes. Sobra de uma importação
    // interrompida é apagada.
    let novo = p.dados.with_file_name("janela.importando");
    if novo.exists() {
        fs::remove_dir_all(&novo)?;
    }
    pasta_privada(&novo)?;
    let resultado = extrair(&arquivo, &novo, c, p, host).and_then(|nova| {
        let anterior = trocar(&nova, p, &novo)?;
        Ok((nova, anterior))
    });
    if resultado.is_err() && novo.exists() {
        let _ = fs::remove_dir_all(&novo);
    }
    resultado
}

/// O arquivo pode ter vindo de qualquer lugar: nada é aceito sem conferir.
fn extrair(arquivo: &Path, novo: &Path, c: &Config, p: &Caminhos, host: &Host) -> Result<Config> {
    executar(
        Command::new("tar")
            .args([
                "-x",
                "--no-same-owner",
                "--no-same-permissions",
                "-I",
                "zstd",
                "-f",
            ])
            .arg(arquivo)
            .arg("-C")
            .arg(novo),
        "não consegui ler o backup",
    )?;
    so_arquivos(novo)?;
    let nome = p.config.file_name().context("caminho inválido")?;
    let salva: Config = toml::from_str(&fs::read_to_string(novo.join(nome))?)
        .context("a configuração do backup é inválida")?;
    let disco = Path::new(
        salva
            .disco
            .file_name()
            .context("o backup não diz qual é o disco")?,
    );
    ensure!(
        novo.join(disco).is_file(),
        "o backup está sem o disco do Windows"
    );
    ensure!(
        novo.join("uefi-vars.fd").is_file(),
        "o backup está sem as chaves de inicialização"
    );
    ensure!(
        !salva.tpm || novo.join("tpm/tpm2-00.permall").is_file(),
        "o backup está sem os dados do TPM"
    );
    conferir_disco(&novo.join(disco))?;
    let nova = Config {
        disco: p.dados.join(disco),
        disco_gb: salva.disco_gb,
        tpm: salva.tpm,
        secure_boot: salva.secure_boot,
        usuario: salva.usuario,
        ocultos: salva.ocultos,
        // O resto vale para este computador; `args_extras` de um arquivo seria perigoso.
        ..c.clone()
    };
    nova.validar(host)?;
    File::open(novo.join(disco))?.sync_all()?;
    Ok(nova)
}

fn so_arquivos(pasta: &Path) -> Result<()> {
    for entrada in fs::read_dir(pasta)? {
        let entrada = entrada?;
        let tipo = entrada.file_type()?;
        if tipo.is_dir() {
            fs::set_permissions(entrada.path(), Permissions::from_mode(0o700))?;
            so_arquivos(&entrada.path())?;
        } else {
            ensure!(
                tipo.is_file(),
                "o backup tem um item que não é arquivo nem pasta"
            );
        }
    }
    Ok(())
}

/// Um disco qcow2 pode apontar para outros arquivos do computador; o do backup não deve.
fn conferir_disco(disco: &Path) -> Result<()> {
    let json = executar(
        Command::new("qemu-img")
            .args(["info", "-f", "qcow2", "--output=json"])
            .arg(disco),
        "o disco do backup é inválido",
    )?;
    let info: serde_json::Value = serde_json::from_slice(&json)?;
    ensure!(
        info.get("backing-filename").is_none()
            && info["format-specific"]["data"].get("data-file").is_none(),
        "o disco do backup depende de outro arquivo"
    );
    let check = Command::new("qemu-img")
        .args(["check", "-q", "-f", "qcow2"])
        .arg(disco)
        .output()?;
    // 3: só espaço desperdiçado, sem erro nos dados.
    ensure!(
        matches!(check.status.code(), Some(0 | 3)),
        "o disco do backup está corrompido"
    );
    Ok(())
}

fn trocar(nova: &Config, p: &Caminhos, novo: &Path) -> Result<Option<PathBuf>> {
    let anterior = if p.dados.exists() {
        let agora = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
        let anterior = p.dados.with_file_name(format!("janela.anterior-{agora}"));
        ensure!(!anterior.exists(), "tente de novo em um segundo");
        if p.config.exists() {
            fs::copy(&p.config, p.dados.join("config-anterior.toml"))?;
        }
        fs::rename(&p.dados, &anterior)?;
        Some(anterior)
    } else {
        None
    };
    let resultado = fs::rename(novo, &p.dados)
        .map_err(anyhow::Error::from)
        .and_then(|()| nova.salvar(p));
    if let Err(erro) = resultado {
        // Volta exatamente ao que era.
        if p.dados.exists() {
            fs::rename(&p.dados, novo)?;
        }
        if let Some(anterior) = &anterior {
            fs::rename(anterior, &p.dados)?;
        }
        bail!("não consegui trocar o Windows; o anterior continua no lugar: {erro:#}");
    }
    Ok(anterior)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::config::testes::{caminhos, cfg};

    const HOST: Host = Host {
        cpus: 8,
        ram_mb: 32768,
    };

    fn windows(raiz: &Path, marca: &str) -> (Config, Caminhos) {
        let p = caminhos(raiz);
        for pasta in [&p.runtime, &p.dados.join("tpm")] {
            fs::create_dir_all(pasta).unwrap();
        }
        let c = Config {
            cpus: 2,
            ram_mb: 4096,
            disco: p.dados.join("windows.qcow2"),
            tpm: true,
            usuario: marca.into(),
            ..cfg()
        };
        fs::write(p.dados.join("uefi-vars.fd"), marca).unwrap();
        fs::write(p.dados.join("tpm/tpm2-00.permall"), marca).unwrap();
        criar_disco(&c.disco, &[]);
        c.salvar(&p).unwrap();
        (c, p)
    }

    fn criar_disco(disco: &Path, extra: &[&str]) {
        let saida = Command::new("qemu-img")
            .args(["create", "-q", "-f", "qcow2"])
            .args(extra)
            .arg(disco)
            .arg("64M")
            .output()
            .unwrap();
        assert!(saida.status.success(), "{saida:?}");
    }

    #[test]
    fn exporta_e_importa_guardando_o_anterior() {
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (mut c, p) = windows(a.path(), "origem");
        c.args_extras = vec!["-perigo".into()];
        c.salvar(&p).unwrap();
        let arquivo = a.path().join("b.tar.zst");
        exportar(&c, &p, &arquivo).unwrap();
        assert_eq!(fs::metadata(&arquivo).unwrap().mode() & 0o777, 0o600);
        assert!(!a.path().join("b.tar.zst.parcial").exists());

        let (atual, q) = windows(b.path(), "atual");
        let (nova, anterior) = importar(&atual, &q, &HOST, &arquivo).unwrap();
        assert_eq!(
            (nova.usuario.as_str(), nova.args_extras.len()),
            ("origem", 0)
        );
        assert_eq!(Config::carregar(&q).unwrap(), nova);
        assert_eq!(
            fs::read_to_string(q.dados.join("uefi-vars.fd")).unwrap(),
            "origem"
        );
        assert_eq!(
            fs::read_to_string(q.dados.join("tpm/tpm2-00.permall")).unwrap(),
            "origem"
        );
        assert!(nova.disco.is_file());
        let anterior = anterior.unwrap();
        assert_eq!(
            fs::read_to_string(anterior.join("uefi-vars.fd")).unwrap(),
            "atual"
        );
        assert!(anterior.join("windows.qcow2").is_file());
        assert!(anterior.join("config-anterior.toml").is_file());
    }

    #[test]
    fn backup_ruim_nao_muda_nada() {
        let d = tempfile::tempdir().unwrap();
        let (c, p) = windows(&d.path().join("a"), "origem");
        let inteiro = d.path().join("inteiro");
        exportar(&c, &p, &inteiro).unwrap();
        let bytes = fs::read(&inteiro).unwrap();
        let cortado = d.path().join("cortado");
        fs::write(&cortado, &bytes[..bytes.len() * 2 / 3]).unwrap();
        let outro = d.path().join("outro");
        fs::write(&outro, "isto não é um backup").unwrap();

        // Um disco que aponta para um arquivo de fora.
        let (e, q) = windows(&d.path().join("b"), "mal");
        let fora = d.path().join("fora.qcow2");
        criar_disco(&fora, &[]);
        fs::remove_file(&e.disco).unwrap();
        criar_disco(&e.disco, &["-F", "qcow2", "-b", fora.to_str().unwrap()]);
        let dependente = d.path().join("dependente");
        exportar(&e, &q, &dependente).unwrap();

        // Um link no lugar de um arquivo.
        let (l, r) = windows(&d.path().join("c"), "link");
        std::os::unix::fs::symlink("/etc/passwd", r.dados.join("tpm/link")).unwrap();
        let com_link = d.path().join("link");
        exportar(&l, &r, &com_link).unwrap();

        for ruim in [&cortado, &outro, &dependente, &com_link] {
            assert!(importar(&c, &p, &HOST, ruim).is_err(), "{ruim:?}");
            assert_eq!(
                fs::read_to_string(p.dados.join("uefi-vars.fd")).unwrap(),
                "origem"
            );
            assert!(c.disco.is_file() && !p.dados.with_file_name("janela.importando").exists());
        }
    }

    #[test]
    fn durante_o_backup_a_vm_nao_liga() {
        let d = tempfile::tempdir().unwrap();
        let (c, p) = windows(d.path(), "x");
        let reserva = vm::reservar(&p).unwrap();
        assert!(vm::reservar(&p).is_err());
        assert!(exportar(&c, &p, &d.path().join("b")).is_err());
        let erro = vm::iniciar(&c, &p, &Default::default(), false).unwrap_err();
        assert!(erro.to_string().contains("em andamento"), "{erro}");
        drop(reserva);
        assert!(vm::reservar(&p).is_ok());
    }
}
