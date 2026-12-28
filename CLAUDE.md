# Instruções para agentes

Vale para Claude Code e OpenCode. O OpenCode lê este arquivo quando não existe um `AGENTS.md`; não crie
um segundo arquivo com o mesmo conteúdo.

`windows` mostra programas de uma VM Windows como janelas do Ubuntu. `janela` é só o nome interno de pastas e IDs.
Leia `ARQUITETURA.md` antes de mudar
`vm.rs`, `rdp.rs`, `dock.rs` ou os scripts de `windows/`.

## Comandos

```bash
cargo test                                      # não precisa de VM; usa qemu-img, xorriso e df
cargo clippy --all-targets -- -D warnings       # precisa passar sem avisos
cargo fmt
cargo build                                     # `cargo test` não atualiza target/debug/windows
./empacotar.sh                                  # .deb em target/
```

Compilar exige `libgtk-4-dev` e `libadwaita-1-dev`. Sem `sudo`, dá para baixá-los com `apt-get download`,
extrair com `dpkg -x` e apontar `PKG_CONFIG_PATH` para eles.

## Nunca faça

- Apagar, recriar ou sobrescrever `~/.local/share/janela`. É o Windows real do usuário, com Office ativado.
- Apagar `~/.local/share/janela.anterior-*`: é o Windows guardado por uma importação. Quem apaga é o usuário.
- Matar o processo do QEMU nem usar `quit` por QMP. Use `windows desligar`. O ícone vermelho do app usa `quit`,
  mas só quem clica é o usuário.
- Desligar a VM durante uma atualização do Windows.
- Pôr a senha em argumento, log, teste, commit ou configuração. Não peça a senha ao usuário: ele usa
  `windows senha`. O PIN do Windows não funciona no RDP.
- Abrir portas fora de `127.0.0.1`.
- Compartilhar a pasta pessoal inteira com o Windows.

## Antes de testar com o Windows real

`windows abrir`, `executar`, `procurar` e `atalhos` assumem a conexão e tiram da tela o que está aberto. Verifique primeiro
se há programas em uso e, se houver, pergunte:

```bash
pgrep -a xfreerdp3
```

Para testar a VM sem tocar na real, use outra pasta em `HOME` e em `XDG_RUNTIME_DIR`. A pasta de `HOME`
precisa ficar dentro da pasta pessoal, porque o AppArmor bloqueia o swtpm fora dela. Use também outra
`rdp_porta`.

## Convenções

- Código, comentários, mensagens e commits em português. Commits como `feat:`, `fix:` e `docs:`.
- A menor mudança que resolve. Sem dependência nova para poucas linhas nem abstração para uso futuro.
- Comentário só para o motivo que o código não mostra. Atalho com limite conhecido: `// shortcut: ...`.
- Programas externos por `Command` com argumentos separados, nunca por shell.
- Campo novo em `Config` precisa de `#[serde(default)]`, valor em `padrao`, validação e linha nos Ajustes.
  O `tema` é a exceção: fica no botão da janela principal. Sem o `default`, a configuração existente deixa de abrir.
- Todo dado vindo do Windows é não confiável. Valide antes de gravar no Ubuntu.
- Lógica nova leva teste. Funções que montam argumentos ficam puras, para testar sem VM.

## Armadilhas já encontradas

| Sintoma | Causa |
|---|---|
| swtpm não inicia | socket fora da pasta pessoal; veja `~/.local/share/janela/swtpm.log` |
| "bus supports only 1 units" | duas unidades no mesmo canal IDE |
| Saída 131 do FreeRDP | conexão recusada; o Windows pode estar se atualizando |
| Saída 132 ou 134 | usuário ou senha recusados |
| Porta aberta, mas nada conecta | o QEMU aceita antes de o Windows subir; use `esperar_rdp` |
| Ícone errado no Dock | conexão nova assumiu as janelas; veja `dock.rs` |
| `xdg-mime query` mostra o LibreOffice | resposta errada; confira com `gio mime <tipo>` |
| Teclado americano no Windows | no Wayland o FreeRDP detecta `us`; veja `rdp::teclado`. Vale só em sessão nova |
| Diálogo pisca sem parar | `AdwAlertDialog` com texto longo; crie sempre com `ajustes::dialogo` |
| Terminal preto ao rodar PowerShell | o Windows Terminal ignora `-WindowStyle Hidden`; use `conhost.exe --headless` |
| Programa abre de novo após o pedido de administrador | o FreeRDP repete o `/app`; use `rdp::abrir_uma_vez` |
| Janelas pretas após o pedido de administrador | o FreeRDP não as redesenha; `abrir_janela` reconecta |
| Porta aberta e estado `suspended` no QMP | o Windows suspendeu; `system_wakeup` no QMP o acorda |
| Barra sem memória nem disco | VM ligada antes da 0.13.0, ou Windows sem o virtio-win-guest-tools |
| Barra não se oculta sozinha | extensão `barra@janela` ainda não carregada; sair da conta e entrar de novo |
| Acentos quebrados no PowerShell | o script precisa ser gravado com BOM |

Para diagnosticar: `WLOG_LEVEL=INFO windows abrir notepad.exe`. Para ver a tela da VM sem interferir, use
o comando `screendump` do QMP em `$XDG_RUNTIME_DIR/janela/qmp.sock`.

## Ao terminar uma mudança

1. Rode testes, clippy e fmt.
2. Diga o que foi testado no Windows real e o que não foi.
3. Atualize `CHANGELOG.md` em "Não publicado" e `ARQUITETURA.md`, se uma decisão mudou.
4. Para publicar: aumente `version` no `Cargo.toml`, rode `cargo build`, feche a seção no `CHANGELOG.md`
   e rode `./empacotar.sh`. Crie a Release com a tag `vX.Y.Z` e o `.deb`, sem mudar o nome dele: é por ela que
   o app avisa e se atualiza.

## Recriar do zero

Siga esta ordem e só avance quando a etapa funcionar: `config` e `qemu` → `preparo` e `vm` → instalar o
Windows → `rdp` com o `notepad.exe` → `atalhos` e `dock` → arquivos com dois cliques → `ajustes` → `painel` → pacote.
O desenho original está em `docs/superpowers/specs/`; onde ele divergir, vale o `ARQUITETURA.md`.

Para outro sistema operacional, siga "Levar para outro sistema" em `ARQUITETURA.md`.
