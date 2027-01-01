<div align="center">

<img src="docs/logo.png" width="96" alt="WRFE logo">

# WRFE

**Windows Rusty File Explorer**

A file explorer written in Rust that can take the place of Windows' Open and Save window.

[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)
![Windows 10 and 11, 64-bit](https://img.shields.io/badge/Windows-10%20%7C%2011%20(x64)-0078D4)
![Rust 1.100+](https://img.shields.io/badge/Rust-1.100%2B-B7410E)
![Status: experimental](https://img.shields.io/badge/status-experimental-orange)

[Features](#features) · [Screenshots](#screenshots) · [Install](#install) · [How it works](#how-it-works) · [Undo](#getting-windows-back) · [Build](#build-from-source)

<img src="docs/screenshots/open-window.png" width="850" alt="WRFE answering a program's request to open a file, with picture thumbnails and a preview">

*A program asks to open a file, and WRFE answers.*

</div>

> [!WARNING]
> **WRFE has not been tried on a real Windows PC yet.** It was built on Linux and tried only with [Wine](https://www.winehq.org/), which
> imitates Windows. Treat it as experimental, and read [how to get Windows back](#getting-windows-back) before you install it.

## Why

When you press **Browse**, **Open** or **Save as** in a program, Windows shows its own file window
(`IFileOpenDialog` / `IFileSaveDialog`). WRFE shows its own file explorer there instead, so you get the same tools in every program.

## Features

**In your programs**

- Open, save, pick a folder and pick several files
- Works for both 64-bit and 32-bit programs
- Keeps the file types, default names and extra controls that a program asks for
- No administrator password needed

**In the explorer**

- Picture thumbnails and a preview pane
- Tabs, two panes and tags
- Archives that open like folders
- Bulk rename, file conversion, disk usage and duplicate finding

**Safety**

- Saves your Windows settings before the first change
- One button to put Windows back
- A built-in test for 64-bit and 32-bit programs
- Uninstalling restores Windows first

## Screenshots

### The file explorer

<img src="docs/screenshots/explorer.png" width="850" alt="The WRFE file explorer showing a folder of pictures">

### Setup and test

| Switch it on | Check that it works |
|:---:|:---:|
| <img src="docs/screenshots/setup.png" alt="Setup page with switches for 64-bit and 32-bit programs"> | <img src="docs/screenshots/test.png" alt="Test page with passing checks for 64-bit and 32-bit programs"> |

<sub>All screenshots were taken with Wine on Linux, so fonts and small details will differ on Windows. The folder icons come from the
optional <a href="https://github.com/PapirusDevelopmentTeam/papirus-icon-theme">Papirus</a> icon theme; by default WRFE uses Windows'
own icons. The passing checks were run inside Wine, not on Windows.</sub>

## Install

There is no ready-made download here yet, so for now you need to [build the installer](#build-from-source). Then:

1. Run `WRFE-Install-1.0.0.exe`. The file is not signed, so Windows may warn you: click **More info**, then **Run anyway**.
2. Installing switches WRFE on. In the setup window, press **Test it now**, then **Check now**.
3. On the **Test** page, try each button.
4. Try it in your own programs. Restart any program that was already open.

The full instructions are in [WRFE-Read-me.txt](installer/WRFE-Read-me.txt).

## How it works

```mermaid
flowchart LR
    A["A program asks for<br>an Open or Save window"] --> B["wrfe_dialog.dll<br>(64-bit or 32-bit)"]
    B --> C["WRFE.exe<br>shows its window"]
    C -->|"the file you picked"| B
    B --> A
    B -.->|"if something is wrong"| D["Windows' own window"]
```

WRFE registers its DLL **for your user only** as the answer to Windows' file window. The DLL passes each request to `WRFE.exe` and
gives the program your choice back. If WRFE cannot answer, Windows' own window is used. The same happens for a program that ended
unexpectedly while a WRFE window was open.

## Getting Windows back

Use the first of these that works:

1. In **WRFE Setup and test**, page **Help**: **Stop WRFE everywhere now**.
2. Page **Start**: **Put Windows back as it was**.
3. Open `%LOCALAPPDATA%\WRFE Backup` and double-click **Put Windows back (double-click).reg**.

To remove WRFE, go to **Windows Settings → Apps → Installed apps → WRFE → Uninstall**.

## Limits

- Programs running as administrator keep Windows' window.
- So may very old programs, Microsoft Store apps, and a short list of programs that WRFE leaves alone on purpose.
- **Smart App Control** will probably block WRFE, because it is not signed.
- ARM PCs cannot use the replacement.
- The text added for WRFE is available in English and Arabic only.

## Build from source

The build script runs on **Linux** and produces the Windows programs and the installer.

You need Rust 1.100 or newer with `rust-src`, the MinGW-w64 cross compilers (64-bit and 32-bit), NSIS 3, and the compiled D3D11 shaders
of `rf-gpui` (they can only be compiled on Windows).

```bash
GPUI_SHADERS_DIR=/path/to/shaders installer/build.sh
```

| Folder | What it is |
|---|---|
| `crates/rf-app` | The file explorer |
| `crates/rf-dialog` | The DLL that answers for Windows' file window |
| `crates/wrfe-guard` | Setup, test, backup and restore (`WRFE-Setup.exe`) |
| `crates/wrfe-probe` | Test programs |
| `crates/wrfe-reg` | The registry changes |
| `installer` | The installer |

## Credits and license

WRFE is a modified version of the file explorer in [rustyfiles](https://github.com/gelenmedya/rustyfiles) by
**Özer Güzel (gelenmedya)**. It is released under the [MIT License](LICENSE). Other components keep their own licenses, listed in
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
