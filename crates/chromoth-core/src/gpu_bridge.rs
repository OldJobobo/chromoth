use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};

use crate::types::{EffectLayer, EffectParams};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComputeBackend {
    #[default]
    Auto,
    Gpu,
    Cpu,
}

impl ComputeBackend {
    pub fn parse_str(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Ok(Self::Auto),
            "gpu" | "vulkan" | "wgpu" => Ok(Self::Gpu),
            "cpu" | "reference" | "sw" => Ok(Self::Cpu),
            other => Err(format!(
                "Invalid --backend '{other}' (expected 'auto', 'gpu', or 'cpu')"
            )),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Gpu => "gpu",
            Self::Cpu => "cpu",
        }
    }
}

static ACTIVE_BACKEND: AtomicU8 = AtomicU8::new(0);

pub fn get_compute_backend() -> ComputeBackend {
    match ACTIVE_BACKEND.load(Ordering::Relaxed) {
        1 => ComputeBackend::Gpu,
        2 => ComputeBackend::Cpu,
        _ => ComputeBackend::Auto,
    }
}

pub fn set_compute_backend(backend: ComputeBackend) {
    let v = match backend {
        ComputeBackend::Auto => 0,
        ComputeBackend::Gpu => 1,
        ComputeBackend::Cpu => 2,
    };
    ACTIVE_BACKEND.store(v, Ordering::Relaxed);
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuBackendInfo {
    pub compiled_with_gpu: bool,
    pub active_preference: ComputeBackend,
    pub available: bool,
    pub name: String,
    pub backend: String,
    pub device_type: String,
    pub driver: String,
    pub driver_info: String,
    pub max_texture_dimension_2d: u32,
    pub error: Option<String>,
}

pub fn probe_gpu_backend() -> GpuBackendInfo {
    let pref = get_compute_backend();
    #[cfg(feature = "gpu")]
    {
        let info = chromoth_gpu::probe_gpu_adapter();
        GpuBackendInfo {
            compiled_with_gpu: true,
            active_preference: pref,
            available: info.available,
            name: info.name,
            backend: info.backend,
            device_type: info.device_type,
            driver: info.driver,
            driver_info: info.driver_info,
            max_texture_dimension_2d: info.max_texture_dimension_2d,
            error: info.error,
        }
    }
    #[cfg(not(feature = "gpu"))]
    {
        GpuBackendInfo {
            compiled_with_gpu: false,
            active_preference: pref,
            available: false,
            name: "CPU Reference (built without gpu feature)".into(),
            backend: "cpu".into(),
            device_type: "Cpu".into(),
            driver: String::new(),
            driver_info: String::new(),
            max_texture_dimension_2d: 0,
            error: Some("Built without chromoth-core/gpu feature".into()),
        }
    }
}

pub fn clear_gpu_pools() {
    #[cfg(feature = "gpu")]
    chromoth_gpu::clear_gpu_pools();
}

pub const GPU_AUTO_MIN_PIXELS: usize = 256 * 256;

pub fn should_use_gpu_for_size(width: u32, height: u32) -> bool {
    #[cfg(not(feature = "gpu"))]
    {
        let _ = (width, height);
        false
    }
    #[cfg(feature = "gpu")]
    {
        match get_compute_backend() {
            ComputeBackend::Cpu => false,
            ComputeBackend::Gpu => width >= 16 && height >= 16,
            ComputeBackend::Auto => (width as usize) * (height as usize) >= GPU_AUTO_MIN_PIXELS,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StackSegment {
    GpuRun(Vec<usize>),
    CpuLayer(usize),
}

pub fn effect_supports_gpu(params: &EffectParams) -> bool {
    match params {
        EffectParams::Blur { .. }
        | EffectParams::EpsilonGlow { .. }
        | EffectParams::ChromaticAberration { .. }
        | EffectParams::Sharpen { .. }
        | EffectParams::Tint { .. }
        | EffectParams::Thermal { .. }
        | EffectParams::Displacement { .. }
        | EffectParams::NtscVhs { .. }
        | EffectParams::FeedbackLoop { .. }
        | EffectParams::Lenticular { .. }
        | EffectParams::Diffraction { .. }
        | EffectParams::CalciteSplit { .. }
        | EffectParams::ScuffScratches { .. }
        | EffectParams::PrintWear { .. }
        | EffectParams::FilmStock { .. }
        | EffectParams::AnamorphicLens { .. }
        | EffectParams::NoirAtmosphere { .. }
        | EffectParams::HeatFracture { .. }
        | EffectParams::DisplayOptics { .. }
        | EffectParams::WaterCaustics { .. }
        | EffectParams::LiquidChrome { .. }
        | EffectParams::TopographicIsolines { .. }
        | EffectParams::DomainWarpedSmoke { .. }
        | EffectParams::CrumpledPaper { .. }
        | EffectParams::DitheredPosterize { .. }
        | EffectParams::ScanProcessor { .. }
        | EffectParams::CrtMonitor { .. }
        | EffectParams::AnalogStudioChain { .. }
        | EffectParams::SignalFaults { .. } => true,
        _ => false,
    }
}

#[cfg(feature = "gpu")]
#[allow(clippy::too_many_arguments)]
pub fn run_gpu_effect_segment(
    frame: &mut crate::types::ImageFrame,
    stack: &[EffectLayer],
    indices: &[usize],
    frame_index: u32,
    total_frames: u32,
    spatial_scale: f32,
    video_ctx: Option<&crate::VideoFrameContext<'_>>,
    palette_ramp: &[[u8; 3]],
) -> Result<(), String> {
    use std::f32::consts::TAU;
    use crate::print_fx::hash_2i;
    use crate::types::{
        AnamorphicFlareTint, CompositorBlend, DiffractionMode, DisplacementMode, DisplayOpticsMode,
        FilmGateFormat, FilmStockLook, HeatFractureMode, LenticularMode, NoirAtmosphereMode,
        PrintWearMode, ScanAxis, ScanColorMode, SignalFaultMode, ThermalPalette, TintBlendMode,
    };

    let ctx = chromoth_gpu::GpuContext::try_get()?;
    let mut batch = chromoth_gpu::GpuBatch::begin(ctx, frame.width, frame.height, &frame.rgba)?;
    let s = spatial_scale.max(0.05);
    let total = total_frames.max(1);
    let f_wrap = frame_index % total;

    for &idx in indices {
        let layer = &stack[idx];
        let layer_mix = layer.mix.clamp(0.0, 1.0);
        let partial_mix = layer_mix < 0.999;
        if partial_mix {
            batch.snapshot_active_to_source();
        }

        match &layer.params {
            EffectParams::Blur { radius, mix } => {
                let m = mix.clamp(0.0, 1.0);
                let rad = (*radius * s).round().clamp(0.0, 96.0) as u32;
                if m > 1e-4 && rad > 0 {
                    if m < 0.999 && !partial_mix {
                        batch.snapshot_active_to_source();
                    }
                    batch.run_blur_pass(rad, (rad as f32) * 0.42, None)?;
                    if m < 0.999 {
                        batch.blend_active_with_source(m)?;
                    }
                }
            }
            EffectParams::FilmStock {
                stock,
                halation,
                grain,
                gate_weave,
                gate,
                shadow_tint,
                highlight_tint,
                split_balance,
                lut_cube,
                ..
            } => {
                let stock_id = match stock {
                    FilmStockLook::None => 0u32,
                    FilmStockLook::Kodak2383 => 1,
                    FilmStockLook::Cinestill800T => 2,
                    FilmStockLook::FujiEterna => 3,
                    FilmStockLook::BleachBypass => 4,
                    FilmStockLook::Technicolor2Strip => 5,
                    FilmStockLook::TriX400 => 6,
                };
                let gate_id = |g: FilmGateFormat| match g {
                    FilmGateFormat::None => 0u32,
                    FilmGateFormat::Scope239 => 1,
                    FilmGateFormat::Flat185 => 2,
                    FilmGateFormat::Academy43 => 3,
                    FilmGateFormat::Super16Sprockets => 4,
                    FilmGateFormat::Film35Sprockets => 5,
                };
                let weave = gate_weave.clamp(0.0, 1.0);
                let phase = (f_wrap as f32 / total as f32) * TAU;
                let weave_dx = if weave > 1e-4 {
                    ((hash_2i(f_wrap as i32, 11, 701) - 0.5) * 2.0 + 0.5 * phase.sin())
                        * weave
                        * 2.2
                        * s
                } else {
                    0.0
                };
                let weave_dy = if weave > 1e-4 {
                    ((hash_2i(f_wrap as i32, 29, 709) - 0.5) * 2.0 + 0.5 * (phase * 2.0).cos())
                        * weave
                        * 2.6
                        * s
                } else {
                    0.0
                };
                let flicker = if weave > 1e-4 {
                    1.0 + (hash_2i(f_wrap as i32, 53, 719) - 0.5) * 0.08 * weave
                } else {
                    1.0
                };
                let mut flags = 0u32;
                let sh = shadow_tint.map(|c| {
                    flags |= 1;
                    [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0]
                });
                let hi = highlight_tint.map(|c| {
                    flags |= 2;
                    [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0]
                });
                let parsed_lut = lut_cube.as_deref().and_then(|txt| {
                    if txt.trim().is_empty() {
                        None
                    } else {
                        crate::cinema_fx::cached_cube_lut_with_hash(txt)
                    }
                });
                let lut_ref = parsed_lut.as_ref().map(|(h, l)| chromoth_gpu::FilmStockLutRef {
                    content_hash: *h,
                    size: l.size as u32,
                    domain_min: l.domain_min,
                    domain_max: l.domain_max,
                    data: &l.data,
                });
                let u = chromoth_gpu::FilmStockUniform {
                    width: frame.width,
                    height: frame.height,
                    stock: stock_id,
                    gate: if partial_mix { 0 } else { gate_id(*gate) },
                    halation: halation.clamp(0.0, 1.0),
                    grain: grain.clamp(0.0, 1.0),
                    weave_dx,
                    weave_dy,
                    flicker,
                    inv_s: 1.0 / s,
                    split_w: split_balance.clamp(0.0, 1.0),
                    flags,
                    shadow_r: sh.map_or(0.0, |c| c[0]),
                    shadow_g: sh.map_or(0.0, |c| c[1]),
                    shadow_b: sh.map_or(0.0, |c| c[2]),
                    frame_seed: f_wrap.wrapping_mul(97).wrapping_add(1337),
                    highlight_r: hi.map_or(0.0, |c| c[0]),
                    highlight_g: hi.map_or(0.0, |c| c[1]),
                    highlight_b: hi.map_or(0.0, |c| c[2]),
                    lut_size: 0.0,
                    dom_min_r: 0.0,
                    dom_min_g: 0.0,
                    dom_min_b: 0.0,
                    _pad0: 0.0,
                    dom_max_r: 1.0,
                    dom_max_g: 1.0,
                    dom_max_b: 1.0,
                    _pad1: 0.0,
                };
                batch.run_film_stock(u, s, lut_ref)?;
            }
            EffectParams::AnamorphicLens {
                flare_intensity,
                flare_threshold,
                flare_tint,
                pro_mist,
                tilt_shift,
                focus_y,
                iris_open,
            } => {
                let tint_id = match flare_tint {
                    AnamorphicFlareTint::CobaltBlue => 0u32,
                    AnamorphicFlareTint::WarmAmber => 1,
                    AnamorphicFlareTint::Natural => 2,
                };
                batch.run_anamorphic_lens(
                    *flare_intensity,
                    *flare_threshold,
                    tint_id,
                    *pro_mist,
                    *tilt_shift,
                    *focus_y,
                    *iris_open,
                    s,
                )?;
            }
            EffectParams::NoirAtmosphere {
                mode,
                intensity,
                scale,
                angle,
                warmth,
                speed,
                seed,
            } => {
                let mode_id = match mode {
                    NoirAtmosphereMode::VenetianBlinds => 0u32,
                    NoirAtmosphereMode::Searchlight => 1,
                    NoirAtmosphereMode::LightPillars => 2,
                    NoirAtmosphereMode::RainLens => 3,
                    NoirAtmosphereMode::LightLeak => 4,
                };
                let phase = (f_wrap as f32 / total as f32) * TAU * speed.clamp(0.0, 4.0);
                let angle_rad = angle.to_radians();
                let (sin_a, cos_a) = angle_rad.sin_cos();
                batch.run_noir_atmosphere(chromoth_gpu::NoirUniform {
                    width: frame.width,
                    height: frame.height,
                    mode: mode_id,
                    seed: *seed,
                    inten: intensity.clamp(0.0, 1.0),
                    sc: scale.clamp(0.3, 3.0),
                    warm: warmth.clamp(0.0, 1.0),
                    s,
                    phase,
                    angle_rad,
                    sin_a,
                    cos_a,
                })?;
            }
            EffectParams::HeatFracture {
                mode,
                amount,
                scale,
                speed,
                seed,
            } => {
                let mode_id = match mode {
                    HeatFractureMode::SchlierenHaze => 0u32,
                    HeatFractureMode::ShatteredGlass => 1,
                    HeatFractureMode::KintsugiGold => 2,
                };
                let phase = (f_wrap as f32 / total as f32) * TAU * speed.clamp(0.0, 4.0);
                let imp_x = (hash_2i(1, 7, *seed) - 0.5) * 0.68;
                let imp_y = (hash_2i(2, 13, *seed) - 0.5) * 0.46;
                let (glass_ly, glass_lx) = (-0.82 + phase).sin_cos();
                let mut g_seeds = [[0.0f32; 4]; 22];
                const GOLDEN_ANGLE: f32 = 2.399_963_1;
                for i in 0..44usize {
                    let u_idx = (i as f32 + 0.5) / 44.0;
                    let base_r = 0.022 + 1.48 * u_idx.powf(2.15);
                    let r_jit = base_r * (0.76 + 0.48 * hash_2i(i as i32, 11, seed.wrapping_add(31)));
                    let ang = i as f32 * GOLDEN_ANGLE
                        + (hash_2i(i as i32, 23, seed.wrapping_add(47)) - 0.5) * 0.62;
                    let (sx, sy) = (ang.cos() * r_jit, ang.sin() * r_jit);
                    if i % 2 == 0 {
                        g_seeds[i / 2][0] = sx;
                        g_seeds[i / 2][1] = sy;
                    } else {
                        g_seeds[i / 2][2] = sx;
                        g_seeds[i / 2][3] = sy;
                    }
                }
                let mut ray_data = [[0.0f32; 4]; 7];
                for k in 0..7usize {
                    let a = (k as f32 / 7.0) * TAU
                        + (hash_2i(k as i32, 5, seed.wrapping_add(89)) - 0.5) * 0.58;
                    let (sa, ca) = a.sin_cos();
                    let rlen = 0.52 + 1.12 * hash_2i(k as i32, 19, seed.wrapping_add(97));
                    ray_data[k] = [sa, ca, rlen, 0.0];
                }
                let mut k_seeds = [[0.0f32; 4]; 4];
                for i in 0..7usize {
                    let a = (i as f32 / 7.0) * TAU + hash_2i(i as i32, 3, *seed) * 0.65;
                    let rad = if i == 0 {
                        0.12 * hash_2i(0, 9, *seed)
                    } else {
                        0.48 + 0.42 * hash_2i(i as i32, 17, *seed)
                    };
                    let (sx, sy) = (a.cos() * rad, a.sin() * rad);
                    if i % 2 == 0 {
                        k_seeds[i / 2][0] = sx;
                        k_seeds[i / 2][1] = sy;
                    } else {
                        k_seeds[i / 2][2] = sx;
                        k_seeds[i / 2][3] = sy;
                    }
                }
                batch.run_heat_fracture(chromoth_gpu::HeatFractureUniform {
                    width: frame.width,
                    height: frame.height,
                    mode: mode_id,
                    seed: *seed,
                    amt: amount.clamp(0.0, 1.0),
                    sc: scale.clamp(0.3, 3.0),
                    s,
                    phase,
                    imp_x,
                    imp_y,
                    glass_lx,
                    glass_ly,
                    g_seeds,
                    ray_data,
                    k_seeds,
                })?;
            }
            EffectParams::DisplayOptics {
                mode,
                pitch,
                intensity,
                angle,
            } => {
                let mode_id = match mode {
                    DisplayOpticsMode::FiberOptic => 0u32,
                    DisplayOpticsMode::TrinitronGrille => 1,
                    DisplayOpticsMode::OledPentile => 2,
                    DisplayOpticsMode::EInkStipple => 3,
                    DisplayOpticsMode::DichroicGlass => 4,
                };
                let pitch_canon = pitch.clamp(4.0, 32.0);
                let p_px = (pitch_canon * s).max(2.0);
                let (sin_a, cos_a) = angle.to_radians().sin_cos();
                batch.run_display_optics(chromoth_gpu::DisplayOpticsUniform {
                    width: frame.width,
                    height: frame.height,
                    mode: mode_id,
                    _pad: 0,
                    pitch_canon,
                    p_px,
                    intensity: intensity.clamp(0.0, 1.0),
                    sin_a,
                    cos_a,
                    _pad1: 0.0,
                    _pad2: 0.0,
                    _pad3: 0.0,
                })?;
            }
            EffectParams::EpsilonGlow {
                threshold,
                intensity,
                radius,
                soft_knee,
                tint,
            } => {
                batch.run_epsilon_glow(*threshold, *intensity, *radius, *soft_knee, *tint, s)?;
            }
            EffectParams::ChromaticAberration {
                offset_x,
                offset_y,
                radial,
                mix,
            } => {
                batch.run_chromatic_aberration(*offset_x, *offset_y, *radial, *mix, s)?;
            }
            EffectParams::Sharpen { amount, radius } => {
                batch.run_sharpen(*amount, *radius, s)?;
            }
            EffectParams::Tint {
                color,
                opacity,
                blend,
            } => {
                let b_id = match blend {
                    TintBlendMode::Colorize => 0u32,
                    TintBlendMode::Multiply => 1,
                    TintBlendMode::Screen => 2,
                    TintBlendMode::Overlay => 3,
                };
                batch.run_tint(*color, *opacity, b_id)?;
            }
            EffectParams::Thermal {
                palette,
                shift,
                contrast,
                contours,
                mix,
                preserve_black,
            } => {
                let p_id = match palette {
                    ThermalPalette::FlirIron => 0u32,
                    ThermalPalette::Infrared => 1,
                    ThermalPalette::AcidChrome => 2,
                    ThermalPalette::CobaltHeat => 3,
                    ThermalPalette::Solarize => 4,
                };
                batch.run_thermal(p_id, *shift, *contrast, *contours, *mix, *preserve_black)?;
            }
            EffectParams::Displacement {
                mode,
                strength,
                scale,
                angle,
                speed,
                refract_chroma,
            } => {
                let m_id = match mode {
                    DisplacementMode::FlutedGlass => 0u32,
                    DisplacementMode::Liquid => 1,
                    DisplacementMode::Ripple => 2,
                    DisplacementMode::Kaleidoscope => 3,
                };
                let phase = (f_wrap as f32 / total as f32) * TAU * speed.clamp(0.0, 4.0);
                batch.run_displacement(m_id, *strength, *scale, *angle, phase, *refract_chroma, s)?;
            }
            EffectParams::NtscVhs {
                chroma_bleed,
                luma_ring,
                dot_crawl,
                tape_jitter,
                head_switch,
                snow,
                crt_curve,
                step_frames,
                carrier_comets,
            } => {
                let bleed = chroma_bleed.clamp(0.0, 1.0);
                let ring = luma_ring.clamp(0.0, 1.0);
                let crawl = dot_crawl.clamp(0.0, 1.0);
                let jitter = tape_jitter.clamp(0.0, 1.0);
                let head = head_switch.clamp(0.0, 1.0);
                let snow_amt = snow.clamp(0.0, 1.0);
                let curve = crt_curve.clamp(0.0, 1.0);
                let comets = carrier_comets.clamp(0.0, 1.0);
                if bleed > 0.001
                    || ring > 0.001
                    || crawl > 0.001
                    || jitter > 0.001
                    || head > 0.001
                    || snow_amt > 0.001
                    || curve > 0.001
                    || comets > 0.001
                {
                    let w = frame.width;
                    let h = frame.height;
                    let cadence = (*step_frames).clamp(1, 6);
                    let stepped = frame_index / cadence;
                    let cycle_steps = (total / cadence).max(1);
                    let phase = (stepped as f32 / cycle_steps as f32) * TAU;
                    let subcarrier_step = (frame_index % 4) as f32 * std::f32::consts::FRAC_PI_2;
                    let canon_w = w as f32 / s;
                    let base_scale = (canon_w / 512.0).clamp(0.5, 2.5);
                    let res_scale = (base_scale * s).max(0.25);
                    let i_radius = ((bleed * 9.0 * res_scale).round() as u32).clamp(0, 256);
                    let q_radius = ((bleed * 15.0 * res_scale).round() as u32).clamp(0, 360);
                    let chroma_lag = (bleed * 3.0 * res_scale).round() as i32;
                    let head_max = (h / 4).max(2).min(h);
                    let head_rows = ((h as f32 * (0.025 + head * 0.045)).round() as u32)
                        .clamp(2.min(h), head_max);
                    let seam_h = (2.0 * s).round().max(2.0) as u32;
                    let tear_center = ((phase / TAU).rem_euclid(1.0) * h as f32) as i32;
                    let dc_step = (s.round() as u32).max(1);
                    let d1 = (2.0 * res_scale).round().max(1.0) as u32;
                    let d2 = (5.0 * res_scale).round().max(2.0) as u32;
                    batch.run_ntsc_vhs(chromoth_gpu::NtscUniform {
                        width: w,
                        height: h,
                        pass_mode: 0,
                        stepped,
                        bleed,
                        ring,
                        crawl,
                        jitter,
                        head,
                        snow_amt,
                        curve,
                        comets,
                        phase,
                        subcarrier_step,
                        spatial_scale: s,
                        res_scale,
                        i_radius,
                        q_radius,
                        chroma_lag,
                        head_rows,
                        seam_h,
                        tear_center,
                        dc_step,
                        d1,
                        d2,
                        _p0: 0,
                        _p1: 0,
                        _p2: 0,
                    })?;
                }
            }
            EffectParams::FeedbackLoop {
                decay,
                zoom,
                rotation,
                hue_drift,
                blend,
            } => {
                let b_id = match blend {
                    CompositorBlend::Normal => 0u32,
                    CompositorBlend::Multiply => 1,
                    CompositorBlend::Screen => 2,
                    CompositorBlend::Overlay => 3,
                    CompositorBlend::Difference => 4,
                    CompositorBlend::Exclusion => 5,
                };
                let prev_slice = video_ctx
                    .and_then(|c| c.prev_rendered)
                    .filter(|p| p.width == frame.width && p.height == frame.height)
                    .map(|p| p.rgba.as_slice());
                let phase = (f_wrap as f32 / total as f32) * TAU;
                batch.run_feedback_loop(
                    &layer.id,
                    frame_index,
                    prev_slice,
                    chromoth_gpu::FeedbackUniform {
                        width: frame.width,
                        height: frame.height,
                        has_prev: 0,
                        blend_mode: b_id,
                        decay: decay.clamp(0.0, 0.96),
                        zoom_inv: (1.0 - zoom.clamp(-0.12, 0.12)).max(0.5),
                        rot_rad: rotation.clamp(-15.0, 15.0).to_radians(),
                        hue_rad: hue_drift.clamp(-1.0, 1.0) * 0.45,
                        phase,
                        _p0: 0.0,
                        _p1: 0.0,
                        _p2: 0.0,
                    },
                )?;
            }
            EffectParams::Lenticular {
                mode,
                pitch,
                refraction,
                angle,
                sheen,
            } => {
                let m_id = match mode {
                    LenticularMode::Lenticular => 0u32,
                    LenticularMode::Fresnel => 1,
                    LenticularMode::FlutedGlass => 2,
                };
                let phase_slide = f_wrap as f32 / total as f32;
                batch.run_lenticular(m_id, *pitch, *refraction, *angle, *sheen, phase_slide, s)?;
            }
            EffectParams::Diffraction {
                mode,
                pitch,
                intensity,
                angle,
                phase,
                speed,
            } => {
                let m_id = match mode {
                    DiffractionMode::Grating => 0u32,
                    DiffractionMode::PolarizerStress => 1,
                };
                let t_loop = (f_wrap as f32 / total as f32) * TAU;
                let anim_phase = *phase * TAU + t_loop * speed.clamp(0.0, 4.0);
                batch.run_diffraction(m_id, *pitch, *intensity, *angle, anim_phase, s)?;
            }
            EffectParams::CalciteSplit {
                separation,
                angle,
                balance,
                dispersion,
            } => {
                batch.run_calcite_split(*separation, *angle, *balance, *dispersion, s)?;
            }
            EffectParams::ScuffScratches {
                density,
                depth,
                angle,
                curvature,
                burr_sheen,
                seed,
            } => {
                batch.run_scuff_scratches(*density, *depth, *angle, *curvature, *burr_sheen, *seed)?;
            }
            EffectParams::PrintWear {
                mode,
                amount,
                scale,
                warmth,
                seed,
            } => {
                let m_id = match mode {
                    PrintWearMode::WaterStain => 0u32,
                    PrintWearMode::WaterRings => 1,
                    PrintWearMode::CharFront => 2,
                    PrintWearMode::Fingerprint => 3,
                };
                let sc = scale.clamp(0.3, 3.0);
                let mut rings = [[0.0f32; 4]; 11];
                let mut ring_w = [[0.0f32; 4]; 3];
                if *mode == PrintWearMode::WaterRings {
                    let specs = [
                        ((hash_2i(0, 1, *seed) - 0.5) * 0.75, (hash_2i(0, 2, *seed) - 0.5) * 0.55, 0.46 * sc.sqrt(), 2.0, 1.0f32),
                        ((hash_2i(1, 1, *seed) - 0.5) * 1.1, (hash_2i(1, 2, *seed) - 0.5) * 0.85, 0.30 * sc.sqrt(), 7.0, 0.88),
                        ((hash_2i(2, 1, *seed) - 0.5) * 1.2, (hash_2i(2, 2, *seed) - 0.5) * 0.9, 0.26 * sc.sqrt(), 4.0, 0.78),
                    ];
                    for (i, &(cx, cy, sz, key, wt)) in specs.iter().enumerate() {
                        rings[i] = [cx, cy, sz, key];
                        ring_w[i / 4][i % 4] = wt;
                    }
                    for i in 3..11usize {
                        let lane = hash_2i(i as i32, 6, *seed);
                        let sz = (0.045 + 0.14 * hash_2i(i as i32, 8, *seed).powi(2)) * sc.sqrt();
                        let cx = -1.15 + lane * 2.30;
                        let cy = 0.52 - 0.52 * lane + 0.48 * (hash_2i(i as i32, 4, *seed) - 0.5);
                        rings[i] = [cx, cy, sz, i as f32 + 11.0];
                        ring_w[i / 4][i % 4] = 0.78;
                    }
                }
                let fp1_x = (hash_2i(10, 1, *seed) - 0.5) * 0.55;
                let fp1_y = (hash_2i(10, 2, *seed) - 0.5) * 0.45;
                let fp1_ang = (hash_2i(10, 3, *seed) - 0.5) * 1.1 - 0.34;
                let (fp1_s, fp1_c) = fp1_ang.sin_cos();
                let fp2_x = fp1_x + if fp1_x > 0.0 { -0.68 } else { 0.68 };
                let fp2_y = fp1_y + if fp1_y > 0.0 { -0.46 } else { 0.46 };
                let (fp2_s, fp2_c) = (fp1_ang + 0.72).sin_cos();
                let ws_ox = (hash_2i(20, 1, *seed) - 0.5) * 0.55;
                let ws_oy = (hash_2i(20, 2, *seed) - 0.5) * 0.45;
                batch.run_print_wear(chromoth_gpu::PrintWearUniform {
                    width: frame.width,
                    height: frame.height,
                    mode: m_id,
                    seed: *seed,
                    amt: amount.clamp(0.0, 1.0),
                    sc,
                    warm: warmth.clamp(0.0, 1.0),
                    ws_ox,
                    ws_oy,
                    fp1_x,
                    fp1_y,
                    fp1_s,
                    fp1_c,
                    fp2_x,
                    fp2_y,
                    fp2_s,
                    fp2_c,
                    _p0: 0.0,
                    _p1: 0.0,
                    _p2: 0.0,
                    rings,
                    ring_w,
                })?;
            }
            EffectParams::WaterCaustics {
                intensity,
                scale,
                chromatic,
                speed,
                seed,
            } => {
                let inten = intensity.clamp(0.0, 1.0);
                if inten > 1e-4 {
                    let phase = (f_wrap as f32 / total as f32) * TAU * speed.clamp(0.0, 4.0);
                    batch.run_surface_pack(
                        chromoth_gpu::SurfacePackUniform {
                            width: frame.width,
                            height: frame.height,
                            op: 0,
                            seed: *seed,
                            step_px: 1,
                            has_color: 0,
                            _p0: 0,
                            _p1: 0,
                            f0: inten,
                            f1: scale.clamp(0.3, 3.0),
                            f2: chromatic.clamp(0.0, 1.0),
                            f3: phase,
                            f4: 14.0 * inten * s,
                            f5: 0.0,
                            f6: 0.0,
                            f7: 0.0,
                            c_r: 0.0,
                            c_g: 0.0,
                            c_b: 0.0,
                            _c_pad: 0.0,
                        },
                        "water_caustics",
                    )?;
                }
            }
            EffectParams::LiquidChrome {
                amount,
                scale,
                specular,
                tint,
                speed,
                seed,
            } => {
                let amt = amount.clamp(0.0, 1.0);
                if amt > 1e-4 {
                    let phase = (f_wrap as f32 / total as f32) * TAU * speed.clamp(0.0, 4.0);
                    let tc = tint
                        .map(|c| [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0])
                        .unwrap_or([0.92, 0.96, 1.0]);
                    batch.run_surface_pack(
                        chromoth_gpu::SurfacePackUniform {
                            width: frame.width,
                            height: frame.height,
                            op: 1,
                            seed: *seed,
                            step_px: 1,
                            has_color: 1,
                            _p0: 0,
                            _p1: 0,
                            f0: amt,
                            f1: scale.clamp(0.3, 3.0),
                            f2: specular.clamp(0.0, 1.5),
                            f3: phase,
                            f4: 26.0 * amt * s,
                            f5: 0.0,
                            f6: 0.0,
                            f7: 0.0,
                            c_r: tc[0],
                            c_g: tc[1],
                            c_b: tc[2],
                            _c_pad: 0.0,
                        },
                        "liquid_chrome",
                    )?;
                }
            }
            EffectParams::TopographicIsolines {
                levels,
                line_width,
                elevation_warp,
                color,
                speed,
                mix,
            } => {
                let m = mix.clamp(0.0, 1.0);
                if m > 1e-4 {
                    let phase = (f_wrap as f32 / total as f32) * TAU * speed.clamp(0.0, 4.0);
                    let step_px = (1.5 * s).round().max(1.0) as u32;
                    let (has_c, cr, cg, cb) = match color {
                        Some(c) => (1u32, c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0),
                        None => (0u32, 0.0, 0.0, 0.0),
                    };
                    batch.run_surface_pack(
                        chromoth_gpu::SurfacePackUniform {
                            width: frame.width,
                            height: frame.height,
                            op: 2,
                            seed: 311,
                            step_px,
                            has_color: has_c,
                            _p0: 0,
                            _p1: 0,
                            f0: (*levels).clamp(4, 32) as f32,
                            f1: (line_width.clamp(0.4, 3.5) * 0.048).clamp(0.015, 0.24),
                            f2: elevation_warp.clamp(0.0, 1.0),
                            f3: phase,
                            f4: m,
                            f5: 0.0,
                            f6: 0.0,
                            f7: 0.0,
                            c_r: cr,
                            c_g: cg,
                            c_b: cb,
                            _c_pad: 0.0,
                        },
                        "topographic_isolines",
                    )?;
                }
            }
            EffectParams::DomainWarpedSmoke {
                density,
                scale,
                turbulence,
                tint,
                speed,
                seed,
            } => {
                let dens = density.clamp(0.0, 1.0);
                if dens > 1e-4 {
                    let phase = (f_wrap as f32 / total as f32) * TAU * speed.clamp(0.0, 4.0);
                    let tc = tint
                        .map(|c| [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0])
                        .unwrap_or([0.84, 0.88, 0.94]);
                    batch.run_surface_pack(
                        chromoth_gpu::SurfacePackUniform {
                            width: frame.width,
                            height: frame.height,
                            op: 3,
                            seed: *seed,
                            step_px: 1,
                            has_color: 1,
                            _p0: 0,
                            _p1: 0,
                            f0: dens,
                            f1: scale.clamp(0.3, 3.0),
                            f2: turbulence.clamp(0.0, 1.0),
                            f3: phase.cos() * 0.65,
                            f4: phase.sin() * 0.65,
                            f5: 0.0,
                            f6: 0.0,
                            f7: 0.0,
                            c_r: tc[0],
                            c_g: tc[1],
                            c_b: tc[2],
                            _c_pad: 0.0,
                        },
                        "domain_warped_smoke",
                    )?;
                }
            }
            EffectParams::CrumpledPaper {
                depth,
                scale,
                light_angle,
                sheen,
                seed,
            } => {
                let dep = depth.clamp(0.0, 1.0);
                if dep > 1e-4 {
                    let rad = light_angle.to_radians();
                    batch.run_surface_pack(
                        chromoth_gpu::SurfacePackUniform {
                            width: frame.width,
                            height: frame.height,
                            op: 4,
                            seed: *seed,
                            step_px: 1,
                            has_color: 0,
                            _p0: 0,
                            _p1: 0,
                            f0: dep,
                            f1: scale.clamp(0.3, 3.0),
                            f2: rad.cos() * 0.82,
                            f3: rad.sin() * 0.82,
                            f4: 0.57,
                            f5: sheen.clamp(0.0, 1.0),
                            f6: 9.0 * dep * s,
                            f7: 0.0,
                            c_r: 0.0,
                            c_g: 0.0,
                            c_b: 0.0,
                            _c_pad: 0.0,
                        },
                        "crumpled_paper",
                    )?;
                }
            }
            EffectParams::DitheredPosterize {
                levels,
                dither_strength,
                contour_bias,
                mix,
            } => {
                let m = mix.clamp(0.0, 1.0);
                if m > 1e-4 {
                    let steps = ((*levels).clamp(2, 16) - 1).max(1) as f32;
                    batch.run_surface_pack(
                        chromoth_gpu::SurfacePackUniform {
                            width: frame.width,
                            height: frame.height,
                            op: 5,
                            seed: 0,
                            step_px: 1,
                            has_color: 0,
                            _p0: 0,
                            _p1: 0,
                            f0: steps,
                            f1: dither_strength.clamp(0.0, 1.0),
                            f2: contour_bias.clamp(0.0, 1.0),
                            f3: m,
                            f4: 0.0,
                            f5: 0.0,
                            f6: 0.0,
                            f7: 0.0,
                            c_r: 0.0,
                            c_g: 0.0,
                            c_b: 0.0,
                            _c_pad: 0.0,
                        },
                        "dithered_posterize",
                    )?;
                }
            }
            EffectParams::ScanProcessor {
                axis,
                lines,
                elevation,
                tilt_x,
                tilt_y,
                line_width,
                beam_glow,
                occlusion,
                color_mode,
                bg_dim,
            } => {
                let n_lines = (*lines).clamp(24, 240);
                let elev = elevation.clamp(0.0, 2.0);
                let line_step = 2.0 / (n_lines as f32);
                let beam_w = (line_width.clamp(0.5, 4.0) * 0.0022).max(line_step * 0.09);
                let halo_w = beam_w * 3.4;
                let disp_gain = elev * 0.34;
                let max_ahead = ((disp_gain / line_step).ceil() as i32 + 3).min(n_lines as i32);
                let ramp5 = crate::analog_synth_fx::build_5stop_ramp(palette_ramp, true);
                let stops = std::array::from_fn(|i| [ramp5[i][0], ramp5[i][1], ramp5[i][2], 1.0]);
                let cm = match color_mode {
                    ScanColorMode::Source => 0u32,
                    ScanColorMode::PhosphorCyan => 1,
                    ScanColorMode::PaletteRamp => 2,
                };
                batch.run_scan_processor(chromoth_gpu::ScanProcessorUniform {
                    width: frame.width,
                    height: frame.height,
                    is_vertical: if *axis == ScanAxis::Vertical { 1 } else { 0 },
                    n_lines,
                    color_mode: cm,
                    max_ahead,
                    _p0: 0,
                    _p1: 0,
                    yaw: tilt_x.clamp(-45.0, 45.0).to_radians(),
                    pitch: tilt_y.clamp(-45.0, 45.0).to_radians(),
                    line_step,
                    beam_w,
                    halo_w,
                    disp_gain,
                    glow: beam_glow.clamp(0.0, 2.0),
                    occ: occlusion.clamp(0.0, 1.0),
                    bg_k: bg_dim.clamp(0.0, 1.0),
                    _f1: 0.0,
                    _f2: 0.0,
                    _f3: 0.0,
                    stops,
                })?;
            }
            EffectParams::CrtMonitor {
                bulge,
                tilt_x,
                tilt_y,
                screen_size,
                phosphor,
                colour_fringe,
                scanline_count,
                roll_bar,
                roll_speed,
            } => {
                let roll_phase = (f_wrap as f32 / total as f32) * roll_speed.clamp(-4.0, 4.0);
                batch.run_crt_monitor(chromoth_gpu::CrtMonitorUniform {
                    width: frame.width,
                    height: frame.height,
                    _p0: 0,
                    _p1: 0,
                    bul: bulge.clamp(0.0, 1.0),
                    yaw: tilt_x.clamp(-25.0, 25.0).to_radians(),
                    pitch: tilt_y.clamp(-25.0, 25.0).to_radians(),
                    s_size: screen_size.clamp(0.65, 1.0),
                    phos: phosphor.clamp(0.0, 1.0),
                    fringe: colour_fringe.clamp(0.0, 1.0),
                    scans: (*scanline_count).clamp(110, 540) as f32,
                    r_bar: roll_bar.clamp(0.0, 1.0),
                    roll_phase,
                    _f1: 0.0,
                    _f2: 0.0,
                    _f3: 0.0,
                })?;
            }
            EffectParams::AnalogStudioChain {
                tube_light,
                tube_lag,
                delay_outline,
                colourizer,
                sync_palette,
                tape_copies,
                carrier_comets,
                tube_lines,
                refilm_exposure,
                lens_aperture,
            } => {
                let ramp5 = crate::analog_synth_fx::build_5stop_ramp(palette_ramp, *sync_palette);
                let stops = std::array::from_fn(|i| [ramp5[i][0], ramp5[i][1], ramp5[i][2], 1.0]);
                let prev_slice = video_ctx
                    .and_then(|c| c.prev_rendered)
                    .filter(|p| p.width == frame.width && p.height == frame.height)
                    .map(|p| p.rgba.as_slice());
                let aperture = lens_aperture.clamp(0.0, 1.0);
                let exposure = refilm_exposure.clamp(1.0, 24.0);
                let phase = (f_wrap as f32 / total as f32) * TAU;
                batch.run_analog_studio_chain(
                    &layer.id,
                    frame_index,
                    prev_slice,
                    chromoth_gpu::AnalogChainUniform {
                        width: frame.width,
                        height: frame.height,
                        pass_mode: 0,
                        has_prev: 0,
                        frame_index,
                        delay_px: (4.5 * s).round().max(1.0) as u32,
                        d_edge: (2.0 * s).round().max(1.0) as u32,
                        _p0: 0,
                        light: tube_light.clamp(0.2, 3.0),
                        lag: tube_lag.clamp(0.0, 0.95),
                        outline: delay_outline.clamp(0.0, 1.0),
                        col_mix: colourizer.clamp(0.0, 1.0),
                        copies: (*tape_copies).clamp(0, 8) as f32,
                        comets: carrier_comets.clamp(0.0, 1.0),
                        lines: (*tube_lines).clamp(80, 360) as f32,
                        exp_gain: 1.0 + (exposure - 1.0) * 0.14,
                        aperture,
                        bokeh_r: (aperture * 22.0 * s).clamp(0.0, 48.0),
                        phase,
                        spatial_scale: s,
                        stops,
                    },
                )?;
            }
            EffectParams::SignalFaults {
                mode,
                amount,
                scale,
                angle,
                speed,
                seed,
            } => {
                let amt = amount.clamp(0.0, 1.0);
                if amt > 1e-4 || *mode == SignalFaultMode::PictureWall {
                    let m_id = match mode {
                        SignalFaultMode::Degauss => 0u32,
                        SignalFaultMode::SwitchOn => 1,
                        SignalFaultMode::VerticalHoldRoll => 2,
                        SignalFaultMode::HorizontalHoldSlip => 3,
                        SignalFaultMode::RfGhost => 4,
                        SignalFaultMode::ColourLockBands => 5,
                        SignalFaultMode::PictureWall => 6,
                    };
                    let rad = angle.to_radians();
                    let (sin_a, cos_a) = rad.sin_cos();
                    let t_norm = f_wrap as f32 / total as f32;
                    let spd = speed.clamp(0.0, 4.0);
                    batch.run_signal_faults(chromoth_gpu::SignalFaultsUniform {
                        width: frame.width,
                        height: frame.height,
                        mode: m_id,
                        seed: *seed,
                        frame_index,
                        _p0: 0,
                        _p1: 0,
                        _p2: 0,
                        amt,
                        sc: scale.clamp(0.1, 4.0),
                        rad,
                        sin_a,
                        cos_a,
                        speed: spd,
                        t_norm,
                        phase: t_norm * TAU * spd,
                        spatial_scale: s,
                        _f1: 0.0,
                        _f2: 0.0,
                        _f3: 0.0,
                    })?;
                }
            }
            _ => return Err("Unsupported effect in GPU segment".into()),
        }

        if partial_mix {
            batch.blend_active_with_source(layer_mix)?;
            if let EffectParams::FilmStock { gate, .. } = &layer.params {
                if *gate != FilmGateFormat::None {
                    let g_id = match gate {
                        FilmGateFormat::None => 0u32,
                        FilmGateFormat::Scope239 => 1,
                        FilmGateFormat::Flat185 => 2,
                        FilmGateFormat::Academy43 => 3,
                        FilmGateFormat::Super16Sprockets => 4,
                        FilmGateFormat::Film35Sprockets => 5,
                    };
                    let u = chromoth_gpu::FilmStockUniform::gate_only(
                        frame.width,
                        frame.height,
                        g_id,
                    );
                    batch.run_film_stock(u, s, None)?;
                }
            }
        }
    }

    batch.finish_readback(&mut frame.rgba)
}

#[cfg(feature = "gpu")]
pub fn run_gpu_generator(
    width: u32,
    height: u32,
    cfg: &crate::types::GeneratorConfig,
    t: f32,
) -> Result<Vec<u8>, String> {
    use crate::types::{GeneratorKind, StrataLayout};
    let kind_id = match cfg.kind {
        GeneratorKind::MeshGradient => 0u32,
        GeneratorKind::SimplexNoise => 1,
        GeneratorKind::OpticalMoire => 2,
        GeneratorKind::CombedMarbling => 3,
        GeneratorKind::ContourStrata => match cfg.strata_layout {
            StrataLayout::Damascus => 4,
            StrataLayout::AgateCavity => 5,
        },
        GeneratorKind::KineticType => return Err("KineticType runs on CPU".into()),
        GeneratorKind::Lichtenberg => return Err("Lichtenberg runs on CPU".into()),
    };
    let ctx = chromoth_gpu::GpuContext::try_get()?;
    let mut batch = chromoth_gpu::GpuBatch::begin_empty(ctx, width, height)?;
    let angle_rad = cfg.angle.to_radians();
    let (sin_a, cos_a) = angle_rad.sin_cos();
    batch.run_generator(chromoth_gpu::GeneratorUniform {
        width,
        height,
        kind: kind_id,
        seed: cfg.seed,
        bg_r: cfg.bg_color[0] as f32 / 255.0,
        bg_g: cfg.bg_color[1] as f32 / 255.0,
        bg_b: cfg.bg_color[2] as f32 / 255.0,
        scale: cfg.scale.clamp(0.25, 3.0),
        ca_r: cfg.color_a[0] as f32 / 255.0,
        ca_g: cfg.color_a[1] as f32 / 255.0,
        ca_b: cfg.color_a[2] as f32 / 255.0,
        distortion: cfg.distortion.clamp(0.0, 1.0),
        cb_r: cfg.color_b[0] as f32 / 255.0,
        cb_g: cfg.color_b[1] as f32 / 255.0,
        cb_b: cfg.color_b[2] as f32 / 255.0,
        phase: t * cfg.speed.clamp(0.0, 4.0),
        angle_rad,
        sin_a,
        cos_a,
        _p0: 0.0,
    })?;
    let mut rgba = vec![0u8; (width as usize) * (height as usize) * 4];
    batch.finish_readback(&mut rgba)?;
    Ok(rgba)
}

#[cfg(feature = "gpu")]
pub fn run_gpu_parallel_dither(
    pixels: &[[f32; 4]],
    width: u32,
    height: u32,
    cfg: &crate::types::AlgorithmConfig,
    sampler: &crate::palette::PaletteSampler,
) -> Result<Vec<u8>, String> {
    use crate::types::{AlgorithmId, QuantizeMode};
    let algo_id = match cfg.id {
        AlgorithmId::Bayer2x2 => 0u32,
        AlgorithmId::Bayer4x4 => 1,
        AlgorithmId::Bayer8x8 => 2,
        AlgorithmId::Bayer16x16 => 3,
        AlgorithmId::Beehive => 4,
        AlgorithmId::Crosshatch => 5,
        AlgorithmId::DiagonalHatch => 6,
        AlgorithmId::HorizontalLines => 7,
        AlgorithmId::VerticalLines => 8,
        AlgorithmId::HalftoneDots => 9,
        AlgorithmId::DiamondGrid => 10,
        AlgorithmId::Stipple => 11,
        AlgorithmId::BlueNoise => 12,
        _ => return Err("Algorithm not supported by parallel GPU dither".into()),
    };
    let quant_mode = match sampler.mode {
        QuantizeMode::LuminanceRamp => 0u32,
        QuantizeMode::NearestOklab => 1,
        QuantizeMode::NearestRgb => 2,
    };
    let mut ramp_rgb = [[0.0f32; 4]; 32];
    let mut ramp_oklab = [[0.0f32; 4]; 32];
    let depth = sampler.depth.clamp(2, 32);
    for i in 0..depth {
        ramp_rgb[i] = [
            sampler.ramp_rgb[i][0],
            sampler.ramp_rgb[i][1],
            sampler.ramp_rgb[i][2],
            1.0,
        ];
        ramp_oklab[i] = [
            sampler.ramp_oklab[i][0],
            sampler.ramp_oklab[i][1],
            sampler.ramp_oklab[i][2],
            0.0,
        ];
    }
    use rayon::prelude::*;
    let mut src_rgba = vec![0u8; pixels.len() * 4];
    src_rgba
        .par_chunks_exact_mut(4)
        .zip(pixels.par_iter())
        .for_each(|(dst, p)| {
            dst[0] = (p[0].clamp(0.0, 1.0) * 255.0).round() as u8;
            dst[1] = (p[1].clamp(0.0, 1.0) * 255.0).round() as u8;
            dst[2] = (p[2].clamp(0.0, 1.0) * 255.0).round() as u8;
            dst[3] = (p[3].clamp(0.0, 1.0) * 255.0).round() as u8;
        });
    let ctx = chromoth_gpu::GpuContext::try_get()?;
    let mut batch = chromoth_gpu::GpuBatch::begin(ctx, width, height, &src_rgba)?;
    let bias = cfg.threshold.clamp(-0.5, 0.5);
    let spread = cfg.pattern_spread.clamp(0.0, 1.0);
    let step_amp = spread / (depth.saturating_sub(1).max(1) as f32);
    batch.run_parallel_dither(chromoth_gpu::ParallelDitherUniform {
        width,
        height,
        algo: algo_id,
        quant_mode,
        depth: depth as u32,
        preserve_alpha: if sampler.preserve_alpha { 1 } else { 0 },
        _p0: 0,
        _p1: 0,
        bias,
        step_amp,
        cell_size: cfg.cell_size,
        _f3: 0.0,
        ramp_rgb,
        ramp_oklab,
    })?;
    let mut out = vec![0u8; src_rgba.len()];
    batch.finish_readback(&mut out)?;
    Ok(out)
}

pub fn plan_hybrid_effect_stack(
    stack: &[EffectLayer],
    gpu_enabled: bool,
    is_supported: impl Fn(&EffectParams) -> bool,
) -> Vec<StackSegment> {
    let mut plan: Vec<StackSegment> = Vec::new();
    let mut current_gpu: Vec<usize> = Vec::new();

    for (idx, layer) in stack.iter().enumerate() {
        if !layer.enabled || layer.mix.clamp(0.0, 1.0) <= 1e-3 {
            continue;
        }
        if gpu_enabled && is_supported(&layer.params) {
            current_gpu.push(idx);
        } else {
            if !current_gpu.is_empty() {
                plan.push(StackSegment::GpuRun(std::mem::take(&mut current_gpu)));
            }
            plan.push(StackSegment::CpuLayer(idx));
        }
    }
    if !current_gpu.is_empty() {
        plan.push(StackSegment::GpuRun(current_gpu));
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{PixelSortAxis, PixelSortKey};

    #[test]
    fn hybrid_planner_batches_contiguous_gpu_runs_around_cpu_layers() {
        let stack = vec![
            EffectLayer {
                id: "1".into(),
                enabled: true,
                mix: 1.0,
                params: EffectParams::Blur {
                    radius: 4.0,
                    mix: 1.0,
                },
            },
            EffectLayer {
                id: "2".into(),
                enabled: true,
                mix: 1.0,
                params: EffectParams::DisplayOptics {
                    mode: crate::types::DisplayOpticsMode::TrinitronGrille,
                    pitch: 8.0,
                    intensity: 0.8,
                    angle: 0.0,
                },
            },
            EffectLayer {
                id: "3".into(),
                enabled: true,
                mix: 1.0,
                params: EffectParams::PixelSort {
                    axis: PixelSortAxis::Horizontal,
                    sort_by: PixelSortKey::Luminance,
                    low_threshold: 0.2,
                    high_threshold: 0.8,
                    reverse: false,
                    span_break: 0.0,
                    drift_speed: 0.0,
                    mix: 1.0,
                },
            },
            EffectLayer {
                id: "4".into(),
                enabled: true,
                mix: 1.0,
                params: EffectParams::HeatFracture {
                    mode: crate::types::HeatFractureMode::KintsugiGold,
                    amount: 0.6,
                    scale: 1.0,
                    speed: 0.0,
                    seed: 7,
                },
            },
        ];

        let plan = plan_hybrid_effect_stack(&stack, true, effect_supports_gpu);
        assert_eq!(
            plan,
            vec![
                StackSegment::GpuRun(vec![0, 1]),
                StackSegment::CpuLayer(2),
                StackSegment::GpuRun(vec![3]),
            ]
        );
    }
}
