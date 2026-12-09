import type { EffectKind } from "../types";

/**
 * Concise 2-line physical-craft & hardware lineage notes shown when the user clicks
 * the collapsible `?` / `NOTES` toggle in any FX module header.
 */
export const EFFECT_LINER_NOTES: Partial<Record<EffectKind, string>> = {
  scan_processor:
    "Rutt-Etra V4 / Sandin analog scan processor: luminance deflects horizontal or vertical oscilloscope beams in 3D space with front-to-back hidden-line occlusion and additive phosphor rim bunching.",
  crt_monitor:
    "Studio broadcast monitor filmed off curved glass: combines 3D off-axis tilt, convex glass bulge, radial corner-weighted RGB misconvergence, phosphor triads, and a looping camera shutter hum bar.",
  analog_studio_chain:
    "Full 1970s/80s broadcast chain: overdriven Vidicon camera lag (highlights persist 3× longer than shadows) → delay-line edge outline & Paik/Abe level colourizer → multi-gen VHS FM comets → coarse 110-line bokeh re-film.",
  signal_faults:
    "Modular CRT & broadcast sync fault bench: magnetic degauss purity rings, CRT power-off collapse dot, V-hold blanking roll, H-sync hook slip, RF multipath ghosts, NTSC chroma phase bands, and multi-screen CCTV wall.",
  water_caustics:
    "Dual-layer animated Voronoi refraction simulating sunlight focused through rippling water onto a submerged surface, with subtle RGB chromatic dispersion across caustic webs.",
  liquid_chrome:
    "Molten mercury heightfield normal warp reflecting synthetic HDR studio softbox bands and specular rims across the underlying artwork.",
  topographic_isolines:
    "Analytic gradient-normalized contour isolines tracing equal-elevation luminance terraces with optional domain-warped organic drift.",
  domain_warped_smoke:
    "Two-stage nested fBM domain-warped atmospheric vapor plumes seamlessly looping over the canvas without muddying deep shadows.",
  crumpled_paper:
    "Faceted Voronoi fold creases with directional raking relief lighting, ridge specular sheen, and subtle coordinate displacement across bent planes.",
  dithered_posterize:
    "Smooth tonal band quantization softened by ordered 4×4 Bayer micro-dither transitions and optional luminance step contour accents.",
  ntsc_vhs:
    "Analog composite YIQ chroma low-pass smear, 3.58MHz subcarrier dot crawl, head-switch tear, snow dropouts, and FM carrier-loss bright comets shooting off sharp contrast edges.",
  film_stock:
    "Motion-picture 35mm/16mm print emulation: supports imported .cube 3D LUTs, red-orange film-base highlight halation, silver-halide grain, gate weave, and feathered cinema gates.",
  anamorphic_lens:
    "Cylindrical 2× anamorphic optics: thresholded horizontal streak flares, Black Pro-Mist frosted highlight bloom, selective tilt-shift focus plane, and a 9-blade iris wipe.",
  noir_atmosphere:
    "Cinematic practical lighting & weather: distance-penumbra Venetian gobos, multi-lobe volumetric searchlight, anisotropic light pillars, wet-lens condensation tracks, and warm light leaks.",
  heat_fracture:
    "Thermal & physical fracture optics: buoyant Schlieren refractive heat plumes, 44-shard Voronoi laminated safety glass dispersion, and 24k Kintsugi gold lacquer seams.",
  display_optics:
    "Macro electronic & optical displays: coherent hexagonal fiber-optic faceplates, Sony Trinitron aperture grilles, OLED PenTile diamonds, E-Ink microcapsules, and kiln-fused dichroic glass.",
  lenticular:
    "Extruded PMMA ribbed lenticular sheets, concentric condenser Fresnel grooves, and cylindrical reeded Fluted Glass with Fresnel edge highlights.",
  diffraction:
    "Spectral ruled diffraction gratings summing m=1 & m=2 interference orders, or crossed-polarizer photoelastic stress fringes.",
  calcite_split:
    "Iceland spar birefringent crystal splitting ordinary (O-ray) and extraordinary (E-ray) walk-off images with cleavage plane glints.",
  print_wear:
    "Physical archival wear: capillary tea/water tidelines, pinned mineral hard-water rings, 3D bump-lit alligator pyrolysis charring front, and sebaceous fingerprint ridges.",
  scuff_scratches:
    "Four-pass directional abrasive gouge trenches with raised metallic/cellulose plough burrs catching directional grazing light.",
  letterpress:
    "Physical metal-die letterpress impression with deboss normal relief, Beer-Lambert edge ink-squeeze meniscus, cellulose tooth breakthrough, and dry shoulder halo.",
  pigment_pool:
    "Watercolor capillary drying-edge rim gathering, wet-into-wet cauliflower backrun blooms, and cold-press valley granulation.",
  feedback_loop:
    "Recursive optical video feedback blending previous frames (resident in GPU VRAM during playback) with per-frame zoom, rotation, and hue drift.",
  epsilon_glow:
    "Three-octave luminance-isolated HDR bloom pyramid combining tight core glow, medium halo, and wide atmospheric falloff.",
  engine_layer:
    "Mixable Engine Track: runs any Chromoth primary engine in parallel from the clean original (ORIG) or serially from the signal chain (CHAIN), composited with blend mode, tonal/edge mask, and keyframeable Timeline mix.",
};

export function getEffectLinerNote(kind: EffectKind): string | undefined {
  return EFFECT_LINER_NOTES[kind];
}
