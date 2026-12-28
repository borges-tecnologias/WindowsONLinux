# janela, etapa 1: base e teste do Word. Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** Instalar o Windows Pro por ISO e abrir o Word como janela no GNOME, comparando IronRDP e FreeRDP.

**Architecture:** Um binário Rust gera argumentos do QEMU a partir de um TOML validado, controla a VM por QMP e chama um cliente RDP externo. Funções que montam argumentos são puras e testadas sem VM.

**Tech Stack:** Rust 1.100, clap, serde, toml, serde_json, anyhow; dev: tempfile. QEMU, swtpm, OVMF, xorriso, FreeRDP 3, ironrdp-viewer 0.2.0.

**Spec:** `docs/superpowers/specs/2026-12-27-janela-design.md`

## Global Constraints

- RDP escuta somente em `127.0.0.1`.
- Senha nunca em argumento de processo, log ou TOML.
- Nenhum comando apaga ou recria um disco existente.
- Padrões: 6 CPUs, 8192 MB de RAM, 80 GB de disco; pastas Documentos e Downloads.
- Config em `~/.config/janela/config.toml`; dados em `~/.local/share/janela`; sockets em `$XDG_RUNTIME_DIR/janela`.
- Mensagens ao usuário em português. Programas externos via `Command` com argumentos separados, nunca por shell.
- Commits terminam com `Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>`.

## Review Focus

- `instalar` executado de novo: recusa e preserva o disco (Tarefa 3).
- Pouco espaço livre: recusa antes de criar arquivos (Tarefa 3).
- Vírgula no caminho da ISO ou do disco: o QEMU recebe o caminho certo (Tarefa 2).
- Socket antigo depois de queda de energia: a VM aparece como desligada e liga (Tarefa 4).
- Windows demora a desligar: avisa e não mata a VM (Tarefa 4).

## Arquivos

- `src/config.rs`: configuração, caminhos e validação.
- `src/qemu.rs`: argumentos do QEMU e do swtpm.
- `src/preparo.rs`: disco, UEFI e ISO de preparação.
- `src/vm.rs`: QMP e ciclo de vida.
- `src/rdp.rs`: clientes RDP.
- `src/main.rs`: linha de comando.
- `windows/preparar.ps1`: ativa RDP e RemoteApp.

---

### Task 1: Configuração

**Files:** Create `Cargo.toml`, `.gitignore`, `src/main.rs`, `src/config.rs` (testes no próprio módulo).

**Interfaces, produces:**
- `enum Rede { Nat, Isolada }` (`Isolada` = sem internet, RDP continua funcionando)
- `struct Config { cpus: u32, ram_mb: u32, disco_gb: u32, disco: PathBuf, rdp_porta: u16, rede: Rede, tpm: bool, secure_boot: bool, pastas: Vec<PathBuf>, usuario: String, args_extras: Vec<String> }`
- `struct Host { cpus: u32, ram_mb: u32 }`, `Host::detectar() -> Result<Host>`
- `struct Caminhos { config: PathBuf, dados: PathBuf, runtime: PathBuf }`, `Caminhos::do_ambiente() -> Result<Caminhos>`
- `Config::padrao(&Caminhos, home: &Path) -> Config`, `Config::carregar(&Caminhos) -> Result<Config>`, `Config::salvar(&self, &Caminhos) -> Result<()>`, `Config::validar(&self, &Host) -> Result<()>`

- [x] **Step 1:** `git init -b main`, `cargo init --name janela`, adicionar as dependências; ignorar `target/`.
- [x] **Step 2: Testes que falham**

```rust
#[test] fn padrao_bate_com_o_desenho() {
    let c = cfg(); // Config::padrao com diretórios temporários
    assert_eq!((c.cpus, c.ram_mb, c.disco_gb, c.rdp_porta), (6, 8192, 80, 33890));
    assert!(c.tpm && c.secure_boot);
}
#[test] fn salva_e_carrega_igual() { /* salvar, carregar */ assert_eq!(lida, original); }
#[test] fn recusa_valores_ruins() {
    let h = Host { cpus: 12, ram_mb: 46080 };
    for (cpus, ram, disco) in [(0,8192,80), (13,8192,80), (6,2048,80), (6,46080,80), (6,8192,63)] {
        assert!(Config { cpus, ram_mb: ram, disco_gb: disco, ..cfg() }.validar(&h).is_err());
    }
}
```

- [x] **Step 3:** Implementar. Limites: CPUs de 2 ao total do host; RAM de 4096 até o total menos 4096; disco mínimo 64 GB; porta mínima 1024. Sem arquivo, `carregar` devolve o padrão. `salvar` grava em temporário no mesmo diretório e renomeia.
- [x] **Step 4:** `cargo test config` passa.
- [x] **Step 5:** Commit `feat: configuração validada`.

### Task 2: Argumentos do QEMU

**Files:** Create `src/qemu.rs`.

**Interfaces:** Consumes `Config`, `Caminhos`. Produces:
- `struct Midia<'a> { windows: Option<&'a Path>, preparo: Option<&'a Path> }`
- `args_qemu(&Config, &Caminhos, &Midia, tela: bool) -> Vec<OsString>`
- `args_swtpm(&Caminhos) -> Vec<OsString>`

- [x] **Step 1: Testes que falham** (`linha` junta os argumentos com espaço)

```rust
#[test] fn rdp_fica_so_no_localhost() {
    assert!(linha(&cfg()).contains("hostfwd=tcp:127.0.0.1:33890-:3389"));
}
#[test] fn rede_isolada_corta_internet() {
    assert!(linha(&Config { rede: Rede::Isolada, ..cfg() }).contains("restrict=on"));
}
#[test] fn virgula_no_caminho_e_escapada() {
    let c = Config { disco: "/vm/a,b.qcow2".into(), ..cfg() };
    assert!(linha(&c).contains("file=/vm/a,,b.qcow2"));
}
#[test] fn sem_tpm_nao_cita_tpm() {
    assert!(!linha(&Config { tpm: false, ..cfg() }).contains("tpm"));
}
#[test] fn sem_tela_roda_em_segundo_plano() { // com tela=false
    assert!(l.contains("-display none") && l.contains("-daemonize"));
}
```

- [x] **Step 2:** Implementar com: `-machine q35,accel=kvm,smm=on`; `-cpu host,hv_relaxed,hv_vapic,hv_spinlocks=0x1fff,hv_time`; disco `nvme`; rede `user` + `e1000e`; `-device qemu-xhci -device usb-tablet`; `-rtc base=localtime`; QMP e pidfile em `runtime`; TPM `tpm-crb` por socket do swtpm; ISOs como CD-ROM somente leitura, com a do Windows em primeiro no boot; `-display gtk` com tela. `args_extras` vai por último.
- [x] **Step 3:** Secure Boot usa `/usr/share/OVMF/OVMF_CODE_4M.ms.fd` e `-global driver=cfi.pflash01,property=secure,value=on`; sem ele, `OVMF_CODE_4M.fd`. Variáveis em `dados/uefi-vars.fd`.
- [x] **Step 4:** `cargo test qemu` passa. Commit `feat: argumentos do QEMU`.

### Task 3: Disco e ISO de preparação

**Files:** Create `src/preparo.rs`, `windows/preparar.ps1`.

**Interfaces:** Consumes `Config`, `Caminhos`. Produces:
- `verificar_espaco(livre_gb: u64, disco_gb: u32) -> Result<()>` (exige `disco_gb`)
- `criar_vm(&Config, &Caminhos) -> Result<()>` (disco `qcow2` + cópia de `OVMF_VARS_4M.ms.fd` ou `OVMF_VARS_4M.fd`)
- `criar_iso_preparo(&Caminhos) -> Result<PathBuf>`

- [x] **Step 1: Testes que falham**

```rust
#[test] fn recusa_pouco_espaco() {
    assert!(verificar_espaco(33, 80).is_err());
    assert!(verificar_espaco(80, 80).is_ok());
}
#[test] fn nunca_sobrescreve_disco() {
    // disco existente com b"dados"
    assert!(criar_vm(&c, &p).is_err());
    assert_eq!(std::fs::read(&c.disco).unwrap(), b"dados");
}
```

- [x] **Step 2:** Implementar. Conferir disco existente primeiro e espaço depois. Se uma etapa falhar, remover só o que esta chamada criou.
- [x] **Step 3:** `preparar.ps1`, embutido com `include_str!`: exige administrador; se `EditionID` começar com `Core`, para com "O Windows Home não aceita conexões RDP. Use o Pro."; define `fDenyTSConnections=0` em `HKLM:\SYSTEM\CurrentControlSet\Control\Terminal Server`; `fDisabledAllowList=1` em `HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Terminal Server\TSAppAllowList`; `fAllowUnlistedRemotePrograms=1` em `HKLM:\SOFTWARE\Policies\Microsoft\Windows NT\Terminal Services`; mantém NLA; libera o grupo de firewall `@FirewallAPI.dll,-28752`; pede reinício.
- [x] **Step 4:** Gerar a ISO com `xorriso -as mkisofs -V JANELA -J -r`. Um `preparar.cmd` ao lado chama o script com `-ExecutionPolicy Bypass`.
- [x] **Step 5:** `cargo test preparo` passa. Commit `feat: disco e preparação do Windows`.

### Task 4: Ligar, desligar e linha de comando

**Files:** Create `src/vm.rs`; modify `src/main.rs`.

**Interfaces:** Consumes Tarefas 1 a 3. Produces:
- `enum Estado { Desligada, Ligada }`, `estado(&Caminhos) -> Estado` (conexão QMP, não existência do arquivo)
- `iniciar(&Config, &Caminhos, &Midia, tela: bool) -> Result<()>`
- `desligar(&Caminhos, prazo: Duration) -> Result<()>`
- `esperar_rdp(porta: u16, prazo: Duration) -> Result<()>`

O redirecionamento do QEMU aceita TCP antes de o Windows subir. `esperar_rdp` envia um pedido X.224 e só aceita resposta iniciada por `0x03`.

- [x] **Step 1: Testes que falham**

```rust
#[test] fn socket_velho_conta_como_desligada() {
    drop(UnixListener::bind(p.runtime.join("qmp.sock")).unwrap());
    assert!(matches!(estado(&p), Estado::Desligada));
}
#[test] fn desligar_no_prazo_esgotado_avisa_e_nao_mata() {
    // servidor QMP falso aceita comandos e nunca encerra
    assert!(desligar(&p, Duration::from_millis(200)).is_err());
    assert_eq!(comandos_recebidos(), ["qmp_capabilities", "system_powerdown"]);
}
#[test] fn porta_aberta_sem_rdp_nao_basta() {
    // servidor TCP aceita e fecha sem responder
    assert!(esperar_rdp(porta, Duration::from_millis(300)).is_err());
}
```

- [x] **Step 2:** Implementar. `iniciar` valida a config, recusa VM ligada ou porta ocupada, liga o swtpm e depois o QEMU.
- [x] **Step 3:** Comandos: `instalar <ISO>`, `iniciar [--tela]`, `desligar`, `estado`. `instalar` verifica a ISO, cria a VM e abre a tela com as duas ISOs. `iniciar --tela` anexa a ISO de preparação.
- [x] **Step 4:** `cargo test` e `cargo clippy -- -D warnings` passam. Commit `feat: ciclo de vida da VM`.

### Desvios das tarefas 1 a 4

- `janela iniciar --tela --iso <ISO>` foi acrescentado: sem ele, uma instalação interrompida não teria como continuar.
- O `swtpm` roda como processo filho, e não com `--daemon`, para ser encerrado se o QEMU falhar.
- O socket do TPM fica em `~/.local/share/janela/tpm`: o AppArmor do Ubuntu bloqueia o swtpm em `$XDG_RUNTIME_DIR/janela`.

### Task 5: Abrir um programa como janela

**Files:** Create `src/rdp.rs`; modify `src/main.rs`.

**Interfaces:** Consumes `Config`, `iniciar`, `esperar_rdp`. Produces:
- `enum Cliente { Ironrdp, Freerdp }`
- `comando(Cliente, &Config, programa: &str) -> Result<Command>`
- CLI: `janela abrir --cliente <ironrdp|freerdp> <programa>` (cliente obrigatório nesta etapa)

- [x] **Step 1:** Instalar com `cargo install ironrdp-viewer --version 0.2.0 --locked`. Ler `ironrdp-viewer --help` e `xfreerdp3 /help` e anotar em `docs/teste-clientes.md` as opções de RemoteApp, certificado e entrada de senha.
- [x] **Step 2: Testes que falham**

```rust
#[test] fn programa_com_espaco_e_um_argumento_so() {
    let prog = r"C:\Program Files\Microsoft Office\root\Office16\WINWORD.EXE";
    assert_eq!(args(Cliente::Freerdp, prog).iter().filter(|a| a.contains(prog)).count(), 1);
}
#[test] fn conecta_so_no_localhost() {
    for c in [Cliente::Ironrdp, Cliente::Freerdp] {
        assert!(args(c, "notepad.exe").iter().any(|a| a.contains("127.0.0.1")));
    }
}
#[test] fn recusa_quebra_de_linha() {
    assert!(comando(Cliente::Ironrdp, &cfg(), "a\nb").is_err());
}
#[test] fn usuario_vazio_e_erro() { assert!(comando(Cliente::Freerdp, &sem_usuario(), "x").is_err()); }
```

- [x] **Step 3:** Implementar com as opções anotadas. FreeRDP recebe pastas, área de transferência, som e certificado `tofu`. A senha é pedida pelo próprio cliente no terminal.
- [x] **Step 4:** `cargo test` passa. Commit `feat: abrir programa como janela`.

### Task 6: Teste real

**Files:** Modify `docs/teste-clientes.md`; create `README.md`.

Depende do usuário: ISO do Windows Pro, 80 GB livres, senha do `sudo` e licenças.

- [ ] **Step 1:** Usuário executa `sudo apt install qemu-system-x86 qemu-utils swtpm ovmf freerdp3-x11`. Conferir que os arquivos OVMF da Tarefa 2 existem.
- [ ] **Step 2:** `janela instalar <ISO>`; usuário instala o Windows com conta que tenha senha, executa `preparar.cmd` como administrador, instala o Office e preenche `usuario` na config.
- [ ] **Step 3:** `ss -ltn` mostra a porta 33890 só em `127.0.0.1`.
- [ ] **Step 4:** Abrir `notepad.exe` e depois o Word nos dois clientes. Preencher uma tabela com cada critério da etapa 1 do desenho, com resultado e observação.
- [ ] **Step 5:** `janela desligar` encerra o Windows normalmente; ligar de novo e reabrir o Word.
- [ ] **Step 6:** Registrar a escolha do cliente e sua razão no desenho. `README.md` com requisitos e os cinco comandos. Commit `docs: resultado do teste dos clientes`.
