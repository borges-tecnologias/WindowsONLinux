#!/bin/bash
# Gera target/windows_<versão>_<arquitetura>.deb
set -euo pipefail
cd "$(dirname "$0")"
# Tira do binário os caminhos da pasta pessoal de quem compilou.
export RUSTFLAGS="--remap-path-prefix=$HOME=/build"
cargo build --release --locked --target-dir target/deb

versao=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
arquitetura=$(dpkg --print-architecture)
raiz=target/pacote
rm -rf "$raiz"
install -Dm755 target/deb/release/windows "$raiz/usr/bin/windows"
strip "$raiz/usr/bin/windows"
install -Dm644 README.md "$raiz/usr/share/doc/windows/README.md"
install -Dm644 dados/br.janela.Janela.desktop -t "$raiz/usr/share/applications"
install -Dm644 dados/br.janela.Janela.svg -t "$raiz/usr/share/icons/hicolor/scalable/apps"
install -d "$raiz/DEBIAN" "$raiz/debian"

# dpkg-shlibdeps descobre as bibliotecas e exige um debian/control.
printf 'Source: windows\n\nPackage: windows\nArchitecture: any\n' > "$raiz/debian/control"
bibliotecas=$(cd "$raiz" && dpkg-shlibdeps -O usr/bin/windows | sed -n 's/^shlibs:Depends=//p')
rm -r "$raiz/debian"
test -n "$bibliotecas"

cat > "$raiz/DEBIAN/control" <<FIM
Package: windows
Version: $versao
Architecture: $arquitetura
Maintainer: windows <windows@localhost>
Installed-Size: $(du -sk "$raiz/usr" | cut -f1)
Section: utils
Priority: optional
Depends: $bibliotecas, libsecret-tools, qemu-system-x86, qemu-system-gui, qemu-utils, swtpm, ovmf, freerdp3-x11, xorriso, zstd, xdg-utils, libnotify-bin
Recommends: desktop-file-utils
Conflicts: janela
Replaces: janela
Description: Programas do Windows como janelas do Ubuntu
 Instala o Windows numa máquina virtual QEMU/KVM e abre cada programa
 em janela própria, com atalho e ícone no menu. Não inclui o Windows
 nem o Office, que precisam de licença própria.
FIM
saida="target/windows_${versao}_${arquitetura}.deb"
dpkg-deb --build --root-owner-group "$raiz" "$saida"
