use crate::config::{Caminhos, Config, Rede, ler_porta};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct Midia<'a> {
    pub windows: Option<&'a Path>,
    pub preparo: Option<&'a Path>,
    pub drivers: Option<&'a Path>,
}

/// `prefixo` + caminho; o QEMU separa opções por vírgula e lê `,,` como vírgula literal.
fn com_caminho(prefixo: &str, caminho: &Path) -> OsString {
    use std::os::unix::ffi::{OsStrExt, OsStringExt};
    let mut saida = prefixo.as_bytes().to_vec();
    for &b in caminho.as_os_str().as_bytes() {
        saida.push(b);
        if b == b',' {
            saida.push(b);
        }
    }
    OsString::from_vec(saida)
}

/// Fica nos dados porque o AppArmor do Ubuntu só libera ao swtpm a pasta pessoal.
pub fn socket_tpm(p: &Caminhos) -> PathBuf {
    p.dados.join("tpm/swtpm.sock")
}

pub fn socket_agente(p: &Caminhos) -> PathBuf {
    p.runtime.join("qga.sock")
}

pub fn args_qemu(c: &Config, p: &Caminhos, midia: &Midia, tela: bool) -> Vec<OsString> {
    let mut a: Vec<OsString> = Vec::new();
    let mut opt = |nome: &str, valor: &OsStr| {
        a.push(nome.into());
        a.push(valor.into());
    };
    macro_rules! opt { ($n:expr, $($v:tt)+) => { opt($n, format!($($v)+).as_ref()) } }

    opt!("-name", "Windows");
    opt!("-machine", "q35,accel=kvm,smm=on");
    // Suspenso por falta de uso, o Windows não aceitaria mais conexões.
    opt!("-global", "ICH9-LPC.disable_s3=1");
    opt!(
        "-cpu",
        "host,hv_relaxed,hv_vapic,hv_spinlocks=0x1fff,hv_time"
    );
    opt!("-smp", "{0},sockets=1,cores={0},threads=1", c.cpus);
    opt!("-m", "{}", c.ram_mb);
    opt!("-rtc", "base=localtime");

    let codigo = if c.secure_boot {
        opt!("-global", "driver=cfi.pflash01,property=secure,value=on");
        "/usr/share/OVMF/OVMF_CODE_4M.ms.fd"
    } else {
        "/usr/share/OVMF/OVMF_CODE_4M.fd"
    };
    opt!(
        "-drive",
        "if=pflash,format=raw,unit=0,readonly=on,file={codigo}"
    );
    opt(
        "-drive",
        &com_caminho(
            "if=pflash,format=raw,unit=1,file=",
            &p.dados.join("uefi-vars.fd"),
        ),
    );

    opt(
        "-drive",
        &com_caminho(
            "if=none,id=disco,format=qcow2,discard=unmap,file=",
            &c.disco,
        ),
    );
    opt!("-device", "nvme,drive=disco,serial=janela,bootindex=2");
    for (id, iso, canal, ordem) in [
        ("windows", midia.windows, "ide.0", 1),
        ("preparo", midia.preparo, "ide.1", 3),
        ("drivers", midia.drivers, "ide.2", 4),
    ] {
        if let Some(iso) = iso {
            let prefixo = format!("if=none,id={id},media=cdrom,format=raw,readonly=on,file=");
            opt("-drive", &com_caminho(&prefixo, iso));
            opt!("-device", "ide-cd,drive={id},bus={canal},bootindex={ordem}");
        }
    }

    let restrito = if c.rede == Rede::Isolada {
        "restrict=on,"
    } else {
        ""
    };
    let mut portas = format!("hostfwd=tcp:127.0.0.1:{}-:3389", c.rdp_porta);
    for (local, windows) in c.portas.iter().filter_map(|p| ler_porta(p).ok()) {
        portas += &format!(",hostfwd=tcp:127.0.0.1:{local}-:{windows}");
    }
    opt!("-netdev", "user,id=rede,{restrito}{portas}");
    opt!("-device", "e1000e,netdev=rede");
    opt!("-device", "qemu-xhci");
    opt!("-device", "usb-tablet");
    // Sem o driver, o Windows usa a VirtIO como vídeo básico e continua mostrando a tela.
    opt!("-vga", "{}", if c.video_virtio { "virtio" } else { "std" });

    if c.tpm {
        opt(
            "-chardev",
            &com_caminho("socket,id=chrtpm,path=", &socket_tpm(p)),
        );
        opt!("-tpmdev", "emulator,id=tpm0,chardev=chrtpm");
        opt!("-device", "tpm-crb,tpmdev=tpm0");
    }

    // Por aqui o Windows informa disco e memória, acerta o relógio e hiberna.
    opt!("-device", "virtio-serial-pci");
    opt(
        "-chardev",
        &com_caminho("socket,id=qga,server=on,wait=off,path=", &socket_agente(p)),
    );
    opt!(
        "-device",
        "virtserialport,chardev=qga,name=org.qemu.guest_agent.0"
    );
    opt!("-device", "virtio-balloon-pci,id=balao");

    opt(
        "-chardev",
        &com_caminho(
            "socket,id=qmp,server=on,wait=off,path=",
            &p.runtime.join("qmp.sock"),
        ),
    );
    opt!("-mon", "chardev=qmp,mode=control");
    opt("-pidfile", p.runtime.join("qemu.pid").as_ref());
    opt!("-display", "{}", if tela { "gtk" } else { "none" });
    a.push("-daemonize".into());
    a.extend(c.args_extras.iter().map(OsString::from));
    a
}

pub fn args_swtpm(p: &Caminhos) -> Vec<OsString> {
    vec![
        "socket".into(),
        "--tpm2".into(),
        "--tpmstate".into(),
        com_caminho("dir=", &p.dados.join("tpm")),
        "--ctrl".into(),
        com_caminho("type=unixio,path=", &socket_tpm(p)),
        "--terminate".into(),
    ]
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::config::testes::{caminhos, cfg};

    fn linha_com(c: &Config, midia: &Midia, tela: bool) -> String {
        args_qemu(c, &caminhos(Path::new("/t")), midia, tela)
            .join(OsStr::new(" "))
            .into_string()
            .unwrap()
    }
    fn linha(c: &Config) -> String {
        linha_com(c, &Midia::default(), false)
    }

    #[test]
    fn rdp_fica_so_no_localhost() {
        assert!(linha(&cfg()).contains("hostfwd=tcp:127.0.0.1:33890-:3389"));
    }
    #[test]
    fn portas_extras_so_no_localhost() {
        let l = linha(&Config {
            portas: vec!["8080:80".into()],
            ..cfg()
        });
        assert!(l.contains(",hostfwd=tcp:127.0.0.1:8080-:80"));
    }
    #[test]
    fn rede_isolada_corta_internet() {
        assert!(!linha(&cfg()).contains("restrict"));
        assert!(
            linha(&Config {
                rede: Rede::Isolada,
                ..cfg()
            })
            .contains("restrict=on")
        );
    }
    #[test]
    fn virgula_no_caminho_e_escapada() {
        let c = Config {
            disco: "/vm/a,b.qcow2".into(),
            ..cfg()
        };
        let iso = Path::new("/iso/w,11.iso");
        let l = linha_com(
            &c,
            &Midia {
                windows: Some(iso),
                ..Midia::default()
            },
            true,
        );
        assert!(l.contains("file=/vm/a,,b.qcow2"));
        assert!(l.contains("file=/iso/w,,11.iso"));
    }
    #[test]
    fn cada_iso_tem_seu_canal() {
        let iso = Path::new("/a.iso");
        let l = linha_com(
            &cfg(),
            &Midia {
                windows: Some(iso),
                preparo: Some(iso),
                drivers: Some(iso),
            },
            true,
        );
        assert!(l.contains("drive=windows,bus=ide.0") && l.contains("drive=preparo,bus=ide.1"));
        assert!(l.contains("drive=drivers,bus=ide.2"));
    }
    #[test]
    fn video_virtio_so_quando_escolhido() {
        assert!(linha(&cfg()).contains("-vga std"));
        let c = Config {
            video_virtio: true,
            ..cfg()
        };
        assert!(linha(&c).contains("-vga virtio"));
    }
    #[test]
    fn sem_tpm_nao_cita_tpm() {
        assert!(linha(&cfg()).contains("tpm-crb"));
        assert!(
            !linha(&Config {
                tpm: false,
                ..cfg()
            })
            .contains("tpm")
        );
    }
    #[test]
    fn sem_tela_roda_em_segundo_plano() {
        let l = linha(&cfg());
        assert!(l.contains("-display none") && l.contains("-daemonize"));
        assert!(l.contains("ICH9-LPC.disable_s3=1"));
    }
}
