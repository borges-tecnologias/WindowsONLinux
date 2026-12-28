#!/bin/bash
# Gera target/janela_<versão>_<arquitetura>.deb
set -euo pipefail
cd "$(dirname "$0")"
# Tira do binário os caminhos da pasta pessoal de quem compilou.
export RUSTFLAGS="--remap-path-prefix=$HOME=/build"
cargo build --release --locked --target-dir target/deb

versao=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
arquitetura=$(dpkg --print-architecture)
raiz=target/pacote
rm -rf "$raiz"
install -Dm755 target/deb/release/janela "$raiz/usr/bin/janela"
strip "$raiz/usr/bin/janela"
install -Dm644 README.md "$raiz/usr/share/doc/janela/README.md"
install -d "$raiz/usr/share/applications" "$raiz/DEBIAN" "$raiz/debian"
cat > "$raiz/usr/share/applications/br.janela.Ajustes.desktop" <<FIM
[Desktop Entry]
Type=Application
Name=Ajustes do janela
Comment=Configura o Windows e seus programas
Exec=/usr/bin/janela ajustes
Icon=preferences-system
Terminal=false
Categories=Settings;
FIM

# dpkg-shlibdeps descobre as bibliotecas e exige um debian/control.
printf 'Source: janela\n\nPackage: janela\nArchitecture: any\n' > "$raiz/debian/control"
bibliotecas=$(cd "$raiz" && dpkg-shlibdeps -O usr/bin/janela | sed -n 's/^shlibs:Depends=//p')
rm -r "$raiz/debian"
test -n "$bibliotecas"

cat > "$raiz/DEBIAN/control" <<FIM
Package: janela
Version: $versao
Architecture: $arquitetura
Maintainer: janela <janela@localhost>
Installed-Size: $(du -sk "$raiz/usr" | cut -f1)
Section: utils
Priority: optional
Depends: $bibliotecas, libsecret-tools, qemu-system-x86, qemu-system-gui, qemu-utils, swtpm, ovmf, freerdp3-x11, xorriso, xdg-utils, libnotify-bin
Recommends: desktop-file-utils
Description: Programas do Windows como janelas do Ubuntu
 Instala o Windows numa máquina virtual QEMU/KVM e abre cada programa
 em janela própria, com atalho e ícone no menu. Não inclui o Windows
 nem o Office, que precisam de licença própria.
FIM
saida="target/janela_${versao}_${arquitetura}.deb"
chmod 644 "$raiz/usr/share/applications/"*.desktop
dpkg-deb --build --root-owner-group "$raiz" "$saida"
