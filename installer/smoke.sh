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
quit
EOF
run=
if [ "$(uname -s)" = Linux ]; then run='xvfb-run -a -s "-screen 0 1400x1000x24"'; fi
(VISOR_PIPE=guion VISOR_SCRIPT=dist/guion eval "$run target/release/visorpdf \"\$pdf\"") &
p=$!
i=0
while kill -0 $p 2>/dev/null; do i=$((i + 1)); [ $i -lt 60 ] || { kill $p; echo 'el guion no termina'; exit 1; }; sleep 1; done
wait $p
test -s "$shots/completa.png"

# Instalacion real, dos veces (la segunda actualiza).
sh install.sh
sh install.sh
if [ "$(uname -s)" = Linux ]; then
    desktop-file-validate ~/.local/share/applications/visorpdf.desktop
    Xvfb :77 -screen 0 1400x1000x24 & x=$!
    export DISPLAY=:77
    sleep 2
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
