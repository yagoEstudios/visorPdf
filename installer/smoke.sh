#!/bin/sh
# Prueba para GitHub Actions: instala el paquete de dist/, lo abre y hace capturas en dist/shots.
set -eux
cd "$(dirname "$0")/.."
mkdir -p dist/shots
shots=$PWD/dist/shots
pdf="$shots/../prueba ñ.pdf"
python3 installer/sample.py "$pdf"
cargo build --release --locked --features uitest
export VISOR_CONFIG=$PWD/dist/config
cat > dist/guion <<EOF
wait 2500
shot $shots/vista.png
wait 500
key S
wait 300
shot $shots/marcar.png
wait 500
key F11
wait 2500
shot $shots/completa.png
wait 1000
key F11
wait 1500
key P ctrl
wait 5000
shot $shots/imprimir.png
wait 3000
quit
EOF
if [ "$(uname -s)" = Linux ]; then
    Xvfb :77 -screen 0 1400x1000x24 & x=$!
    export DISPLAY=:77 XDG_CURRENT_DESKTOP=GNOME
    bus="dbus-run-session --"
    sleep 2
    screen() { import -window root "$1" || true; }
else
    bus=
    screen() { screencapture -x "$1" || true; }
fi
VISOR_PIPE=guion VISOR_SCRIPT=dist/guion $bus target/release/visorpdf "$pdf" & p=$!
set +x
i=0
while kill -0 $p 2>/dev/null; do
    i=$((i + 1))
    if [ $i = 13 ] || [ $i = 16 ]; then screen "$shots/dialogo$i.png"; fi
    if [ $i -ge 40 ]; then
        echo 'el guion no termina'
        screen "$shots/colgado.png"
        if command -v gdb >/dev/null; then sudo gdb -p $p -batch -ex 'thread apply all bt 25' 2>&1 | grep -v '^\[New' | tail -150; fi
        kill $p
        exit 1
    fi
    sleep 1
done
set -x
wait $p
test -s "$shots/completa.png"

# Lo mismo en Wayland, sin X11 al que recurrir.
if [ "$(uname -s)" = Linux ]; then
    weston --backend=headless-backend.so --socket=wl-visor --width=1400 --height=1000 --idle-time=0 & w=$!
    sleep 3
    sed -e '/^key P/,$d' -e "s#$shots/#$shots/wayland-#" dist/guion > dist/guion-wl
    echo quit >> dist/guion-wl
    env -u DISPLAY WAYLAND_DISPLAY=wl-visor WAYLAND_DEBUG=1 VISOR_PIPE=guion VISOR_SCRIPT=dist/guion-wl timeout 40 target/release/visorpdf "$pdf" 2> dist/shots/wayland.log || { tail -40 dist/shots/wayland.log; exit 1; }
    grep -m3 -E 'xdg_toplevel|set_app_id' dist/shots/wayland.log
    kill $w
    test -s "$shots/wayland-completa.png"
fi

# Instalacion real, dos veces (la segunda actualiza).
sh install.sh
sh install.sh
if [ "$(uname -s)" = Linux ]; then
    desktop-file-validate ~/.local/share/applications/visorpdf.desktop
    ~/.local/bin/visorpdf & a=$!
    sleep 4
    # Una segunda llamada entrega el PDF a la primera ventana y sale.
    timeout 10 ~/.local/bin/visorpdf "$pdf"
    sleep 3
    kill -0 $a
    import -window root "$shots/instalado.png" || true
    kill $a $x
    xdg-mime default visorpdf.desktop application/pdf
    test "$(xdg-mime query default application/pdf)" = visorpdf.desktop
else
    codesign --verify --strict ~/Applications/visorPdf.app
    lipo -archs ~/Applications/visorPdf.app/Contents/MacOS/visorpdf ~/Applications/visorPdf.app/Contents/MacOS/libpdfium.dylib || true
    # Por Finder/LaunchServices: en frio y con la ventana ya abierta.
    open -a ~/Applications/visorPdf.app "$pdf"
    sleep 8
    title() { osascript -e 'tell application "System Events" to get name of windows of process "visorpdf"' || true; }
    title
    screencapture -x "$shots/finder.png" || true
    cp "$pdf" dist/segundo.pdf
    open -a ~/Applications/visorPdf.app dist/segundo.pdf
    sleep 4
    screencapture -x "$shots/finder2.png" || true
    title
    pgrep -x visorpdf
    osascript -l JavaScript -e 'ObjC.import("CoreServices"); $.LSSetDefaultRoleHandlerForContentType($("com.adobe.pdf"), 0xFFFFFFFF, $("io.github.yagoestudios.visorpdf"))'
    # Sin cambios pendientes, Cmd+Q sale.
    osascript -e 'tell application id "io.github.yagoestudios.visorpdf" to quit'
    sleep 3
    ! pgrep -x visorpdf
fi
sh install.sh --uninstall
test ! -e ~/.local/share/visorPdf && test ! -e ~/Applications/visorPdf.app
