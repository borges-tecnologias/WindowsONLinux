use crate::config::{Caminhos, Config, ESCALAS, Host, Rede, home, ler_porta};
use crate::disco::{self, Acao};
use crate::{atalhos, atualizacao, rdp, vm};
use adw::prelude::*;
use adw::{gio, glib, gtk};
use anyhow::{Context, Result, anyhow};
use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

pub const TITULO: &str = "Ajustes do Windows";

/// Botões sempre lado a lado: sem isso, um texto longo faz a janela alternar os formatos sem parar.
pub fn dialogo(titulo: Option<&str>, texto: Option<&str>) -> adw::AlertDialog {
    let dialogo = adw::AlertDialog::new(titulo, texto);
    dialogo.set_prefer_wide_layout(true);
    dialogo
}

/// Executa `trabalho` fora da interface e entrega o resultado a `depois`, já de volta nela.
pub fn segundo_plano<R: Send + 'static>(
    trabalho: impl FnOnce() -> Result<R> + Send + 'static,
    depois: impl FnOnce(Result<R>) + 'static,
) {
    glib::spawn_future_local(async move {
        let resultado = gio::spawn_blocking(trabalho).await;
        depois(resultado.unwrap_or_else(|_| Err(anyhow!("a operação parou por um erro interno"))));
    });
}

struct Tela {
    config: RefCell<Config>,
    caminhos: Caminhos,
    host: Host,
    janela: adw::ApplicationWindow,
    avisos: adw::ToastOverlay,
    ocupada: Cell<bool>,
}

type T = Rc<Tela>;

impl Tela {
    fn avisar(&self, texto: &str) {
        let aviso = adw::Toast::new(&glib::markup_escape_text(texto));
        aviso.set_timeout(5);
        self.avisos.add_toast(aviso);
    }

    /// Salva na hora; se o valor for inválido, avisa e mantém o anterior.
    fn mudar(&self, mudanca: impl FnOnce(&mut Config)) -> bool {
        // Lê do disco porque a janela principal também grava, como na troca de tema.
        let nova = Config::carregar(&self.caminhos).and_then(|mut nova| {
            mudanca(&mut nova);
            nova.validar(&self.host)?;
            nova.salvar(&self.caminhos)?;
            Ok(nova)
        });
        match nova {
            Ok(nova) => {
                self.config.replace(nova);
                true
            }
            Err(erro) => {
                self.avisar(&format!("{erro:#}"));
                false
            }
        }
    }

    fn aplicar_atalhos(&self) {
        let resultado =
            home().and_then(|h| atalhos::aplicar(&self.config.borrow(), &self.caminhos, &h));
        if let Err(erro) = resultado {
            self.avisar(&format!("{erro:#}"));
        }
    }

    /// Executa fora da interface; ao terminar mostra o resultado e chama `depois`.
    fn tarefa<R: Send + 'static>(
        self: &Rc<Self>,
        texto: &str,
        trabalho: impl FnOnce(Config, Caminhos) -> Result<R> + Send + 'static,
        depois: impl FnOnce(&T, R) + 'static,
    ) {
        self.avisar(texto);
        self.ocupada.set(true);
        self.avisos.set_sensitive(false);
        let (config, caminhos) = (self.config.borrow().clone(), self.caminhos.clone());
        let tela = self.clone();
        segundo_plano(
            move || trabalho(config, caminhos),
            move |resultado| {
                tela.ocupada.set(false);
                tela.avisos.set_sensitive(true);
                match resultado {
                    Ok(valor) => depois(&tela, valor),
                    Err(erro) => tela.avisar(&format!("{erro:#}")),
                }
            },
        );
    }

    fn confirmar(
        self: &Rc<Self>,
        titulo: &str,
        texto: &str,
        botao: &str,
        sim: impl Fn(&T) + 'static,
    ) {
        let dialogo = dialogo(Some(titulo), Some(texto));
        dialogo.add_responses(&[("nao", "Cancelar"), ("sim", botao)]);
        dialogo.set_response_appearance("sim", adw::ResponseAppearance::Destructive);
        dialogo.set_default_response(Some("nao"));
        dialogo.set_close_response("nao");
        let tela = self.clone();
        dialogo.connect_response(Some("sim"), move |_, _| sim(&tela));
        dialogo.present(Some(&self.janela));
    }

    fn escolher_pasta(self: &Rc<Self>, escolhida: impl FnOnce(&T, PathBuf) + 'static) {
        let tela = self.clone();
        gtk::FileDialog::builder()
            .title("Escolher pasta")
            .build()
            .select_folder(
                Some(&self.janela),
                gio::Cancellable::NONE,
                move |resposta| {
                    // Cancelar também chega aqui como erro.
                    if let Some(pasta) = resposta.ok().and_then(|p| p.path()) {
                        escolhida(&tela, pasta);
                    }
                },
            );
    }
}

fn grupo(titulo: &str, descricao: &str) -> adw::PreferencesGroup {
    adw::PreferencesGroup::builder()
        .title(titulo)
        .description(descricao)
        .build()
}

fn chave(
    titulo: &str,
    detalhe: &str,
    valor: bool,
    ao_mudar: impl Fn(bool) + 'static,
) -> adw::SwitchRow {
    let linha = adw::SwitchRow::builder()
        .title(titulo)
        .subtitle(detalhe)
        .active(valor)
        .build();
    linha.connect_active_notify(move |l| ao_mudar(l.is_active()));
    linha
}

fn numero(
    titulo: &str,
    detalhe: &str,
    (minimo, maximo, passo): (u32, u32, u32),
    valor: u32,
    ao_mudar: impl Fn(u32) + 'static,
) -> adw::SpinRow {
    let linha = adw::SpinRow::with_range(
        f64::from(minimo),
        f64::from(maximo.max(minimo)),
        f64::from(passo),
    );
    linha.set_title(titulo);
    linha.set_subtitle(detalhe);
    linha.set_value(f64::from(valor));
    linha.connect_value_notify(move |l| ao_mudar(l.value() as u32));
    linha
}

fn lista(
    titulo: &str,
    detalhe: &str,
    opcoes: &[&str],
    atual: usize,
    ao_mudar: impl Fn(usize) + 'static,
) -> adw::ComboRow {
    let linha = adw::ComboRow::builder()
        .title(titulo)
        .subtitle(detalhe)
        .model(&gtk::StringList::new(opcoes))
        .selected(atual as u32)
        .build();
    linha.connect_selected_notify(move |l| ao_mudar(l.selected() as usize));
    linha
}

fn texto(titulo: &str, valor: &str, ao_aplicar: impl Fn(&str) + 'static) -> adw::EntryRow {
    let linha = adw::EntryRow::builder()
        .title(titulo)
        .text(valor)
        .show_apply_button(true)
        .build();
    linha.connect_apply(move |l| ao_aplicar(&l.text()));
    linha
}

fn botao(linha: &adw::ActionRow, rotulo: &str, ao_clicar: impl Fn() + 'static) -> gtk::Button {
    let botao = gtk::Button::builder()
        .label(rotulo)
        .valign(gtk::Align::Center)
        .build();
    botao.connect_clicked(move |_| ao_clicar());
    linha.add_suffix(&botao);
    botao
}

fn linha(titulo: &str, detalhe: &str) -> adw::ActionRow {
    adw::ActionRow::builder()
        .title(titulo)
        .subtitle(detalhe)
        .use_markup(false)
        .build()
}

macro_rules! com {
    ($t:ident, || $corpo:expr) => {{ let $t = $t.clone(); move || $corpo }};
    ($t:ident, |$($a:pat_param),*| $corpo:expr) => {{ let $t = $t.clone(); move |$($a),*| $corpo }};
}

fn itens(texto: &str) -> Vec<String> {
    texto.split_whitespace().map(str::to_owned).collect()
}

// Cópia da ISO oficial: o site do Fedora mostra uma verificação contra robôs e pode bloquear o download.
const ISO_DRIVERS: &str = "https://www.israelborges.com.br/downloads/iso/virtio-win.iso";

fn descrever_iso(iso: Option<&Path>) -> String {
    match iso {
        None => "Nenhuma".into(),
        Some(iso) if iso.is_file() => iso.display().to_string(),
        Some(iso) => format!("Não encontrei {}", iso.display()),
    }
}

fn pagina_sistema(t: &T) -> adw::PreferencesPage {
    let pagina = adw::PreferencesPage::new();
    let c = t.config.borrow().clone();

    let g = grupo("Windows", "");
    let estado = linha("Estado", "");
    let mostrar = {
        let (estado, p) = (estado.clone(), t.caminhos.clone());
        move || {
            let ligada = vm::estado(&p) == vm::Estado::Ligada;
            estado.set_subtitle(if ligada { "Ligado" } else { "Desligado" });
        }
    };
    mostrar();
    glib::timeout_add_seconds_local(3, move || {
        mostrar();
        glib::ControlFlow::Continue
    });
    botao(
        &estado,
        "Ligar",
        com!(t, || t.tarefa(
            "Ligando o Windows...",
            |c, p| {
                vm::iniciar(&c, &p, &Default::default(), false)?;
                vm::esperar_rdp(c.rdp_porta, Duration::from_secs(180))
            },
            |t, ()| t.avisar("Windows pronto")
        )),
    );
    botao(
        &estado,
        "Desligar",
        com!(t, || {
            t.confirmar(
                "Desligar o Windows?",
                "Se algum programa perguntar, salve seu documento. O que ficou aberto no Modo Live será fechado sem salvar.",
                "Desligar",
                |t| {
                    t.tarefa(
                        "Desligando o Windows...",
                        |c, p| crate::desligar(&c, &p, true),
                        |t, ()| t.avisar("Windows desligado"),
                    )
                },
            )
        }),
    );
    g.add(&estado);
    let inicio = home()
        .map(|h| h.join(".config/autostart/janela.desktop"))
        .unwrap_or_default();
    g.add(&chave(
        "Ligar com o Ubuntu",
        "Os programas abrem mais rápido, mas a memória fica reservada",
        inicio.exists(),
        com!(t, |ligado| {
            if let Err(erro) = ligar_com_ubuntu(&inicio, ligado) {
                t.avisar(&format!("{erro:#}"));
            }
        }),
    ));
    g.add(&numero(
        "Desligar quando ocioso",
        "Minutos depois de fechar o último programa; 0 nunca desliga",
        (0, 240, 5),
        c.ocioso_min,
        com!(t, |v| {
            t.mudar(|c| c.ocioso_min = v);
        }),
    ));
    pagina.add(&g);

    let g = grupo("Atualização", "");
    let versao = linha(&format!("Versão {}", atualizacao::INSTALADA), "");
    let atualizar = gtk::Button::builder()
        .label("Atualizar")
        .valign(gtk::Align::Center)
        .css_classes(["suggested-action"])
        .action_name("app.atualizar")
        .visible(false)
        .build();
    let verificar = {
        let (versao, atualizar) = (versao.clone(), atualizar.clone());
        move || {
            versao.set_subtitle("Consultando o GitHub…");
            let (versao, atualizar) = (versao.clone(), atualizar.clone());
            segundo_plano(atualizacao::consultar, move |resposta| match resposta {
                Ok(publicada) => {
                    versao.set_subtitle(&publicada.descrever(atualizacao::INSTALADA));
                    atualizar.set_visible(publicada.atualiza(atualizacao::INSTALADA));
                }
                Err(erro) => versao.set_subtitle(&format!("{erro:#}")),
            });
        }
    };
    verificar();
    botao(&versao, "Verificar atualizações", verificar);
    versao.add_suffix(&atualizar);
    g.add(&versao);
    pagina.add(&g);

    let g = grupo("Recursos", "Valem na próxima vez que o Windows ligar.");
    g.add(&numero(
        "CPUs",
        &format!("Seu computador tem {}", t.host.cpus),
        (2, t.host.cpus, 1),
        c.cpus,
        com!(t, |v| {
            t.mudar(|c| c.cpus = v);
        }),
    ));
    g.add(&numero(
        "Memória (MB)",
        &format!("Até {}, para sobrar memória ao Ubuntu", t.host.ram_max()),
        (4096, t.host.ram_max(), 1024),
        c.ram_mb,
        com!(t, |v| {
            t.mudar(|c| c.ram_mb = v);
        }),
    ));
    g.add(&linha("GPU", "Virtual. A RTX dedicada exige ativar o vídeo integrado na BIOS e ainda não está disponível."));
    pagina.add(&g);

    let g = grupo(
        "Vídeo",
        "Para mudar a resolução, escolha a ISO virtio-win, desligue o Windows e use Mostrar a área de trabalho. \
         Lá dentro, abra a unidade virtio-win, execute virtio-win-guest-tools e reinicie.",
    );
    let placa = chave(
        "Resolução ajustável (VirtIO)",
        "Vale na próxima vez que o Windows ligar. Se a tela ficar preta, desligue esta opção",
        c.video_virtio,
        com!(t, |v| {
            t.mudar(|c| c.video_virtio = v);
        }),
    );
    let drivers = linha("ISO dos drivers", &descrever_iso(c.drivers.as_deref()));
    botao(
        &drivers,
        "Baixar",
        com!(t, || gtk::UriLauncher::new(ISO_DRIVERS).launch(
            Some(&t.janela),
            gio::Cancellable::NONE,
            |_| {}
        )),
    );
    let ejetar = gtk::Button::builder()
        .label("Ejetar")
        .valign(gtk::Align::Center)
        .visible(c.drivers.is_some())
        .build();
    let (mostrar_iso, ligar, pode_ejetar) = (drivers.clone(), placa.clone(), ejetar.clone());
    botao(
        &drivers,
        "Escolher…",
        com!(t, || {
            let (t2, linha, ligar) = (t.clone(), mostrar_iso.clone(), ligar.clone());
            let ejetar = pode_ejetar.clone();
            crate::painel::seletor("Escolher a ISO dos drivers", "Imagem ISO", "iso").open(
                Some(&t.janela),
                gio::Cancellable::NONE,
                move |resposta| {
                    let Some(iso) = resposta.ok().and_then(|f| f.path()) else {
                        return;
                    };
                    if t2.mudar(|c| c.drivers = Some(iso.clone())) {
                        linha.set_subtitle(&descrever_iso(Some(&iso)));
                        ligar.set_active(true);
                        ejetar.set_visible(true);
                    }
                },
            );
        }),
    );
    let iso = drivers.clone();
    ejetar.connect_clicked(com!(t, |botao| {
        let (iso, botao) = (iso.clone(), botao.clone());
        t.tarefa(
            "Ejetando a ISO dos drivers…",
            |_, p| vm::ejetar_drivers(&p),
            move |t, ()| {
                if t.mudar(|c| c.drivers = None) {
                    iso.set_subtitle(&descrever_iso(None));
                    botao.set_visible(false);
                    t.avisar("ISO ejetada. O driver instalado no Windows continua valendo");
                }
            },
        );
    }));
    drivers.add_suffix(&ejetar);
    g.add(&drivers);
    g.add(&placa);
    pagina.add(&g);
    pagina
}

pub fn ligar_com_ubuntu(arquivo: &PathBuf, ligado: bool) -> Result<()> {
    if !ligado {
        return Ok(fs::remove_file(arquivo)?);
    }
    fs::create_dir_all(arquivo.parent().context("caminho inválido")?)?;
    let exe = atalhos::escapar_exec(&crate::config::programa()?);
    fs::write(
        arquivo,
        format!(
            "[Desktop Entry]\nType=Application\nName=Windows\nComment=Liga o Windows\nExec={exe} iniciar\n"
        ),
    )?;
    Ok(())
}

fn pagina_disco(t: &T) -> adw::PreferencesPage {
    let pagina = adw::PreferencesPage::new();
    let c = t.config.borrow().clone();

    let g = grupo(
        "Disco",
        "Desligue o Windows antes de mudar. Depois de aumentar, estenda a partição no Gerenciamento de Disco do Windows.",
    );
    let tamanho = numero(
        "Tamanho (GB)",
        "Só pode crescer",
        (c.disco_gb, 2000, 10),
        c.disco_gb,
        |_| {},
    );
    let aumentar = gtk::Button::builder()
        .label("Aumentar")
        .valign(gtk::Align::Center)
        .build();
    aumentar.connect_clicked({
        let (t, tamanho) = (t.clone(), tamanho.clone());
        move |_| {
            let (gb, tamanho) = (tamanho.value() as u32, tamanho.clone());
            t.tarefa(
                "Aumentando o disco...",
                move |c, p| disco::aumentar(&c, &p, gb),
                move |t, ()| {
                    t.mudar(|c| c.disco_gb = gb);
                    tamanho.adjustment().set_lower(f64::from(gb));
                    t.avisar("Disco aumentado");
                },
            );
        }
    });
    tamanho.add_suffix(&aumentar);
    g.add(&tamanho);
    let local = linha("Local", &c.disco.display().to_string());
    botao(&local, "Mudar…", {
        let (t, local) = (t.clone(), local.clone());
        move || {
            let local = local.clone();
            t.escolher_pasta(move |t, pasta| {
                t.tarefa(
                    "Copiando o disco. Pode demorar...",
                    move |c, p| disco::copiar(&c, &p, &pasta),
                    move |t, novo| {
                        local.set_subtitle(&novo.display().to_string());
                        if t.mudar(|c| c.disco = novo) {
                            t.avisar("Local alterado. O arquivo antigo não foi apagado");
                        }
                    },
                );
            });
        }
    });
    g.add(&local);
    pagina.add(&g);

    let g = grupo(
        "Snapshots",
        "Guardam o estado do Windows para voltar atrás. Não substituem um backup.",
    );
    let criar = linha("Criar snapshot", "Exige o Windows desligado");
    g.add(&criar);
    let linhas: Rc<RefCell<Vec<adw::ActionRow>>> = Rc::default();
    listar_snapshots(t, &g, &linhas);
    botao(&criar, "Criar", {
        let (t, g, linhas) = (t.clone(), g.clone(), linhas.clone());
        move || {
            let nome = glib::DateTime::now_local().and_then(|d| d.format("%Y-%m-%d %H:%M:%S"));
            let Ok(nome) = nome else { return };
            let (g, linhas) = (g.clone(), linhas.clone());
            t.tarefa(
                "Criando snapshot...",
                move |c, p| disco::snapshot(&c, &p, Acao::Criar, &nome),
                move |t, ()| listar_snapshots(t, &g, &linhas),
            );
        }
    });
    pagina.add(&g);
    pagina
}

fn listar_snapshots(t: &T, g: &adw::PreferencesGroup, linhas: &Rc<RefCell<Vec<adw::ActionRow>>>) {
    for antiga in linhas.take() {
        g.remove(&antiga);
    }
    let nomes = disco::snapshots(&t.config.borrow()).unwrap_or_else(|erro| {
        t.avisar(&format!("{erro:#}"));
        vec![]
    });
    for nome in nomes {
        let item = linha(&nome, "");
        for (rotulo, aviso, acao) in [
            (
                "Restaurar",
                "Tudo o que mudou no Windows depois deste snapshot será perdido.",
                false,
            ),
            (
                "Apagar",
                "Não será mais possível voltar a este ponto.",
                true,
            ),
        ] {
            let (t, g, linhas, nome) = (t.clone(), g.clone(), linhas.clone(), nome.clone());
            botao(&item, rotulo, move || {
                let (g, linhas, nome) = (g.clone(), linhas.clone(), nome.clone());
                t.confirmar(&format!("{rotulo} {nome}?"), aviso, rotulo, move |t| {
                    let (g, linhas, nome) = (g.clone(), linhas.clone(), nome.clone());
                    t.tarefa(
                        "Aguarde...",
                        move |c, p| {
                            disco::snapshot(
                                &c,
                                &p,
                                if acao { Acao::Apagar } else { Acao::Restaurar },
                                &nome,
                            )
                        },
                        move |t, ()| {
                            listar_snapshots(t, &g, &linhas);
                            t.avisar("Pronto");
                        },
                    );
                });
            });
        }
        g.add(&item);
        linhas.borrow_mut().push(item);
    }
}

fn pagina_integracao(t: &T) -> adw::PreferencesPage {
    let pagina = adw::PreferencesPage::new();
    let c = t.config.borrow().clone();

    let g = grupo("Conta do Windows", "");
    g.add(&texto(
        "Usuário",
        &c.usuario,
        com!(t, |v| {
            t.mudar(|c| c.usuario = v.trim().into());
        }),
    ));
    let senha = adw::PasswordEntryRow::builder()
        .title("Nova senha")
        .show_apply_button(true)
        .build();
    senha.connect_apply(com!(t, |l| match rdp::salvar_senha_texto(&l.text()) {
        Ok(()) => {
            l.set_text("");
            t.avisar("Senha salva no chaveiro");
        }
        Err(erro) => t.avisar(&format!("{erro:#}")),
    }));
    g.add(&senha);
    pagina.add(&g);

    let g = grupo(
        "Programas em janela",
        "Valem no próximo programa que você abrir.",
    );
    let atual = ESCALAS.iter().position(|e| *e == c.escala).unwrap_or(0);
    g.add(&lista(
        "Escala",
        "Aumente em telas de alta resolução",
        &["100%", "140%", "180%"],
        atual,
        com!(t, |i| {
            t.mudar(|c| c.escala = ESCALAS[i]);
        }),
    ));
    g.add(&chave(
        "Área de transferência",
        "Copiar e colar entre Ubuntu e Windows",
        c.area_transferencia,
        com!(t, |v| {
            t.mudar(|c| c.area_transferencia = v);
        }),
    ));
    g.add(&chave(
        "Som",
        "",
        c.som,
        com!(t, |v| {
            t.mudar(|c| c.som = v);
        }),
    ));
    g.add(&chave(
        "Microfone",
        "",
        c.microfone,
        com!(t, |v| {
            t.mudar(|c| c.microfone = v);
        }),
    ));
    g.add(&chave(
        "Impressoras",
        "",
        c.impressoras,
        com!(t, |v| {
            t.mudar(|c| c.impressoras = v);
        }),
    ));
    pagina.add(&g);

    let g = grupo(
        "Pastas compartilhadas",
        "O Windows pode ler, alterar e apagar tudo o que está nelas.",
    );
    let nova = linha("Adicionar pasta", "");
    botao(&nova, "Escolher…", {
        let (t, g) = (t.clone(), g.clone());
        move || {
            let g = g.clone();
            t.escolher_pasta(move |t, pasta| {
                if t.mudar(|c| c.pastas.push(pasta.clone())) {
                    adicionar_pasta(t, &g, pasta);
                }
            });
        }
    });
    g.add(&nova);
    for pasta in c.pastas {
        adicionar_pasta(t, &g, pasta);
    }
    pagina.add(&g);
    pagina
}

fn adicionar_pasta(t: &T, g: &adw::PreferencesGroup, pasta: PathBuf) {
    let item = linha(&pasta.display().to_string(), "");
    botao(&item, "Remover", {
        let (t, g, item) = (t.clone(), g.clone(), item.clone());
        move || {
            if t.mudar(|c| c.pastas.retain(|p| *p != pasta)) {
                g.remove(&item);
            }
        }
    });
    g.add(&item);
}

fn pagina_aplicativos(t: &T) -> adw::PreferencesPage {
    let pagina = adw::PreferencesPage::new();
    let c = t.config.borrow().clone();

    let g = grupo(
        "Abrir com dois cliques",
        "Desligado, o arquivo volta para o programa padrão do Ubuntu. Programas e scripts rodam só dentro do Windows.",
    );
    for tipo in &atalhos::TIPOS {
        let ligado = c.tipos.iter().any(|e| e == tipo.extensao);
        g.add(&chave(
            tipo.nome,
            "",
            ligado,
            com!(t, |v| {
                t.mudar(|c| {
                    c.tipos.retain(|e| e != tipo.extensao);
                    if v {
                        c.tipos.push(tipo.extensao.into());
                    }
                });
                t.aplicar_atalhos();
            }),
        ));
    }
    pagina.add(&g);

    let g = grupo(
        "Atalhos no menu do Ubuntu",
        "Desligar um atalho não desinstala o programa.",
    );
    let atualizar = linha(
        "Atualizar a lista de programas",
        "Feche antes os programas do Windows",
    );
    let linhas: Rc<RefCell<Vec<adw::SwitchRow>>> = Rc::default();
    botao(&atualizar, "Procurar", {
        let (t, g, linhas) = (t.clone(), g.clone(), linhas.clone());
        move || {
            let (g, linhas) = (g.clone(), linhas.clone());
            t.tarefa(
                "Lendo os programas do Windows...",
                |c, p| atalhos::procurar(&c, &p),
                move |t, nomes| {
                    listar_atalhos(t, &g, &linhas);
                    t.avisar(&format!("{} atalhos no menu", nomes.len()));
                },
            );
        }
    });
    g.add(&atualizar);
    listar_atalhos(t, &g, &linhas);
    pagina.add(&g);
    pagina
}

fn listar_atalhos(t: &T, g: &adw::PreferencesGroup, linhas: &Rc<RefCell<Vec<adw::SwitchRow>>>) {
    for antiga in linhas.take() {
        g.remove(&antiga);
    }
    for a in atalhos::salvos(&t.caminhos) {
        let id = atalhos::id(&a.nome);
        let visivel = !t.config.borrow().ocultos.contains(&id);
        let png = t.caminhos.dados.join(format!("icones/{id}.png"));
        let icone = if png.exists() {
            gtk::Image::from_file(png)
        } else {
            gtk::Image::from_icon_name(a.icone_do_tema())
        };
        icone.set_pixel_size(32);
        let item = chave(
            &glib::markup_escape_text(&a.nome),
            "",
            visivel,
            com!(t, |v| {
                t.mudar(|c| {
                    c.ocultos.retain(|o| *o != id);
                    if !v {
                        c.ocultos.push(id.clone());
                    }
                });
                t.aplicar_atalhos();
            }),
        );
        item.add_prefix(&icone);
        g.add(&item);
        linhas.borrow_mut().push(item);
    }
}

fn pagina_avancado(t: &T) -> adw::PreferencesPage {
    let pagina = adw::PreferencesPage::new();
    let c = t.config.borrow().clone();

    let g = grupo("Rede", "Vale na próxima vez que o Windows ligar.");
    g.add(&chave(
        "Internet",
        "Desligada, só a conexão com o Ubuntu funciona",
        c.rede == Rede::Nat,
        com!(t, |v| {
            t.mudar(|c| c.rede = if v { Rede::Nat } else { Rede::Isolada });
        }),
    ));
    g.add(&numero(
        "Porta da conexão",
        "Acessível só neste computador",
        (1024, 65535, 1),
        c.rdp_porta.into(),
        com!(t, |v| {
            t.mudar(|c| c.rdp_porta = v as u16);
        }),
    ));
    g.add(&texto(
        "Outras portas, como 8080:80 3000:3000",
        &c.portas.join(" "),
        com!(t, |v| {
            let portas = itens(v);
            match portas.iter().try_for_each(|p| ler_porta(p).map(drop)) {
                Ok(()) => {
                    t.mudar(|c| c.portas = portas);
                }
                Err(erro) => t.avisar(&format!("{erro:#}")),
            }
        }),
    ));
    pagina.add(&g);

    let g = grupo(
        "Segurança da VM",
        "Mudar isto com o Windows instalado pode impedir que ele ligue ou pedir a chave do BitLocker.",
    );
    g.add(&chave(
        "TPM 2.0",
        "Exigido pelo Windows 11; guarda também o PIN",
        c.tpm,
        com!(t, |v| {
            t.mudar(|c| c.tpm = v);
        }),
    ));
    g.add(&chave(
        "Secure Boot",
        "",
        c.secure_boot,
        com!(t, |v| {
            t.mudar(|c| c.secure_boot = v);
        }),
    ));
    pagina.add(&g);

    let g = grupo(
        "QEMU",
        "Um argumento errado impede o Windows de ligar. Separe por espaços.",
    );
    g.add(&texto(
        "Argumentos extras",
        &c.args_extras.join(" "),
        com!(t, |v| {
            t.mudar(|c| c.args_extras = itens(v));
        }),
    ));
    pagina.add(&g);
    pagina
}

fn montar(app: &adw::Application, config: Config, caminhos: Caminhos, host: Host) -> T {
    let pilha = adw::ViewStack::new();
    let seletor = adw::ViewSwitcher::builder()
        .stack(&pilha)
        .policy(adw::ViewSwitcherPolicy::Wide)
        .build();
    let barra = adw::HeaderBar::builder().title_widget(&seletor).build();
    let conteudo = adw::ToolbarView::builder().content(&pilha).build();
    conteudo.add_top_bar(&barra);
    let avisos = adw::ToastOverlay::new();
    avisos.set_child(Some(&conteudo));
    let janela = adw::ApplicationWindow::builder()
        .application(app)
        .title(TITULO)
        .default_width(860)
        .default_height(700)
        .content(&avisos)
        .build();
    let t = Rc::new(Tela {
        config: RefCell::new(config),
        caminhos,
        host,
        janela,
        avisos,
        ocupada: Cell::new(false),
    });
    for (nome, titulo, icone, pagina) in [
        (
            "sistema",
            "Sistema",
            "computer-symbolic",
            pagina_sistema(&t),
        ),
        (
            "disco",
            "Disco",
            "drive-harddisk-symbolic",
            pagina_disco(&t),
        ),
        (
            "integracao",
            "Integração",
            "folder-publicshare-symbolic",
            pagina_integracao(&t),
        ),
        (
            "aplicativos",
            "Aplicativos",
            "view-app-grid-symbolic",
            pagina_aplicativos(&t),
        ),
        (
            "avancado",
            "Avançado",
            "preferences-other-symbolic",
            pagina_avancado(&t),
        ),
    ] {
        pilha.add_titled_with_icon(&pagina, Some(nome), titulo, icone);
    }
    let tela = t.clone();
    t.janela.connect_close_request(move |_| {
        // Fechar no meio de uma cópia ou snapshot poderia deixar arquivos incompletos.
        if tela.ocupada.get() {
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    t
}

pub fn janela(
    app: &adw::Application,
    config: Config,
    caminhos: Caminhos,
    host: Host,
) -> adw::ApplicationWindow {
    montar(app, config, caminhos, host).janela.clone()
}
