use anyhow::{Context, Result, bail, ensure};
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

/// Cores do app, não do Windows.
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tema {
    #[default]
    Preto,
    Branco,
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
    /// Portas extras do Windows abertas só neste computador, como "8080:80".
    #[serde(default)]
    pub portas: Vec<String>,
    /// Minutos sem uso até desligar a VM; 0 nunca desliga.
    #[serde(default)]
    pub ocioso_min: u32,
    /// Placa VirtIO, que muda de resolução com o driver instalado no Windows.
    #[serde(default)]
    pub video_virtio: bool,
    /// ISO `virtio-win`, conectada junto com a área de trabalho.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drivers: Option<PathBuf>,
    #[serde(default)]
    pub tema: Tema,
    #[serde(default = "cem")]
    pub escala: u32,
    #[serde(default = "sim")]
    pub area_transferencia: bool,
    #[serde(default = "sim")]
    pub som: bool,
    #[serde(default)]
    pub microfone: bool,
    #[serde(default)]
    pub impressoras: bool,
    /// Tipos de `atalhos::TIPOS` que abrem no Windows com dois cliques.
    #[serde(default = "tipos_padrao")]
    pub tipos: Vec<String>,
    /// Atalhos que não aparecem no menu.
    #[serde(default)]
    pub ocultos: Vec<String>,
}

pub const ESCALAS: [u32; 3] = [100, 140, 180];

fn cem() -> u32 {
    100
}
fn sim() -> bool {
    true
}
fn tipos_padrao() -> Vec<String> {
    ["docx", "xlsx", "exe", "msi", "bat"]
        .map(String::from)
        .to_vec()
}

/// "8080:80" → porta deste computador e porta do Windows.
pub fn ler_porta(texto: &str) -> Result<(u16, u16)> {
    let partes = texto
        .split_once(':')
        .and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)));
    match partes {
        Some((local, windows)) if local >= 1024 && windows > 0 => Ok((local, windows)),
        _ => bail!("porta inválida: {texto}. Use, por exemplo, 8080:80"),
    }
}

/// Nome da pasta dentro do Windows.
pub fn nome_pasta(pasta: &Path) -> Result<&str> {
    let caminho = pasta.to_str().context("pasta com nome inválido")?;
    ensure!(
        !caminho.contains([',', '\'', '"']),
        "a pasta {caminho} tem vírgula ou aspas no nome, e o FreeRDP não aceita"
    );
    pasta
        .file_name()
        .and_then(|n| n.to_str())
        .context("pasta sem nome")
}

#[derive(Clone, Copy)]
pub struct Host {
    pub cpus: u32,
    pub ram_mb: u32,
}

impl Host {
    /// O Ubuntu fica com pelo menos 4 GB.
    pub fn ram_max(&self) -> u32 {
        self.ram_mb.saturating_sub(4096)
    }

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

#[derive(Clone)]
pub struct Caminhos {
    pub config: PathBuf,
    pub dados: PathBuf,
    pub runtime: PathBuf,
}

pub fn home() -> Result<PathBuf> {
    env::home_dir().context("não encontrei sua pasta pessoal")
}

/// Caminho deste programa. Depois de uma atualização, o Linux acrescenta " (deleted)" ao do que ficou aberto.
pub fn programa() -> Result<PathBuf> {
    Ok(sem_apagado(env::current_exe()?))
}

fn sem_apagado(exe: PathBuf) -> PathBuf {
    match exe.to_str().and_then(|e| e.strip_suffix(" (deleted)")) {
        Some(caminho) => caminho.into(),
        None => exe,
    }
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
            portas: vec![],
            ocioso_min: 0,
            video_virtio: false,
            drivers: None,
            tema: Tema::Preto,
            escala: 100,
            area_transferencia: true,
            som: true,
            microfone: false,
            impressoras: false,
            tipos: tipos_padrao(),
            ocultos: vec![],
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
        let ram_max = host.ram_max();
        ensure!(
            (4096..=ram_max).contains(&self.ram_mb),
            "ram_mb deve ficar entre 4096 e {ram_max}"
        );
        ensure!(self.disco_gb >= 64, "disco_gb deve ser no mínimo 64");
        ensure!(
            self.disco.is_absolute(),
            "disco deve ser um caminho absoluto"
        );
        ensure!(
            self.drivers.as_ref().is_none_or(|d| d.is_absolute()),
            "drivers deve ser um caminho absoluto"
        );
        ensure!(self.rdp_porta >= 1024, "rdp_porta deve ser no mínimo 1024");
        ensure!(
            ESCALAS.contains(&self.escala),
            "escala deve ser 100, 140 ou 180"
        );
        let mut locais = vec![self.rdp_porta];
        for porta in &self.portas {
            let (local, _) = ler_porta(porta)?;
            ensure!(!locais.contains(&local), "a porta {local} está repetida");
            locais.push(local);
        }
        let mut nomes = vec![];
        for pasta in &self.pastas {
            let nome = nome_pasta(pasta)?.to_lowercase();
            ensure!(
                !nomes.contains(&nome),
                "já existe uma pasta compartilhada chamada {nome}"
            );
            nomes.push(nome);
        }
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
    fn programa_atualizado_continua_achando_o_caminho() {
        for exe in ["/usr/bin/windows", "/usr/bin/windows (deleted)"] {
            assert_eq!(sem_apagado(exe.into()), Path::new("/usr/bin/windows"));
        }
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

    #[test]
    fn config_antiga_ganha_os_padroes_novos() {
        let texto = toml::to_string(&cfg()).unwrap();
        let antiga = texto.split("portas = ").next().unwrap();
        assert_eq!(toml::from_str::<Config>(antiga).unwrap(), cfg());
    }

    #[test]
    fn recusa_portas_e_pastas_ruins() {
        let h = Host {
            cpus: 12,
            ram_mb: 46080,
        };
        let portas = |p: &[&str]| Config {
            portas: p.iter().map(|p| p.to_string()).collect(),
            ..cfg()
        };
        assert!(portas(&["8080:80"]).validar(&h).is_ok());
        for ruim in [
            &["80:80"][..],
            &["x"],
            &["33890:80"],
            &["8080:80", "8080:81"],
            &["8080:80,x"],
        ] {
            assert!(portas(ruim).validar(&h).is_err(), "{ruim:?}");
        }
        for ruim in [["/a/X", "/b/x"], ["/a/x,y", "/b/z"]] {
            assert!(
                Config {
                    pastas: ruim.map(PathBuf::from).to_vec(),
                    ..cfg()
                }
                .validar(&h)
                .is_err()
            );
        }
    }
}
