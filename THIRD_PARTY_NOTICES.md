# Third-Party Notices

Chromoth is licensed under the MIT License (see [LICENSE](LICENSE)).

Chromoth builds on open-source Rust crates (declared in `Cargo.toml` / workspace `Cargo.toml` manifests, including `tract-onnx` under Apache-2.0/MIT), JavaScript/TypeScript packages (declared in `package.json`), optional system runtime tools (`FFmpeg`), and optional user-downloaded OpenCV Zoo ONNX computer-vision models (`face_detection_yunet_2023mar.onnx`, MIT License; `object_detection_nanodet_2022nov.onnx`, Apache-2.0 License). Each dependency and model remains governed by its upstream license.

## Procedural Print, Surface Wear, Optics & Cinema Lab Math (`v0.3.0`)

Several procedural print, paper-fiber, marbling, contour-strata, surface-wear, optical, display, and Cinema Lab Post-FX algorithms in `crates/chromoth-core/src/print_fx.rs`, `crates/chromoth-core/src/wear_optics_fx.rs`, `crates/chromoth-core/src/cinema_fx.rs`, `crates/chromoth-core/src/risograph.rs`, and `crates/chromoth-core/src/generators.rs` are adapted into pure-Rust 2D image-processing routines from:

- **Gökay Aydoğan — `glsl-studies`** (<https://github.com/gokayfem/glsl-studies>), licensed under the **MIT License**.
  - Print & Paper: `pulpMat` / `pulpHeight` / `strands` cellulose paper fiber relief, `04_letterpress_impression_with_ink_squeeze.glsl`, `07_watercolor_pigment_gathering_at_a_drying_edge.glsl`, `08_watercolor_backrun_bloom.glsl`, `09_graphite_catching_on_paper_tooth.glsl`, `10_dry_brush_bristle_skips.glsl`, `01_folded_paper_crease_with_sheet_thickness.glsl`, `04_torn_paper_edge.glsl`.
  - Generators: `11_combed_marbling_bands.glsl`, `19_damascus.glsl`, `01_agate_slice_with_bands_growing_inward_from_a_cavity.glsl`.
  - Surface Wear: `01_directional_scuff_scratches.glsl`, `07_hard_water_rings.glsl`, `08_greasy_fingerprint_ridges.glsl`, `15_charring_front.glsl`, `16_water_staining.glsl`.
  - Optics & Diffraction: `01_fresnel_lens_grooves.glsl`, `02_lenticular_view_selector_sheet.glsl`, `03_ruled_diffraction_grating.glsl`, `06_stress_fringes_between_crossed_polarizers.glsl`, `07_calcite_double_imaging.glsl`.
  - Cinema Lenses & Iris: `10_cylindrical_anamorphic_lens.glsl`, `05_frosted_transmissive_diffuser.glsl`, `11_overlapping_blades_of_a_variable_iris.glsl`.
  - Noir Lighting & Weather: `06_slatted_window.glsl`, `07_sweeping_searchlight.glsl`, `31_ice_plate_light_pillar.glsl`, `05_pinned_drop_slipping_down_a_surface.glsl`, `09_rain_cleaned_tracks_through_dust.glsl`.
  - Heat & Fracture: `07_thermal_schlieren_mirage_plume.glsl`, `07_laminated_safety_glass_spiderweb.glsl`, `03_kintsugi_gold_lacquer_seam.glsl`.
  - Display & Dichroic Optics: `10_fiber_optic_faceplate_bundle.glsl`, `02_crt_aperture_grille_phosphor_stripes.glsl`, `01_rgb_oled_pentile_subpixel_matrix.glsl`, `05_e_ink_microcapsule_stipple.glsl`, `08_dichroic_kiln_fused_glass.glsl`.

## Surface & Optical Shader Pack (`v0.4.0`)

Several procedural optical, surface, and engraving routines in `crates/chromoth-core/src/surface_fx.rs`, `crates/chromoth-core/src/wear_optics_fx.rs`, `crates/chromoth-core/src/algorithms/special.rs`, and `crates/chromoth-gpu/src/shaders/surface_pack.wgsl` draw inspiration from open-source shader studies re-implemented into unified Rust CPU + WGSL compute shaders:

- **Paper Design — `paper-design/shaders`** (<https://github.com/paper-design/shaders>), licensed under the **Apache License 2.0**:
  - Cylindrical reeded `LenticularMode::FlutedGlass`, `WaterCaustics`, `LiquidChrome`, and `CrumpledPaper`.
- **Jawad Jalal — `jawadjalal/shaders`** (<https://github.com/jawadjalal/shaders>), licensed under the **MIT License**:
  - Shape-bent anti-aliased engraving line screen (`HalftoneLineScreen`), `TopographicIsolines`, `DomainWarpedSmoke`, and `DitheredPosterize`.
