#!/usr/bin/env bash
# Export PhotoKitty as a single-file Flatpak bundle:
#
#   dist/release/photokitty-<version>-linux-<arch>.flatpak
#
# Usage:
#   packaging/linux/export-flatpak.sh [--skip-build] [--portable] [--install]
#
# Options:
#   --skip-build   Reuse target/release/photokitty without rebuilding
#   --portable     Build with generic x86-64 baseline (instead of target-cpu=native) so the
#                  .flatpak runs on any x86-64 PC, not only Intel Ivy Bridge+
#   --install      Also install the exported .flatpak for the current user after building
#
# Works directly with `flatpak` (no flatpak-builder required), as long as
# org.freedesktop.Platform//26.08 and org.freedesktop.Sdk//26.08 are installed.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
HERE="$ROOT/packaging/linux"
APP_ID="io.photokitty.PhotoKitty"
FLATHUB="https://dl.flathub.org/repo/flathub.flatpakrepo"

SKIP_BUILD=0
PORTABLE=0
INSTALL=0
while [[ $# -gt 0 ]]; do
  case "$1" in
    --skip-build) SKIP_BUILD=1; shift ;;
    --portable) PORTABLE=1; shift ;;
    --install) INSTALL=1; shift ;;
    -h | --help) sed -n '2,18p' "$0"; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done

export PATH="$HOME/.cargo/bin:$PATH"
command -v flatpak >/dev/null || { echo "error: flatpak not found" >&2; exit 1; }

ARCH="$(uname -m)"
case "$ARCH" in
  x86_64) ;;
  aarch64 | arm64) ARCH="aarch64" ;;
  *) echo "unsupported architecture: $ARCH" >&2; exit 2 ;;
esac

VERSION="$(awk '/^\[/{p=($0=="[workspace.package]");next} p&&$1=="version"{gsub(/[" ]/,"",$3);print $3;exit}' "$ROOT/Cargo.toml")"
DATE="$(date -u +%Y-%m-%d)"
DIST="$ROOT/dist/release"
mkdir -p "$DIST"
OUT="$DIST/photokitty-$VERSION-linux-$ARCH.flatpak"

if [[ "$SKIP_BUILD" = 0 ]]; then
  echo "==> Building release photokitty ($ARCH)..."
  if [[ "$PORTABLE" = 1 ]]; then
    (cd "$ROOT" && RUSTFLAGS="-C target-cpu=x86-64-v2" cargo build --release -p photocraft --bin photokitty)
  else
    (cd "$ROOT" && cargo build --release -p photocraft --bin photokitty)
  fi
fi

BIN="$ROOT/target/release/photokitty"
[[ -x "$BIN" ]] || { echo "error: $BIN not found (run without --skip-build)" >&2; exit 1; }

WORK="$(mktemp -d "${TMPDIR:-/tmp}/photokitty-flatpak.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT
BUILD_DIR="$WORK/build"
REPO_DIR="$WORK/repo"

echo "==> Initializing Flatpak build tree for $APP_ID ($VERSION)..."
flatpak build-init "$BUILD_DIR" "$APP_ID" org.freedesktop.Sdk org.freedesktop.Platform 26.08

FILES="$BUILD_DIR/files"
install -Dm755 "$BIN" "$FILES/bin/photokitty"
strip "$FILES/bin/photokitty" 2>/dev/null || true
if [[ -x "$ROOT/target/release/photocraft-cli" ]]; then
  install -Dm755 "$ROOT/target/release/photocraft-cli" "$FILES/bin/photocraft-cli"
  strip "$FILES/bin/photocraft-cli" 2>/dev/null || true
fi

install -Dm644 "$HERE/$APP_ID.desktop" "$FILES/share/applications/$APP_ID.desktop"
install -Dm644 "$HERE/$APP_ID.mime.xml" "$FILES/share/mime/packages/$APP_ID.xml"
mkdir -p "$FILES/share/metainfo"
sed -e "s/@VERSION@/$VERSION/g" -e "s/@DATE@/$DATE/g" \
  "$HERE/$APP_ID.metainfo.xml.in" >"$FILES/share/metainfo/$APP_ID.metainfo.xml"

for s in 16 24 32 48 64 128 256 512; do
  install -Dm644 "$ROOT/assets/app-icon/hicolor/${s}x${s}/apps/$APP_ID.png" \
    "$FILES/share/icons/hicolor/${s}x${s}/apps/$APP_ID.png"
done
install -Dm644 "$ROOT/assets/app-icon/hicolor/scalable/apps/$APP_ID.svg" \
  "$FILES/share/icons/hicolor/scalable/apps/$APP_ID.svg"

for f in README.md LICENSE LICENSE-MIT LICENSE-APACHE NOTICE ATTRIBUTION.md; do
  [[ -f "$ROOT/$f" ]] && install -Dm644 "$ROOT/$f" "$FILES/share/doc/photokitty/$f"
done

echo "==> Finishing Flatpak sandbox permissions..."
flatpak build-finish "$BUILD_DIR" \
  --command=photokitty \
  --socket=wayland \
  --socket=fallback-x11 \
  --share=ipc \
  --share=network \
  --device=dri \
  --socket=cups \
  --system-talk-name=org.freedesktop.Avahi \
  --filesystem=~/.cups:ro \
  --filesystem=xdg-pictures \
  --filesystem=xdg-documents

echo "==> Exporting OSTree repository & single-file bundle..."
flatpak build-export "$REPO_DIR" "$BUILD_DIR" stable
flatpak build-bundle --runtime-repo="$FLATHUB" "$REPO_DIR" "$OUT" "$APP_ID" stable

if [[ "$INSTALL" = 1 ]]; then
  flatpak install --user -y --noninteractive --reinstall "$OUT"
fi

echo "==> Done: $OUT"
ls -lh "$OUT"
