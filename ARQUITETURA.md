# Arquitetura

O `windows` é um único binário Rust que coordena programas prontos. Ele não emula hardware nem
implementa RDP.

```
atalho .desktop ─► windows abrir word doc.docx
                      │
                      ├─ vm.rs ──► swtpm + QEMU/KVM ──► Windows Pro
                      │              controle por QMP        ▲
                      ├─ rdp.rs ─► xfreerdp3 ── RDP em 127.0.0.1
                      │              │
                      └─ dock.rs ◄── janelas X11 (XWayland) no GNOME
```

## Módulos

| Arquivo | Responsabilidade |
|---|---|
| `src/main.rs` | linha de comando, notificação de erros, vigia de ociosidade |
| `src/config.rs` | `Config` (TOML), validação, `Host`, `Caminhos` |
| `src/qemu.rs` | monta os argumentos do QEMU e do swtpm; funções puras |
| `src/preparo.rs` | cria disco e UEFI; gera a ISO PREPARAR |
| `src/vm.rs` | liga, desliga, estado, espera do RDP, trava de uso |
| `src/rdp.rs` | argumentos do cliente RDP, senha, caminhos do Windows, códigos de saída |
| `src/atalhos.rs` | lista programas, grava `.desktop`, associa tipos de arquivo |
| `src/dock.rs` | corrige a `WM_CLASS` de cada janela |
| `src/disco.rs` | aumentar, copiar e snapshots |
| `src/painel.rs` | app Windows: programas, estado, instalação e acesso aos Ajustes |
| `src/atualizacao.rs` | consulta a última Release no GitHub e instala o `.deb` |
| `src/backup.rs` | exporta e importa a VM inteira num `.tar.zst` |
| `src/tema.rs` | cores preta e branca, acima do tema do GNOME |
| `src/ajustes.rs` | janela de Ajustes, aberta pela engrenagem ou por `windows ajustes` |
| `dados/` | ícone e `.desktop` do app |
| `windows/preparar.ps1` | roda uma vez no Windows: ativa RDP, RemoteApp e firewall |
| `windows/procurar.ps1` | roda no Windows a cada `windows procurar`: escolhe e inicia um programa |
| `windows/listar.ps1` | roda no Windows a cada `windows atalhos`: programas e ícones |
| `empacotar.sh` | gera o `.deb` |

Os scripts de `windows/` são embutidos no binário com `include_str!`.

## Fluxos

**Instalar.** `criar_vm` reserva o disco com `create_new`, copia as variáveis UEFI e chama o `qemu-img`.
Depois a VM liga com duas ISOs: a do Windows em `ide.0` e a PREPARAR em `ide.1`.

**Abrir um programa.** Converte o arquivo para `\\tsclient\<pasta>\...`, liga a VM se preciso, espera uma
resposta RDP real, busca a senha no chaveiro e inicia o `xfreerdp3` com a senha pela entrada padrão.
Enquanto ele roda, `dock.rs` acompanha as janelas.

**Atualizar atalhos.** Abre o PowerShell como RemoteApp, compartilhando só a pasta `troca`. O script grava
`lista.json` e os PNGs ali. O app valida tudo e escreve os `.desktop`.

**Desligar quando ocioso.** Cada `abrir` mantém uma trava compartilhada em `uso.lock`. Ao terminar, inicia
um processo que espera o prazo e só desliga se ninguém tiver a trava, ninguém tiver usado a VM nesse
período e ela não estiver com `--tela`.

**App gráfico.** Há uma instância só, com o ID `br.janela.Janela`. Ele abre cada programa num processo
`windows abrir` separado, então fechar o app não fecha os programas.

**Executar.** `rdp::executar` decide como abrir: `.exe` direto, `.msi` pelo `msiexec` e o resto pelo
`explorer.exe`. `br.janela.Executar.desktop` recebe esses tipos com dois cliques.

**Procurar.** `windows/procurar.ps1` abre, pelo PowerShell, a janela "Abrir" do próprio Windows e inicia o arquivo
escolhido ali. O caminho nunca passa pelo Ubuntu.

**Pedido de administrador.** Durante o pedido, o Windows sai do modo de janelas separadas; na volta, o FreeRDP
executa de novo o programa da conexão. Sem cuidado, cada resposta gera outro pedido. `windows/abrir.ps1` recebe
um código por abertura e ignora as repetições. Vale para os atalhos de administrador e para `windows executar`;
os programas da lista abrem direto, porque o PowerShell atrasaria a abertura. O FreeRDP também deixa as janelas
pretas na volta: `dock.rs` percebe o fim da tela inteira, e `abrir_janela` reconecta com um comando vazio.

**Suspensão.** Com o driver VirtIO, o Windows passa a suspender por falta de uso e deixa de aceitar conexões. A VM
liga com `disable_s3`, e `garantir` acorda a que tiver sido ligada antes disso.

**Modo Live.** O Windows dá uma sessão à área de trabalho e outra aos programas, e só deixa uma conectada: a segunda
ouviria que "outro usuário está conectado". Por isso `rdp::abrir` derruba antes o cliente do outro modo, com KILL, para
não parecer que a pessoa fechou a janela. Ao fechar o Live, o app reconecta os programas que estavam abertos.

**Ocultar a barra sozinha.** No Wayland, um programa não vê as janelas dos outros nem o mouse fora das suas. Quem
responde é a extensão `dados/barra@janela`, pelo D-Bus do GNOME, com dois sim ou não: há janela em cima e o mouse está
ali. Sem resposta, a barra só deixa de ficar no topo, e as janelas passam por cima dela. Recolhida, ela continua aberta, transparente e sem receber cliques.

**Barra flutuante e cartões.** Os dois usam `medidas.rs`. A barra roda em outro processo, pelo X11: no Wayland, o GNOME não deixa um programa ficar por cima nem
escolher onde aparece. O ícone da barra superior é um StatusNotifierItem feito à mão em `bandeja.rs`, porque o GTK4 não
tem um. O processador é medido pelo tempo que o QEMU gasta; a memória vem do `virtio-balloon`, e o disco, do agente do
QEMU no Windows, por um socket na pasta privada do usuário. **Hibernar** usa esse agente, e não o `savevm` do QEMU, que
não aceita a memória do UEFI em formato raw. Se a memória ou os processadores mudarem, o Windows hibernado perde o
que estava aberto; por isso `pecas.json` guarda os da hibernação para a próxima ligação. `vm::acordar` continua uma VM pausada e acerta o relógio do Windows.

**Desligamento.** O botão de energia da VM (`system_powerdown`) faz o que o Windows decidir: com a tela apagada, só a
acende. E o `shutdown.exe` espera calado por um programa aberto, recusa com duas sessões, ou perde documentos com `/f`.
Por isso `windows/desligar.ps1` fecha cada programa como o X da janela, encerra a sessão do Live e só então desliga. O
desligamento por falta de uso desiste se há uma sessão do Live. O botão fica de reserva, com dois apertos. O `quit` do QEMU só existe no ícone
vermelho da janela principal, com confirmação: nenhuma outra parte do app pode usá-lo.

**Atualização.** O app lê `releases/latest` e só oferece um `.deb` deste repositório, para este processador, de
versão maior e com `digest`. O SHA-256 detecta download corrompido, mas a confiança é a da conta do GitHub: quem
a controla publica o pacote e o `digest`. A instalação usa `pkexec apt-get`, e o processo se troca pelo novo
com `exec`. A barra flutuante faz o mesmo ao notar que o arquivo do programa foi trocado. O pedido dos Ajustes passa pela janela principal, que recusa se houver outra operação.

**Backup.** Disco, UEFI e TPM só funcionam juntos, por isso vão no mesmo arquivo. A importação extrai numa
pasta ao lado, recusa links e discos que dependem de outro arquivo, e só então troca as pastas de nome.
`args_extras` do backup é ignorado, porque são argumentos livres do QEMU. `vm::reservar` impede que a VM
ligue durante operações no disco.

**Nome.** O app se chama Windows e o comando é `windows`. `janela` ficou como nome interno em pastas, IDs,
classes e chaveiro: trocá-lo exigiria mover a VM e salvar a senha de novo.

## Arquivos em uso

| Caminho | Conteúdo |
|---|---|
| `~/.config/janela/config.toml` | configuração |
| `~/.config/janela/barra.toml` | aparência da barra flutuante; separado porque os Ajustes do app regravam o `config.toml` inteiro |
| `~/.local/share/janela/` | disco, `uefi-vars.fd`, `tpm/`, `preparo.iso`, `atalhos.json`, `icones/`, `troca/`, `swtpm.log` |
| `$XDG_RUNTIME_DIR/janela/` | `qmp.sock`, `qemu.pid`, `uso.lock` |
| `~/.local/share/applications/` | `janela-<id>.desktop`, `br.janela.Executar.desktop`, `br.janela.Janela.desktop` (só sem o pacote) |
| Chaveiro | senha, com o atributo `aplicativo=janela` |

## Decisões e motivos

| Decisão | Motivo |
|---|---|
| QEMU/KVM em vez de hipervisor próprio | UEFI, TPM, vídeo e disco já prontos e mantidos |
| RDP em vez de SPICE, VNC ou Looking Glass | só o RDP entrega cada programa como janela separada |
| FreeRDP como padrão | no Linux, o `ironrdp-viewer` 0.2.0 não compartilha pastas |
| Disco NVMe e rede e1000e | o instalador do Windows reconhece os dois sem driver extra |
| Vídeo básico por padrão, VirtIO opcional | a VirtIO muda de resolução, mas exige driver no Windows; o básico é a volta segura |
| Uma ISO por canal IDE | cada canal do q35 aceita uma unidade |
| Socket do TPM em `~/.local/share` | o AppArmor do Ubuntu bloqueia o swtpm em `$XDG_RUNTIME_DIR/janela` |
| Resposta X.224, e não só porta aberta | o QEMU aceita a conexão antes de o Windows subir |
| Desligar sem forçar | forçar poderia corromper documentos |
| Classe da janela pelo final do título | o FreeRDP não informa de qual programa é cada janela |

**Uma conexão por usuário.** O Windows Pro mantém uma sessão. Cada `abrir` cria uma conexão, que assume
as janelas da anterior e dá a todas a mesma classe. Por isso existe o `dock.rs`, e por isso as janelas
somem por instantes. A solução definitiva seria um processo único com uma conexão só, provavelmente
usando as bibliotecas do IronRDP.

**Vírgulas e aspas no FreeRDP.** `/app:` separa subopções por vírgula. O caminho entre aspas duplas, como
última subopção, aceita vírgulas. Apóstrofos não têm escape que funcione, então são recusados.

## Segurança

- RDP e portas extras escutam só em `127.0.0.1`.
- A senha nunca vai em argumento, log ou TOML.
- O Windows é tratado como não confiável: nomes viram `id()` com `[a-z0-9-]`, ícones precisam ser PNG,
  e o `.desktop` chama `windows abrir <id>`, nunca um comando vindo do Windows.
- `caminho_windows` resolve links antes de verificar se o arquivo está numa pasta compartilhada.
- O Windows pode ler e alterar tudo nas pastas compartilhadas. Não compartilhe a pasta pessoal inteira.
- O certificado RDP usa confiança no primeiro uso (`/cert:tofu`).

## Levar para outro sistema

Só o Ubuntu 26.04 em x86_64 foi testado. O restante são orientações, não suporte existente.

### Pontos presos ao sistema

| Onde | O que depende | O que mudar |
|---|---|---|
| `qemu.rs`, `preparo.rs` | arquivos `/usr/share/OVMF/OVMF_*_4M*.fd` | nomes, pastas e formatos variam por distribuição |
| `qemu.rs` | `accel=kvm`, `q35`, `smm`, opções `hv_*` | acelerador e máquina da plataforma |
| `vm.rs` | `qemu-system-x86_64`, `/proc/<pid>/cmdline` | nome do binário e leitura de processos |
| `vm.rs`, `disco.rs`, `preparo.rs` | sockets Unix, `process_group`, `df`, `cp --sparse` | equivalentes da plataforma |
| `config.rs` | `/proc/meminfo`, `XDG_RUNTIME_DIR` | leitura de RAM e pasta de execução |
| `rdp.rs` | `xfreerdp3`, `secret-tool` | nome do cliente e chaveiro |
| `atalhos.rs`, `ajustes.rs` | `.desktop`, `xdg-mime`, `autostart` | menu e associações |
| `dock.rs` | X11/XWayland, instância `RAIL` | identificação das janelas |
| `preparo.rs`, `rdp.rs` | mensagens com `apt install` | gerenciador de pacotes |
| `empacotar.sh` | `dpkg-deb` | formato do pacote |

### Por destino

- **Debian e derivados:** o mais próximo. Confira os nomes dos pacotes e a versão do FreeRDP; o binário
  precisa se chamar `xfreerdp3`.
- **Fedora, Arch, openSUSE:** adapte os caminhos do OVMF, os nomes dos pacotes e o empacotamento. No Fedora,
  verifique também o SELinux com o swtpm.
- **KDE e outros ambientes:** `secret-tool` precisa de um serviço compatível com o Secret Service. Teste os
  ícones e as associações.
- **Linux ARM64:** exige Windows ARM, máquina `virt`, firmware AArch64 e outros dispositivos. É um porte.
- **macOS:** exige outro acelerador (`hvf`), Keychain, menu e identificação de janelas. É quase outro
  programa; só `config.rs` e parte de `rdp.rs` se aproveitam bem.
- **Windows:** não faz sentido, porque os programas já rodam nele.

### Ordem sugerida

1. Faça `cargo test` passar no destino.
2. Confirme à mão que o QEMU liga com os argumentos de `args_qemu`.
3. Instale o Windows e abra o `notepad.exe`.
4. Só depois adapte atalhos, ícones, associações e pacote.

Quando houver um segundo sistema funcionando, separe o que varia num módulo de plataforma. Antes disso,
seria abstração sem uso.

## Próximos passos possíveis

- Uma conexão RDP para todos os programas.
- RTX dedicada: exige vídeo integrado ativo na BIOS e o monitor ligado à placa-mãe.
- Comando de backup, USB e atualização automática dos atalhos.
