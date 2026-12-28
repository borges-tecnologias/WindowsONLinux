# WindowsONLinux

Programas do Windows em janelas próprias no Ubuntu, com atalho e ícone no menu.

O Windows roda numa máquina virtual (VM) QEMU/KVM e cada programa aparece no GNOME por RDP.
O app não inclui o Windows nem o Office: você usa sua ISO e suas licenças.

# Prints

<img width="1805" height="1015" alt="image" src="https://github.com/user-attachments/assets/f25b6cbe-8f5f-467b-a73e-ab139f1b0d94" />

<img width="3440" height="1440" alt="image" src="https://github.com/user-attachments/assets/a8ff6a7c-9e8b-486b-8476-19b035e8ecfa" />

<img width="745" height="499" alt="image" src="https://github.com/user-attachments/assets/c342be92-ad02-4204-a0ee-186bfaeb2b7e" />

<img width="745" height="499" alt="image" src="https://github.com/user-attachments/assets/f2e3e465-5751-4f7c-962f-f353179aac34" />

<img width="745" height="499" alt="image" src="https://github.com/user-attachments/assets/0d79d526-eeb7-4fd8-ad8b-b968e572a179" />

<img width="3440" height="1205" alt="image" src="https://github.com/user-attachments/assets/0527521d-74f4-48a0-9689-055044988d5c" />


## Requisitos

- Ubuntu 26.04, processador Intel/AMD de 64 bits com virtualização ativada na BIOS.
- Pelo menos 8 GB de RAM (o Ubuntu fica com 4 GB, e a VM usa no mínimo 4 GB).
- 80 GB livres, com os ajustes padrão.
- ISO e licença do Windows 11 **Pro**. O Home não aceita conexões RDP.

## Instalar

Baixe o `.deb` em [Releases](https://github.com/borges-tecnologias/WindowsONLinux/releases/latest) e, na pasta
dele, rode:

    sudo apt install ./windows_0.15.2_amd64.deb

O `apt` baixa as dependências. Para gerar o pacote, veja [Compilar](#compilar).

## Primeiro uso

1. Crie a VM e instale o Windows Pro na janela que abrir:

       windows instalar ~/Downloads/Win11.iso

   Pressione uma tecla no primeiro início. Nos reinícios seguintes, não pressione nada.
2. Use no Windows uma conta **com senha**. Só o PIN não serve para a conexão.
3. No Windows, abra a unidade **PREPARAR** e execute `preparar.cmd` como administrador. Reinicie.
4. No Ubuntu, abra `windows ajustes` e preencha o usuário em **Integração**.
5. Guarde a senha no chaveiro com `windows senha`.
6. Instale seus programas no Windows, feche-os e rode `windows atalhos`.

## O app Windows

Abra **Windows** no menu do Ubuntu ou rode `windows`. Nele você abre os programas, liga e desliga o Windows
e, pela **engrenagem**, chega aos Ajustes. O menu ao lado dela atualiza a lista de programas e mostra a área de
trabalho do Windows. Sem uma VM criada, o app oferece instalar o Windows a partir da ISO.

Os primeiros da lista são do próprio Windows: **Configurações**, **Explorador de Arquivos**, **Este Computador**,
**PowerShell**, **Prompt de Comando** e **Executar**. O PowerShell e o Prompt abrem como administrador: o pedido de
permissão do Windows ocupa a tela inteira até você responder, e depois as janelas somem por alguns segundos.
Para esconder algum, use **Aplicativos** nos Ajustes.

**Modo Live**, no menu ⋯, mostra a área de trabalho inteira do Windows, em janela ou em tela cheia, sem desligar
nada. Ctrl+Alt+Enter alterna entre as duas. Os programas abertos no Ubuntu somem enquanto ele está aberto e voltam
quando você o fecha. O que você abrir dentro dele continua lá para a próxima vez, até o Windows desligar.

Os **cartões** no alto da janela mostram o processador, a memória, o disco e a situação do Windows, em tempo real.

**Barra flutuante**, que abre junto com o app e também está no menu ⋯, fica por cima das outras janelas e mostra o processador, a memória e o disco do
Windows. Arraste-a para onde quiser. **Ocultar** deixa só o ícone na barra superior do Ubuntu; clique nele para trazer
a barra de volta. A engrenagem **Ajustes**, também no menu desse ícone e no botão direito na barra, muda o tamanho e a transparência, exibe ou oculta
a barra e zera a configuração. Em **Comportamento**, ela pode sumir quando outra janela ocupa o lugar dela e voltar ao
passar o mouse ali; na primeira vez, saia da sua conta do Ubuntu e entre de novo. Para mudar a largura, puxe a borda direita. Na barra você também pode:

- **Pausar**: congela o Windows, mas a memória continua ocupada. Abrir um programa já o faz continuar;
- **Hibernar**: guarda tudo o que está aberto e desliga. Ao ligar, seus programas voltam como estavam. Mudanças de
  processador e memória nos Ajustes esperam a próxima vez que você o desligar;
- **Reiniciar**, **Desligar** e ir para o **Modo Live**.

A memória, o disco e a hibernação precisam do `virtio-win-guest-tools.exe`, da ISO dos drivers, instalado no Windows.

O botão **Procurar…** mostra as pastas de dentro do Windows: o programa escolhido abre no Ubuntu.

O botão **Executar…** abre um programa pelo caminho: `C:\Pasta\programa.exe`, `notepad.exe` ou um arquivo
do Ubuntu que esteja numa pasta compartilhada.

O botão de sol e lua troca entre o tema preto e o branco.

No menu, **Instalar Windows…** aparece se ainda não há Windows, e **Reparar Windows…**, se já há. Os dois pedem
a ISO. O reparo é feito pelo instalador da Microsoft e mantém programas e documentos, desde que você confirme
"Manter arquivos pessoais e aplicativos".

## Atualizar o app

Ao abrir, o app consulta a última versão neste repositório e avisa se houver uma mais nova. O botão
**Atualizar**, na faixa ou em **Ajustes → Sistema → Atualização**, baixa o pacote, confere o SHA-256 informado
pelo GitHub, instala e reabre o app. O Ubuntu pede a senha de administrador. O Windows continua ligado.

A versão 0.7.1 e as anteriores não têm esse botão: instale o `.deb` mais novo uma vez.

## Mudar a resolução

O vídeo básico da VM não muda de resolução. Isto vale para **Mostrar a área de trabalho**; os programas
abertos no Ubuntu já seguem o seu monitor.

1. Em **Ajustes → Sistema → Vídeo**, baixe a ISO `virtio-win` e selecione-a em **Escolher…**. Isso também liga
   **Resolução ajustável (VirtIO)**.
2. Crie um snapshot em **Ajustes**, com o Windows desligado.
3. No menu do app, abra **Mostrar a área de trabalho**.
4. No Windows, abra a unidade `virtio-win`, execute `virtio-win-guest-tools` e reinicie.
5. Mude a resolução em **Configurações → Sistema → Tela**.
6. Se quiser, use **Ejetar** ao lado da ISO. O driver já instalado continua funcionando.

**Baixar** usa uma cópia da ISO 0.1.302 do
[Fedora](https://fedorapeople.org/groups/virt/virtio-win/direct-downloads/stable-virtio/). Para conferir,
`sha256sum virtio-win.iso` deve mostrar
`303f7ae40dad495d6ae474fdc571df58958a4dbc5c37a522d80f9a203867949d`.

Se a tela ficar preta, desligue o Windows e a opção **Resolução ajustável (VirtIO)**.

## Arquivos do Windows

Com dois cliques, `.exe`, `.msi`, `.msix`, `.appx`, `.bat`, `.reg`, `.vbs` e `.lnk` abrem no Windows. Outros
programas, como o Winebottle, continuam em **Abrir com**. O arquivo precisa estar numa pasta compartilhada;
veja **Integração** nos Ajustes. Para desligar um tipo, use a mesma página. `.cmd`, `.com` e `.ps1` são
texto comum para o Ubuntu: abra-os pelo **Executar…**.

Um programa executado assim tem acesso às pastas compartilhadas. Só abra arquivos em que você confia.

## Comandos

Tudo também funciona pelo terminal.

| Comando | O que faz |
|---|---|
| `windows` | abre o app |
| `windows instalar <ISO>` | cria a VM e abre o instalador do Windows |
| `windows reparar <ISO>` | reinicia com a ISO conectada, para reparar o Windows |
| `windows exportar <arquivo>` | faz backup do Windows inteiro |
| `windows importar <arquivo>` | restaura um backup e guarda o Windows atual |
| `windows iniciar` | liga a VM |
| `windows live` | mostra a área de trabalho sem desligar; `--tela-cheia` ocupa a tela toda |
| `windows barra` | mostra a barra flutuante |
| `windows iniciar --tela` | liga mostrando a área de trabalho |
| `windows iniciar --tela --iso <ISO>` | retoma uma instalação interrompida |
| `windows abrir <programa> [arquivo]` | abre um atalho (`word`) ou programa (`notepad.exe`) |
| `windows executar <arquivo ou caminho>` | executa um `.exe`, `.msi` ou outro arquivo no Windows |
| `windows procurar` | escolhe um programa navegando pelas pastas do Windows |
| `windows atalhos` | atualiza os atalhos com os programas do Windows |
| `windows senha` | guarda a senha do Windows no chaveiro |
| `windows ajustes` | abre as configurações |
| `windows desligar` | fecha os programas e desliga; se algum perguntar, salve |
| `windows estado` | diz se a VM está ligada |

Arquivos `.docx`, `.doc`, `.xlsx` e `.xls` abrem no Office com dois cliques. Eles precisam estar numa
pasta compartilhada: Documentos e Downloads, por padrão.

## Seus dados

| Caminho | Conteúdo |
|---|---|
| `~/.local/share/janela/windows.qcow2` | disco do Windows |
| `~/.local/share/janela/uefi-vars.fd`, `tpm/` | inicialização e chaves; **não apague** |
| `~/.config/janela/config.toml` | configuração |

### Backup

No menu do app, **Exportar Windows (backup)…** grava num arquivo `.tar.zst` o Windows, os programas, os
documentos, os snapshots e a ativação. **Importar Windows (backup)…** restaura. Pelo terminal:

    windows exportar "/media/disco/Windows.tar.zst"
    windows importar "/media/disco/Windows.tar.zst"

- O Windows é desligado antes. **Cancelar** interrompe a qualquer momento sem mudar o Windows atual.
- O arquivo não é criptografado e contém as chaves do TPM: guarde-o num lugar seguro.
- A importação guarda o Windows atual em `~/.local/share/janela.anterior-<número>`. Apague essa pasta só
  depois de conferir o importado. Para voltar a ele, desligue o Windows, troque os nomes das pastas e copie
  `config-anterior.toml` para `~/.config/janela/config.toml`.
- CPU, memória, pastas compartilhadas e portas continuam as deste computador. A senha não vai no backup.
- Em outro computador, o Windows ou o Office podem pedir ativação de novo.
- Desinstalar o pacote não apaga a VM.

## Limitações

- Ao abrir outro programa, as janelas já abertas podem sumir por alguns segundos.
- Nomes com apóstrofo (`d'água.docx`) não abrem, por um limite do FreeRDP.
- Caixas de diálogo podem aparecer com o ícone de outro programa.
- Não há RTX dedicada, USB nem escolha de monitores. Não serve para jogos ou 3D pesado.

## Problemas comuns

| Sintoma | O que fazer |
|---|---|
| "o Windows não aceitou a conexão" | O Windows pode estar se atualizando. Espere sem desligar a VM. |
| "o Windows recusou o usuário ou a senha" | Rode `windows senha`. Use a senha da conta, não o PIN. |
| Nada abre depois de mudar a porta | Desligue e ligue o Windows. |
| Preciso ver a tela do Windows | Use o **Modo Live**. Se ele não conectar, `windows desligar` e depois `windows iniciar --tela`. |
| A resolução não muda | Veja [Mudar a resolução](#mudar-a-resolução). |
| Acentos ou `ç` errados | Desligue e ligue o Windows: uma sessão antiga mantém o teclado antigo. |
| Outro erro de conexão | `WLOG_LEVEL=INFO windows abrir notepad.exe` mostra o log. |

## Compilar

Exige Rust 1.89 ou mais novo.

    sudo apt install build-essential dpkg-dev pkg-config libgtk-4-dev libadwaita-1-dev \
      qemu-utils xorriso
    cargo test
    ./empacotar.sh          # gera target/windows_<versão>_<arquitetura>.deb

Para outro sistema operacional, veja "Levar para outro sistema" em [ARQUITETURA.md](ARQUITETURA.md).

## Documentação

- [ARQUITETURA.md](ARQUITETURA.md): como funciona e por quê.
- [CLAUDE.md](CLAUDE.md): instruções para Claude Code e OpenCode.
- [INSTRUCOES.md](INSTRUCOES.md): passo a passo para recriar, melhorar e compilar com um agente.
- [CHANGELOG.md](CHANGELOG.md): o que mudou em cada versão.

## Licença

[MIT](LICENSE). Windows e Office são marcas da Microsoft, que não tem relação com este projeto.
