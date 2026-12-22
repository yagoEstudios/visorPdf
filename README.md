# visorPdf

A small, fast PDF viewer for Windows, Linux and macOS. Written in Rust on top of PDFium, the PDF engine used by Chromium.

## Install

### Windows

Open PowerShell, paste this and press Enter:

```powershell
irm https://raw.githubusercontent.com/yagoEstudios/visorPdf/main/install.ps1 | iex
```

Needs 64-bit Windows 10 or 11. It installs for your user only, without administrator rights. Run the same command again to update.

At the end it asks whether you want visorPdf as your default PDF viewer. If you answer `y`, it opens the Windows settings page where you confirm it.

You can also download `visorPdf-setup.exe` from [Releases](https://github.com/yagoEstudios/visorPdf/releases/latest). The program is not signed, so Windows may show a "Windows protected your PC" warning: choose **More info**, then **Run anyway**.

To uninstall it, go to Settings > Apps.

### Linux and macOS

Open a terminal, paste this and press Enter:

```sh
curl -fsSL https://raw.githubusercontent.com/yagoEstudios/visorPdf/main/install.sh | sh
```

Needs macOS 11 or newer (Apple Silicon or Intel), or a Linux desktop with glibc 2.35 or newer (Ubuntu 22.04, Debian 12, Fedora 36...) on x86-64 or ARM64. It installs for your user only, without administrator rights: in `~/Applications` on macOS, in `~/.local` on Linux. Run the same command again to update.

The macOS app is not signed by Apple. Installed with the command it opens normally; if you download it from Releases with a browser, macOS blocks it until you allow it in Settings > Privacy & Security.

To uninstall it:

```sh
curl -fsSL https://raw.githubusercontent.com/yagoEstudios/visorPdf/main/install.sh | sh -s -- --uninstall
```

## Features

- Tabs, thumbnails, outline, links, two-page view and full screen
- Highlighting that keeps black text black, in any color you choose
- Text boxes, drawing, undo and redo, saved as standard PDF annotations
- Search that ignores case and accents
- Password-protected PDFs, which stay protected when you save
- Color themes
- Text cursor in the color you choose, or black over light and white over dark (Windows and macOS)
- No CPU use while you read

Forms are displayed but cannot be filled in.

## Shortcuts

On macOS, use Cmd instead of Ctrl (except Ctrl+Tab).

### View

| Shortcut | Action |
|---|---|
| F, F11 or F5 | Full screen |
| D | Hide or show the toolbar. While hidden, move the mouse to the top edge to see it |
| Esc | Leave the current mode |
| Wheel, arrows, Page Up / Page Down, Space | Scroll |
| Wheel click | Autoscroll, as in Chrome |
| Ctrl+Home / Ctrl+End | First / last page |
| Ctrl+wheel, Ctrl + / - | Zoom |
| Ctrl+0 | 100% zoom; in full screen, fit the page |
| Ctrl+\ | Fit to page / fit to width |
| Ctrl+[ / Ctrl+] | Rotate left / right |
| Alt+Left | Go back after following a link |

### Edit

| Shortcut | Action |
|---|---|
| S | Highlight: drag over text to mark it, click a mark to remove it |
| Drag | Select text; when zoomed in, move the page |
| Shift+drag | Always select text |
| Double / triple click | Select a word / a line |
| Ctrl+A, Ctrl+C | Select all, copy |
| Ctrl+V | Paste text onto the page |
| Ctrl+Z / Ctrl+Y | Undo / redo |

### Files and tabs

| Shortcut | Action |
|---|---|
| Ctrl+O, Ctrl+T | Open one or more PDFs |
| Ctrl+S / Ctrl+Shift+S | Save / save as |
| R | Reload the file from disk, staying on the same page |
| Ctrl+P | Print |
| Ctrl+F | Find |
| F3 / Shift+F3 | Next / previous result |
| Ctrl+W, wheel click on the tab | Close the tab |
| Ctrl+Shift+T | Reopen the last closed tab |
| Ctrl+Tab / Ctrl+Shift+Tab | Next / previous tab |
| Ctrl+1 to Ctrl+8, Ctrl+9 | Go to that tab, go to the last one |
| Ctrl+Q | Quit |

## Build

On Windows you need Rust, the Visual Studio C++ build tools and the Windows SDK.

    cargo build --release

The program is created in `target\release`. The installer is built from `installer\visorpdf.iss` with Inno Setup 6.

On Linux and macOS you need Rust:

    sh vendor/get-pdfium.sh
    cargo build --release

`installer/package.sh` creates the package in `dist`.

## License

visorPdf is released under the [MIT license](LICENSE).

PDFium comes from [pdfium-binaries](https://github.com/bblanchon/pdfium-binaries). Its licenses are in `vendor\licenses`. The icons on Linux and macOS come from [Fluent UI System Icons](https://github.com/microsoft/fluentui-system-icons) (MIT).
