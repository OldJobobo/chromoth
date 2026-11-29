#!/usr/bin/env bash
set -euo pipefail

PKG_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd -- "${PKG_DIR}/../.." && pwd)"

PKGVER="$(sed -n 's/^pkgver=//p' "${PKG_DIR}/PKGBUILD" | head -n 1)"
TARBALL="${PKG_DIR}/chromoth-${PKGVER}.tar.gz"
SOURCE_REF="${CHROMOTH_BUILD_REF:-HEAD}"
UPDATE_SUMS=0
PACK_ONLY=0
MAKEPKG_ARGS=()

for arg in "$@"; do
  case "${arg}" in
    --update-sums)
      UPDATE_SUMS=1
      ;;
    --pack-only)
      PACK_ONLY=1
      ;;
    *)
      MAKEPKG_ARGS+=("${arg}")
      ;;
  esac
done

# Produce a byte-reproducible source tarball from the tracked git tree (excluding packaging/arch
# and using ^{tree} so commit hash/mtime and PKGBUILD checksum updates never alter the archive digest).
echo "==> Packaging reproducible source tarball from git ref '${SOURCE_REF}': $(basename "${TARBALL}")"
git -C "${REPO_ROOT}" archive \
  --format=tar \
  --mtime="2026-01-01T00:00:00Z" \
  --prefix="chromoth-${PKGVER}/" \
  "${SOURCE_REF}^{tree}" \
  -- . ':!packaging/arch' \
  | gzip -n > "${TARBALL}"

cd "${PKG_DIR}"

if [[ "${UPDATE_SUMS}" -eq 1 ]]; then
  echo "==> Updating sha256sums in PKGBUILD..."
  TAR_SHA="$(sha256sum "${TARBALL}" | awk '{print $1}')"
  DESKTOP_SHA="$(sha256sum "${PKG_DIR}/chromoth.desktop" | awk '{print $1}')"
  python3 - "${PKG_DIR}/PKGBUILD" "${TAR_SHA}" "${DESKTOP_SHA}" <<'PY'
import re, sys
from pathlib import Path
p = Path(sys.argv[1])
txt = p.read_text()
replacement = f"sha256sums=('{sys.argv[2]}'\n            '{sys.argv[3]}')"
out, n = re.subn(r"sha256sums=\([^)]*\)", replacement, txt, count=1, flags=re.S)
if n != 1:
    raise SystemExit("Failed to update sha256sums in PKGBUILD")
p.write_text(out)
PY
fi

if [[ "${PACK_ONLY}" -eq 1 ]]; then
  echo "==> Verifying PKGBUILD checksums..."
  makepkg --verifysource --nobuild
  exit 0
fi

echo "==> Running makepkg..."
makepkg -fc "${MAKEPKG_ARGS[@]}"
