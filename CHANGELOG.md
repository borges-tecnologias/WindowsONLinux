# Histórico de mudanças

As versões seguem o [versionamento semântico](https://semver.org/lang/pt-BR/). Mudanças ainda não
publicadas entram em "Não publicado".

## Não publicado

## 0.15.4 - 2026-12-29

### Adicionado

- A barra de título da janela principal mostra a versão instalada.

## 0.15.3 - 2026-12-29

### Corrigido

- Depois de uma atualização, a barra flutuante aberta passa sozinha para a versão nova.

## 0.15.2 - 2026-12-28

### Adicionado

- **Em todas as áreas de trabalho**, nos Ajustes da barra flutuante.

### Mudado

- O botão direito na barra abre os Ajustes dela, no lugar do menu do GNOME, que tinha um "Sempre no topo" à parte.

### Corrigido

- **Ocultar sob janelas** já vale antes de entrar de novo no Ubuntu: as outras janelas passam por cima da barra. A volta
  com o mouse continua dependendo da extensão.

## 0.15.1 - 2026-12-28

### Mudado

- A barra flutuante abre junto com a janela principal. Para desligar, use **Abrir junto com o aplicativo** nos Ajustes
  da barra.

## 0.15.0 - 2026-12-28

### Adicionado

- Comportamento da barra flutuante, nos Ajustes dela: sempre no topo, ocultar sob janelas ou exibir só com o
  mouse. Oculta, ela volta ao passar o mouse no lugar dela e deixa os cliques passarem para a janela de baixo.
- Uma pequena extensão do GNOME, `barra@janela`, que os dois modos novos usam. Só é ativada ao escolher um deles, e o
  GNOME a carrega depois de sair da conta do Ubuntu e entrar de novo.

## 0.14.0 - 2026-12-28

### Adicionado

- Ajustes da barra flutuante, pela engrenagem na barra ou pelo ícone na barra superior: exibir ou não, tamanho,
  transparência, permitir redimensionar e zerar a configuração.
- Puxar a borda direita da barra muda a largura dela.

### Corrigido

- O percentual do processador fica no meio do quadro dele, mesmo com o gráfico ainda vazio.

## 0.13.2 - 2026-12-28

### Mudado

- Na barra flutuante, o percentual do processador fica no centro do gráfico.

## 0.13.1 - 2026-12-28

### Mudado

- Os cartões de memória e disco mostram o percentual usado e o livre.
- Com o Windows ligado desde antes da 0.13.0, eles avisam que é preciso desligá-lo e ligá-lo para ver os dados.

## 0.13.0 - 2026-12-28

### Adicionado

- **Cartões** na janela principal com processador, memória, disco C: e sistema do Windows, atualizados a cada 2 segundos.
- **Barra flutuante** no menu ⋯: gráfico do processador, memória e disco do Windows, com Pausar, Hibernar, Reiniciar,
  Desligar e Modo Live. **Ocultar** a deixa como um ícone na barra superior do Ubuntu.

## 0.12.0 - 2026-12-28

### Adicionado

- **Modo Live** no menu ⋯: a área de trabalho inteira do Windows, em janela ou em tela cheia, sem desligar nada. Ao
  fechar, os programas voltam às janelas deles.
- Ícone vermelho ao lado de **Desligar**, quando o Windows está ligado: força o desligamento na hora, como tirar
  da tomada. Pede confirmação, porque pode perder dados.

### Corrigido

- **Desligar** podia só acender a tela do Windows ou suspendê-lo. Agora o app fecha os programas, que podem perguntar
  se você quer salvar, e desliga o Windows por dentro.

## 0.10.1 - 2026-12-28

### Mudado

- Quando o GitHub limita as consultas, **Verificar atualizações** explica o motivo e quando tentar de novo, no
  lugar de "error: 403".

## 0.10.0 - 2026-12-28

### Mudado

- Tela principal redesenhada: as ferramentas do Windows ficam em blocos compactos no topo, e os programas, numa
  grade separada. Um ponto ao lado do estado mostra se o Windows está ligado.
- A janela abre maior, e o tema preto passou a um cinza-escuro mais claro, com um degradê suave no fundo.
- Ícone novo do app: duas janelas sobrepostas, no lugar da porta.

### Corrigido

- Alguns programas apareciam com um ícone minúsculo dentro de uma moldura.

## 0.9.1 - 2026-12-28

### Corrigido

- As janelas ficavam pretas depois de um pedido de administrador. O app agora reconecta sozinho.
- **Executar (Win+R)** abria com textos errados, como "RunDLL". Agora se chama só **Executar**.
- O Windows podia suspender por falta de uso, e nenhum programa abria mais.

### Mudado

- **PowerShell (Admin)** e **Prompt de Comando (Admin)** agora se chamam só **PowerShell** e **Prompt de
  Comando**. Continuam abrindo como administrador.

## 0.9.0 - 2026-12-28

### Adicionado

- No começo da lista de programas: **Configurações**, **Explorador de Arquivos**, **Este Computador**,
  **PowerShell (Admin)**, **Prompt de Comando (Admin)** e **Executar (Win+R)**, todos do Windows.

### Corrigido

- Programas que pedem administrador, como instaladores, abriam de novo depois de cada resposta ao pedido.

## 0.8.0 - 2026-12-28

### Adicionado

- Ao abrir, o app consulta a última versão no GitHub e mostra uma faixa se houver uma mais nova.
- **Atualização** nos Ajustes, com **Verificar atualizações** e **Atualizar**, que baixa, confere, instala e
  reabre o app.
- **Ejetar** na ISO dos drivers, mesmo com o Windows ligado.

### Corrigido

- Programas abertos durante uma atualização do app continuam achando o comando `windows`.

## 0.7.1 - 2026-12-28

### Corrigido

- O botão **Baixar** dos drivers VirtIO abria um site que podia bloquear o download. Agora usa uma cópia da
  ISO oficial.

## 0.7.0 - 2026-12-28

### Adicionado

- **Vídeo** nos Ajustes: ISO dos drivers VirtIO e **Resolução ajustável**, para mudar a resolução da área de
  trabalho do Windows.

## 0.6.0 - 2026-12-28

### Adicionado

- Barra de progresso, percentual, GB e tempo restante ao exportar e importar, no app e no terminal.
- Botão **Cancelar** na exportação e na importação. Apaga só o arquivo incompleto; o Windows não muda.
- Licença MIT, e os avisos de licença das bibliotecas no pacote.

## 0.5.0 - 2026-12-28

### Adicionado

- **Exportar Windows (backup)…** e **Importar Windows (backup)…** no menu do app, e os comandos
  `windows exportar` e `windows importar`. O backup é um arquivo só, conferido no final. A importação guarda
  o Windows atual em vez de apagá-lo.

### Mudado

- O Windows não liga enquanto uma operação no disco está em andamento.

## 0.4.2 - 2026-12-28

### Mudado

- **Reparar Windows…** agora abre uma página inteira, igual à de instalação, em vez de um aviso pequeno.

## 0.4.1 - 2026-12-28

### Corrigido

- A janela "Reparar o Windows?" piscava sem parar e não deixava clicar.

## 0.4.0 - 2026-12-27

### Adicionado

- Botão **Procurar…** e comando `windows procurar`, para escolher um programa dentro do Windows.
- **Instalar Windows…** ou **Reparar Windows…** no menu do app, conforme já exista ou não um Windows, e o
  comando `windows reparar <ISO>`.
- Tema preto suave, que é o padrão, e tema branco. O botão de sol e lua no topo do app troca entre eles.

### Corrigido

- O teclado brasileiro era tratado como americano: `:`, `ç` e acentos saíam errados.

### Mudado

- "Procurar programas novos" agora se chama "Atualizar a lista de programas".

## 0.3.0 - 2026-12-27

### Adicionado

- Botão **Executar…** e comando `windows executar`, para abrir um programa pelo caminho.
- `.exe`, `.msi`, `.msix`, `.appx`, `.bat`, `.reg`, `.vbs` e `.lnk` abrem no Windows com dois cliques.

### Mudado

- O app agora se chama Windows, e o comando `janela` virou `windows`. A VM, a configuração e a senha
  continuam no mesmo lugar.

## 0.2.0 - 2026-12-27

### Adicionado

- App Janela: grade com os programas do Windows, botão de ligar e desligar e instalação pela ISO.
- Ícone próprio.

### Mudado

- Os Ajustes agora são abertos pela engrenagem do app Janela, e não por um item separado no menu.
  O comando `janela ajustes` continua igual.
- `janela` sem comando abre o app.

## 0.1.0 - 2026-12-27

Primeira versão.

### Adicionado

- Criação da VM Windows a partir de uma ISO, com UEFI, Secure Boot e TPM 2.0.
- ISO de preparação que ativa RDP e RemoteApp no Windows Pro.
- Programas do Windows em janelas próprias, pelo FreeRDP. O IronRDP pode ser usado com `--cliente`.
- Atalhos com o ícone original, criados a partir dos programas do Menu Iniciar.
- Documentos do Word, Excel e PowerPoint com dois cliques.
- Senha do Windows no chaveiro do GNOME.
- Janela de Ajustes em GTK4: sistema, disco, snapshots, integração, aplicativos, rede e avançado.
- Desligamento quando ocioso e início com o Ubuntu.
- Pacote `.deb`.

### Corrigido durante o desenvolvimento

- Socket do TPM em local bloqueado pelo AppArmor.
- As duas ISOs no mesmo canal IDE, o que impedia a VM de ligar.
- Ícone errado no Dock com dois ou mais programas abertos.
- Erro sem explicação quando o Windows recusa a conexão, por exemplo durante uma atualização.

### Ainda sem teste no Windows real

- Aumentar, mudar de lugar e restaurar snapshots do disco (testados só num disco vazio).
- Som, microfone, impressoras, escala e desligamento quando ocioso.
- `janela desligar` com o Windows instalado.
