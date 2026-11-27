#!/usr/bin/env bash
set -euo pipefail

PREFIX="${HOME}/.local"
DATA_HOME="${XDG_DATA_HOME:-${HOME}/.local/share}"
CONFIG_HOME="${XDG_CONFIG_HOME:-${HOME}/.config}"
PURGE=0

usage() {
  cat <<'EOF'
Usage: ./uninstall.sh [OPTIONS]

Removes installed Chromoth binaries, icon, and desktop launcher entry.
User palettes, presets, and settings are preserved unless --purge is passed.

Options:
  --prefix <dir>   Installation prefix used during install (default: ~/.local)
  --purge          Also delete saved user palettes, presets, and config (~/.config/studio.chromoth.app)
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
    --purge)
      PURGE=1
      shift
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
CONFIG_DIR="${CONFIG_HOME}/studio.chromoth.app"

removed=()

for f in \
  "${BIN_DIR}/chromoth-studio" \
  "${BIN_DIR}/chromoth" \
  "${APP_DIR}/chromoth.desktop" \
  "${ICON_ROOT}/128x128/apps/chromoth.png" \
  "${ICON_ROOT}/256x256/apps/chromoth.png" \
  "${ICON_ROOT}/512x512/apps/chromoth.png" \
  "${ICON_ROOT}/scalable/apps/chromoth.svg"
do
  if [[ -e "${f}" || -L "${f}" ]]; then
    rm -f "${f}"
    removed+=("${f}")
  fi
done

if [[ -d "${APP_DIR}" ]] && command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "${APP_DIR}" >/dev/null 2>&1 || true
fi
if [[ -d "${ICON_ROOT}" ]] && command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f "${ICON_ROOT}" >/dev/null 2>&1 || true
fi

if [[ "${PURGE}" -eq 1 && -d "${CONFIG_DIR}" ]]; then
  rm -rf "${CONFIG_DIR}"
  removed+=("${CONFIG_DIR} (user config, palettes & presets)")
fi

if [[ ${#removed[@]} -eq 0 ]]; then
  echo "Chromoth does not appear to be installed under ${PREFIX}."
else
  echo "Removed Chromoth installation:"
  for item in "${removed[@]}"; do
    echo "  - ${item}"
  done
fi

if [[ "${PURGE}" -eq 0 && -d "${CONFIG_DIR}" ]]; then
  echo ""
  echo "Preserved saved palettes & presets in ${CONFIG_DIR}."
  echo "Re-run with --purge to remove them as well."
fi
