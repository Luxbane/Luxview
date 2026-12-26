# Luxview

A fast, free PDF reader for Windows with a PowerPoint-style presentation mode that works for any PDF.

Written in Rust (egui) on top of Google's PDFium engine. MIT licensed.

## Features

- Reader with a sidebar: **Sections** (the PDF's bookmarks, or headings detected from the text when there are none) and **thumbnails**.
- Fit-to-page by default, zoom, rotate, search, go to page, dark / light / night themes, document properties.
- **Presentation (F5)** like PowerPoint: a full-screen slide show for the audience and a separate **presenter view window** with the current slide, next slide, timer, clock, and a slide grid. The presenter view is an ordinary window, so you can still use other programs while presenting.
- Choose the monitor for the slide show and turn the presenter view on or off (the arrow next to the play button).
- Opens PDFs by drag and drop, from the command line, or from "Open with".

## Install

- **Installer**: run `Luxview-Setup-<version>.exe`. It installs for the current user only and needs no administrator rights.
- **Portable**: unzip `Luxview-<version>-portable.zip` anywhere and run `Luxview.exe`. Keep `pdfium.dll` next to it.

### Making Luxview the default PDF viewer

Windows does not allow a program to make itself the default. Use the ⋮ menu, **Set as default PDF viewer**: Luxview registers itself and opens Windows Settings, where you pick Luxview for `.pdf` once. The installer has an option that does the same at the end of setup.

`Luxview.exe --register` and `--unregister` do the registration without opening a window.

## Keyboard shortcuts

Reader:

| Key | Action |
| --- | --- |
| `F5` | Start the presentation at the current page |
| `Ctrl` + wheel | Zoom |
| Wheel | Scroll |

Presentation:

| Key | Action |
| --- | --- |
| Right, Down, Space, PgDn, `N` | Next slide |
| Left, Up, PgUp, Backspace | Previous slide |
| Home / End | First / last slide |
| number + Enter | Go to that slide |
| `B` | Black screen |
| Left click / right click | Next / previous |
| Esc | Exit |

After the last slide the screen goes black; advancing once more exits.

## Build

Requirements: Rust (stable, MSVC toolchain) and the Visual Studio C++ build tools with a Windows SDK.

```
cargo run -- path\to\file.pdf
cargo test
```

PDFium is not downloaded by the build. Put `pdfium.dll` (x64) in `third_party\pdfium\` (for example from the [pdfium-binaries](https://github.com/bblanchon/pdfium-binaries) releases), and keep its `licenses` folder in this repository. Luxview looks for it next to the executable, then in `third_party\pdfium`.

Release packages:

```
.\scripts\build-release.ps1
```

This builds `dist\Luxview`, the portable zip, and the installer if [Inno Setup 6](https://jrsoftware.org/isinfo.php) (free) is installed. `.\scripts\gen-licenses.ps1` regenerates `THIRD_PARTY_LICENSES.txt` and warns about any crate whose license is not clearly permissive.

The `samples\` folder is local test material and is not part of the repository.

## Licenses

Luxview is MIT licensed (see `LICENSE`). It uses PDFium (BSD-3-Clause and other notices in `licenses\`) and the Rust crates listed in `THIRD_PARTY_LICENSES.txt`.

The original C++ version is kept in `legacy\`.
