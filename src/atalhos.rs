use crate::config::{Caminhos, Config};
use crate::preparo::pasta_privada;
use crate::rdp::{self, Cliente};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Atalho {
    pub nome: String,
    pub programa: String,
    pub argumentos: String,
    /// Arquivo PNG na pasta de troca; vazio quando não há ícone.
    pub icone: String,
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

pub fn procurar(p: &Caminhos, procurado: &str) -> Option<Atalho> {
    let texto = fs::read_to_string(p.dados.join("atalhos.json")).ok()?;
    let lista: Vec<Atalho> = serde_json::from_str(&texto).ok()?;
    lista.into_iter().find(|a| id(&a.nome) == procurado)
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

fn desktop(a: &Atalho, executavel: &Path, icone: Option<&Path>) -> String {
    let id = id(&a.nome);
    let nome: String = a.nome.chars().filter(|l| !l.is_control()).collect();
    let exe = executavel
        .display()
        .to_string()
        .replace('\\', r"\\")
        .replace('"', "\\\"");
    let icone = icone.map_or("application-x-executable".into(), |i| {
        i.display().to_string()
    });
    format!(
        "[Desktop Entry]\nType=Application\nName={}\nComment=Programa do Windows\n\
         Exec=\"{exe}\" abrir {id}\nIcon={icone}\nStartupWMClass=janela-{id}\n\
         StartupNotify=false\nTerminal=false\nX-Janela=true\n",
        nome.replace('\\', r"\\")
    )
}

/// Grava os atalhos novos e remove só os antigos criados pelo próprio janela.
fn publicar(
    p: &Caminhos,
    lista: Vec<Atalho>,
    troca: &Path,
    menu: &Path,
    executavel: &Path,
) -> Result<Vec<String>> {
    let icones = p.dados.join("icones");
    pasta_privada(&icones)?;
    fs::create_dir_all(menu)?;
    let mut publicados: Vec<Atalho> = vec![];
    for a in lista {
        let id = id(&a.nome);
        if id.is_empty()
            || publicados.iter().any(|b| self::id(&b.nome) == id)
            || rdp::validar(&a.programa, &a.argumentos).is_err()
        {
            continue;
        }
        let png = Path::new(&a.icone)
            .file_name()
            .and_then(|n| fs::read(troca.join(n)).ok())
            .filter(|b| b.starts_with(b"\x89PNG"));
        let icone: Option<PathBuf> = match png {
            Some(bytes) => {
                let destino = icones.join(format!("{id}.png"));
                fs::write(&destino, bytes)?;
                Some(destino)
            }
            None => None,
        };
        let texto = desktop(&a, executavel, icone.as_deref());
        fs::write(menu.join(format!("janela-{id}.desktop")), texto)?;
        publicados.push(a);
    }
    ensure!(
        !publicados.is_empty(),
        "o Windows não informou nenhum programa"
    );
    fs::write(
        p.dados.join("atalhos.json"),
        serde_json::to_string_pretty(&publicados)?,
    )?;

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
        let atual = publicados.iter().any(|a| self::id(&a.nome) == id);
        if !atual && fs::read_to_string(&caminho)?.contains("\nX-Janela=true\n") {
            fs::remove_file(&caminho)?;
        }
    }
    Ok(publicados.into_iter().map(|a| a.nome).collect())
}

pub fn atualizar(c: &Config, p: &Caminhos, home: &Path) -> Result<Vec<String>> {
    let troca = p.dados.join("troca");
    let lista = listar(c, &troca)?;
    let menu = home.join(".local/share/applications");
    publicar(p, lista, &troca, &menu, &std::env::current_exe()?)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::config::testes::caminhos;

    fn atalho(nome: &str) -> Atalho {
        Atalho {
            nome: nome.into(),
            programa: r"C:\x\a.exe".into(),
            argumentos: String::new(),
            icone: "0.png".into(),
        }
    }

    #[test]
    fn id_so_tem_caracteres_seguros() {
        assert_eq!(id("Bloco de Notas"), "bloco-de-notas");
        assert_eq!(id("Edição; rm -rf \"$HOME\"\n"), "edicao-rm-rf-home");
        assert_eq!(id("日本"), "");
    }

    #[test]
    fn nome_do_windows_nao_injeta_linhas() {
        let texto = desktop(&atalho("Word\nExec=mal"), Path::new("/bin/janela"), None);
        assert_eq!(texto.lines().filter(|l| l.starts_with("Exec=")).count(), 1);
    }

    #[test]
    fn publica_e_remove_so_os_seus() {
        let d = tempfile::tempdir().unwrap();
        let p = caminhos(d.path());
        let (troca, menu) = (d.path().join("troca"), d.path().join("menu"));
        fs::create_dir_all(&troca).unwrap();
        fs::write(troca.join("0.png"), b"\x89PNG...").unwrap();
        let exe = Path::new("/bin/janela");
        publicar(
            &p,
            vec![atalho("Word"), atalho("Velho")],
            &troca,
            &menu,
            exe,
        )
        .unwrap();
        fs::write(menu.join("janela-minha.desktop"), "[Desktop Entry]\n").unwrap();
        fs::write(menu.join("outro.desktop"), "X").unwrap();

        publicar(&p, vec![atalho("Word")], &troca, &menu, exe).unwrap();
        assert!(!menu.join("janela-velho.desktop").exists());
        assert!(menu.join("janela-minha.desktop").exists() && menu.join("outro.desktop").exists());
        let word = fs::read_to_string(menu.join("janela-word.desktop")).unwrap();
        assert!(word.contains("Exec=\"/bin/janela\" abrir word\n"));
        assert!(word.contains("StartupWMClass=janela-word\n") && word.contains("icones/word.png"));
        assert_eq!(procurar(&p, "word"), Some(atalho("Word")));

        assert!(publicar(&p, vec![], &troca, &menu, exe).is_err());
        assert!(menu.join("janela-word.desktop").exists());
    }
}
