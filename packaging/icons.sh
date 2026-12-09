#!/usr/bin/env bash
# Regenerate every app and tray icon from the Nodalia mark in assets/brand/.
#
# - App icon (Dock, taskbar, Start menu, Linux menus, installers): the mark on its dark tile.
# - Tray: the single-colour black mark is the macOS menu-bar template; the mark on its tile is
#   used on Windows, Linux and BSD.
#
# Needs: resvg (brew install resvg / cargo install resvg). The .ico and .icns are packed by
# `cargo xtask ico` / `cargo xtask icns`, so this runs on any OS. The outputs are committed, so
# packaging (and the Rust build, which include_bytes!s some of them) never needs these tools.
#
#   packaging/icons.sh
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIR="$ROOT/assets/app-icon"
BRAND="$ROOT/assets/brand"
SVG="$BRAND/nodalia-mark.svg"
ID="dev.danielmiguelt.NodaliaLauncher"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

command -v magick >/dev/null || command -v convert >/dev/null || { echo "error: ImageMagick not found" >&2; exit 1; }
command -v resvg >/dev/null || { echo "error: resvg not found (cargo install resvg)" >&2; exit 1; }

# The mark's artwork is untouched, in every proportion. macOS icons get a little transparent margin
# by widening the view box around it, so the tile covers 88% of the canvas, as the other Nodalia
# apps' tiles do (Forja's is 88%, Luz's 82%; Apple's own grid is 80%). The glyph inside the tile
# is never enlarged: a bigger "n" looked wrong (0.4.1), so the tile grows and the "n" keeps its
# proportion. Everything else uses the file as is.
BOX='viewBox="0 0 64 64"'
grep -q "$BOX" "$SVG" || { echo "error: expected $BOX in $SVG" >&2; exit 1; }
MAC="$TMP/mac.svg"
sed "s/$BOX/viewBox=\"-4.36 -4.36 72.72 72.72\"/" "$SVG" >"$MAC"
FLAT="$SVG"

render() {
  local src="$1" size="$2" out="$3"
  resvg -w "$size" -h "$size" "$src" "$out" </dev/null
}

mkdir -p "$DIR"
render "$MAC" 1024 "$DIR/nodalia-launcher-1024.png"

# Linux hicolor theme.
for s in 16 24 32 48 64 128 256 512; do
  mkdir -p "$DIR/hicolor/${s}x${s}/apps"
  render "$FLAT" "$s" "$DIR/hicolor/${s}x${s}/apps/$ID.png"
done
mkdir -p "$DIR/hicolor/scalable/apps"
cp "$SVG" "$DIR/hicolor/scalable/apps/$ID.svg"
cp "$SVG" "$DIR/nodalia-launcher.svg"

# Windows .ico.
ICO_PNGS=()
for s in 16 20 24 32 40 48 64 128 256; do
  render "$FLAT" "$s" "$TMP/ico-$s.png"
  ICO_PNGS+=("$TMP/ico-$s.png")
done
(cd "$ROOT" && cargo run -q -p xtask -- ico "$DIR/nodalia-launcher.ico" "${ICO_PNGS[@]}")

# macOS .icns.
ICNS_PNGS=()
for s in 16 32 64 128 256 512 1024; do
  render "$MAC" "$s" "$TMP/icns-$s.png"
  ICNS_PNGS+=("$TMP/icns-$s.png")
done
(cd "$ROOT" && cargo run -q -p xtask -- icns "$DIR/nodalia-launcher.icns" "${ICNS_PNGS[@]}")

# Tray icons: the black mark is the macOS menu-bar template (macOS tints it). tray-icon scales an
# image to the bar's 22 pt height, so the mark is drawn 36 px (18 pt @2x, the size of the system's
# own glyphs) centred on a transparent 44 px (22 pt) canvas, which is what leaves the margin.
# The tiled one is for the Windows notification area and Linux/BSD status notifiers.
render "$BRAND/nodalia-mark-mono-black.svg" 36 "$TMP/mark-black-36.png"
if command -v magick >/dev/null; then IM=(magick); else IM=(convert); fi
"${IM[@]}" "$TMP/mark-black-36.png" -background none -gravity center -extent 44x44 "PNG32:$BRAND/nodalia-mark-black-44.png"
render "$SVG" 64 "$BRAND/nodalia-mark-64.png"
echo "icons written to $DIR"
