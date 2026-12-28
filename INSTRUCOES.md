# Instruções: recriar, melhorar e compilar

Passo a passo para mexer no app Windows com o Claude Code ou o OpenCode, mesmo sem programar.
Para instalar e usar o programa, veja o [README.md](README.md).

## 1. Antes de começar

1. Copie a pasta do projeto inteira, com a pasta oculta `.git`, que guarda o histórico.
2. Faça backup da VM se for mexer no computador onde ela está: desligue o Windows e copie
   `~/.local/share/janela`.
3. Instale o Rust 1.89 ou mais novo, por <https://rustup.rs>.
4. Instale o que o projeto precisa para compilar (Ubuntu):

   ```bash
   sudo apt install git build-essential dpkg-dev pkg-config libgtk-4-dev libadwaita-1-dev \
     qemu-utils xorriso
   ```

5. Confira se está tudo certo. Os testes não ligam nem alteram a sua VM:

   ```bash
   cargo test
   ```

## 2. Abrir com um agente

Entre na pasta do projeto e abra um dos dois:

```bash
claude      # Claude Code
opencode    # OpenCode
```

Os dois leem o `CLAUDE.md`, com as regras do projeto. Comece sempre com este pedido:

> Leia o CLAUDE.md e o ARQUITETURA.md. Rode os testes e me diga se o projeto está funcionando antes de
> mudar qualquer coisa.

Nunca escreva sua senha ou PIN do Windows na conversa. Use `windows senha` no terminal.

## 3. Melhorar

Peça uma mudança por vez e diga como você vai saber que funcionou:

> Quero que [o que deve acontecer]. Hoje acontece [o que acontece]. Antes de mudar, explique em poucas
> linhas o que vai fazer. Depois rode os testes e diga o que não foi testado no Windows real.

Exemplos:

> Crie o comando `windows backup <pasta>`, que copia a VM desligada e confere a cópia no final.

> As janelas somem por alguns segundos quando abro outro programa. Estude uma conexão única, como o
> ARQUITETURA.md sugere, e me apresente um plano antes de escrever código.

Para corrigir um erro, copie a mensagem inteira. Se for de conexão, mande a saída deste comando, depois de
conferir que não há dados pessoais nela:

```bash
WLOG_LEVEL=INFO windows abrir notepad.exe
```

## 4. Compilar e gerar o instalador

```bash
cargo test
./empacotar.sh
sudo apt install ./target/windows_0.4.2_amd64.deb
windows
```

O último comando abre o app e atualiza os atalhos. Troque `0.4.2` pela versão gerada.

Para lançar uma versão nova, peça:

> Prepare a versão 0.5.0 seguindo "Ao terminar uma mudança" do CLAUDE.md.

## 5. Salvar a senha, testar e criar os atalhos

Faça isto depois de instalar o Windows e executar o `preparar.cmd`, como explica o [README.md](README.md).
Siga a ordem: os atalhos dependem da senha e da conexão.

1. **Informe o usuário do Windows.** Rode o comando e preencha o campo em **Integração**.
   No app Windows, os Ajustes ficam na engrenagem:

   ```bash
   windows ajustes
   ```

2. **Salve a senha.** Digite o comando exatamente assim, sem pôr a senha nele:

   ```bash
   windows senha
   ```

   Ele pergunta a senha em seguida, e nada aparece enquanto você digita. Use a senha da conta do Windows,
   não o PIN. Ela fica no chaveiro do GNOME. Se você trocar a senha no Windows, rode de novo.

3. **Teste a conexão** com o Bloco de Notas:

   ```bash
   windows abrir --cliente freerdp notepad.exe
   ```

   Ele deve abrir em janela própria, sem pedir senha. O `--cliente freerdp` é opcional, porque já é o padrão.

4. **Crie os atalhos.** Feche antes os programas do Windows, porque o comando tira as janelas da tela:

   ```bash
   windows atalhos
   ```

   Pode levar até 2 minutos. No fim, ele mostra a lista criada, e os programas aparecem no menu do Ubuntu.
   **Rode de novo sempre que instalar ou remover um programa no Windows**, como o Office.

5. **Abra pelo atalho**, no menu do Ubuntu ou no terminal:

   ```bash
   windows abrir word
   ```

| Se aparecer | Faça |
|---|---|
| "senha do Windows não salva" | `windows senha` |
| "o Windows recusou o usuário ou a senha" | confira o usuário nos Ajustes e rode `windows senha` |
| "o Windows não aceitou a conexão" | espere: o Windows pode estar se atualizando |
| "falta o secret-tool" | `sudo apt install libsecret-tools` |

## 6. Levar para outro sistema

Só o Ubuntu 26.04 em Intel/AMD de 64 bits foi testado. Trabalhe **no computador de destino**, com uma cópia
do projeto:

> Quero que este app funcione no [sistema e versão]. Siga "Levar para outro sistema" do ARQUITETURA.md.
> Verifique neste computador os nomes dos pacotes e os caminhos reais, sem supor. Mostre o que precisa
> mudar antes de alterar o código e mantenha o Ubuntu funcionando.

| Destino | Dificuldade |
|---|---|
| Debian e derivados | baixa: conferir pacotes e versões |
| Fedora, Arch, openSUSE | média: caminhos, pacotes e formato do instalador |
| Linux ARM64 | alta: exige Windows ARM e outra máquina virtual |
| macOS | muito alta: quase outro programa |

## 7. Recriar do zero

Se você perdeu o código, mas tem os documentos, crie uma pasta vazia, ponha nela `CLAUDE.md`,
`ARQUITETURA.md`, `README.md` e a pasta `docs`, e peça:

> Recrie este app a partir do CLAUDE.md, do ARQUITETURA.md e do README.md. Siga a ordem de "Recriar do
> zero", uma etapa por vez, com testes. Pare no fim de cada etapa e me mostre o resultado.

O resultado terá o mesmo comportamento, mas não o mesmo código. Se já existir uma VM em
`~/.local/share/janela`, avise o agente de que ela deve ser reaproveitada, não recriada.

## 8. Conferir antes de confiar

Depois de qualquer mudança, teste no Windows real, com um documento sem importância:

- [ ] O Bloco de Notas abre sem pedir senha, com o ícone certo.
- [ ] Um `.docx` em Documentos abre no Word com dois cliques.
- [ ] Os acentos funcionam: `ação, você, à, ü`.
- [ ] Copiar e colar funciona nos dois sentidos.
- [ ] O documento salvo aparece no Ubuntu.
- [ ] Dois programas ficam abertos ao mesmo tempo.
- [ ] `windows desligar` termina, e o Windows liga normalmente depois.

## 9. Voltar atrás

Veja as versões salvas e peça ajuda ao agente para desfazer:

```bash
git log --oneline
```

> A última mudança piorou o programa. Desfaça com `git revert`, sem apagar o histórico, e rode os testes.

O git guarda só o código. Ele não desfaz mudanças no Windows; para isso, use um snapshot ou o backup da VM.
