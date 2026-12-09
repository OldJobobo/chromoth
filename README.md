# Chromoth

**Print, Raster & Signal Studio** — a standalone Linux creative dithering, Risograph press, CMYK offset, geometric mosaic, analog video synth, pen plotter, ASCII, Cinema Lab, procedural generator, and looping video studio built with **Rust**, **Vulkan `wgpu` GPU compute**, **Tauri v2**, **React + TypeScript**, and **FFmpeg**.

> **Release `v0.4.0`:** Built and tested for Linux (Arch / Omarchy primary). Native reproducible Arch package (`PKGBUILD`) and local user installer (`./install.sh`) included.

Designed around a tactile hardware-rack workflow with a pure `#000000` canvas, hybrid Vulkan `wgpu` GPU + Rayon CPU rendering, full vector & hardware-accelerated video export, and an agent-ready CLI + local Unix socket control plane.

![Chromoth Studio — Multi-Drum Risograph Press, Palette Sync & Hardware Rack](docs/assets/hero-studio.webp)

---

## Live Split-Compare, Timeline & Multi-FX Rack

![Chromoth Studio — Split Compare, Timeline & Modulators, Thermal + Displacement + NTSC/VHS Stack](docs/assets/hero-timeline-fx.webp)

---

## `v0.4.0` Output Showcase

Rendered directly with `chromoth --backend gpu` using the new Analog Video Synth, CMYK Offset Press, Geometric Mosaic, Stackable Engine Layers, and Surface & Optical Shader Pack:

| **Rutt-Etra 3D Scope (`SYN`)** | **CMYK Offset Rosette (`CMYK`)** | **Stacked Engine Layer (`SYN × PLOT`)** |
| :---: | :---: | :---: |
| ![Rutt-Etra 3D Scope](docs/assets/v040-rutt-etra.webp) | ![CMYK Offset Rosette](docs/assets/v040-cmyk-rosette.webp) | ![Stacked Engine Layer](docs/assets/v040-hybrid-engine.webp) |
| **Filmed PVM CRT (`CRT`)** | **Delaunay Vector Mosaic (`MOS · SVG`)** | **Fluted Glass + Caustics (`OPTICS`)** |
| ![Filmed PVM CRT](docs/assets/v040-filmed-pvm.webp) | ![Delaunay Vector Mosaic](docs/assets/v040-delaunay-mosaic.webp) | ![Fluted Glass + Caustics](docs/assets/v040-fluted-caustics.webp) |

### Vulkan `wgpu` GPU vs. Rayon CPU (`chromoth bench`)

Measured on an **AMD Radeon RX 6600 XT (RADV)** with deterministic CPU fallback when no Vulkan adapter is present:

| Preset | Resolution | CPU (`ms` / FPS) | Vulkan GPU (`ms` / FPS) | Speedup |
| --- | :---: | :---: | :---: | :---: |
| **Rutt-Etra 3D Cyan Scope** | `1080p` | `276.9 ms` (3.6 fps) | **`18.0 ms` (55.5 fps)** | **15.4×** |
| **Overdriven Analog Studio Chain** | `1080p` | `174.4 ms` (5.7 fps) | **`13.9 ms` (71.8 fps)** | **12.5×** |
| **Midnight Rain Noir 800T** | `1080p` | `241.0 ms` (4.1 fps) | **`27.4 ms` (36.5 fps)** | **8.8×** |
| **Rutt-Etra 3D Cyan Scope** | `4K` | `1112.2 ms` (0.9 fps) | **`75.9 ms` (13.2 fps)** | **14.7×** |
| **Overdriven Analog Studio Chain** | `4K` | `719.9 ms` (1.4 fps) | **`49.4 ms` (20.3 fps)** | **14.6×** |
| **Filmed PVM CRT + Degauss** | `4K` | `488.3 ms` (2.0 fps) | **`56.2 ms` (17.8 fps)** | **8.7×** |

---

## Classic Print, Plotter & Dither Showcase

All six renders below were generated directly from a single source artwork using the `chromoth` CLI engine:

| **Risograph · Palette-Synced Obsidian** | **Risograph · 3-Drum Warm Cream** | **Pen Plotter · Flow Field** |
| :---: | :---: | :---: |
| ![Risograph Obsidian Palette Sync](docs/assets/showcase-riso-obsidian.webp) | ![Risograph 3-Drum Warm Cream](docs/assets/showcase-riso-cream.webp) | ![Pen Plotter Flow Field](docs/assets/showcase-plotter-gold.webp) |
| **FLIR Thermal + NTSC/VHS Broadcast** | **Masked Pixel Sort + Halftone** | **ASCII Braille + Phosphor Glow** |
| ![Thermal + NTSC/VHS](docs/assets/showcase-thermal-vhs.webp) | ![Masked Pixel Sort](docs/assets/showcase-pixel-sort.webp) | ![ASCII Braille Phosphor Glow](docs/assets/showcase-ascii-neo.webp) |

---

## Core Engines (`chromoth-core` + `chromoth-gpu`)

Chromoth runs **9 primary engine modules** (stackable anywhere in the signal chain via `EngineLayer`), a **hybrid Vulkan `wgpu` GPU compute / Rayon CPU pipeline** (`--backend auto|gpu|cpu` + pure-CPU `--no-default-features` builds), a **49-effect stackable post-FX pipeline**, **output compositor**, **timeline/LFO/audio modulator engine**, and **multi-format exporter**.

### 1. Primary Engine Modules (`DIR`, `DIT`, `SYN`, `CMYK`, `MOS`, `ASC`, `SHP`, `RISO`, `PLOT`)
- **Direct (`direct`):** Pure 24-bit continuous-tone passthrough with Exposure, Saturation, Warmth, and Palette Grade for unquantized Cinema Lab & Analog Synth grades.
- **Dither (`dither` — 67 Algorithms):**
  - *Error Diffusion (15):* Floyd-Steinberg, False Floyd-Steinberg, Atkinson, Jarvis-Judice-Ninke, Stucki, Burkes, Sierra 3-Row, Two-Row Sierra, Sierra Lite, Stevenson-Arce, Shiau-Fan (4 & 5), Fan, Riemersma (Hilbert), Variable (Ostromoukhov).
  - *Ordered (5):* Bayer 2×2, 4×4, 8×8, 16×16, Beehive (decoupled `Cell Size` vs. `Scale`).
  - *Pattern (8):* Crosshatch, Diagonal Hatch, Horizontal Lines, Vertical Lines, Halftone Dots, Diamond Grid, Organic Stipple, Blue Noise.
  - *Glitch (17):* Uniform Modulation X/Y, Modulation Lines, Wave Dither, Error Overflow, Directional Bleed X/Y, Scanline Drift, Row Sort Dither, Channel Desync, Threshold Wrap, Bit-Crush Diffusion, Block Corrupt, Signal Interference, Feedback Echo, Pixel Tear, Bitplane XOR.
  - *Special & Halftone (18):* CMYK Halftone, Halftone Circle/Ellipse/Line/Square (including shape-bent anti-aliased copperplate engraving), Concentric Rings, Spiral Halftone, Contour Edge Dither, CRT Aperture Grille, CRT Shadow Mask, Woodcut Engraving, Mezzotint Grain, Riso Duotone, Voronoi Mosaic, Reaction Stripes, Optical Moiré, Lissajous Weave, Xerox Grain.
  - *Retro Hardware (4):* ZX Spectrum Clash (8×8 attribute block constraint), C64 Multicolor (double-wide pixels, 4 colors/cell), Game Boy DMG LCD, Apple II Artifact.
- **Analog Video Synth (`analog_synth`):** Dedicated GPU-accelerated Rutt-Etra 3D Scanline, Paik/Abe Colourizer, 4-stage Studio Chain, and Video Oscillator engine.
- **CMYK Offset Press (`cmyk_press`):** 4-plate lithographic press with Murray-Davies dot gain, LPI, misregistration, paper stocks, and `Rosette | Stochastic | Engraving | CrossEngrave` screens.
- **Geometric Mosaic (`mosaic`):** Edge-adaptive `Voronoi`, `Delaunay`, `StainedGlass`, and `Isometric` 3D prism facets with native vector polygon SVG export (`svg-mosaic`).
- **Multi-Drum Risograph Press (`risograph`):** 1–4 spot-ink drums, **18 authentic spot inks** + custom inks, *Auto Spot* (NNLS) / *Luminance Bands* / *CMYK* separation, live **Palette Bank ↔ Drum Sync (`PAL SYNC`)**, stochastic grain or rotated halftone screens, Classic & 3-sheet **Cellulose (`PULP`)** paper textures, 6 paper stocks (including pure black Obsidian), and multi-plate `svg-riso` export.
- **Pen Plotter Vector Engine (`plotter`):** **5 stroke algorithms** (`line_raster`, `flow_field`, `voronoi_stipple`, `squiggle_spiral`, and Rutt-Etra `scan_lines`), live Palette Bank pen sync, and AxiDraw-ready nearest-neighbor sorted `svg-plotter` export.
- **ASCII / Unicode (`ascii`) & Shape Shifter (`shape_shifter`):** **48 built-in charsets**, *Neo Glow* sweep, raw `.txt` export, and 16 SDF shapes + custom PNG/JPG mask import.
- **Stackable Multi-Engine Layers (`engine_layer`):** Layer any of the 9 engines anywhere in the signal chain with independent engine settings, `ORIG` (parallel) vs `CHAIN` (serial) routing, blend modes, masking, and keyframeable mix.

### 2. Palette Studio, Presets, Generators & Bundled Footage
- **24 Built-in Palettes & 55 Built-in Presets** with full custom persistence.
- **Quantization:** Luminance Ramp (Smooth & *Cycle Glitch* mismatch), Perceptual OKLab, Nearest RGB, Reverse Ramp, 2–32 color depth.
- **Interchange & Auto-Extraction:** Import/export `.json`, `.zip`, `.hex`, `.gpl`, **Omarchy `colors.toml`**, and **Base16 / Base24** (`.yaml` / `.yml` / `.toml`). Extract palettes from the active canvas, reference files, or clipboard screenshots (*Retro Contrast*, *OKLab K-Means*, *Median Cut*).
- **6 Live Procedural Generators:** `kinetic_type`, `mesh_gradient`, `simplex_noise`, `optical_moire`, `combed_marbling`, and `contour_strata` (Damascus Steel & Agate Cavity) — render standalone canvases with no source image required.
- **7 Built-In Studio Footages:** CC0 Greco-Roman Marble Bust (`BUST`), CC0 Neon Shanghai Skyline (`NEON`), CC0 Crimson Twilight Coast (`SUNSET`), Swiss Print Specimen (`TYPE`), plus 48-frame looping `MOTION`, `SMPTE`, and `LIGHTS` plates.

### 3. 49 Stackable Post-FX, Cinema Lab, Analog Synth, Compositor & Timeline
- **Cinema & Film Lab:** `FilmStock` (7 cinema looks + `.cube` 3D LUTs + halation/grain/gates), `AnamorphicLens` (streak flares, Pro-Mist, tilt-shift, 9-blade iris), `NoirAtmosphere` (Venetian blinds, searchlight, light pillars, rain lens, light leak), `HeatFracture` (Schlieren haze, shattered glass, Kintsugi gold), `DisplayOptics` (fiber optic, Trinitron, OLED PenTile, E-Ink, dichroic glass), and **Camera Motion** (`00B CAMERA`).
- **Analog Video Synth & Filmed-Tube FX:** `ScanProcessor` (Rutt-Etra 3D beams), `CrtMonitor` (convex glass CRT bezel/triads/hum bar), `AnalogStudioChain` (Vidicon lag → Paik/Abe colourizer → multi-gen VHS → re-filmed HDR bokeh), and `SignalFaults` (7 broadcast & sync faults).
- **Physical Print, Surface Wear & Optical Shader Pack:** `InkBleed`, `Copyscan`, `Letterpress`, `PigmentPool`, `GraphiteDryBrush`, `PaperFoldEdge`, `ScuffScratches`, `PrintWear` (water stain/rings, charring front, fingerprint), `Lenticular` (lenticular, Fresnel, cylindrical `FlutedGlass`), `Diffraction`, `CalciteSplit`, `WaterCaustics`, `LiquidChrome`, `TopographicIsolines`, `DomainWarpedSmoke`, `CrumpledPaper`, and `DitheredPosterize`.
- **Thermal, CV HUD v2 & Time-Sculpting FX:** `Thermal`, `BlobTrack` CV HUD v2 (8 detectors including local `tract-onnx` face & object detection, 5 telemetry profiles), `NtscVhs`, `ChromaticAberration`, `Displacement`, `LowPoly`, `PixelSort`, `SlitScan`, `Datamosh`, `FeedbackLoop`, `PixelDisintegrate`, `CoronaPulse`, `ScanlineMelt`, `EchoTrail`, `AsciiOverlay`, `EpsilonGlow`, `JpegGlitch`, `Lick`, `StressRelief`, `Blur`, `Sharpen`, `Tint`.
- **Output Compositor & Timeline:** Blend modes (`Normal`, `Multiply`, `Screen`, `Overlay`, `Difference`, `Exclusion`) with `Highlights` / `Shadows` / `Edges` masking; native video import & scrubbing, **9 Temporal Variation patterns**, keyframe tracks, **6 LFO waveforms**, **4-band audio envelope reactivity**, seamless loops (`seamless_crossfade`, `ping_pong`, `--snap-loop`), and zero-copy preview IPC with live GPU/FPS telemetry.

---

## Export Formats

| Category | Formats & Capabilities |
| --- | --- |
| **Static Raster** | `PNG`, `JPG`, `WebP` (up to `8×` lossless nearest-neighbor upscale) + full-res Clipboard Copy |
| **Video & Animation** | `MP4` (H.264 with auto `VA-API` / `NVENC` / `VideoToolbox` HW encode + `libx264` fallback), `WebM`, `GIF`, and transparent `PNG Sequence` via FFmpeg |
| **Vector SVG** | Black Print/Embroidery (`svg-black`), Multi-Layer Color (`svg-color`), Multi-Drum Riso Plates (`svg-riso`), Pen Plotter Strokes (`svg-plotter`), Mosaic Polygons (`svg-mosaic`) |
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
# Inspect GPU adapter, benchmark compute backends, and query machine-readable schema
chromoth info --gpu
chromoth bench --backend auto --sizes 720p,1080p -o baseline.json
chromoth bench --backend gpu --compare baseline.json
chromoth schema
chromoth list algorithms --category hardware
chromoth list palettes
chromoth list presets --category print

# Headless image, vector & generator renders (`--backend auto|gpu|cpu`)
chromoth render input.png -o poster.png --mode risograph --palette neon_miami --effect ink_bleed --json
chromoth render input.png -o plates.svg --mode risograph --palette ./colors.toml --format svg-riso --json
chromoth render input.png -o strokes.svg --preset builtin_plotter_flow_gold --format svg-plotter --json
chromoth render input.png -o mosaic.svg --mode mosaic --format svg-mosaic --json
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
