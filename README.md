# WRFE (Windows Rusty File Explorer)

A file explorer written in Rust that can also take the place of Windows' Open and Save window (`IFileOpenDialog` / `IFileSaveDialog`),
for 64-bit and 32-bit programs.

**Status: not yet tried on a real Windows PC.** It has been built on Linux and tried only with Wine.

## Before installing

Read [installer/WRFE-Read-me.txt](installer/WRFE-Read-me.txt). It explains how to test WRFE and how to put Windows back.

## Building

`installer/build.sh` runs on Linux and builds the Windows programs and the installer. The top of the script lists what it needs.

## Main parts

| Folder | What it is |
|---|---|
| `crates/rf-app` | The file explorer |
| `crates/rf-dialog` | The DLL that answers for Windows' file window |
| `crates/wrfe-guard` | Setup, test, backup and restore (`WRFE-Setup.exe`) |
| `crates/wrfe-probe` | Test programs |
| `crates/wrfe-reg` | The registry changes |
| `installer` | The installer |

## Credits and licence

WRFE is a modified version of the file explorer in [rustyfiles](https://github.com/gelenmedya/rustyfiles) by Özer Güzel (gelenmedya),
used under the MIT License. See [LICENSE](LICENSE) and [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
