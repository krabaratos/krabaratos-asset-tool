#!/usr/bin/env bash
# Builds the Krabaratos Asset Tool for Linux.
#
#   ./build.sh            install Rust if needed, build, copy the binary to ../dist
#   ./build.sh --test     run the tests first, then build
#
# The result is one self-contained file: ../dist/KrabaratosAssetTool
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
project="$(cd "$here/.." && pwd)"
cd "$project"

say() { printf '\033[1;36m==> %s\033[0m\n' "$*"; }
fail() {
  printf '\033[1;31m==> %s\033[0m\n' "$*" >&2
  exit 1
}

# 1. Rust ---------------------------------------------------------------------
if ! command -v cargo >/dev/null 2>&1 && [ -f "$HOME/.cargo/env" ]; then
  # shellcheck disable=SC1091
  . "$HOME/.cargo/env"
fi

if ! command -v cargo >/dev/null 2>&1; then
  say "Rust is not installed. Installing it with rustup (stable, minimal)..."
  if ! command -v curl >/dev/null 2>&1; then
    fail "curl is needed to install Rust. Install curl, or install Rust by hand:
    https://www.rust-lang.org/tools/install"
  fi
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs |
    sh -s -- -y --profile minimal --default-toolchain stable
  # shellcheck disable=SC1091
  . "$HOME/.cargo/env"
fi
say "Using $(rustc --version)"

# 2. The tools the windowing crates need --------------------------------------
missing=""
for tool in cc pkg-config; do
  command -v "$tool" >/dev/null 2>&1 || missing="$missing $tool"
done
if [ -n "$missing" ]; then
  fail "Missing build tools:$missing

Install them first, for example:
  Fedora:  sudo dnf install gcc pkgconf-pkg-config wayland-devel libxkbcommon-devel \\
               mesa-libEGL-devel mesa-libGL-devel libX11-devel libXcursor-devel \\
               libXi-devel libXrandr-devel
  Ubuntu:  sudo apt install build-essential pkg-config libwayland-dev libxkbcommon-dev \\
               libegl1-mesa-dev libgl1-mesa-dev libx11-dev libxcursor-dev libxi-dev \\
               libxrandr-dev
  Arch:    sudo pacman -S base-devel pkgconf wayland libxkbcommon mesa libx11 \\
               libxcursor libxi libxrandr

Then run this script again. See README.txt for details."
fi

# 3. Build --------------------------------------------------------------------
if [ "${1:-}" = "--test" ]; then
  say "Running the tests..."
  cargo test --release
fi

say "Building in release mode (this takes a few minutes the first time)..."
cargo build --release

out="$project/dist"
mkdir -p "$out"
cp -f "$project/target/release/krabaratos" "$out/KrabaratosAssetTool"
chmod +x "$out/KrabaratosAssetTool"

# 4. Icon and desktop launcher -------------------------------------------------
# The window icon is already inside the program (icon.png is compiled in); the
# copy here is for the desktop launcher, so the menu and dock show it too.
if [ -f "$project/icon.png" ]; then
  cp -f "$project/icon.png" "$out/KrabaratosAssetTool.png"
  cat >"$out/KrabaratosAssetTool.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Krabaratos Asset Tool
Comment=Wood, block and palette tools for Axiom blueprints
Exec=$out/KrabaratosAssetTool
Icon=$out/KrabaratosAssetTool.png
Terminal=false
Categories=Graphics;Utility;
StartupWMClass=KrabaratosAssetTool
DESKTOP
  say "Launcher: $out/KrabaratosAssetTool.desktop"
  say "To add it to your menu: cp \"$out/KrabaratosAssetTool.desktop\" ~/.local/share/applications/"
else
  say "icon.png is missing - the launcher was skipped (the window icon still works)"
fi

say "Done: $out/KrabaratosAssetTool"
say "Run it with: $out/KrabaratosAssetTool"
