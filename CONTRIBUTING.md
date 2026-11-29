# Developing & Contributing to Chromoth

This guide covers building Chromoth from source, running the desktop dev server, executing tests, and navigating the workspace architecture.

---

## Prerequisites

- **Rust** toolchain (`1.90+`, Edition 2024)
- **Node.js** (`20+`) and **pnpm** (`9+`)
- **FFmpeg** (`ffmpeg` on `PATH`) for video import, audio envelope extraction, and MP4/WebM/GIF animation export
- **Tauri v2 system dependencies** (on Linux: `webkit2gtk-4.1`, `gtk3`, `libayatana-appindicator`, `librsvg`, `openssl` — see [Tauri Prerequisites](https://v2.tauri.app/start/prerequisites/))

---

## Workspace Layout

```text
chromoth/
├── crates/
│   ├── chromoth-core/   # Pure Rust rendering, Risograph, Plotter, FX, SVG, batch & project engine
│   └── chromoth-cli/    # Unified headless & Live Desktop Control CLI (`chromoth`)
├── src-tauri/           # Tauri v2 desktop host (`chromoth-studio`), palette/preset stores, FFmpeg & control socket
├── src/                 # React + TypeScript hardware-rack UI & viewport
├── docs/assets/         # README screenshots & output showcase renders
├── packaging/arch/      # Arch Linux / Omarchy PKGBUILD, .desktop, .omarchy metadata & build-pkg.sh
├── install.sh           # Streamlined release build + user installer
└── uninstall.sh         # Clean uninstaller (optional --purge)
```

---

## Local Development Workflow

```bash
# Install frontend dependencies
pnpm install

# Launch desktop studio with Vite hot-reload
pnpm tauri:dev
```

### Running Tests & Type Checks

```bash
# Full Rust workspace tests (core engine, CLI integration, Tauri backend)
cargo test --workspace

# TypeScript check + Vitest unit tests (including Rust ↔ TS parity fixtures)
pnpm exec tsc --noEmit
pnpm test
```

---

## Building Release Artifacts

```bash
# Build native Linux bundles (AppImage, deb, rpm)
pnpm tauri:build

# Or build standalone release binaries without packaging bundles
pnpm tauri build --no-bundle
cargo build --release -p chromoth-cli

# Install already-built release binaries without rebuilding
./install.sh --skip-build
```

---

## Live Desktop Control Socket (Agent & Script Integration)

While `chromoth-studio` is running, it exposes a local user-only (`0600`) Unix domain socket at:

```text
$XDG_RUNTIME_DIR/chromoth-control.sock
```

You can inspect the full machine-readable engine schema and drive the running desktop window from scripts or external agents via `chromoth schema` and `chromoth live ...`.
