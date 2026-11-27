# Changelog

All notable changes to **Chromoth** are documented in this file.

## [0.2.0] - 2026-11-26 (Alpha)

First Linux Alpha release of **Chromoth — Print, Raster & Signal Studio**.

### Engines & Creative Tools
- **Multi-Drum Risograph Press:** 1–4 spot-ink drums, 18 curated Risograph inks + custom inks, Auto Spot (NNLS) / Luminance Bands / CMYK separation, stochastic grain & rotated halftone dot/line screens, X/Y misregistration & seamless elliptical drift, 6 paper stocks (including pure black Obsidian), and live **Palette Bank ↔ Drum Sync (`PAL SYNC`)** with 1-click per-drum palette swatch pinning and `AUTO` spread.
- **67 Dithering & Hardware Algorithms:** 15 Error Diffusion, 5 Ordered, 8 Pattern, 17 Glitch, 18 Special & Halftone, and 4 Retro Hardware emulators (ZX Spectrum Clash, C64 Multicolor, Game Boy DMG LCD, Apple II Artifact).
- **Pen Plotter Vector Engine:** 4 stroke algorithms (`line_raster`, `flow_field`, `voronoi_stipple`, `squiggle_spiral`) with AxiDraw-ready nearest-neighbor stroke-sorted SVG export.
- **ASCII / Unicode Engine & Shape Shifter:** 48 built-in charsets, Neo Glow sweep, `.txt` export, and 16 SDF shapes + custom PNG/JPG mask import.
- **24 Stackable Post-FX & Output Compositor:** Ink Bleed, Copyscan, NTSC/VHS Broadcast, FLIR Thermal, Blob Track, Displacement, Low Poly, Pixel Sort, Slit-Scan, Datamosh, Feedback Loop, Pixel Disintegrate, Corona Pulse, Scanline Melt, Echo Trail, ASCII Overlay, Epsilon Glow, Chromatic Aberration, JPEG Glitch, Lick, Stress Relief, Blur, Sharpen, Tint, plus 6 blend modes and Highlights/Shadows/Edges masking.
- **Palette Studio & Procedural Generators:** 24 built-in palettes, 25 built-in presets, Omarchy `colors.toml` & Base16/Base24 import, auto palette extraction, and 4 standalone live generators (`kinetic_type`, `mesh_gradient`, `simplex_noise`, `optical_moire`).
- **Timeline, LFOs & Audio Reactivity:** Native video import & scrubbing, keyframe tracks, 9 temporal patterns, 6 LFO waveforms, 4-band audio envelope reactivity (`bass`, `mid`, `treble`, `rms`), and seamless looping (`seamless_crossfade`, `ping_pong`, `--snap-loop`).

### Export, CLI & Packaging
- **Exports:** Static raster (`PNG`, `JPG`, `WebP` up to `8×` upscale, clipboard copy), animation (`MP4`, `WebM`, `GIF`, transparent `PNG` sequence), 4 Vector SVG modes (`svg-black`, `svg-color`, `svg-riso`, `svg-plotter`), ASCII `.txt`, input-safe batch export, and self-contained `.chromoth` project bundles.
- **CLI & Live Desktop Control (`chromoth`):** Full headless rendering (`render`, `render-loop`, `batch`, `project`, `extract-palette`, `schema`, `list`) plus real-time desktop control over a `0600` Unix domain socket (`chromoth live ...`).
- **Linux / Arch / Omarchy Packaging:** Native `packaging/arch/PKGBUILD` + `build-pkg.sh` + `.omarchy/package.json`, streamlined `./install.sh` and `./uninstall.sh` (`--purge`), and startup file opening (`chromoth-studio <file>`).
