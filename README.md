# janela

Programas do Windows como janelas do Ubuntu, com o Windows numa VM QEMU/KVM.

## Compilar

    sudo apt install libgtk-4-dev libadwaita-1-dev
    cargo install --path . --locked

Para gerar o pacote `.deb` em `target/`: `./empacotar.sh`

## Usar

    sudo apt install qemu-system-x86 qemu-utils swtpm ovmf freerdp3-x11 libsecret-tools
    janela instalar Win11.iso    # depois, execute preparar.cmd no Windows como administrador
    janela senha                 # guarda a senha no chaveiro
    janela atalhos               # cria os atalhos dos programas
    janela ajustes               # configurações
    janela desligar

A VM fica em `~/.local/share/janela`; a configuração, em `~/.config/janela/config.toml`.
Para diagnosticar a conexão: `WLOG_LEVEL=INFO janela abrir word`.
