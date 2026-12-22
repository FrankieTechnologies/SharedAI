#!/usr/bin/env bash
# ============================================================================
# Plantilla oficial de compilacion y empaquetado para macOS (HeroZaGa Studios)
# - Compila Apple Silicon (aarch64-apple-darwin: M1/M2/M3/M4) e Intel (x86_64-apple-darwin).
# - Fusiona ambos con `lipo -create` para el binario Universal Mach-O nativo.
# - Genera 3 instaladores `.dmg` (sin portable .zip):
#   1. `<slug>-<ver>-macos.dmg`         (Universal: Apple Silicon + Intel)
#   2. `<slug>-<ver>-macos-silicon.dmg` (Apple Silicon M1/M2/M3/M4)
#   3. `<slug>-<ver>-macos-intel.dmg`   (Intel x86_64)
# ============================================================================
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT_DIR="$ROOT_DIR/target/packages"

# --- Personaliza estos valores para tu proyecto ---
APP_NAME="SharedxAI"
APP_SLUG="sharedxai"
BIN_NAME="sharedxai"
BUNDLE_ID="com.herozagastudios.sharedxai"

VER="$(awk '/^\[package\]/{f=1;next}/^\[/{f=0} f && /^version[[:space:]]*=/{gsub(/.*=[[:space:]]*"|".*/,""); print; exit}' "$ROOT_DIR/Cargo.toml")"
if [[ -z "$VER" ]]; then
  echo "Error: no se pudo leer version desde Cargo.toml" >&2
  exit 1
fi

mkdir -p "$OUT_DIR"
cd "$ROOT_DIR"

echo "=== Compilando macOS Apple Silicon (aarch64-apple-darwin) ==="
cargo build --release --target aarch64-apple-darwin

echo "=== Compilando macOS Intel (x86_64-apple-darwin) ==="
cargo build --release --target x86_64-apple-darwin

ARM_BIN="$ROOT_DIR/target/aarch64-apple-darwin/release/$BIN_NAME"
X64_BIN="$ROOT_DIR/target/x86_64-apple-darwin/release/$BIN_NAME"

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT

UNIV_BIN="$STAGE/$BIN_NAME-universal"
echo "=== Creando binario Universal Mach-O (lipo) ==="
lipo -create "$ARM_BIN" "$X64_BIN" -output "$UNIV_BIN"

build_dmg() {
  local bin_src="$1"
  local dmg_name="$2"
  local work_dir="$STAGE/work_$dmg_name"
  local app_dir="$work_dir/$APP_NAME.app"
  local dmg_stage="$work_dir/dmg"

  rm -rf "$work_dir"
  mkdir -p "$app_dir/Contents/MacOS" "$app_dir/Contents/Resources" "$dmg_stage"

  cp "$bin_src" "$app_dir/Contents/MacOS/$BIN_NAME"
  chmod +x "$app_dir/Contents/MacOS/$BIN_NAME"

  sed \
    -e "s|__APP_NAME__|$APP_NAME|g" \
    -e "s|__BIN_NAME__|$BIN_NAME|g" \
    -e "s|__BUNDLE_ID__|$BUNDLE_ID|g" \
    -e "s|__APP_VERSION__|$VER|g" \
    "$ROOT_DIR/packaging/macos/Info.plist.template" > "$app_dir/Contents/Info.plist"

  if [[ -f "$ROOT_DIR/assets/icons/app/app.icns" ]]; then
    cp "$ROOT_DIR/assets/icons/app/app.icns" "$app_dir/Contents/Resources/AppIcon.icns"
  fi

  # Firma ad-hoc para evitar alertas de binario dañado en Apple Silicon
  codesign --force --deep --sign - "$app_dir" >/dev/null 2>&1 || true

  cp -R "$app_dir" "$dmg_stage/"
  ln -s /Applications "$dmg_stage/Applications"

  local dmg_out="$OUT_DIR/$dmg_name"
  rm -f "$dmg_out"
  hdiutil create -volname "$APP_NAME" -srcfolder "$dmg_stage" -ov -format UDZO "$dmg_out"
}

echo "=== Empaquetando 3 DMG (Universal, Silicon, Intel) ==="
build_dmg "$UNIV_BIN" "$APP_SLUG-$VER-macos.dmg"
build_dmg "$ARM_BIN"  "$APP_SLUG-$VER-macos-silicon.dmg"
build_dmg "$X64_BIN"  "$APP_SLUG-$VER-macos-intel.dmg"

(
  cd "$OUT_DIR"
  shasum -a 256 "$APP_SLUG-$VER-macos"*.dmg > SHA256SUMS-macos.txt
)

echo "=== Artefactos macOS generados en $OUT_DIR ==="
ls -lh "$OUT_DIR"/"$APP_SLUG-$VER-macos"*.dmg
