use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::{env, fs};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rede {
    Nat,
    /// Sem internet; o RDP continua funcionando.
    Isolada,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub cpus: u32,
    pub ram_mb: u32,
    pub disco_gb: u32,
    pub disco: PathBuf,
    pub rdp_porta: u16,
    pub rede: Rede,
    pub tpm: bool,
    pub secure_boot: bool,
    pub pastas: Vec<PathBuf>,
    pub usuario: String,
    pub args_extras: Vec<String>,
}

pub struct Host {
    pub cpus: u32,
    pub ram_mb: u32,
}

impl Host {
    pub fn detectar() -> Result<Self> {
        let meminfo = fs::read_to_string("/proc/meminfo")?;
        let kb: u64 = meminfo
            .lines()
            .find_map(|l| l.strip_prefix("MemTotal:"))
            .and_then(|l| l.split_whitespace().next())
            .context("MemTotal ausente em /proc/meminfo")?
            .parse()?;
        Ok(Self {
            cpus: std::thread::available_parallelism()?.get() as u32,
            ram_mb: (kb / 1024) as u32,
        })
    }
}

pub struct Caminhos {
    pub config: PathBuf,
    pub dados: PathBuf,
    pub runtime: PathBuf,
}

pub fn home() -> Result<PathBuf> {
    env::home_dir().context("não encontrei sua pasta pessoal")
}

impl Caminhos {
    pub fn do_ambiente() -> Result<Self> {
        let home = home()?;
        let runtime = env::var_os("XDG_RUNTIME_DIR").context("XDG_RUNTIME_DIR não definido")?;
        Ok(Self {
            config: home.join(".config/janela/config.toml"),
            dados: home.join(".local/share/janela"),
            runtime: PathBuf::from(runtime).join("janela"),
        })
    }
}

impl Config {
    pub fn padrao(caminhos: &Caminhos, home: &Path) -> Self {
        Self {
            cpus: 6,
            ram_mb: 8192,
            disco_gb: 80,
            disco: caminhos.dados.join("windows.qcow2"),
            rdp_porta: 33890,
            rede: Rede::Nat,
            tpm: true,
            secure_boot: true,
            pastas: vec![home.join("Documentos"), home.join("Downloads")],
            usuario: String::new(),
            args_extras: vec![],
        }
    }

    pub fn carregar(caminhos: &Caminhos) -> Result<Self> {
        match fs::read_to_string(&caminhos.config) {
            Ok(texto) => toml::from_str(&texto)
                .with_context(|| format!("configuração inválida em {}", caminhos.config.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Ok(Self::padrao(caminhos, &home()?))
            }
            Err(e) => Err(e).context("não consegui ler a configuração"),
        }
    }

    pub fn salvar(&self, caminhos: &Caminhos) -> Result<()> {
        let pasta = caminhos
            .config
            .parent()
            .context("caminho de config inválido")?;
        fs::create_dir_all(pasta)?;
        let temporario = caminhos.config.with_extension("toml.tmp");
        fs::write(&temporario, toml::to_string_pretty(self)?)?;
        fs::rename(temporario, &caminhos.config)?;
        Ok(())
    }

    pub fn validar(&self, host: &Host) -> Result<()> {
        ensure!(
            (2..=host.cpus).contains(&self.cpus),
            "cpus deve ficar entre 2 e {}",
            host.cpus
        );
        let ram_max = host.ram_mb.saturating_sub(4096);
        ensure!(
            (4096..=ram_max).contains(&self.ram_mb),
            "ram_mb deve ficar entre 4096 e {ram_max}"
        );
        ensure!(self.disco_gb >= 64, "disco_gb deve ser no mínimo 64");
        ensure!(
            self.disco.is_absolute(),
            "disco deve ser um caminho absoluto"
        );
        ensure!(self.rdp_porta >= 1024, "rdp_porta deve ser no mínimo 1024");
        Ok(())
    }
}

#[cfg(test)]
pub mod testes {
    use super::*;

    pub fn caminhos(raiz: &Path) -> Caminhos {
        Caminhos {
            config: raiz.join("config/config.toml"),
            dados: raiz.join("dados"),
            runtime: raiz.join("run"),
        }
    }

    pub fn cfg() -> Config {
        Config::padrao(&caminhos(Path::new("/t")), Path::new("/home/u"))
    }

    #[test]
    fn padrao_bate_com_o_desenho() {
        let c = cfg();
        assert_eq!(
            (c.cpus, c.ram_mb, c.disco_gb, c.rdp_porta),
            (6, 8192, 80, 33890)
        );
        assert!(c.tpm && c.secure_boot);
    }

    #[test]
    fn salva_e_carrega_igual() {
        let d = tempfile::tempdir().unwrap();
        let p = caminhos(d.path());
        let original = Config {
            usuario: "José".into(),
            rede: Rede::Isolada,
            ..cfg()
        };
        original.salvar(&p).unwrap();
        assert_eq!(Config::carregar(&p).unwrap(), original);
    }

    #[test]
    fn recusa_valores_ruins() {
        let h = Host {
            cpus: 12,
            ram_mb: 46080,
        };
        cfg().validar(&h).unwrap();
        for (cpus, ram_mb, disco_gb) in [
            (0, 8192, 80),
            (13, 8192, 80),
            (6, 2048, 80),
            (6, 46080, 80),
            (6, 8192, 63),
        ] {
            assert!(
                Config {
                    cpus,
                    ram_mb,
                    disco_gb,
                    ..cfg()
                }
                .validar(&h)
                .is_err()
            );
        }
    }
}
