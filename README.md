# janela

Programas do Windows em janelas próprias no Ubuntu, com atalho e ícone no menu.

O Windows roda numa máquina virtual (VM) QEMU/KVM e cada programa aparece no GNOME por RDP.
O `janela` não inclui o Windows nem o Office: você usa sua ISO e suas licenças.

## Requisitos

- Ubuntu 26.04, processador Intel/AMD de 64 bits com virtualização ativada na BIOS.
- Pelo menos 8 GB de RAM (o Ubuntu fica com 4 GB, e a VM usa no mínimo 4 GB).
- 80 GB livres, com os ajustes padrão.
- ISO e licença do Windows 11 **Pro**. O Home não aceita conexões RDP.

## Instalar

    sudo apt install ./janela_0.2.0_amd64.deb

O `apt` baixa as dependências. Para gerar o pacote, veja [Compilar](#compilar).

## Primeiro uso

1. Crie a VM e instale o Windows Pro na janela que abrir:

       janela instalar ~/Downloads/Win11.iso

   Pressione uma tecla no primeiro início. Nos reinícios seguintes, não pressione nada.
2. Use no Windows uma conta **com senha**. Só o PIN não serve para a conexão.
3. No Windows, abra a unidade **JANELA** e execute `preparar.cmd` como administrador. Reinicie.
4. No Ubuntu, abra `janela ajustes` e preencha o usuário em **Integração**.
5. Guarde a senha no chaveiro com `janela senha`.
6. Instale seus programas no Windows, feche-os e rode `janela atalhos`.

## O app Janela

Abra **Janela** no menu do Ubuntu ou rode `janela`. Nele você abre os programas, liga e desliga o Windows
e, pela **engrenagem**, chega aos Ajustes. O menu ao lado dela procura programas novos e mostra a área de
trabalho do Windows. Sem uma VM criada, o app oferece instalar o Windows a partir da ISO.

## Comandos

Tudo também funciona pelo terminal.

| Comando | O que faz |
|---|---|
| `janela` | abre o app |
| `janela instalar <ISO>` | cria a VM e abre o instalador do Windows |
| `janela iniciar` | liga a VM |
| `janela iniciar --tela` | liga mostrando a área de trabalho |
| `janela iniciar --tela --iso <ISO>` | retoma uma instalação interrompida |
| `janela abrir <programa> [arquivo]` | abre um atalho (`word`) ou programa (`notepad.exe`) |
| `janela atalhos` | atualiza os atalhos com os programas do Windows |
| `janela senha` | guarda a senha do Windows no chaveiro |
| `janela ajustes` | abre as configurações |
| `janela desligar` | pede ao Windows que desligue |
| `janela estado` | diz se a VM está ligada |

Arquivos `.docx`, `.doc`, `.xlsx` e `.xls` abrem no Office com dois cliques. Eles precisam estar numa
pasta compartilhada: Documentos e Downloads, por padrão.

## Seus dados

| Caminho | Conteúdo |
|---|---|
| `~/.local/share/janela/windows.qcow2` | disco do Windows |
| `~/.local/share/janela/uefi-vars.fd`, `tpm/` | inicialização e chaves; **não apague** |
| `~/.config/janela/config.toml` | configuração |

Para fazer backup, desligue o Windows e copie a pasta `~/.local/share/janela` inteira. Se você mudou o
disco de lugar nos Ajustes, copie-o também. Desinstalar o pacote não apaga a VM.

## Limitações

- Ao abrir outro programa, as janelas já abertas podem sumir por alguns segundos.
- Nomes com apóstrofo (`d'água.docx`) não abrem, por um limite do FreeRDP.
- Caixas de diálogo podem aparecer com o ícone de outro programa.
- Não há RTX dedicada, USB nem escolha de monitores. Não serve para jogos ou 3D pesado.

## Problemas comuns

| Sintoma | O que fazer |
|---|---|
| "o Windows não aceitou a conexão" | O Windows pode estar se atualizando. Espere sem desligar a VM. |
| "o Windows recusou o usuário ou a senha" | Rode `janela senha`. Use a senha da conta, não o PIN. |
| Nada abre depois de mudar a porta | Desligue e ligue o Windows. |
| Preciso ver a tela do Windows | `janela desligar` e depois `janela iniciar --tela`. |
| Outro erro de conexão | `WLOG_LEVEL=INFO janela abrir notepad.exe` mostra o log. |

## Compilar

Exige Rust 1.89 ou mais novo.

    sudo apt install build-essential dpkg-dev pkg-config libgtk-4-dev libadwaita-1-dev \
      qemu-utils xorriso
    cargo test
    ./empacotar.sh          # gera target/janela_<versão>_<arquitetura>.deb

Para outro sistema operacional, veja "Levar para outro sistema" em [ARQUITETURA.md](ARQUITETURA.md).

## Documentação

- [ARQUITETURA.md](ARQUITETURA.md): como funciona e por quê.
- [CLAUDE.md](CLAUDE.md): instruções para Claude Code e OpenCode.
- [INSTRUCOES.md](INSTRUCOES.md): passo a passo para recriar, melhorar e compilar com um agente.
- [CHANGELOG.md](CHANGELOG.md): o que mudou em cada versão.
