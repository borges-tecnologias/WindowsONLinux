use crate::config::{Caminhos, Config, Host};
use crate::preparo::{PACOTES, pasta_privada};
use crate::qemu::{Midia, args_qemu, args_swtpm, socket_tpm};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

#[derive(Debug, PartialEq)]
pub enum Estado {
    Desligada,
    Ligada,
}

fn conectar_qmp(p: &Caminhos) -> std::io::Result<UnixStream> {
    UnixStream::connect(p.runtime.join("qmp.sock"))
}

/// Tenta conectar: depois de uma queda de energia, o arquivo do socket pode sobrar.
pub fn estado(p: &Caminhos) -> Estado {
    if conectar_qmp(p).is_ok() {
        Estado::Ligada
    } else {
        Estado::Desligada
    }
}

fn trava_do_disco(p: &Caminhos) -> Result<File> {
    pasta_privada(&p.runtime)?;
    let caminho = p.runtime.join("disco.lock");
    Ok(File::options().create(true).append(true).open(caminho)?)
}

/// Garante a VM desligada enquanto o retorno existir: `iniciar` recusa até ele ser descartado.
pub fn reservar(p: &Caminhos) -> Result<Reserva> {
    let trava = trava_do_disco(p)?;
    ensure!(trava.try_lock().is_ok(), "{EM_ANDAMENTO}");
    let reserva = Reserva(trava);
    ensure!(estado(p) == Estado::Desligada, "desligue o Windows antes");
    Ok(reserva)
}

pub struct Reserva(File);

impl Drop for Reserva {
    /// Fechar não basta: um processo que esteja sendo criado agora tem uma cópia do arquivo aberto.
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

const EM_ANDAMENTO: &str = "há uma operação em andamento no disco do Windows; espere ela terminar";

pub fn iniciar(c: &Config, p: &Caminhos, midia: &Midia, tela: bool) -> Result<()> {
    c.validar(&Host::detectar()?)?;
    let trava = trava_do_disco(p)?;
    ensure!(trava.try_lock_shared().is_ok(), "{EM_ANDAMENTO}");
    ensure!(estado(p) == Estado::Desligada, "a VM já está ligada");
    ensure!(
        c.disco.is_file(),
        "não achei o disco {}. Instale o Windows com: windows instalar <ISO>",
        c.disco.display()
    );
    TcpListener::bind((Ipv4Addr::LOCALHOST, c.rdp_porta))
        .with_context(|| format!("a porta {} está ocupada; mude rdp_porta", c.rdp_porta))?;
    pasta_privada(&p.runtime)?;

    let mut tpm = if c.tpm { Some(iniciar_tpm(p)?) } else { None };
    let resultado = Command::new("qemu-system-x86_64")
        .args(args_qemu(c, p, midia, tela))
        .status()
        .with_context(|| format!("não consegui executar o QEMU. Instale com: {PACOTES}"))
        .and_then(|s| {
            ensure!(s.success(), "o QEMU não iniciou; veja a mensagem acima");
            Ok(())
        });
    if resultado.is_err()
        && let Some(tpm) = &mut tpm
    {
        let _ = tpm.kill();
        let _ = tpm.wait();
    }
    resultado
}

/// Liga a VM, se preciso, e espera o Windows aceitar conexões.
pub fn garantir(c: &Config, p: &Caminhos) -> Result<()> {
    if estado(p) == Estado::Desligada {
        iniciar(c, p, &Midia::default(), false)?;
    } else {
        // Falhar aqui não impede tentar a conexão.
        let _ = acordar(p);
    }
    esperar_rdp(c.rdp_porta, Duration::from_secs(180))
        .context("a VM está ligada; para ver a tela, desligue e use: windows iniciar --tela")
}

/// Marca a VM como em uso; vários programas podem usá-la ao mesmo tempo.
pub struct Uso(File);

impl Uso {
    fn arquivo(p: &Caminhos) -> Result<File> {
        pasta_privada(&p.runtime)?;
        let caminho = p.runtime.join("uso.lock");
        Ok(File::options().create(true).append(true).open(caminho)?)
    }

    pub fn iniciar(p: &Caminhos) -> Result<Self> {
        let arquivo = Self::arquivo(p)?;
        arquivo.lock_shared()?;
        Ok(Self(arquivo))
    }

    /// Ninguém usa a VM agora nem usou durante `prazo`.
    pub fn parado_ha(p: &Caminhos, prazo: Duration) -> Result<bool> {
        let arquivo = Self::arquivo(p)?;
        if arquivo.try_lock().is_err() {
            return Ok(false);
        }
        let folga = Duration::from_secs(2);
        Ok(arquivo
            .metadata()?
            .modified()?
            .elapsed()
            .unwrap_or_default()
            + folga
            >= prazo)
    }
}

impl Drop for Uso {
    fn drop(&mut self) {
        let _ = self.0.set_modified(std::time::SystemTime::now());
        // Um processo recém-criado pode ter uma cópia do arquivo; fechar só a nossa não soltaria a trava.
        let _ = self.0.unlock();
    }
}

/// Com a área de trabalho aberta, a VM pode estar em uso sem nenhum programa em janela.
pub fn sem_tela(p: &Caminhos) -> bool {
    fs::read_to_string(p.runtime.join("qemu.pid"))
        .and_then(|pid| fs::read(format!("/proc/{}/cmdline", pid.trim())))
        .is_ok_and(|linha| linha.windows(14).any(|t| t == b"-display\0none\0"))
}

fn iniciar_tpm(p: &Caminhos) -> Result<Child> {
    pasta_privada(&p.dados.join("tpm"))?;
    let socket = socket_tpm(p);
    match fs::remove_file(&socket) {
        Err(e) if e.kind() != ErrorKind::NotFound => return Err(e.into()),
        _ => {}
    }
    let log = p.dados.join("swtpm.log");
    let mut filho = Command::new("swtpm")
        .args(args_swtpm(p))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(File::create(&log)?)
        .process_group(0)
        .spawn()
        .with_context(|| format!("não consegui executar o swtpm. Instale com: {PACOTES}"))?;
    let fim = Instant::now() + Duration::from_secs(5);
    while !socket.exists() {
        if filho.try_wait()?.is_some() || Instant::now() >= fim {
            let _ = filho.kill();
            let _ = filho.wait();
            bail!("o TPM virtual não iniciou; veja {}", log.display());
        }
        sleep(Duration::from_millis(50));
    }
    Ok(filho)
}

/// Apresenta-se ao QEMU e manda os comandos. Devolve a última resposta, ou `None` se ele encerrar antes.
fn mandar(
    socket: &mut UnixStream,
    leitor: &mut BufReader<UnixStream>,
    fim: Instant,
    comandos: &[Value],
) -> Result<Option<Value>> {
    ler_ate(leitor, fim, |v| v.get("QMP").is_some())?;
    let mut resposta = None;
    for comando in [json!({ "execute": "qmp_capabilities" })]
        .iter()
        .chain(comandos)
    {
        writeln!(socket, "{comando}")?;
        resposta = ler_ate(leitor, fim, |v| {
            v.get("return").is_some() || v.get("error").is_some()
        })?;
    }
    Ok(resposta)
}

const SEGUNDO_APERTO: Duration = Duration::from_secs(10);

/// Pede ao Windows que desligue e espera. Nunca força: isso poderia corromper documentos.
pub fn desligar(p: &Caminhos, prazo: Duration) -> Result<()> {
    let Ok(mut socket) = conectar_qmp(p) else {
        bail!("a VM já está desligada")
    };
    let fim = Instant::now() + prazo;
    let mut leitor = BufReader::new(socket.try_clone()?);
    // Suspenso, o Windows ignoraria o pedido. O erro do primeiro, se ele está acordado, não importa.
    let comandos = ["system_wakeup", "system_powerdown"].map(|c| json!({ "execute": c }));
    match mandar(&mut socket, &mut leitor, fim, &comandos)? {
        Some(v) if v.get("error").is_some() => bail!("o QEMU recusou o desligamento: {v}"),
        Some(_) => {}
        None => return Ok(()),
    }
    // Com a tela apagada, o primeiro aperto só a acende.
    if ler_ate(
        &mut leitor,
        fim.min(Instant::now() + SEGUNDO_APERTO),
        |_| false,
    )
    .is_ok()
    {
        return Ok(());
    }
    if Instant::now() < fim {
        writeln!(socket, "{}", json!({ "execute": "system_powerdown" }))?;
    }
    ler_ate(&mut leitor, fim, |_| false).context(
        "o Windows ainda não desligou. Pode haver um documento não salvo ou uma atualização",
    )?;
    Ok(())
}

/// Corta a energia da VM, sem o Windows saber. Pode perder dados: só a pedido de quem usa.
pub fn cortar_energia(p: &Caminhos) -> Result<()> {
    let mut socket = conectar_qmp(p).context("a VM já está desligada")?;
    let fim = Instant::now() + Duration::from_secs(10);
    let mut leitor = BufReader::new(socket.try_clone()?);
    let quit = json!({ "execute": "quit" });
    if mandar(&mut socket, &mut leitor, fim, &[quit])?.is_some() {
        ler_ate(&mut leitor, fim, |_| false)?;
    }
    Ok(())
}

/// Uma VM ligada antes de `disable_s3` existir ainda pode suspender e deixar de aceitar conexões.
pub fn acordar(p: &Caminhos) -> Result<()> {
    let mut socket = conectar_qmp(p)?;
    let fim = Instant::now() + Duration::from_secs(5);
    let mut leitor = BufReader::new(socket.try_clone()?);
    // Se ela não estiver suspensa, o QEMU responde com um erro, que não importa.
    mandar(
        &mut socket,
        &mut leitor,
        fim,
        &[json!({ "execute": "system_wakeup" })],
    )?;
    Ok(())
}

/// Tira a ISO dos drivers da unidade, mesmo com o Windows ligado.
pub fn ejetar_drivers(p: &Caminhos) -> Result<()> {
    let Ok(mut socket) = conectar_qmp(p) else {
        return Ok(());
    };
    let fim = Instant::now() + Duration::from_secs(10);
    let mut leitor = BufReader::new(socket.try_clone()?);
    // `force`: o Windows tranca a gaveta enquanto usa o disco.
    let comando = json!({
        "execute": "eject",
        "arguments": { "device": "drivers", "force": true }
    });
    match mandar(&mut socket, &mut leitor, fim, &[comando])? {
        // Ligado sem a ISO: não há o que ejetar.
        Some(v) if v["error"]["class"] == "DeviceNotFound" => Ok(()),
        Some(v) if v.get("error").is_some() => bail!("o QEMU não ejetou a ISO: {v}"),
        _ => Ok(()),
    }
}

/// Lê mensagens até uma satisfazer `serve`; `None` significa que o QEMU encerrou.
fn ler_ate(
    leitor: &mut BufReader<UnixStream>,
    fim: Instant,
    serve: impl Fn(&Value) -> bool,
) -> Result<Option<Value>> {
    let mut linha = String::new();
    loop {
        let resta = fim.saturating_duration_since(Instant::now());
        ensure!(!resta.is_zero(), "o QEMU não respondeu a tempo");
        leitor.get_ref().set_read_timeout(Some(resta))?;
        match leitor.read_line(&mut linha) {
            Ok(0) => return Ok(None),
            Ok(_) => {
                let v = serde_json::from_str(&linha).context("resposta inválida do QEMU")?;
                if serve(&v) {
                    return Ok(Some(v));
                }
                linha.clear();
            }
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(e) if e.kind() == ErrorKind::ConnectionReset => return Ok(None),
            Err(e) => return Err(e.into()),
        }
    }
}

/// O QEMU aceita a conexão antes de o Windows subir, então só uma resposta RDP conta.
pub fn esperar_rdp(porta: u16, prazo: Duration) -> Result<()> {
    let fim = Instant::now() + prazo;
    while Instant::now() < fim {
        if responde_rdp(porta).unwrap_or(false) {
            return Ok(());
        }
        sleep(Duration::from_millis(100));
    }
    bail!("o Windows não respondeu por RDP a tempo")
}

fn responde_rdp(porta: u16) -> std::io::Result<bool> {
    // Pedido de conexão X.224 oferecendo TLS e NLA.
    const PEDIDO: [u8; 19] = [3, 0, 0, 19, 14, 0xe0, 0, 0, 0, 0, 0, 1, 0, 8, 0, 3, 0, 0, 0];
    let limite = Duration::from_secs(2);
    let mut s =
        TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, porta)), limite)?;
    s.set_read_timeout(Some(limite))?;
    s.write_all(&PEDIDO)?;
    let mut primeiro = [0];
    s.read_exact(&mut primeiro)?;
    Ok(primeiro[0] == 3)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::config::testes::{caminhos, cfg};
    use std::os::unix::net::UnixListener;
    use std::thread::{JoinHandle, spawn};

    fn pasta() -> (tempfile::TempDir, Caminhos) {
        let d = tempfile::tempdir().unwrap();
        let p = caminhos(d.path());
        fs::create_dir_all(&p.runtime).unwrap();
        (d, p)
    }

    /// QMP falso: devolve os comandos recebidos quando o cliente sai ou após `system_powerdown`,
    /// se `encerra`.
    fn qmp_falso(p: &Caminhos, encerra: bool) -> JoinHandle<Vec<String>> {
        let l = UnixListener::bind(p.runtime.join("qmp.sock")).unwrap();
        spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            writeln!(s, r#"{{"QMP":{{}}}}"#).unwrap();
            let mut recebidos = vec![];
            for linha in BufReader::new(s.try_clone().unwrap()).lines() {
                let v: Value = serde_json::from_str(&linha.unwrap()).unwrap();
                let nome = v["execute"].as_str().unwrap().to_owned();
                writeln!(s, r#"{{"event":"X"}}"#).unwrap();
                writeln!(s, r#"{{"return":{{}}}}"#).unwrap();
                let ultimo = nome == "system_powerdown" || nome == "quit";
                recebidos.push(nome);
                if encerra && ultimo {
                    break;
                }
            }
            recebidos
        })
    }

    #[test]
    fn acordar_manda_o_comando() {
        let (_d, p) = pasta();
        let servidor = qmp_falso(&p, false);
        acordar(&p).unwrap();
        assert_eq!(
            servidor.join().unwrap(),
            ["qmp_capabilities", "system_wakeup"]
        );
    }

    #[test]
    fn ejetar_pede_ao_qemu_e_aceita_vm_desligada() {
        let (_d, p) = pasta();
        ejetar_drivers(&p).unwrap();
        let servidor = qmp_falso(&p, false);
        ejetar_drivers(&p).unwrap();
        assert_eq!(servidor.join().unwrap(), ["qmp_capabilities", "eject"]);
    }

    #[test]
    fn socket_velho_conta_como_desligada() {
        let (_d, p) = pasta();
        drop(UnixListener::bind(p.runtime.join("qmp.sock")).unwrap());
        assert!(p.runtime.join("qmp.sock").exists());
        // Um processo criado por outro teste pode segurar uma cópia do socket até o `exec`.
        let fechou = (0..100).any(|_| {
            std::thread::sleep(Duration::from_millis(10));
            estado(&p) == Estado::Desligada
        });
        assert!(fechou);
    }

    #[test]
    fn desligar_no_prazo_esgotado_avisa_e_nao_mata() {
        let (_d, p) = pasta();
        let servidor = qmp_falso(&p, false);
        assert!(desligar(&p, Duration::from_millis(200)).is_err());
        assert_eq!(
            servidor.join().unwrap(),
            ["qmp_capabilities", "system_wakeup", "system_powerdown"]
        );
    }

    #[test]
    fn desligar_termina_quando_o_qemu_encerra() {
        let (_d, p) = pasta();
        let servidor = qmp_falso(&p, true);
        desligar(&p, Duration::from_secs(5)).unwrap();
        servidor.join().unwrap();
    }

    #[test]
    fn cortar_energia_encerra_o_qemu() {
        let (_d, p) = pasta();
        assert!(cortar_energia(&p).is_err());
        let servidor = qmp_falso(&p, true);
        cortar_energia(&p).unwrap();
        assert_eq!(servidor.join().unwrap(), ["qmp_capabilities", "quit"]);
    }

    #[test]
    fn porta_ocupada_impede_iniciar() {
        let (d, p) = pasta();
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let c = Config {
            cpus: 2,
            ram_mb: 4096,
            disco: d.path().join("w.qcow2"),
            rdp_porta: l.local_addr().unwrap().port(),
            ..cfg()
        };
        fs::write(&c.disco, b"x").unwrap();
        let erro = iniciar(&c, &p, &Midia::default(), false).unwrap_err();
        assert!(erro.to_string().contains("ocupada"), "{erro}");
    }

    #[test]
    fn ocioso_so_sem_uso_e_depois_do_prazo() {
        let (_d, p) = pasta();
        let hora = Duration::from_secs(3600);
        let uso = Uso::iniciar(&p).unwrap();
        let _outro = Uso::iniciar(&p).unwrap();
        assert!(!Uso::parado_ha(&p, Duration::ZERO).unwrap());
        drop((uso, _outro));
        assert!(Uso::parado_ha(&p, Duration::ZERO).unwrap());
        assert!(!Uso::parado_ha(&p, hora).unwrap());
    }

    fn servidor_tcp(resposta: &'static [u8]) -> u16 {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let porta = l.local_addr().unwrap().port();
        spawn(move || {
            for s in l.incoming() {
                let mut s = s.unwrap();
                let _ = s.read_exact(&mut [0; 19]);
                let _ = s.write_all(resposta);
            }
        });
        porta
    }

    #[test]
    fn porta_aberta_sem_rdp_nao_basta() {
        assert!(esperar_rdp(servidor_tcp(b""), Duration::from_millis(300)).is_err());
        assert!(esperar_rdp(servidor_tcp(&[3, 0]), Duration::from_secs(3)).is_ok());
    }
}
