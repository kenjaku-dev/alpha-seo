#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN_SRC="$ROOT_DIR/src-tauri/target/release/alpha-seo"
ICON_PNG_512="$ROOT_DIR/src-tauri/icons/icon.png"
ICON_PNG_128="$ROOT_DIR/src-tauri/icons/128x128.png"
ICON_SVG="$ROOT_DIR/src-tauri/icons/app-icon.svg"

if [[ ! -x "$BIN_SRC" ]]; then
  echo "Release binary not found at $BIN_SRC. Run 'pnpm run build:fast' first." >&2
  exit 1
fi

BIN_DIR="$HOME/.local/bin"
APP_DIR="$HOME/.local/share/applications"
ICON_512_DIR="$HOME/.local/share/icons/hicolor/512x512/apps"
ICON_128_DIR="$HOME/.local/share/icons/hicolor/128x128/apps"
ICON_SVG_DIR="$HOME/.local/share/icons/hicolor/scalable/apps"

mkdir -p "$BIN_DIR" "$APP_DIR" "$ICON_512_DIR" "$ICON_128_DIR" "$ICON_SVG_DIR"

install -m 755 "$BIN_SRC" "$BIN_DIR/alpha-seo"
install -m 644 "$ICON_PNG_512" "$ICON_512_DIR/alpha-seo.png"
install -m 644 "$ICON_PNG_128" "$ICON_128_DIR/alpha-seo.png"
install -m 644 "$ICON_SVG" "$ICON_SVG_DIR/alpha-seo.svg"

cat > "$APP_DIR/alpha-seo.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Alpha SEO
Comment=Local-first deterministic SEO auditing tool
Exec=$BIN_DIR/alpha-seo
Icon=alpha-seo
Terminal=false
Categories=Development;WebDevelopment;Network;
StartupWMClass=alpha-seo
EOF

chmod 644 "$APP_DIR/alpha-seo.desktop"

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t "$HOME/.local/share/icons/hicolor" >/dev/null 2>&1 || true
fi

echo "Installed Alpha SEO to $BIN_DIR/alpha-seo with application menu icon ($APP_DIR/alpha-seo.desktop)."
