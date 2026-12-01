#!/bin/sh
# Adds Amatla to your applications menu (no root needed).
set -e
DIR="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$HOME/.local/bin" "$HOME/.local/share/applications" "$HOME/.local/share/icons/hicolor/512x512/apps"
cp "$DIR/amatla" "$HOME/.local/bin/amatla"
chmod +x "$HOME/.local/bin/amatla"
cp "$DIR/amatla.png" "$HOME/.local/share/icons/hicolor/512x512/apps/amatla.png"
sed "s|^Exec=.*|Exec=$HOME/.local/bin/amatla|" "$DIR/amatla.desktop" > "$HOME/.local/share/applications/amatla.desktop"
echo "Amatla installed. Look for it in your applications menu."
