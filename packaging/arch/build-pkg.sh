#!/usr/bin/env bash
set -euo pipefail

PKG_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd -- "${PKG_DIR}/../.." && pwd)"

PKGVER="$(sed -n 's/^pkgver=//p' "${PKG_DIR}/PKGBUILD" | head -n 1)"
TARBALL="${PKG_DIR}/chromoth-${PKGVER}.tar.gz"

echo "==> Packaging clean source tarball: $(basename "${TARBALL}")"
tar -czf "${TARBALL}" \
  --exclude='target' \
  --exclude='src-tauri/target' \
  --exclude='node_modules' \
  --exclude='dist' \
  --exclude='.git' \
  --exclude='packaging/arch/src' \
  --exclude='packaging/arch/pkg' \
  --exclude='packaging/arch/*.tar.gz' \
  --exclude='packaging/arch/*.pkg.tar.*' \
  --transform="s,^\.,chromoth-${PKGVER}," \
  -C "${REPO_ROOT}" .

cd "${PKG_DIR}"

if command -v updpkgsums >/dev/null 2>&1; then
  echo "==> Updating sha256sums in PKGBUILD..."
  updpkgsums
fi

echo "==> Running makepkg..."
makepkg -f "$@"
