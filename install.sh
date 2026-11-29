#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
PREFIX="${HOME}/.local"
DATA_HOME="${XDG_DATA_HOME:-${HOME}/.local/share}"
SKIP_BUILD=0
INSTALL_DESKTOP=1

usage() {
  cat <<'EOF'
Usage: ./install.sh [OPTIONS]

Builds and installs Chromoth Studio (desktop app), the `chromoth` CLI,
icon, and Linux desktop launcher entry.

Options:
  --prefix <dir>   Installation prefix for binaries (default: ~/.local)
  --skip-build     Install existing binaries from target/release without rebuilding
  --no-desktop     Skip installing the .desktop launcher entry and icon
  --uninstall      Run uninstall.sh instead
  -h, --help       Show this help message
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --prefix)
      [[ $# -ge 2 ]] || { echo "error: --prefix requires a directory argument" >&2; exit 1; }
      PREFIX="$2"
      shift 2
      ;;
    --skip-build)
      SKIP_BUILD=1
      shift
      ;;
    --no-desktop)
      INSTALL_DESKTOP=0
      shift
      ;;
    --uninstall)
      shift
      exec "${SCRIPT_DIR}/uninstall.sh" "$@"
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "error: unknown option '$1' (try --help)" >&2
      exit 1
      ;;
  esac
done

BIN_DIR="${PREFIX}/bin"
APP_DIR="${DATA_HOME}/applications"
ICON_ROOT="${DATA_HOME}/icons/hicolor"

if [[ "${SKIP_BUILD}" -eq 0 ]]; then
  for cmd in cargo pnpm node; do
    if ! command -v "${cmd}" >/dev/null 2>&1; then
      echo "error: required tool '${cmd}' not found on PATH. See CONTRIBUTING.md for prerequisites." >&2
      exit 1
    fi
  done

  if ! command -v ffmpeg >/dev/null 2>&1; then
    echo "warning: 'ffmpeg' not found on PATH — video import, audio reactivity, and MP4/WebM/GIF export require ffmpeg." >&2
  fi

  echo "==> Installing frontend dependencies (frozen lockfile)..."
  (cd "${SCRIPT_DIR}" && pnpm install --frozen-lockfile)

  echo "==> Building Chromoth Studio (release)..."
  (cd "${SCRIPT_DIR}" && pnpm tauri build --no-bundle)

  echo "==> Building Chromoth CLI (release)..."
  (cd "${SCRIPT_DIR}" && cargo build --release --locked -p chromoth-cli)
fi

STUDIO_BIN="${SCRIPT_DIR}/target/release/chromoth-studio"
CLI_BIN="${SCRIPT_DIR}/target/release/chromoth"

if [[ ! -x "${STUDIO_BIN}" || ! -x "${CLI_BIN}" ]]; then
  echo "error: release binaries not found in target/release/ (run without --skip-build)" >&2
  exit 1
fi

echo "==> Installing binaries into ${BIN_DIR}..."
install -Dm755 "${STUDIO_BIN}" "${BIN_DIR}/chromoth-studio"
install -Dm755 "${CLI_BIN}" "${BIN_DIR}/chromoth"

if [[ "${INSTALL_DESKTOP}" -eq 1 && "$(uname -s)" == "Linux" ]]; then
  echo "==> Installing desktop entry and icons..."
  install -Dm644 "${SCRIPT_DIR}/src-tauri/icons/128x128.png" "${ICON_ROOT}/128x128/apps/chromoth.png"
  install -Dm644 "${SCRIPT_DIR}/src-tauri/icons/128x128@2x.png" "${ICON_ROOT}/256x256/apps/chromoth.png"
  install -Dm644 "${SCRIPT_DIR}/src-tauri/icons/icon.png" "${ICON_ROOT}/512x512/apps/chromoth.png"
  mkdir -p "${APP_DIR}"
  # Escape desktop Exec path per freedesktop Desktop Entry Specification (handles spaces & special chars)
  EXEC_BIN="${BIN_DIR}/chromoth-studio"
  EXEC_ESCAPED="${EXEC_BIN//\\/\\\\}"
  EXEC_ESCAPED="${EXEC_ESCAPED//\"/\\\"}"
  EXEC_ESCAPED="${EXEC_ESCAPED//\$/\\\$}"
  EXEC_ESCAPED="${EXEC_ESCAPED//\`/\\\`}"
  cat > "${APP_DIR}/chromoth.desktop" <<EOF
[Desktop Entry]
Name=Chromoth
GenericName=Print, Raster & Signal Studio
Comment=Creative dithering, risograph, analog signal, pen plotter, kinetic type & video studio
Exec="${EXEC_ESCAPED}" %f
Icon=chromoth
Terminal=false
Type=Application
Categories=Graphics;2DGraphics;RasterGraphics;
Keywords=dither;risograph;halftone;pixel;ascii;plotter;vhs;glitch;video;
StartupWMClass=chromoth-studio
MimeType=image/png;image/jpeg;image/webp;image/bmp;image/gif;image/tiff;video/mp4;video/webm;video/quicktime;video/x-matroska;video/x-msvideo;
EOF

  if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "${APP_DIR}" >/dev/null 2>&1 || true
  fi
  if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -q -t -f "${DATA_HOME}/icons/hicolor" >/dev/null 2>&1 || true
  fi
fi

echo ""
echo "Chromoth installed:"
echo "  Desktop Studio : ${BIN_DIR}/chromoth-studio"
echo "  CLI            : ${BIN_DIR}/chromoth"
if [[ "${INSTALL_DESKTOP}" -eq 1 && "$(uname -s)" == "Linux" ]]; then
  echo "  Launcher Entry : ${APP_DIR}/chromoth.desktop"
fi

case ":${PATH}:" in
  *":${BIN_DIR}:"*) ;;
  *)
    echo ""
    echo "Note: ${BIN_DIR} is not on your PATH. Add this to your shell profile:"
    echo "  export PATH=\"${BIN_DIR}:\$PATH\""
    ;;
esac
