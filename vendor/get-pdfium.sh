#!/bin/sh
# Downloads PDFium for Linux or macOS into vendor/. Same build as pdfium.dll.
set -eu
cd "$(dirname "$0")"
case "$(uname -s)-$(uname -m)" in
    Linux-x86_64) n=linux-x64 f=libpdfium.so h=d9a0530e58ba813240eb699ad47c1c699e4dd6f967941b4a76ca1e9e61f38d89 ;;
    Linux-aarch64) n=linux-arm64 f=libpdfium.so h=f45c3e58b3d1a478533ac19fd8a508e19c6bb847a98de6b320c0e51b14628971 ;;
    Darwin-*) n=mac-univ f=libpdfium.dylib h=e10ba3e47c70dbd9d16f087d132568d543d3bc8bf243136e66aa853323318bbf ;;
    *) echo "Unsupported system" >&2; exit 1 ;;
esac
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
curl -fsSL "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F8206/pdfium-$n.tgz" -o "$tmp/p.tgz"
if command -v sha256sum >/dev/null; then got=$(sha256sum "$tmp/p.tgz"); else got=$(shasum -a 256 "$tmp/p.tgz"); fi
[ "${got%% *}" = "$h" ] || { echo "Wrong checksum" >&2; exit 1; }
tar -xzf "$tmp/p.tgz" -C "$tmp" "lib/$f"
cp "$tmp/lib/$f" .
