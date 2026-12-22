#!/usr/bin/env bash
# ============================================================================
# Plantilla oficial de compilacion y empaquetado para Linux (HeroZaGa Studios)
# - Soporta x86_64 (x64) y aarch64 (arm64).
#   Uso: ./scripts/build-linux.sh [x64|arm64]
# - Genera:
#   1. Portable `.tar.gz` (ejecutable unico listo para correr).
#   2. Paquete `.deb` (si `dpkg-deb` esta instalado).
#   3. Portable `.AppImage` universal entre distros (si `appimagetool` esta instalado).
# ============================================================================
set -euo pipefail

ARCH_ARG="${1:-auto}"
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT_DIR="$ROOT_DIR/target/packages"

# --- Personaliza estos valores para tu proyecto ---
APP_NAME="SharedxAI"
APP_SLUG="sharedxai"
BIN_NAME="sharedxai"
APP_DESC="Comparte carpetas locales para IA mediante servidor HTTP embebido, tuneles o GitHub Gists"
MAINTAINER="HeroZaGa Studios <contact@herozagastudios.dev>"

if [[ "$ARCH_ARG" == "auto" ]]; then
  case "$(uname -m)" in
    aarch64|arm64) ARCH_LABEL="arm64" ;;
    *) ARCH_LABEL="x64" ;;
  esac
else
  ARCH_LABEL="$ARCH_ARG"
fi

case "$ARCH_LABEL" in
  x64|x86_64)
    TARGET="x86_64-unknown-linux-gnu"
    DEB_ARCH="amd64"
    APPIMAGE_ARCH="x86_64"
    ARCH_LABEL="x64"
    ;;
  arm64|aarch64)
    TARGET="aarch64-unknown-linux-gnu"
    DEB_ARCH="arm64"
    APPIMAGE_ARCH="aarch64"
    ARCH_LABEL="arm64"
    ;;
  *)
    echo "Arquitectura no soportada: $ARCH_LABEL (usa x64 o arm64)" >&2
    exit 1
    ;;
esac

VER="$(awk '/^\[package\]/{f=1;next}/^\[/{f=0} f && /^version[[:space:]]*=/{gsub(/.*=[[:space:]]*"|".*/,""); print; exit}' "$ROOT_DIR/Cargo.toml")"
if [[ -z "$VER" ]]; then
  echo "Error: no se pudo leer version desde Cargo.toml" >&2
  exit 1
fi

mkdir -p "$OUT_DIR"
cd "$ROOT_DIR"

echo "=== Compilando Linux $ARCH_LABEL ($TARGET) ==="
cargo build --release --target "$TARGET"
BIN_PATH="$ROOT_DIR/target/$TARGET/release/$BIN_NAME"

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT

render_desktop() {
  sed \
    -e "s|__APP_NAME__|$APP_NAME|g" \
    -e "s|__APP_DESC__|$APP_DESC|g" \
    -e "s|__BIN_NAME__|$BIN_NAME|g" \
    -e "s|__APP_SLUG__|$APP_SLUG|g" \
    "$ROOT_DIR/packaging/linux/app.desktop.template"
}

# 1. Portable .tar.gz
PORT_DIR="$STAGE/$APP_SLUG-$VER-linux-$ARCH_LABEL"
mkdir -p "$PORT_DIR"
cp "$BIN_PATH" "$PORT_DIR/$BIN_NAME"
chmod +x "$PORT_DIR/$BIN_NAME"
printf "portable=1\n" > "$PORT_DIR/portable.txt"
TAR_OUT="$OUT_DIR/$APP_SLUG-$VER-linux-$ARCH_LABEL-portable.tar.gz"
tar -C "$STAGE" -czf "$TAR_OUT" "$(basename "$PORT_DIR")"

# 2. Paquete .deb (Debian / Ubuntu / Mint / Zorin)
if command -v dpkg-deb >/dev/null 2>&1; then
  DEB_DIR="$STAGE/deb"
  mkdir -p "$DEB_DIR/DEBIAN" "$DEB_DIR/usr/bin" "$DEB_DIR/usr/share/applications" "$DEB_DIR/usr/share/icons/hicolor/scalable/apps"
  cp "$BIN_PATH" "$DEB_DIR/usr/bin/$BIN_NAME"
  chmod 755 "$DEB_DIR/usr/bin/$BIN_NAME"
  render_desktop > "$DEB_DIR/usr/share/applications/$APP_SLUG.desktop"
  if [[ -f "$ROOT_DIR/assets/icons/app/app.svg" ]]; then
    cp "$ROOT_DIR/assets/icons/app/app.svg" "$DEB_DIR/usr/share/icons/hicolor/scalable/apps/$APP_SLUG.svg"
  fi
  cat > "$DEB_DIR/DEBIAN/control" <<EOF
Package: $APP_SLUG
Version: $VER
Section: utils
Priority: optional
Architecture: $DEB_ARCH
Maintainer: $MAINTAINER
Description: $APP_NAME
 $APP_DESC
EOF
  DEB_OUT="$OUT_DIR/$APP_SLUG-$VER-linux-$ARCH_LABEL.deb"
  dpkg-deb --build --root-owner-group "$DEB_DIR" "$DEB_OUT" >/dev/null
fi

# 3. Portable .AppImage (universal entre distros Linux para esta arquitectura)
if command -v appimagetool >/dev/null 2>&1; then
  APPDIR="$STAGE/$APP_SLUG.AppDir"
  mkdir -p "$APPDIR/usr/bin"
  cp "$BIN_PATH" "$APPDIR/usr/bin/$BIN_NAME"
  chmod 755 "$APPDIR/usr/bin/$BIN_NAME"
  render_desktop > "$APPDIR/$APP_SLUG.desktop"
  if [[ -f "$ROOT_DIR/assets/icons/app/app.svg" ]]; then
    cp "$ROOT_DIR/assets/icons/app/app.svg" "$APPDIR/$APP_SLUG.svg"
  fi
  cat > "$APPDIR/AppRun" <<EOF
#!/bin/sh
HERE="\$(dirname "\$(readlink -f "\$0")")"
exec "\$HERE/usr/bin/$BIN_NAME" "\$@"
EOF
  chmod +x "$APPDIR/AppRun"
  APPIMAGE_OUT="$OUT_DIR/$APP_SLUG-$VER-linux-$ARCH_LABEL-portable.AppImage"
  ARCH="$APPIMAGE_ARCH" appimagetool "$APPDIR" "$APPIMAGE_OUT" >/dev/null
fi

(
  cd "$OUT_DIR"
  sha256sum "$APP_SLUG-$VER-linux-$ARCH_LABEL"* > "SHA256SUMS-linux-$ARCH_LABEL.txt"
)

echo "=== Artefactos Linux ($ARCH_LABEL) generados en $OUT_DIR ==="
ls -lh "$OUT_DIR"/"$APP_SLUG-$VER-linux-$ARCH_LABEL"*
