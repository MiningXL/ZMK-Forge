#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR"

SKIP_BUILD=0
DOWNLOAD_TOOLS=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --skip-build)
      SKIP_BUILD=1
      shift
      ;;
    --download-tools)
      DOWNLOAD_TOOLS=1
      shift
      ;;
    -h|--help)
      echo "Usage: $0 [--skip-build] [--download-tools]"
      echo "Environment overrides: VERSION, OUT_DIR, LINUXDEPLOY"
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 1
      ;;
  esac
done

VERSION="${VERSION:-$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -n1)}"
VERSION="${VERSION#v}"
OUT_DIR="${OUT_DIR:-$ROOT_DIR/dist}"
WORK_DIR="$ROOT_DIR/target/appimage"
APPDIR="$WORK_DIR/AppDir"
TOOLS_DIR="$WORK_DIR/tools"
ARCH="x86_64"
OUTPUT_APPIMAGE="$OUT_DIR/ZMK-Forge-${VERSION}-${ARCH}.AppImage"

if [[ "$SKIP_BUILD" -eq 0 ]]; then
  echo "[zmk-forge] Building release binary..."
  cargo build --release -p zmk-forge-app
fi

BIN_SRC="$ROOT_DIR/target/release/zmk-forge"
if [[ ! -x "$BIN_SRC" ]]; then
  echo "Release binary not found at $BIN_SRC" >&2
  exit 1
fi

echo "[zmk-forge] Assembling AppDir at $APPDIR..."
rm -rf "$APPDIR"
mkdir -p \
  "$APPDIR/usr/bin" \
  "$APPDIR/usr/share/applications" \
  "$APPDIR/usr/share/icons/hicolor/scalable/apps" \
  "$APPDIR/usr/share/icons/hicolor/256x256/apps" \
  "$APPDIR/usr/share/metainfo" \
  "$APPDIR/usr/share/zmk-forge/fixtures" \
  "$OUT_DIR"

install -m 0755 "$BIN_SRC" "$APPDIR/usr/bin/zmk-forge"
install -m 0644 "$ROOT_DIR/packaging/linux/zmk-forge.desktop" \
  "$APPDIR/usr/share/applications/zmk-forge.desktop"
install -m 0644 "$ROOT_DIR/packaging/linux/zmk-forge.svg" \
  "$APPDIR/usr/share/icons/hicolor/scalable/apps/zmk-forge.svg"
install -m 0644 "$ROOT_DIR/packaging/linux/zmk-forge.png" \
  "$APPDIR/usr/share/icons/hicolor/256x256/apps/zmk-forge.png"
install -m 0644 "$ROOT_DIR/packaging/linux/io.github.miningxl.zmk_forge.metainfo.xml" \
  "$APPDIR/usr/share/metainfo/io.github.miningxl.zmk_forge.metainfo.xml"

cp -a "$ROOT_DIR/fixtures/corne-split" "$APPDIR/usr/share/zmk-forge/fixtures/"
cp -a "$ROOT_DIR/fixtures/ansi-60" "$APPDIR/usr/share/zmk-forge/fixtures/"

cat > "$APPDIR/AppRun" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
APPDIR="$(dirname "$(readlink -f "$0")")"
export ZMK_FORGE_FIXTURES_DIR="$APPDIR/usr/share/zmk-forge/fixtures"
export LD_LIBRARY_PATH="$APPDIR/usr/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
exec "$APPDIR/usr/bin/zmk-forge" "$@"
EOF
chmod 0755 "$APPDIR/AppRun"

LINUXDEPLOY_BIN="${LINUXDEPLOY:-}"
if [[ -z "$LINUXDEPLOY_BIN" ]]; then
  if command -v linuxdeploy >/dev/null 2>&1; then
    LINUXDEPLOY_BIN="$(command -v linuxdeploy)"
  elif [[ -x "$TOOLS_DIR/linuxdeploy-${ARCH}.AppImage" ]]; then
    LINUXDEPLOY_BIN="$TOOLS_DIR/linuxdeploy-${ARCH}.AppImage"
  elif [[ "$DOWNLOAD_TOOLS" -eq 1 ]]; then
    mkdir -p "$TOOLS_DIR"
    LINUXDEPLOY_BIN="$TOOLS_DIR/linuxdeploy-${ARCH}.AppImage"
    echo "[zmk-forge] Downloading linuxdeploy..."
    curl -fsSL \
      "https://github.com/linuxdeploy/linuxdeploy/releases/download/continuous/linuxdeploy-${ARCH}.AppImage" \
      -o "$LINUXDEPLOY_BIN"
    chmod 0755 "$LINUXDEPLOY_BIN"
  else
    echo "linuxdeploy not found. Install it, set LINUXDEPLOY, or pass --download-tools." >&2
    exit 1
  fi
fi

echo "[zmk-forge] Packaging $OUTPUT_APPIMAGE..."
rm -f "$OUTPUT_APPIMAGE" "$OUTPUT_APPIMAGE.sha256"
APPIMAGE_EXTRACT_AND_RUN=1 \
  ARCH="$ARCH" \
  OUTPUT="$OUTPUT_APPIMAGE" \
  "$LINUXDEPLOY_BIN" \
    --appdir "$APPDIR" \
    --executable "$APPDIR/usr/bin/zmk-forge" \
    --desktop-file "$APPDIR/usr/share/applications/zmk-forge.desktop" \
    --icon-file "$APPDIR/usr/share/icons/hicolor/256x256/apps/zmk-forge.png" \
    --custom-apprun "$APPDIR/AppRun" \
    --output appimage

(
  cd "$OUT_DIR"
  sha256sum "$(basename "$OUTPUT_APPIMAGE")" > "$(basename "$OUTPUT_APPIMAGE").sha256"
)

echo "[zmk-forge] Done:"
echo "  $OUTPUT_APPIMAGE"
echo "  $OUTPUT_APPIMAGE.sha256"
