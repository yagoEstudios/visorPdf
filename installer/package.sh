#!/bin/sh
# Linux and macOS packages. First: sh vendor/get-pdfium.sh. Output: dist/
set -eu
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
rm -rf dist/pkg
mkdir -p dist/pkg

if [ "$(uname -s)" = Darwin ]; then
    # Universal: Apple Silicon and Intel.
    export MACOSX_DEPLOYMENT_TARGET=11.0
    for t in aarch64 x86_64; do cargo build --release --locked --target $t-apple-darwin; done
    app=dist/pkg/visorPdf.app/Contents
    mkdir -p "$app/MacOS" "$app/Resources"
    lipo -create target/*-apple-darwin/release/visorpdf -output "$app/MacOS/visorpdf"
    cp vendor/libpdfium.dylib "$app/MacOS/"
    docs="$app/Resources"
    set=dist/pkg/icon.iconset
    mkdir "$set"
    for s in 16 32 128 256; do sips -z $s $s assets/icono.png --out "$set/icon_${s}x$s.png" >/dev/null; done
    iconutil -c icns "$set" -o "$app/Resources/icono.icns"
    rm -r "$set"
    cat > "$app/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>io.github.yagoestudios.visorpdf</string>
<key>CFBundleName</key><string>visorPdf</string>
<key>CFBundleExecutable</key><string>visorpdf</string>
<key>CFBundleIconFile</key><string>icono</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>LSMinimumSystemVersion</key><string>11.0</string>
<key>NSHighResolutionCapable</key><true/>
<key>CFBundleDocumentTypes</key><array><dict>
<key>CFBundleTypeName</key><string>PDF Document</string>
<key>CFBundleTypeRole</key><string>Editor</string>
<key>LSHandlerRank</key><string>Alternate</string>
<key>LSItemContentTypes</key><array><string>com.adobe.pdf</string></array>
</dict></array>
</dict></plist>
EOF
    name=visorPdf-macos.tar.gz
    top=visorPdf.app
else
    cargo build --release --locked
    top=visorPdf
    docs=dist/pkg/$top
    mkdir "$docs"
    cp target/release/visorpdf vendor/libpdfium.so assets/icono.png "$docs/"
    name=visorPdf-linux-$(uname -m).tar.gz
fi
cp LICENSE vendor/pdfium-LICENSE.txt "$docs/"
cp -R vendor/licenses "$docs/"
# Ad hoc signature: Apple Silicon refuses to run programs without one.
if [ "$top" = visorPdf.app ]; then
    codesign --force -s - dist/pkg/$top/Contents/MacOS/libpdfium.dylib
    codesign --force -s - dist/pkg/$top
    codesign --verify --strict dist/pkg/$top
fi
tar -czf "dist/$name" -C dist/pkg $top
cd dist
if command -v sha256sum >/dev/null; then sha256sum "$name"; else shasum -a 256 "$name"; fi > "$name.sha256"
cat "$name.sha256"
