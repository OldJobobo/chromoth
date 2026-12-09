# Changelog

All notable changes to **Chromoth** are documented in this file.

## [0.4.0] - 2026-12-08

**Hybrid Vulkan `wgpu` GPU Acceleration + 9 Primary Engine Modules & Stackable Engine Layers + Analog Video Synth Suite + Surface Shader Pack** release.

### Added
- **4 New Primary Engine Modules (9 Total: `DIR`, `DIT`, `SYN`, `CMYK`, `MOS`, `ASC`, `SHP`, `RISO`, `PLOT`):**
  - **`Direct` (`direct`):** Pure 24-bit continuous-tone passthrough with Exposure, Saturation, Warmth, and Palette Grade so Cinema Lab & Analog Synth looks render natively with zero dithering quantization.
  - **`AnalogSynth` (`analog_synth`):** Dedicated GPU-accelerated Rutt-Etra 3D Scanline, Paik/Abe Colourizer, Studio Chain, and Video Oscillator primary engine.
  - **`CmykPress` (`cmyk_press`):** 4-plate offset lithographic press with Murray-Davies dot gain, LPI, misregistration, paper stocks, and `Rosette | Stochastic | Engraving | CrossEngrave` screens.
  - **`Mosaic` (`mosaic`):** Edge-adaptive `Voronoi`, `Delaunay`, `StainedGlass`, and `Isometric` 3D prism mosaic engine with clean vector SVG export (`export_mosaic_to_svg`).
- **Self-Contained Stackable Multi-Engine Mixing (`EffectParams::EngineLayer`):**
  - Layer any of the 9 primary engines anywhere in the signal chain via pinned `+ ENGINE` in the top patchbay or `+MIX` in Module `02`.
  - Every layered engine track carries its own independent `EngineLayerSettings`, `ORIG` (parallel) vs `CHAIN` (serial) routing, `CompositorBlend`, `CompositorMask`, alpha-aware compositing, and keyframeable Timeline `MIX` in dedicated acid-green `ENGINE CONTROLS | BLEND` cards.
  - **55 Total Built-In Presets** (upgraded Cinema Lab & Analog Synth presets to `Direct`/`AnalogSynth`, plus 6 new CMYK Press, Mosaic, and Hybrid Multi-Engine presets).
- **Hybrid Vulkan `wgpu` GPU Compute Engine (`crates/chromoth-gpu`):**
  - Headless pure-Rust `wgpu` / `naga` WGSL compute pipeline shared 1:1 between `chromoth-studio` and `chromoth` CLI with automatic deterministic CPU Rayon fallback (`--backend auto|gpu|cpu` and `--no-default-features` pure-CPU builds).
  - Contiguous GPU run batching ("one upload, N `Rgba16Float` HDR ping-pong shaders, one readback") and hardware `texture_3d<f32>` `.cube` LUT caching.
  - Ported all 6 Cinema Lab stages (`CameraMotion`, `FilmStock`, `AnamorphicLens`, `NoirAtmosphere`, `HeatFracture`, `DisplayOptics`), classic Post-FX (`EpsilonGlow`, `ChromaticAberration`, `Blur`, `Sharpen`, `Tint`, `Thermal`, `Displacement`, `NtscVhs`, `FeedbackLoop`), Wear & Optics (`Lenticular`, `Diffraction`, `CalciteSplit`, `ScuffScratches`, `PrintWear`), all 5 procedural generators (0-upload GPU path), and 13 parallel dithering algorithms.
- **Analog Video Synth & Filmed-Tube Suite (CPU + WGSL Parity):**
  - **`ScanProcessor` (`scan_processor`):** Rutt-Etra 3D luminance-deflected horizontal/vertical oscilloscope scanlines with yaw/pitch projection, front-to-back hidden-line occlusion, additive HDR phosphor rim bunching, and `Source | PhosphorCyan | PaletteRamp` modes.
  - **`PlotterAlgorithm::ScanLines` (5th AxiDraw Vector Mode):** Emits true Rutt-Etra / Joy Division stroke polylines with hidden-line horizon removal and Palette Bank pen grouping for `svg-plotter` export.
  - **`CrtMonitor` (`crt_monitor`):** Dedicated filmed-off-glass 3D CRT monitor stage with convex glass barrel bulge, 3D perspective tilt, dark glass bezel reflection, RGB phosphor triads, radial corner-weighted colour fringing, and looping rolling-shutter hum bar.
  - **`AnalogStudioChain` (`analog_studio_chain`):** 4-stage 1970s/80s studio chain — overdriven Vidicon tube with luminance-weighted lag → delay-line edge outline & Paik/Abe colourizer → multi-gen VHS deck with FM `carrier_comets` → coarse glowing tube re-filmed through a 32-tap Vogel HDR bokeh lens.
  - **`SignalFaults` (`signal_faults`):** 7-mode broadcast & sync hardware fault pack (`Degauss`, `SwitchOn`, `VerticalHoldRoll`, `HorizontalHoldSlip`, `RfGhost`, `ColourLockBands`, `PictureWall`).
- **Surface & Optical Shader Pack (CPU + WGSL Parity):**
  - Cylindrical reeded `LenticularMode::FlutedGlass`, anti-aliased `HalftoneLineScreen` copperplate engraving, plus 6 new looping Post-FX: `WaterCaustics`, `LiquidChrome`, `TopographicIsolines`, `DomainWarpedSmoke`, `CrumpledPaper`, and `DitheredPosterize`.
- **Snappy Live Playback, Zero-Copy Binary Preview IPC & HW Video:**
  - Zero-copy `CRPR` binary RGBA8 transport (`render_preview_raw`) painting directly into `<canvas>` `ImageData`, `768 MiB` O(1) RAM frame cache, 1-frame GPU lookahead prefetch, memoized `RackDock`/`SignalChainBar`, Rayon-parallel area-averaging downscale, and zero-clone source borrows.
  - Startup-cached live `ffmpeg` hardware H.264 probe (`h264_vaapi`, `h264_nvenc`, `h264_videotoolbox`) + `-hwaccel auto` decode with automatic `libx264` fallback (`--hw-encode auto|off`).
- **Studio UX, Curated Footage Plates & CLI Upgrades:**
  - **7 Built-In Studio Footages + Lossless Auto-Pinning:** CC0 Classical Greco-Roman Marble Bust (`BUST`, default startup plate), CC0 Neon Shanghai Skyline (`NEON`), CC0 Crimson Twilight Coast (`SUNSET`), Swiss Print Specimen Poster (`TYPE`), 3D Raymarched Chrome Torus Loop (`MOTION 48f`), Philips PM5544 + SMPTE Broadcast Test Card (`SMPTE 48f`), and Cyber-Noir Rain-Slicked Specular Stage (`LIGHTS 48f`).
  - Default dither pixel scale updated to crisp native **`1×`** (was `2×`).
  - 3-tier preview quality selector (`FAST 640p` / `LIGHT 960p` / `HD 1600p`), non-overlapping flex viewport HUD, live `GPU · <Adapter> | FPS | ms` telemetry pill, `PerformancePopover`, collapsible Physical-Craft Liner Notes (`?`), and CLI `chromoth info --gpu`, `--backend`, and `chromoth bench --compare`.

## [0.3.1] - 2026-12-02

Visual quality overhaul across six `v0.3.0` Cinema Lab, Surface Wear, and Generator optics passes.

### Improved
- **`HeatFracture::ShatteredGlass` (`cinema_fx.rs`):** Replaced uniform polar spokes, concentric circles, `atan2` wrap seam, and soft white tubes with 44 radially-clustered Cartesian Voronoi polygonal glass shards, 7 kinked long-reach primary fracture rays, per-shard 3D tilt refraction + chromatic dispersion + facet sheen, and razor-thin dark cleavage seams with directional icy-silver bevel glints.
- **`PrintWear::CharFront` (`wear_optics_fx.rs`):** Replaced flat grey Voronoi blobs with finite-difference 3D bump-lit alligator charcoal scales, ragged multi-octave paper burn edges, warm toasted sepia heat halos, curling-lip drop shadows, pale wood-ash crown dusting, and true blackbody ember incandescence (white-yellow → molten orange → crimson) inside hot fissures.
- **`NoirAtmosphere::Searchlight` & `VenetianBlinds` (`cinema_fx.rs`):** Fixed off-aspect floating cone apexes by anchoring Xenon lamps strictly off-frame for all aspect ratios; replaced flat hard triangles with soft multi-lobe Gaussian volumetric beams, radial god-ray shafts, drifting fog, fine airborne dust specks, scene illumination lift, screen-blended haze, and distance-widened penumbra on `VenetianBlinds`.
- **`NoirAtmosphere::RainLens` (`cinema_fx.rs`):** Replaced oversized dark/white-ringed droplets with a premultiplied-alpha optically blurred wet condensation layer, razor-sharp rain-cleaned drainage streaks, realistic slender gravity-pulled teardrops with inverted convex-lens refraction, and fine static condensation micro-beads.
- **`HeatFracture::SchlierenHaze` (`cinema_fx.rs`):** Replaced high-frequency sawtooth wobble with smooth, vertically elongated buoyant thermal convection plumes and subtle Schlieren optical density shimmer.
- **`ContourStrata::AgateCavity` (`generators.rs`):** Upgraded from a single isolated blob on black to a full-frame polished multi-lobe fortification agate mineral slab with undulating chalcedony bands, fibrous needles, and faceted drusy quartz pockets.

## [0.3.0] - 2026-11-30

**Physical Print, Marbling, Surface Wear, Optics, Cinema & Film Lab, and CV HUD v2** release.

### Added
- **Cinema & Film Lab (6-Part Cinematic Suite — 38 Total Post-FX):**
  - **`FilmStock` Post-FX & `.cube` 3D LUT Engine:** Built-in cinema looks (`kodak2383`, `cinestill800_t`, `fuji_eterna`, `bleach_bypass`, `technicolor2_strip`, `tri_x400`, `none`), full `.cube` 3D LUT parser & trilinear lookup (with Studio `.CUBE` picker and self-contained embedded project storage), Shadow/Highlight Split-Toning, physical red-orange film-base halation, luminance-weighted silver-halide grain, sub-pixel gate weave + micro exposure flicker, and cinema aspect gates/sprockets (`scope239`, `flat185`, `academy43`, `super16_sprockets`, `film35_sprockets`).
  - **`AnamorphicLens` Post-FX:** Thresholded horizontal anamorphic streak flares (`cobalt_blue`, `warm_amber`, `natural`), Black Pro-Mist frosted highlight bloom diffusion, tilt-shift selective focus blur plane, and animatable 9-blade overlapping mechanical variable iris wipe (`iris_open: 0.0..=1.0`).
  - **`NoirAtmosphere` Post-FX:** 5 atmospheric cinema modes — Film Noir `venetian_blinds` gobos, volumetric sweeping `searchlight`, ice-crystal `light_pillars`, refractive sliding `rain_lens` droplets with cleaned trails, and animated analog 35mm `light_leak` burns (all seamlessly looping).
  - **`HeatFracture` Post-FX:** Convective `schlieren_haze` thermal mirage plumes, laminated safety-glass `shattered_glass` radial/spiderweb cracks, and domain-warped 24k `kintsugi_gold` fracture lacquer seams.
  - **`DisplayOptics` Post-FX:** Macro optical & electronic display surfaces — hexagonal `fiber_optic` faceplate bundles, `trinitron_grille` vertical phosphor stripes + damper wires, `oled_pentile` diamond RGBG subpixels, `e_ink_stipple` microcapsules, and kiln-fused `dichroic_glass` dielectric thin-film color shifts.
  - **Camera Motion Stage (`00B CAMERA` / `camera` config):** Seamless-looping or linear pan, optical zoom, roll rotation, and handheld micro-drift applied at input stage (with `camera_zoom` keyframe & LFO/audio modulation and `--snap-loop` support), turning stills, posters, and procedural generators into cinema loops.
- **CV HUD v2 (`BlobTrack` Multi-Detector & Telemetry Profiles):** 8 detection backends (`luminance`, `dark_blobs`, `edges`, `color`, `motion`, `text_lines`, plus local `tract-onnx` `faces` via YuNet 5-point landmarks and `objects` via NanoDet-Plus 80-class COCO), 5 customizable HUD profiles (`cv_blob`, `face_id`, `location_id`, `tactical`, `ocr_scan`), 6 reticle styles, 4 interior fills (`none`, `tint`, `scanlines`, `pixelate`), custom labels, GPS coordinates, and Studio + CLI (`chromoth models`) model manager.
- **Physical Print & Paper Engine (Phase A):**
  - **Cellulose Paper Stock (`PULP`):** Optional 3-sheet matted cellulose fiber relief with raised-fiber ink-miss breakthrough in Risograph mode (`paperTexture: "classic" | "cellulose"`, defaulting to `"classic"` for 100% `v0.2.0` project compatibility).
  - **`Letterpress` Post-FX:** Physical deboss shadow/highlight relief, edge ink-squeeze meniscus, cellulose paper tooth breakthrough, and dry-pressed highlight halo.
  - **`PigmentPool` Post-FX:** Watercolor capillary drying-edge pooling, wet-into-wet cauliflower backrun blooms, and cold-press paper valley granulation.
  - **`GraphiteDryBrush` Post-FX:** Cross-hatched graphite catching on paper tooth peaks or directional dry-brush bristle skips.
  - **`PaperFoldEdge` Post-FX:** Half, quarter, and trifold poster creases with directional light shading, ink-crack stress wear, and torn cotton-rag deckle borders with protruding fibrils.
- **2 New Standalone Animated Generators (Phase B):**
  - **`CombedMarbling` (`MARBLE`):** Seamless looping Ebru / book-endpaper combed marbling with alternating rake shear and metallic lamina veins.
  - **`ContourStrata` (`STRATA`):** Seamless looping pattern-welded **Damascus Steel** (analytic box-filtered anti-aliased multi-bar twist & raindrop/ladder forging) and **Agate Cavity** inward-growing fortification mineral bands.
- **Physical Surface Wear Post-FX (Phase C):**
  - **`ScuffScratches`:** Multi-pass curved directional abrasive gouges with dark trenches and bright specular plough burrs.
  - **`PrintWear`:** 4 tactile archival wear modes — capillary `water_stain`, mineral `water_rings`, animatable Voronoi pyrolysis `char_front` (with incandescent embers), and sebaceous `fingerprint` ridges with authentic loop dislocations & sweat pores.
- **Optical & Diffraction Post-FX (Phase D):**
  - **`Lenticular`:** Refractive extruded PMMA `lenticular` sheet and concentric sawtooth `fresnel` condenser grooves.
  - **`Diffraction`:** Physically grounded spectral ruled `grating` rainbow dispersion (`m=1, 2` orders) and crossed-polarizer photoelastic `polarizer_stress` birefringent fringes (with seamless timeline looping).
  - **`CalciteSplit`:** Iceland-spar calcite birefringent double-imaging (O-ray + E-ray walk-off, chromatic prism spread, and internal cleavage glints).
- **16 New Built-In Presets (41 Total):** *Letterpress Zine*, *Ebru Marbled Press*, *Watercolor Riso Wash*, *Graphite Tooth Study*, *Damascus Contour Plotter*, *Charred Archive*, *Lenticular Signal*, *Diffraction Chrome*, *Calcite Prism Double*, *CineStill 800T Anamorphic*, *Film Noir Venetian*, *Rain on Cinema Lens*, *Kintsugi Gold Press*, *Shattered Cinema Glass*, *Fiber Optic Faceplate*, and *Trinitron Macro Dichroic*, with full Studio UI, LFO/Audio modulator, Live Control, and CLI schema parity.
- **Attribution:** Added explicit MIT attribution to Gökay Aydoğan (`gokayfem/glsl-studies`) in `THIRD_PARTY_NOTICES.md`.

### Fixed
- **5×7 Bitmap Font Glyph Intercept (`chromoth-core/src/ascii.rs`):** Fixed a bug where `@`, `M`, `W`, `B`, `$`, `%`, `8` were intercepted by dense ASCII halftone blocks before 5×7 glyph rasterization; added complete printable ASCII coverage for crisp CV HUD v2 telemetry labels.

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
