# Changelog

All notable changes to **Chromoth** are documented in this file.

## [0.2.0-alpha.3] - 2026-11-28

### Fixed
- **Non-Destructive, Project-Scoped Dither In/Out Fades:** Moved fade ownership into tri-state `timeline.ditherFade` metadata persisted through `.chromoth` project bundles (`None` = legacy omitted, `Some(None)` = explicit `null`, `Some(Some(state))` = active). Preserves hand-authored keyframes across StrictMode double-invokes, timeline remounts, project switches, keyframe drags/nudges/edits, timeline shortening, and 1-/2-frame video imports, with safe bit-exact legacy fade detection and stripping.
- **LIFO Escape Dismissal & Modal Focus/Accessibility:** Added a shared LIFO dismissal stack (`useDismissableLayer`) so `Escape` closes only the topmost popover/modal layer and global shortcuts are gated while modals are open. Added focus entry, `Tab`/`Shift+Tab` focus traps, menu→modal & stacked-modal focus restore, two-way backdrop drag guards, IME `isComposing` guards, keyboard-accessible Batch `Normalize` switch & Timeline keyframe diamonds, and consistent busy-state close locks across all modals.
- **Atomic Video Exports & Permission Preservation:** FFmpeg MP4/WebM/GIF exports now stage via a pre-created temp sibling, preserve Unix file permissions (`0600`), clean up temp artifacts on abort or spawn failure, and only record `lastAnimExport` after success.
- **Palette Studio & Lossy `.chromoth` Warnings:** Palette Studio now exports live unsaved `draftColors` (`.HEX`/`.GPL`/`.JSON`), preserves mid-typing hex strings, and invalidates native/frontend render caches on same-ID RGB edits. Lossy `.chromoth` save warnings now cover both multi-frame video and still + imported audio and properly await Tauri's async confirmation dialog.
- **Crossfade FX, Fractional FPS, Viewport Clipping & QoL:** Crossfade FX preserves bypassed layers' `fx_mix` tracks; fractional FPS (`23.976` / `29.97`) is preserved through timeline controls, Animation Export, and Quick Re-Export; Rust & TS `snap_config_to_seamless_loop` match on clamped keyframe deduplication; `Add FX` pickers no longer clip on 1440×900 / 1024×680; Riso `DRUMS` trigger is isolated; error toasts sit above modal backdrops with selectable text; Rack toggle moved to `R` (`OPEN RACK (R)`); short-clip ruler ticks and 1-frame controls align cleanly; plus scrollable Batch error lists and empty-search Clear buttons.

### Added
- **Automated Frontend & Bundle Regression Suites:** Added 41 Vitest tests (with `happy-dom` React interaction tests for `TimelineDock` and `useDismissableLayer`, plus `ditherFade` and `loopUtils` unit tests) and Rust tests for atomic FFmpeg staging and tri-state `ditherFade` `.chromoth` bundle round-trips.

## [0.2.0-alpha.2] - 2026-11-27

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
