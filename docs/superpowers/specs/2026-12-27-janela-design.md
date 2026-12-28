# janela: programas do Windows como janelas do Ubuntu

Data: 2026-12-27. Uso pessoal. Nome provisório.

## Intenção

Usar o Microsoft Office licenciado no Ubuntu sem Wine. O usuário instala o Windows
por uma ISO, instala programas nele, e cada programa ganha atalho e janela própria
no GNOME.

## Objetivos

- Criar e instalar uma VM Windows a partir de uma ISO.
- Publicar os programas do Menu Iniciar do Windows no menu do Ubuntu, com ícone.
- Clicar no atalho liga a VM, se preciso, e mostra só a janela do programa.
- Abrir `.docx`, `.xlsx` e outros tipos associados com dois cliques.
- Ajustes gráficos com as opções da tabela abaixo.

## Fora do escopo

- Escrever um hipervisor ou emulador próprio.
- Reimplementar ou modificar o Office; fornecer ou contornar licenças.
- Mais de uma VM. Jogos e 3D pesado na primeira versão.

## Seria um fracasso se

- Digitar em português com acentos não funcionasse bem no Word.
- Uma ação do programa apagasse o disco da VM ou documentos sem confirmação.
- O Windows ficasse acessível pela rede local.

## Restrições

- Ubuntu 26.04, GNOME em Wayland, i5-10600K (12 threads), 45 GB de RAM, RTX 5070 Ti.
- Windows Pro, com licença própria: o Home não aceita conexões RDP.
- Conta do Windows com senha: contas só com PIN não entram por RDP.
- Disco da VM: 80 GB por padrão. Em 2026-12-27 havia 33 GB livres.

## Abordagens

1. **Rust + QEMU/KVM + RDP (escolhida).** O QEMU emula o hardware; o Rust cuida de
   configuração, ciclo de vida, atalhos, janelas e Ajustes.
2. **Hipervisor próprio em Rust.** Exigiria refazer UEFI, TPM, vídeo e disco, sem
   ganho para o usuário.
3. **WinApps ou WinBoat.** Mais rápido, mas não é o programa próprio pedido.

Exibição: **IronRDP como principal, FreeRDP como reserva.** O IronRDP é em Rust e
integrável como biblioteca, mas seu suporte a janelas separadas é de dezembro de 2026.
No Linux, o `ironrdp-viewer` 0.2.0 não documenta pastas compartilhadas nem área de
transferência. A biblioteca já tem a base de pastas para Linux; a área de transferência
teríamos de integrar. O FreeRDP oferece as duas. A etapa 1 confirma ou inverte a ordem.
SPICE, VNC e Looking Glass mostram a área de trabalho inteira.

## Desenho

- **Configuração:** um arquivo TOML em `~/.config/janela/config.toml`. Linha de comando
  e Ajustes usam o mesmo arquivo e a mesma validação.
- **VM:** QEMU com KVM, UEFI, Secure Boot e TPM (`swtpm`). Disco NVMe e rede e1000e,
  que o Windows reconhece sem driver extra. Controle por QMP em socket local.
- **Preparação do Windows:** uma ISO gerada pelo `janela` traz um script que o usuário
  executa uma vez como administrador. Ele ativa RDP e RemoteApp.
- **Janelas:** RDP somente em `127.0.0.1`. Cliente isolado para permitir a troca.
- **Atalhos:** o Windows informa os itens do Menu Iniciar; o `janela` cria arquivos
  `.desktop` em `~/.local/share/applications` e só remove os que ele mesmo criou.
- **Senha:** nunca em argumento de processo, log ou TOML. Na etapa 1 o cliente pergunta;
  na etapa 2 ela vai para o chaveiro do GNOME.

## Ajustes

| Seção | Opções |
|---|---|
| Sistema | CPUs, RAM, ligar com o Ubuntu, desligar quando ocioso |
| Disco | tamanho (só cresce), local do arquivo, snapshots |
| Vídeo | GPU virtual ou RTX dedicada, escala, monitores |
| Integração | pastas, área de transferência, som, microfone, impressoras, USB |
| Rede | NAT, sem internet, portas |
| Aplicativos | quais viram atalho, quais tipos de arquivo abrem |
| Avançado | TPM, Secure Boot, argumentos extras do QEMU |

CPU, RAM, vídeo e rede valem na próxima vez que a VM ligar.

## Etapas

Cada etapa funciona sozinha e tem plano próprio.

1. **Base e teste do Word:** instalar o Windows, abrir um programa como janela e
   comparar IronRDP com FreeRDP. Decide se o projeto segue neste desenho.
2. **Atalhos:** Menu Iniciar, ícones, associação de arquivos, chaveiro.
3. **Ajustes:** interface GTK4/libadwaita com a tabela acima, menos a GPU dedicada.
4. **RTX dedicada:** exige ativar o vídeo integrado na BIOS e ligar o monitor à
   placa-mãe. O Ubuntu perde a RTX enquanto a VM a usa. Não há fração de GPU.

## Critérios da etapa 1

Comparar no Word, em cada cliente: `ação, você, à, ü`; nitidez do texto; menus e caixas
de diálogo; mover e redimensionar; copiar e colar nos dois sentidos; abrir e salvar um
arquivo em Documentos; som; reconexão.
Se nenhum servir, o desenho volta a ser discutido antes da etapa 2.

## Decisões minhas, para conferir

- Pastas compartilhadas por padrão: Documentos e Downloads, e não a pasta pessoal
  inteira, para o Windows não alcançar chaves SSH e senhas de navegador.
- Padrões da VM: 6 CPUs, 8 GB de RAM, 80 GB de disco.
- Atalhos e Ajustes ficam depois do teste do Word.
