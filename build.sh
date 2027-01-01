#!/usr/bin/env bash
set -e
cd "$(dirname "$0")"
args=(--clean --noconfirm --onefile --windowed --name KrabaratosAssetTool --icon icon.ico --add-data textures.zip:.)
for f in banner1.png; do
  if [ -f "$f" ]; then args+=(--add-data "$f:."); fi
done
if [ -d fonts ]; then args+=(--add-data "fonts:fonts"); fi
.venv/bin/python -m PyInstaller "${args[@]}" krabaratos_asset_tool.py
