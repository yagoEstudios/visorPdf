#!/bin/sh
# visorPdf installer for Linux and macOS. No administrator rights needed.
#   curl -fsSL https://raw.githubusercontent.com/yagoEstudios/visorPdf/main/install.sh | sh
# Uninstall:
#   curl -fsSL https://raw.githubusercontent.com/yagoEstudios/visorPdf/main/install.sh | sh -s -- --uninstall
set -eu

fail() { echo "$1" >&2; exit 1; }

refresh() {
    if command -v update-desktop-database >/dev/null; then update-desktop-database "$data/applications" 2>/dev/null || true; fi
}

# Everything is in a function so that a half-downloaded script does nothing.
main() {
    os=$(uname -s)
    arch=$(uname -m)
    data=${XDG_DATA_HOME:-$HOME/.local/share}
    desktop=$data/applications/visorpdf.desktop
    link=$HOME/.local/bin/visorpdf
    case "$os" in
        Linux) parent=$data name=visorPdf ;;
        Darwin) parent=$HOME/Applications name=visorPdf.app ;;
        *) fail 'This installer is for Linux and macOS. On Windows, use install.ps1.' ;;
    esac
    dest=$parent/$name

    if [ "${1:-}" = --uninstall ]; then
        rm -rf "$dest"
        if [ "$os" = Linux ]; then rm -f "$desktop" "$link"; refresh; fi
        echo 'visorPdf was uninstalled.'
        return
    fi

    if [ "$os" = Darwin ]; then
        [ "$(sw_vers -productVersion | cut -d. -f1)" -ge 11 ] || fail 'visorPdf needs macOS 11 or newer.'
        file=visorPdf-macos.tar.gz
    else
        case "$arch" in
            x86_64 | amd64) arch=x86_64 ;;
            aarch64 | arm64) arch=aarch64 ;;
            *) fail "visorPdf is not available for $arch." ;;
        esac
        getconf GNU_LIBC_VERSION 2>/dev/null | awk '{ split($2, v, "."); ok = v[1] > 2 || (v[1] == 2 && v[2] >= 35) } END { exit !ok }' ||
            fail 'visorPdf needs glibc 2.35 or newer (Ubuntu 22.04, Debian 12, Fedora 36...).'
        file=visorPdf-linux-$arch.tar.gz
    fi

    mkdir -p "$parent"
    # Next to the destination, so that the final move is instant.
    tmp=$(mktemp -d "$parent/.visorPdf.XXXXXX")
    trap 'rm -rf "$tmp"' EXIT
    trap 'exit 1' HUP INT TERM
    url=${VISORPDF_URL:-https://github.com/yagoEstudios/visorPdf/releases/latest/download}
    echo 'Downloading visorPdf...'
    curl -fsSL "$url/$file" -o "$tmp/$file" || fail 'The download failed. Nothing was installed.'
    curl -fsSL "$url/$file.sha256" -o "$tmp/sum" || fail 'The download failed. Nothing was installed.'
    if command -v sha256sum >/dev/null; then got=$(sha256sum "$tmp/$file"); else got=$(shasum -a 256 "$tmp/$file"); fi
    [ "${got%% *}" = "$(cut -d' ' -f1 "$tmp/sum")" ] || fail 'The download is damaged. Nothing was installed.'

    echo 'Installing...'
    tar -xzf "$tmp/$file" -C "$tmp"
    if [ -e "$dest" ]; then mv "$dest" "$tmp/old"; fi
    mv "$tmp/$name" "$dest"

    if [ "$os" = Linux ]; then
        mkdir -p "$data/applications" "${link%/*}"
        ln -sf "$dest/visorpdf" "$link"
        cat > "$desktop" <<EOF
[Desktop Entry]
Type=Application
Name=visorPdf
Comment=Lightweight PDF viewer
Exec="$dest/visorpdf" %F
Icon=$dest/icono.png
MimeType=application/pdf;
Categories=Office;Viewer;
StartupWMClass=visorpdf
EOF
        refresh
        echo 'Done. visorPdf is in the applications menu.'
    else
        lsregister=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister
        if [ -x "$lsregister" ]; then "$lsregister" -f "$dest" || true; fi
        echo "Done. visorPdf is in $parent."
    fi

    # The script itself comes through standard input, so the answer is read from the terminal.
    answer=
    if { : < /dev/tty; } 2>/dev/null; then
        printf 'Make visorPdf the default PDF viewer? (y/n) ' > /dev/tty
        read -r answer < /dev/tty || true
    fi
    case "$answer" in
        [yY]*) make_default || echo 'It could not be changed. You can do it from the file properties of any PDF.' ;;
    esac
}

make_default() {
    if [ "$os" = Linux ]; then
        xdg-mime default visorpdf.desktop application/pdf
    else
        code=$(osascript -l JavaScript -e 'ObjC.import("CoreServices"); $.LSSetDefaultRoleHandlerForContentType($("com.adobe.pdf"), 0xFFFFFFFF, $("io.github.yagoestudios.visorpdf"))') && [ "$code" = 0 ]
    fi
}

main "$@"
