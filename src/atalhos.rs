use crate::config::{Caminhos, Config, home};
use crate::preparo::pasta_privada;
use crate::rdp::{self, Cliente};
use crate::{painel, vm};
use adw::gio::{self, prelude::AppInfoExt};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::thread::sleep;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Atalho {
    pub nome: String,
    pub programa: String,
    pub argumentos: String,
    /// Arquivo PNG na pasta de troca; vazio quando não há ícone.
    pub icone: String,
    #[serde(skip)]
    pub fixo: Option<Fixo>,
}

/// Item do próprio Windows, que o app oferece sem depender da lista do Menu Iniciar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fixo {
    pub modo: Modo,
    /// Ícone do tema do Ubuntu, até `windows/listar.ps1` trazer o do Windows.
    pub icone: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Modo {
    Direto,
    Admin,
    /// A janela Executar, que só abre certo por script.
    WinR,
}

/// Os primeiros da lista. Os nomes seguem os títulos das janelas, que o Dock usa para achar o atalho;
/// `windows/listar.ps1` usa os mesmos.
const FIXOS: [(&str, &str, &str, Modo, &str); 6] = [
    (
        "Configurações",
        "explorer.exe",
        "ms-settings:",
        Modo::Direto,
        "preferences-system",
    ),
    (
        "Explorador de Arquivos",
        "explorer.exe",
        "",
        Modo::Direto,
        "system-file-manager",
    ),
    (
        "Este Computador",
        "explorer.exe",
        "shell:MyComputerFolder",
        Modo::Direto,
        "computer",
    ),
    (
        "PowerShell",
        "powershell.exe",
        "",
        Modo::Admin,
        "utilities-terminal",
    ),
    (
        "Prompt de Comando",
        "cmd.exe",
        "",
        Modo::Admin,
        "utilities-terminal",
    ),
    ("Executar", "", "", Modo::WinR, "system-run"),
];

fn fixos() -> Vec<Atalho> {
    FIXOS
        .map(|(nome, programa, argumentos, modo, icone)| Atalho {
            nome: nome.into(),
            programa: programa.into(),
            argumentos: argumentos.into(),
            icone: String::new(),
            fixo: Some(Fixo { modo, icone }),
        })
        .into()
}

impl Atalho {
    pub fn icone_do_tema(&self) -> &'static str {
        self.fixo.map_or("application-x-executable", |f| f.icone)
    }
}

/// Nome seguro para arquivo, classe de janela e linha `Exec`.
pub fn id(nome: &str) -> String {
    let limpo: String = nome
        .to_lowercase()
        .chars()
        .map(|l| match l {
            'á' | 'à' | 'â' | 'ã' => 'a',
            'é' | 'ê' => 'e',
            'í' => 'i',
            'ó' | 'ô' | 'õ' => 'o',
            'ú' | 'ü' => 'u',
            'ç' => 'c',
            l if l.is_ascii_alphanumeric() => l,
            _ => '-',
        })
        .collect();
    let partes: Vec<_> = limpo.split('-').filter(|p| !p.is_empty()).collect();
    partes.join("-")
}

/// Os itens do Windows e os programas encontrados; vazia enquanto ninguém procurou os programas.
pub fn salvos(p: &Caminhos) -> Vec<Atalho> {
    let mut achados: Vec<Atalho> = fs::read_to_string(p.dados.join("atalhos.json"))
        .ok()
        .and_then(|texto| serde_json::from_str(&texto).ok())
        .unwrap_or_default();
    if achados.is_empty() {
        return achados;
    }
    let mut lista = fixos();
    achados.retain(|a| {
        // Os que `windows/listar.ps1` manda só pelo ícone, até com nomes de versões anteriores.
        let so_icone = a.programa == "explorer.exe" && a.argumentos.is_empty();
        !so_icone && !lista.iter().any(|f| id(&f.nome) == id(&a.nome))
    });
    lista.extend(achados);
    lista
}

/// Pede a lista ao Windows e devolve os programas; os ícones ficam em `troca`.
fn listar(c: &Config, troca: &Path) -> Result<Vec<Atalho>> {
    if troca.exists() {
        fs::remove_dir_all(troca)?;
    }
    pasta_privada(troca)?;
    let script = format!("\u{feff}{}", include_str!("../windows/listar.ps1"));
    fs::write(troca.join("listar.ps1"), script)?;
    // O Windows só enxerga a pasta de troca durante a listagem.
    let so_troca = Config {
        pastas: vec![troca.to_owned()],
        ..c.clone()
    };
    let argumentos =
        r"-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File \\tsclient\troca\listar.ps1";
    let comando = rdp::comando(
        Cliente::Freerdp,
        &so_troca,
        "powershell.exe",
        argumentos,
        None,
        "janela-atalhos",
    )?;
    let mut filho = rdp::abrir(Cliente::Freerdp, comando)?;
    let resultado = esperar_lista(&mut filho, troca);
    let _ = filho.kill();
    let _ = filho.wait();
    resultado
}

fn esperar_lista(filho: &mut std::process::Child, troca: &Path) -> Result<Vec<Atalho>> {
    let fim = Instant::now() + Duration::from_secs(120);
    loop {
        let terminou = filho.try_wait()?;
        if let Ok(texto) = fs::read_to_string(troca.join("lista.json")) {
            return serde_json::from_str(&texto).context("o Windows enviou uma lista inválida");
        }
        if let Ok(erro) = fs::read_to_string(troca.join("erro.txt")) {
            bail!("o Windows não conseguiu listar os programas: {erro}");
        }
        if let Some(status) = terminou {
            rdp::conferir(status)?;
            bail!("a conexão terminou antes de o Windows enviar a lista");
        }
        ensure!(
            Instant::now() < fim,
            "o Windows não enviou a lista de programas a tempo"
        );
        sleep(Duration::from_millis(300));
    }
}

pub struct Tipo {
    pub extensao: &'static str,
    pub nome: &'static str,
    abre: Abre,
    mimes: &'static [&'static str],
}

enum Abre {
    /// O atalho cujo programa termina assim.
    Com(&'static str),
    /// O próprio arquivo, com `windows executar`.
    Executando,
}

pub const TIPOS: [Tipo; 6] = [
    Tipo {
        extensao: "docx",
        nome: "Word (.docx e .doc)",
        abre: Abre::Com(r"\WINWORD.EXE"),
        mimes: &[
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            "application/msword",
        ],
    },
    Tipo {
        extensao: "xlsx",
        nome: "Excel (.xlsx e .xls)",
        abre: Abre::Com(r"\EXCEL.EXE"),
        mimes: &[
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            "application/vnd.ms-excel",
        ],
    },
    Tipo {
        extensao: "pptx",
        nome: "PowerPoint (.pptx e .ppt)",
        abre: Abre::Com(r"\POWERPNT.EXE"),
        mimes: &[
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            "application/vnd.ms-powerpoint",
        ],
    },
    Tipo {
        extensao: "exe",
        nome: "Programas (.exe)",
        abre: Abre::Executando,
        mimes: &[
            "application/x-msdownload",
            "application/vnd.microsoft.portable-executable",
            "application/x-ms-dos-executable",
            "application/x-dosexec",
        ],
    },
    Tipo {
        extensao: "msi",
        nome: "Instaladores (.msi, .msix e .appx)",
        abre: Abre::Executando,
        mimes: &[
            "application/x-msi",
            "application/msix",
            "application/msixbundle",
            "application/appx",
            "application/appxbundle",
            "application/appinstaller",
        ],
    },
    Tipo {
        extensao: "bat",
        nome: "Scripts e atalhos (.bat, .reg, .vbs e .lnk)",
        abre: Abre::Executando,
        mimes: &[
            "application/x-bat",
            "text/x-ms-regedit",
            "text/vbscript",
            "application/x-ms-shortcut",
        ],
    },
];

impl Tipo {
    fn abre_com(&self, a: &Atalho) -> bool {
        matches!(self.abre, Abre::Com(exe) if a.programa.to_uppercase().ends_with(exe))
    }
}

const EXECUTAR: &str = "br.janela.Executar.desktop";

/// Recebe os arquivos que rodam direto no Windows; não aparece no menu.
fn desktop_executar(exe: &Path) -> String {
    let mimes: Vec<_> = TIPOS
        .iter()
        .filter(|t| matches!(t.abre, Abre::Executando))
        .flat_map(|t| t.mimes)
        .copied()
        .collect();
    format!(
        "[Desktop Entry]\nType=Application\nName=Windows\nComment=Executa no Windows\n\
         Exec={} executar %f\nIcon={}\nStartupWMClass=janela-arquivo\nNoDisplay=true\n\
         StartupNotify=false\nTerminal=false\nMimeType={};\n",
        escapar_exec(exe),
        painel::ID,
        mimes.join(";")
    )
}

pub fn escapar_exec(executavel: &Path) -> String {
    let exe = executavel.display().to_string();
    format!("\"{}\"", exe.replace('\\', r"\\").replace('"', "\\\""))
}

fn desktop(a: &Atalho, executavel: &Path, icone: Option<&Path>) -> String {
    let id = id(&a.nome);
    let nome: String = a.nome.chars().filter(|l| !l.is_control()).collect();
    let exe = escapar_exec(executavel);
    let icone = icone.map_or_else(|| a.icone_do_tema().into(), |i| i.display().to_string());
    // Só ligam a janela ao ícone no Dock: no menu, seriam confundidos com os do Ubuntu.
    let oculto = if a.fixo.is_some() {
        "NoDisplay=true\n"
    } else {
        ""
    };
    let (arquivo, mimes) = match TIPOS.iter().find(|t| t.abre_com(a)) {
        Some(t) => (" %f", format!("MimeType={};\n", t.mimes.join(";"))),
        None => ("", String::new()),
    };
    format!(
        "[Desktop Entry]\nType=Application\nName={}\nComment=Programa do Windows\n\
         Exec={exe} abrir {id}{arquivo}\nIcon={icone}\nStartupWMClass=janela-{id}\n\
         StartupNotify=false\nTerminal=false\n{oculto}{mimes}X-Janela=true\n",
        nome.replace('\\', r"\\")
    )
}

/// Guarda a lista e os ícones que o Windows enviou.
fn guardar(p: &Caminhos, lista: Vec<Atalho>, troca: &Path) -> Result<()> {
    let icones = p.dados.join("icones");
    pasta_privada(&icones)?;
    let mut guardados: Vec<Atalho> = vec![];
    for a in lista {
        let id = id(&a.nome);
        if id.is_empty()
            || guardados.iter().any(|b| self::id(&b.nome) == id)
            || rdp::validar(&a.programa, &a.argumentos).is_err()
        {
            continue;
        }
        let png = Path::new(&a.icone)
            .file_name()
            .and_then(|n| fs::read(troca.join(n)).ok())
            .filter(|b| b.starts_with(b"\x89PNG"));
        if let Some(bytes) = png {
            fs::write(icones.join(format!("{id}.png")), bytes)?;
        }
        guardados.push(a);
    }
    ensure!(
        !guardados.is_empty(),
        "o Windows não informou nenhum programa"
    );
    fs::write(
        p.dados.join("atalhos.json"),
        serde_json::to_string_pretty(&guardados)?,
    )?;
    Ok(())
}

/// Deixa o menu igual à lista guardada e remove só os atalhos criados pelo próprio app.
fn sincronizar(c: &Config, p: &Caminhos, menu: &Path, executavel: &Path) -> Result<Vec<String>> {
    fs::create_dir_all(menu)?;
    let mut visiveis = salvos(p);
    visiveis.retain(|a| !c.ocultos.contains(&id(&a.nome)));
    for a in &visiveis {
        let id = id(&a.nome);
        let icone = p.dados.join(format!("icones/{id}.png"));
        let texto = desktop(a, executavel, icone.exists().then_some(&icone));
        fs::write(menu.join(format!("janela-{id}.desktop")), texto)?;
    }
    for entrada in fs::read_dir(menu)? {
        let caminho = entrada?.path();
        let nome = caminho
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let Some(id) = nome
            .strip_prefix("janela-")
            .and_then(|n| n.strip_suffix(".desktop"))
        else {
            continue;
        };
        let atual = visiveis.iter().any(|a| self::id(&a.nome) == id);
        if !atual && fs::read_to_string(&caminho)?.contains("\nX-Janela=true\n") {
            fs::remove_file(&caminho)?;
        }
    }
    Ok(visiveis.into_iter().map(|a| a.nome).collect())
}

/// Define ou desfaz o Office como programa padrão, conforme os Ajustes.
fn associar(c: &Config, p: &Caminhos) -> Result<()> {
    let salvos = salvos(p);
    for tipo in &TIPOS {
        let destino = match tipo.abre {
            Abre::Executando => Some(EXECUTAR.to_owned()),
            Abre::Com(_) => salvos
                .iter()
                .filter(|a| tipo.abre_com(a))
                .map(|a| id(&a.nome))
                .find(|id| !c.ocultos.contains(id))
                .map(|id| format!("janela-{id}.desktop")),
        }
        .filter(|_| c.tipos.iter().any(|t| t == tipo.extensao));
        for mime in tipo.mimes {
            let atual = gio::AppInfo::default_for_type(mime, false).and_then(|a| a.id());
            if let Some(destino) = &destino {
                let status = Command::new("xdg-mime")
                    .args(["default", destino, mime])
                    .status()
                    .context("não consegui executar o xdg-mime")?;
                ensure!(status.success(), "não consegui associar {}", tipo.nome);
            } else if atual.is_some_and(|a| a.starts_with("janela-") || a == EXECUTAR) {
                gio::AppInfo::reset_type_associations(mime);
            }
        }
    }
    Ok(())
}

/// Põe o app no menu quando ele não veio pelo pacote, que já traz esses arquivos.
fn registrar_app(home: &Path, menu: &Path, exe: &Path) -> Result<()> {
    let desktop = menu.join(format!("{}.desktop", painel::ID));
    let icone = painel::icone_local(home);
    let mut sobrando = vec![menu.join("br.janela.Ajustes.desktop")];
    if exe.starts_with("/usr") {
        sobrando.extend([desktop, icone]);
    } else {
        fs::create_dir_all(icone.parent().context("caminho inválido")?)?;
        fs::write(&icone, include_str!("../dados/br.janela.Janela.svg"))?;
        let modelo = include_str!("../dados/br.janela.Janela.desktop");
        fs::write(
            &desktop,
            modelo.replace("/usr/bin/windows", &escapar_exec(exe)),
        )?;
    }
    for arquivo in sobrando {
        if arquivo.exists() {
            fs::remove_file(arquivo)?;
        }
    }
    Ok(())
}

/// Reaplica os Ajustes aos atalhos, sem precisar do Windows.
pub fn aplicar(c: &Config, p: &Caminhos, home: &Path) -> Result<Vec<String>> {
    let menu = home.join(".local/share/applications");
    let exe = crate::config::programa()?;
    let nomes = sincronizar(c, p, &menu, &exe)?;
    registrar_app(home, &menu, &exe)?;
    fs::write(menu.join(EXECUTAR), desktop_executar(&exe))?;
    associar(c, p)?;
    // Só acelera o "Abrir com"; sem ele os atalhos continuam funcionando.
    let _ = Command::new("update-desktop-database").arg(&menu).status();
    Ok(nomes)
}

/// Liga o Windows, se preciso, e atualiza os atalhos.
pub fn procurar(c: &Config, p: &Caminhos) -> Result<Vec<String>> {
    let _uso = vm::Uso::iniciar(p)?;
    vm::garantir(c, p)?;
    atualizar(c, p, &home()?)
}

fn atualizar(c: &Config, p: &Caminhos, home: &Path) -> Result<Vec<String>> {
    let troca = p.dados.join("troca");
    let lista = listar(c, &troca)?;
    guardar(p, lista, &troca)?;
    aplicar(c, p, home)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::config::testes::{caminhos, cfg};

    fn atalho(nome: &str) -> Atalho {
        Atalho {
            nome: nome.into(),
            programa: r"C:\x\a.exe".into(),
            argumentos: String::new(),
            icone: "0.png".into(),
            fixo: None,
        }
    }

    #[test]
    fn itens_do_windows_vem_primeiro_e_fora_do_menu() {
        let d = tempfile::tempdir().unwrap();
        let p = caminhos(d.path());
        assert!(salvos(&p).is_empty());
        // O próprio script manda os fixos, para trazer os ícones.
        fs::create_dir_all(&p.dados).unwrap();
        let antigo = Atalho {
            programa: "explorer.exe".into(),
            argumentos: String::new(),
            ..atalho("PowerShell (Admin)")
        };
        let achados = [atalho("Word"), atalho("Este Computador"), antigo];
        fs::write(
            p.dados.join("atalhos.json"),
            serde_json::to_string(&achados).unwrap(),
        )
        .unwrap();
        let lista = salvos(&p);
        let nomes: Vec<_> = lista.iter().map(|a| a.nome.as_str()).collect();
        assert_eq!(
            nomes[..3],
            ["Configurações", "Explorador de Arquivos", "Este Computador"]
        );
        assert_eq!(nomes[FIXOS.len()..], ["Word"]);
        assert_eq!(lista[2].argumentos, "shell:MyComputerFolder");

        let script = include_str!("../windows/listar.ps1");
        for a in fixos() {
            assert!(script.contains(&format!("'{}' =", a.nome)), "{}", a.nome);
            assert!(desktop(&a, Path::new("/w"), None).contains("\nNoDisplay=true\n"));
        }
        assert!(!desktop(&atalho("Word"), Path::new("/w"), None).contains("NoDisplay"));
    }

    #[test]
    fn id_so_tem_caracteres_seguros() {
        assert_eq!(id("Bloco de Notas"), "bloco-de-notas");
        assert_eq!(id("Edição; rm -rf \"$HOME\"\n"), "edicao-rm-rf-home");
        assert_eq!(id("日本"), "");
    }

    #[test]
    fn nome_do_windows_nao_injeta_linhas() {
        let texto = desktop(&atalho("Word\nExec=mal"), Path::new("/bin/windows"), None);
        assert_eq!(texto.lines().filter(|l| l.starts_with("Exec=")).count(), 1);
    }

    #[test]
    fn publica_e_remove_so_os_seus() {
        let d = tempfile::tempdir().unwrap();
        let p = caminhos(d.path());
        let (troca, menu) = (d.path().join("troca"), d.path().join("menu"));
        fs::create_dir_all(&troca).unwrap();
        fs::write(troca.join("0.png"), b"\x89PNG...").unwrap();
        let exe = Path::new("/bin/windows");
        guardar(&p, vec![atalho("Word"), atalho("Velho")], &troca).unwrap();
        sincronizar(&cfg(), &p, &menu, exe).unwrap();
        assert!(menu.join("janela-velho.desktop").exists());
        fs::write(menu.join("janela-minha.desktop"), "[Desktop Entry]\n").unwrap();
        fs::write(menu.join("outro.desktop"), "X").unwrap();

        guardar(&p, vec![atalho("Word")], &troca).unwrap();
        sincronizar(&cfg(), &p, &menu, exe).unwrap();
        assert!(!menu.join("janela-velho.desktop").exists());
        assert!(menu.join("janela-minha.desktop").exists() && menu.join("outro.desktop").exists());
        let word = fs::read_to_string(menu.join("janela-word.desktop")).unwrap();
        assert!(word.contains("Exec=\"/bin/windows\" abrir word\n"));
        assert!(word.contains("StartupWMClass=janela-word\n") && word.contains("icones/word.png"));

        assert!(guardar(&p, vec![], &troca).is_err());
        assert_eq!(salvos(&p)[FIXOS.len()..], [atalho("Word")]);

        let oculto = Config {
            ocultos: vec!["word".into()],
            ..cfg()
        };
        assert_eq!(
            sincronizar(&oculto, &p, &menu, exe).unwrap().len(),
            FIXOS.len()
        );
        assert!(!menu.join("janela-word.desktop").exists());
    }

    #[test]
    fn word_recebe_arquivos() {
        let word = Atalho {
            programa: r"C:\x\WINWORD.EXE".into(),
            ..atalho("Word")
        };
        let texto = desktop(&word, Path::new("/bin/windows"), None);
        assert!(texto.contains(" abrir word %f\n") && texto.contains("wordprocessingml.document;"));
        assert!(!desktop(&atalho("Paint"), Path::new("/b"), None).contains("MimeType"));
    }

    #[test]
    fn app_vai_para_o_menu_so_fora_do_pacote() {
        let d = tempfile::tempdir().unwrap();
        let menu = d.path().join("menu");
        fs::create_dir_all(&menu).unwrap();
        let antigo = menu.join("br.janela.Ajustes.desktop");
        fs::write(&antigo, "x").unwrap();
        let app = menu.join("br.janela.Janela.desktop");

        registrar_app(d.path(), &menu, Path::new("/home/u/bin/windows")).unwrap();
        assert!(!antigo.exists() && painel::icone_local(d.path()).exists());
        assert!(
            fs::read_to_string(&app)
                .unwrap()
                .contains("Exec=\"/home/u/bin/windows\"\n")
        );

        registrar_app(d.path(), &menu, Path::new("/usr/bin/windows")).unwrap();
        assert!(!app.exists() && !painel::icone_local(d.path()).exists());
    }

    #[test]
    fn executaveis_vao_para_o_windows() {
        let texto = desktop_executar(Path::new("/bin/windows"));
        assert!(texto.contains("Exec=\"/bin/windows\" executar %f\n"));
        assert!(
            texto.contains("application/x-msdownload;") && texto.contains("application/x-msi;")
        );
        assert!(!texto.contains("wordprocessingml"));
    }
}
