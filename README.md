# Chromoth

**Print, Raster & Signal Studio** — a standalone Linux creative dithering, Risograph press, pen plotter, ASCII, analog signal, procedural generator, and looping video studio built with **Rust**, **Tauri v2**, **React + TypeScript**, and **FFmpeg**.

> **Release `v0.2.0`:** Built and tested for Linux (Arch / Omarchy primary). Native reproducible Arch package (`PKGBUILD`) and local user installer (`./install.sh`) included.

Designed around a tactile hardware-rack workflow with a pure `#000000` canvas, real-time Rust/Rayon rendering, full vector & video export, and an agent-ready CLI + local Unix socket control plane.

![Chromoth Studio — Multi-Drum Risograph Press, Palette Sync & Hardware Rack](docs/assets/hero-studio.webp)

---

## Live Split-Compare, Timeline & Multi-FX Rack

![Chromoth Studio — Split Compare, Timeline & Modulators, Thermal + Displacement + NTSC/VHS Stack](docs/assets/hero-timeline-fx.webp)

---

## Output Showcase

All six renders below were generated directly from a single source artwork using the `chromoth` CLI engine:

| **Risograph · Palette-Synced Obsidian** | **Risograph · 3-Drum Warm Cream** | **Pen Plotter · Flow Field** |
| :---: | :---: | :---: |
| ![Risograph Obsidian Palette Sync](docs/assets/showcase-riso-obsidian.webp) | ![Risograph 3-Drum Warm Cream](docs/assets/showcase-riso-cream.webp) | ![Pen Plotter Flow Field](docs/assets/showcase-plotter-gold.webp) |
| **FLIR Thermal + NTSC/VHS Broadcast** | **Masked Pixel Sort + Halftone** | **ASCII Braille + Phosphor Glow** |
| ![Thermal + NTSC/VHS](docs/assets/showcase-thermal-vhs.webp) | ![Masked Pixel Sort](docs/assets/showcase-pixel-sort.webp) | ![ASCII Braille Phosphor Glow](docs/assets/showcase-ascii-neo.webp) |

---

## Core Engines (`chromoth-core`)

Chromoth runs **5 native render modes** feeding into a **24-effect stackable post-FX pipeline**, **output compositor**, **timeline/LFO/audio modulator engine**, and **multi-format exporter**.

### 1. Multi-Drum Risograph Press (`risograph`)
- **Live Palette Bank ↔ Drum Sync (`PAL SYNC`):** Drums automatically pull distinct, paper-contrasting ink colors from your loaded palette ramp, with a **1-click palette swatch strip & optgroup selector on every drum** so you can pin any exact swatch per drum (`D1`–`D4`) without leaving sync, plus `AUTO` reset.
- **18 Authentic Spot Inks + Custom Inks:** Fluorescent Pink, Federal Blue, Sunflower, Bright Red, Teal, Mint, Hunter Green, Kelly Green, Cornflower, Fluorescent Orange, Violet, Burgundy, Metallic Gold, Medium Blue, Yellow, Crimson, Black, White.
- **Physical Print Simulation:** 1–4 drums with *Auto Spot* (NNLS), *Luminance Bands*, or *CMYK Channels* separation; per-drum stochastic soy-ink grain or rotated halftone dot/line screens; X/Y misregistration offsets & seamless elliptical sheet-feed drift; Multiply/Screen overprint; 6 paper stocks (*Warm Cream*, *Newsprint*, *Pure White*, *Kraft*, *Obsidian*, *Custom*).
- **True Multi-Plate SVG Export (`svg-riso`):** Emits per-drum `<g id="drum_...">` spot layers with `multiply` (light paper) or `screen` (dark paper) blending, audio/keyframe/drift evaluation, and optional crop & registration crosshairs.

### 2. 67 Dithering & Hardware Algorithms (`dither`)
- **Error Diffusion (15):** Floyd-Steinberg, False Floyd-Steinberg, Atkinson, Jarvis-Judice-Ninke, Stucki, Burkes, Sierra 3-Row, Two-Row Sierra, Sierra Lite, Stevenson-Arce, Shiau-Fan (4 & 5), Fan, Riemersma (Hilbert), Variable (Ostromoukhov).
- **Ordered (5):** Bayer 2×2, 4×4, 8×8, 16×16, Beehive (decoupled `Cell Size` vs. `Scale`).
- **Pattern (8):** Crosshatch, Diagonal Hatch, Horizontal Lines, Vertical Lines, Halftone Dots, Diamond Grid, Organic Stipple, Blue Noise.
- **Glitch (17):** Uniform Modulation X/Y, Modulation Lines, Wave Dither, Error Overflow, Directional Bleed X/Y, Scanline Drift, Row Sort Dither, Channel Desync, Threshold Wrap, Bit-Crush Diffusion, Block Corrupt, Signal Interference, Feedback Echo, Pixel Tear, Bitplane XOR.
- **Special & Halftone (18):** CMYK Halftone, Halftone Circle/Ellipse/Line/Square, Concentric Rings, Spiral Halftone, Contour Edge Dither, CRT Aperture Grille, CRT Shadow Mask, Woodcut Engraving, Mezzotint Grain, Riso Duotone, Voronoi Mosaic, Reaction Stripes, Optical Moiré, Lissajous Weave, Xerox Grain.
- **Retro Hardware (4):** ZX Spectrum Clash (8×8 attribute block constraint), C64 Multicolor (double-wide pixels, 4 colors/cell), Game Boy DMG LCD, Apple II Artifact.

### 3. Pen Plotter Vector Engine (`plotter`)
- **4 Stroke Algorithms:** `line_raster`, `flow_field`, `voronoi_stipple`, and `squiggle_spiral`.
- **AxiDraw-Ready Stroke SVG (`svg-plotter`):** Native `<path fill="none" stroke="..."/>` and `<circle>` output grouped by pen color and nearest-neighbor sorted to minimize pen-up travel.

### 4. ASCII / Unicode Engine (`ascii`) & Shape Shifter (`shape_shifter`)
- **48 Built-in Charsets** across 11 categories (classic, block shades, Braille, geometry, arrows, math/circuit/astro symbols, runes, Katakana, alchemy), custom character injection, animatable Character Offset, *Neo Glow* sweep, and raw `.txt` grid export.
- **Shape Shifter:** 16 built-in SDF shapes, Grid / Hex / Jitter distribution, and custom PNG/JPG silhouette mask import.

### 5. Palette Studio, Presets & Procedural Generators
- **24 Built-in Palettes & 25 Built-in Presets** with full custom persistence.
- **Quantization:** Luminance Ramp (Smooth & *Cycle Glitch* mismatch), Perceptual OKLab, Nearest RGB, Reverse Ramp, 2–32 color depth.
- **Interchange & Auto-Extraction:** Import/export `.json`, `.zip`, `.hex`, `.gpl`, **Omarchy `colors.toml`**, and **Base16 / Base24** (`.yaml` / `.yml` / `.toml`). Extract palettes from the active canvas, reference files, or clipboard screenshots (*Retro Contrast*, *OKLab K-Means*, *Median Cut*).
- **4 Live Procedural Generators:** `kinetic_type`, `mesh_gradient`, `simplex_noise`, and `optical_moire` — render standalone canvases with no source image required.

### 6. 24 Stackable Post-FX, Compositor & Audio-Reactive Timeline
- **Print & Analog:** Ink Bleed (*Trash Press*), Copyscan (*Photocopy*), NTSC/VHS Broadcast, CRT/Chromatic Aberration, JPEG Glitch, Stress Relief, Lick.
- **Thermal, CV & Spatial:** FLIR Thermal (5 thermal palettes), Blob Track HUD, Displacement Map, Low Poly, Blur, Sharpen, Tint, Epsilon Glow.
- **Time-Sculpting & Animated FX:** Pixel Sort, Slit-Scan, Datamosh, Feedback Loop, Pixel Disintegrate, Corona Pulse, Scanline Melt, Echo Trail, ASCII Overlay.
- **Output Compositor:** Blend processed output back over the source (`Normal`, `Multiply`, `Screen`, `Overlay`, `Difference`, `Exclusion`) with opacity and `Highlights`, `Shadows`, or Sobel `Edges` masking.
- **Timeline, LFOs & Audio Reactivity:** Native video import & scrubbing, **9 Temporal Variation patterns**, keyframe tracks, **6 LFO waveforms** (`sine`, `triangle`, `saw`, `square`, `random_step`, `perlin`), **4-band audio envelope extraction** (`bass`, `mid`, `treble`, `rms` from MP3/WAV/FLAC/MP4), and mathematically closed seamless loops (`normal`, `seamless_crossfade`, `ping_pong`, `--snap-loop`).

---

## Export Formats

| Category | Formats & Capabilities |
| --- | --- |
| **Static Raster** | `PNG`, `JPG`, `WebP` (up to `8×` lossless nearest-neighbor upscale) + full-res Clipboard Copy |
| **Video & Animation** | `MP4` (H.264), `WebM`, `GIF`, and transparent `PNG Sequence` via FFmpeg |
| **Vector SVG** | Black Print/Embroidery (`svg-black`), Multi-Layer Color (`svg-color`), Multi-Drum Riso Plates (`svg-riso`), Pen Plotter Strokes (`svg-plotter`) |
| **Text & Projects** | Raw ASCII character grid (`.txt`), multi-image **Batch Processor**, and self-contained `.chromoth` project bundles (plus legacy `.dproj` read support) |

---

## Install & Uninstall

### Arch Linux / Omarchy (Package)

Build and install as a native `pacman` package (installs `/usr/bin/chromoth-studio`, `/usr/bin/chromoth`, icon, desktop launcher, and license):

```bash
# Build & install the Arch/Omarchy package
cd packaging/arch && ./build-pkg.sh -i

# Uninstall cleanly with pacman (keeps saved palettes & presets in ~/.config/studio.chromoth.app)
sudo pacman -Rns chromoth
```

> If you previously installed a local copy into `~/.local` with `./install.sh`, run `./uninstall.sh` so it doesn't shadow the system package.

### Local User Install (Other Linux Distros)

Requires **Rust** (`1.90+`), **Node** (`20+`), **pnpm** (`9+`), **FFmpeg** (for video/audio/animation export), and standard [Tauri v2 WebKitGTK libraries](https://v2.tauri.app/start/prerequisites/).

```bash
# Build & install into ~/.local (binaries, icon, and desktop launcher)
./install.sh

# Uninstall binaries, icon, and desktop launcher (preserves saved palettes & presets)
./uninstall.sh

# Full uninstall including saved palettes, presets, and config (~/.config/studio.chromoth.app)
./uninstall.sh --purge
```

> Pass `--prefix /custom/dir` to either script to install or remove outside `~/.local`, or `./install.sh --no-desktop` for CLI/headless environments.

Launch from your application menu (**Chromoth**) or directly from a terminal with an image, video, or project file:

```bash
chromoth-studio
chromoth-studio ./artwork.png
chromoth-studio ./poster.chromoth
```

---

## CLI & Live Desktop Control

`chromoth` works both **headlessly** (for scripts, CI, and batch pipelines) and as a **live remote controller** over a user-only (`0600`) Unix socket (`$XDG_RUNTIME_DIR/chromoth-control.sock`) to drive a running `chromoth-studio` window in real time.

```bash
# Inspect machine-readable built-in engine schema & catalogs (`list palettes` also includes saved user palettes)
chromoth schema
chromoth list algorithms --category hardware
chromoth list palettes
chromoth list presets --category print

# Headless image, vector & generator renders
chromoth render input.png -o poster.png --mode risograph --palette neon_miami --effect ink_bleed --json
chromoth render input.png -o plates.svg --mode risograph --palette ./colors.toml --format svg-riso --json
chromoth render input.png -o strokes.svg --preset builtin_plotter_flow_gold --format svg-plotter --json
chromoth render generator -o kinetic.png --preset builtin_kinetic_swiss_poster --json

# Headless seamless looping video + matching still & .chromoth project
chromoth render-loop input.png -o loop.mp4 \
  --preset builtin_lfo_breathing_thermal \
  --frames 96 --fps 24 --loop-mode seamless_crossfade --snap-loop \
  --still-out loop-cover.webp --project-out loop.chromoth --json

# Headless batch processing (input-safe naming, custom palettes, all export formats)
chromoth batch ./photos/*.png --out-dir ./out --preset builtin_chromoth_riso_3drum --palette pico_studio --json
chromoth batch ./photos/*.png --out-dir ./plates --format svg-riso --palette ./theme.hex --depth 8

# Inspect or re-render self-contained .chromoth project files
chromoth project inspect ./poster.chromoth --json
chromoth project render ./poster.chromoth -o ./poster-4x.png --upscale 4

# Extract a palette from any image
chromoth extract-palette input.png --count 6 --method retro_contrast -o palette.json

# Drive a running Chromoth desktop window live
chromoth live ping
chromoth live load-image ./photo.png
chromoth live patch '{"mode":"risograph","riso":{"paperStock":"obsidian","syncPalette":true}}'
chromoth live add-effect ink_bleed --params '{"strength":0.7,"spread":5.0}'
chromoth live snapshot -o /tmp/live-preview.png
chromoth live export -o ./plates.svg --format svg-riso
```

---

## Desktop Keyboard Shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl + O` | Open image |
| `Ctrl + V` | Paste image from clipboard |
| `Ctrl + C` | Copy full-resolution render to clipboard |
| `Ctrl + E` | Open still / SVG export modal |
| `Ctrl + Shift + E` | Open video / animation export modal |
| `Space` | Play / pause timeline |
| `B` | Toggle split before/after comparison |
| `P` | Toggle Presets browser |
| `T` | Toggle Timeline & Modulators dock |
| `R` | Show / hide hardware rack dock |

Drag and drop any image, video, or `.chromoth` / `.dproj` file onto the canvas, and scroll the mouse wheel over the Palette Bank swatch grid to cycle palettes live.

---

## Development & Contributing

For development setup, workspace architecture, test suites, and custom build targets, see **[CONTRIBUTING.md](CONTRIBUTING.md)**.

---

## License

Licensed under the [MIT License](LICENSE).
