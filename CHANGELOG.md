# Changelog

All notable changes to **Chromoth** are documented in this file.

## [0.2.0] - 2026-11-29

First stable Linux release of **Chromoth — Print, Raster & Signal Studio**.

### Highlights & Stabilization
- **Atomic Exports & Collision Safety (`chromoth-cli`, `chromoth-core`, `src-tauri`):** All raster, SVG, ASCII `.txt`, `.chromoth` project, and FFmpeg MP4/WebM/GIF exports now stage via unique sibling temp files (preserving existing Unix permissions and cleaning up on abort/failure). CLI `render`, `render-loop`, and `project render` reject colliding input/output/sidecar paths before starting work.
- **Transactional PNG Sequences:** PNG-sequence re-exports now commit transactionally with automatic rollback on failure and clean up trailing stale `frame_NNNNN.png` files from longer prior runs while preserving unrelated files in the target folder.
- **Strict Config & Project Bundle Validation:** Added zero-allocation finite-float validation (`validate_pipeline_config`) across JSON patches, live socket configs, CLI flags, and `.chromoth` save/load so `NaN`/overflow values can never produce unreadable projects. Project loading enforces an outer archive size cap (`280 MiB`) and validates format ID and schema version (`1..=2`).
- **Studio ↔ CLI Render & Generator Parity:** Shared deterministic feedback replay (`render_frame_deterministic`) and export memory safety budgets (`validate_export_memory_budget`) across Studio and CLI. Plotter SVG and ASCII `.txt` exports now synthesize active procedural generators identically to PNG and Risograph SVG exports. SVG attribute escaping filters XML 1.0 illegal control characters.
- **Live Control & Security Hardening:** `live save-project` requires explicit `allowLossy` / `--allow-lossy` opt-in when saving sessions with multi-frame video or imported audio and returns machine-readable lossy metadata. `live load-video` preserves exact 3-decimal fractional FPS (`23.976`, `29.97`) and extracts embedded audio envelopes. Live Unix socket enforces idle read/write timeouts and confirmed-stale-only socket unlinking; Tauri webview ships with an explicit Content Security Policy.
- **Non-Destructive, Project-Scoped Dither In/Out Fades:** Tri-state `timeline.ditherFade` metadata persists cleanly across `.chromoth` round-trips, keyframe edits/drags, timeline shortening, and 1-/2-frame imports, with bit-exact legacy fade detection.
- **Studio UI Polish & Accessibility:** Shared LIFO `Escape` stack (`useDismissableLayer`), modal focus traps & restore, busy-state locks, unclipped `Add FX` pickers, `OPEN RACK (R)` shortcut, exact fractional FPS end-to-end, live Palette Studio draft exports, and `HD`/`PROXY` WYSIWYG playback toggle.
- **Plotter ↔ Palette Bank Live Sync:** Connected the Pen Plotter engine (all 4 algorithms + native stroke SVG export across Studio, Live Control, CLI, and Batch) directly to Module 03 (`PALETTE BANK`) with `→ PLOT` / `PLOT OFF` toggle, `PAL PENS` multi-pen separation honoring palette `DEPTH` / `LUMA` / `OKLAB` / `RGB` / `REV`, `PAL` palette paper mode, clickable `MONO PEN` swatch pinning, and manual ink/paper overrides — bringing all 5 render modes into unified Palette Bank sync.
- **Reproducible Packaging & Performance:** `packaging/arch/build-pkg.sh` builds deterministic `git archive | gzip -n` source tarballs verified by `makepkg --verifysource`; `install.sh` quotes desktop `Exec` paths with spaces and uses strict locked installs; Riemersma Hilbert traversal prunes out-of-bounds quadrants for linear `O(W×H)` cost on narrow strips.

### Previous Alpha Milestones
- **`0.2.0-alpha.2` (2026-11-27):** Resolution-independent WYSIWYG scaling (`CANONICAL_REF_DIM = 1600.0`) across all 5 render modes, 24 Post-FX layers, SVG exports, and `HD`/`PROXY` playback toggle.
- **`0.2.0-alpha.1` (2026-11-26):** Initial release of Multi-Drum Risograph Press, 67 Dithering & Hardware algorithms, Pen Plotter vector engine, ASCII / Shape Shifter engines, 24 Post-FX + Compositor, Palette Studio, 4 procedural generators, Timeline/LFO/Audio modulators, CLI + Live Unix socket control, and Arch/Omarchy packaging.

### Fixed
- **Resolution-Independent WYSIWYG Rendering (`chromoth-core`):** Fixed a preview-vs-export mismatch on 4K/8K sources where effects and dither grids shrank proportionally on full-resolution PNG, MP4/WebM/GIF, SVG, and CLI exports. Introduced canonical spatial scaling (`CANONICAL_REF_DIM = 1600.0`) across all 5 render modes (`Dither`, `Ascii`, `ShapeShifter`, `Risograph`, `Plotter`), SVG exports, Compositor edge masks, and all 24 Post-FX layers — including uncapping `NtscVhs` chroma bleed/jitter/scanlines and canonicalizing `PixelSort` span breaks. Sources `<= 1600px` remain 100% pixel-exact.
- **No More Play/Pause Resolution Jump (`chromoth-studio`):** Unified default playback and paused preview resolution at `1600px` (leveraging the RAM frame cache for full-FPS looping after pass 1) so hitting Play/Pause never enlarges or shifts `scale: 1` dither dots.

### Added
- **Viewport `HD` / `PROXY` Playback Toggle:** Added an optional `HD` (`1600px` WYSIWYG default) / `PROXY` (`768px` fast draft) pill in the top-right viewport toolbar; switching back to `HD` automatically upgrades cached proxy frames.
- **WYSIWYG Parity Regression Tests:** Added automated resolution-tier parity tests across `Bayer4x4`, `Atkinson`, `Ascii`, `ShapeShifter`, `Risograph`, and `Plotter` in `crates/chromoth-core/tests/effects_tests.rs`.

## [0.2.0-alpha.1] - 2026-11-26 (Alpha)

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
