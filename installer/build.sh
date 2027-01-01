#!/bin/bash
# Builds the whole of WRFE and its installer on Linux.
#
# Needs: a recent Rust (1.100 or newer) with the rust-src component, the MinGW-w64 cross compilers (64-bit and 32-bit), NSIS 3, and in
# GPUI_SHADERS_DIR the compiled D3D11 shaders that rf-gpui publishes for this version (they can only be compiled on Windows).
#
# Usage: installer/build.sh            everything, then the installer
#        installer/build.sh pack       only the installer, from what is built already
set -e
cd "$(dirname "$0")/.."
: "${GPUI_SHADERS_DIR:?set GPUI_SHADERS_DIR to the folder with the .cso shader files}"
export RUSTC_BOOTSTRAP=1
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
T64=x86_64-pc-windows-gnu
T32=i686-pc-windows-gnu
STD=-Zbuild-std=std,panic_unwind,panic_abort
STAGE="$CARGO_TARGET_DIR/installer-files"
# "release" (smallest and fastest; linking it needs much memory) or "fast" (the same without link-time optimisation)
PROFILE="${WRFE_PROFILE:-release}"

if [ "$1" != pack ]; then
  # the DLLs and test programs for both kinds of programs, and the setup program
  for T in $T64 $T32; do
    cargo rustc $CARGO_FLAGS $STD --target $T --profile dll -p rf-dialog --lib --crate-type cdylib
    cargo build $CARGO_FLAGS $STD --target $T --profile dll -p wrfe-probe
  done
  cargo build $CARGO_FLAGS $STD --target $T64 --profile dll -p wrfe-guard
  # the file explorer
  cargo build $CARGO_FLAGS -Zbuild-std=std,panic_abort --target $T64 --profile $PROFILE -p rf-app
fi

rm -rf "$STAGE"
mkdir -p "$STAGE"
cp "$CARGO_TARGET_DIR/$T64/$PROFILE/WRFE.exe" "$STAGE/"
cp "$CARGO_TARGET_DIR/$T64/dll/wrfe_dialog.dll" "$STAGE/wrfe_dialog.dll"
cp "$CARGO_TARGET_DIR/$T32/dll/wrfe_dialog.dll" "$STAGE/wrfe_dialog32.dll"
cp "$CARGO_TARGET_DIR/$T64/dll/WRFE-Setup.exe" "$STAGE/"
cp "$CARGO_TARGET_DIR/$T64/dll/wrfe-test.exe" "$STAGE/wrfe-test64.exe"
cp "$CARGO_TARGET_DIR/$T32/dll/wrfe-test.exe" "$STAGE/wrfe-test32.exe"
cp LICENSE "$STAGE/LICENSE.txt"
cp crates/rf-app/assets/wrfe.ico "$STAGE/"
{
  cat THIRD-PARTY-NOTICES.md
  printf '\n\n## Lucide licence\n\n'
  cat crates/rf-ui/assets/icons/LICENSE-LUCIDE
  printf '\n\n## Hugeicons licence\n\n'
  cat crates/rf-ui/assets/LICENSE-HUGEICONS
} > "$STAGE/THIRD-PARTY-NOTICES.txt"

makensis -V2 -INPUTCHARSET UTF8 "-DBIN=$STAGE" "-DOUTDIR=$CARGO_TARGET_DIR" installer/wrfe.nsi
ls -la "$CARGO_TARGET_DIR"/WRFE-Install-*.exe
