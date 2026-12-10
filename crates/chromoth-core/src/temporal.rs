use rayon::prelude::*;

use crate::types::{
    AnimatableParam, Easing, EffectParams, ImageFrame, Keyframe, LfoSync, ModulatorSource,
    PipelineConfig, TemporalConfig, TemporalPattern,
};

#[inline]
fn hash_u32(mut x: u32) -> f32 {
    x = (x ^ 61) ^ (x >> 16);
    x = x.wrapping_add(x << 3);
    x ^= x >> 4;
    x = x.wrapping_mul(0x27d4eb2d);
    x ^= x >> 15;
    (x & 0xFFFF) as f32 / 65535.0
}

#[inline]
fn bayer4(x: usize, y: usize) -> f32 {
    const M: [f32; 16] = [
        0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0,
    ];
    (M[(y & 3) * 4 + (x & 3)] + 0.5) / 16.0 - 0.5
}

/// Injects one of 9 retro-hardware animated temporal noise/modulation patterns onto the virtual grid
/// prior to dithering so static images and video frames animate organically.
pub fn apply_temporal_variation(
    grid: &mut [[f32; 4]],
    width: u32,
    height: u32,
    cfg: &TemporalConfig,
    frame_index: u32,
    fps: f32,
) {
    if !cfg.enabled || cfg.amount <= 1e-4 {
        return;
    }
    let w = width as usize;
    let _h = height as usize;
    let amt = cfg.amount.clamp(0.0, 1.0) * 0.45;
    let speed = cfg.speed.clamp(0.1, 4.0);
    let t = (frame_index as f32 / fps.max(1.0)) * speed;
    let step_frame = ((frame_index as f32 * speed).floor() as u32).wrapping_add(cfg.seed);
    let pattern = cfg.pattern;

    grid.par_chunks_exact_mut(w)
        .enumerate()
        .for_each(|(y, row)| {
            let yf = y as f32;
            for (x, px) in row.iter_mut().enumerate() {
                let lum = 0.299 * px[0] + 0.587 * px[1] + 0.114 * px[2];
                // Preserve pure dark/black backgrounds cleanly without adding stray void static
                let shadow_gate = ((lum - 0.012) / 0.045).clamp(0.0, 1.0);
                if shadow_gate <= 1e-4 {
                    continue;
                }
                let xf = x as f32;
                let delta = match pattern {
                    TemporalPattern::BlueNoiseShift => {
                        // Golden-ratio R1 temporal shift over Interleaved Gradient Noise
                        let phi = 0.5 * (1.0 + 5.0_f32.sqrt());
                        let ign = (52.982_918 * ((0.06711056 * xf + 0.00583715 * yf).fract())).fract();
                        ((ign + (step_frame as f32) * phi).fract() - 0.5) * amt
                    }
                    TemporalPattern::BayerPhaseOffset => {
                        let ox = (step_frame as usize) % 4;
                        let oy = ((step_frame as usize) / 2) % 4;
                        bayer4(x + ox, y + oy) * amt
                    }
                    TemporalPattern::CrtScanlineRoll => {
                        let roll = ((yf * 0.12 - t * 9.0).sin() * 0.65
                            + (yf * 0.45 + t * 18.0).cos() * 0.35)
                            * 0.5;
                        roll * amt
                    }
                    TemporalPattern::InterlacedFlicker => {
                        let field = (step_frame & 1) as usize;
                        let active = (y & 1) == field;
                        let flick = if active { 0.42 } else { -0.42 };
                        let jitter = (hash_u32(step_frame.wrapping_mul(97) ^ (y as u32)) - 0.5) * 0.25;
                        (flick + jitter) * amt
                    }
                    TemporalPattern::AnalogFilmGrain => {
                        let h1 = hash_u32(
                            (x as u32).wrapping_mul(374761393)
                                ^ (y as u32).wrapping_mul(668265263)
                                ^ step_frame.wrapping_mul(1442695041),
                        );
                        (h1 - 0.5) * amt * 1.15
                    }
                    TemporalPattern::SimplexDrift => {
                        let s1 = (xf * 0.06 + t * 2.1 + (yf * 0.05 - t * 1.3).sin() * 1.8).sin();
                        let s2 = (yf * 0.07 - t * 1.7 + (xf * 0.04 + t * 1.1).cos() * 1.5).cos();
                        ((s1 + s2) * 0.25) * amt
                    }
                    TemporalPattern::WaveInterference => {
                        let w1 = ((xf * 0.14 + yf * 0.08) + t * 5.0).sin();
                        let w2 = ((xf * 0.11 - yf * 0.13) - t * 4.2).cos();
                        (w1 * w2 * 0.5) * amt
                    }
                    TemporalPattern::CheckerStrobe => {
                        let parity = ((x + y + step_frame as usize) & 1) as f32;
                        (parity - 0.5) * amt
                    }
                    TemporalPattern::SeededJitter => {
                        let slow_step = step_frame / 2;
                        let cell_x = (x / 2) as u32;
                        let cell_y = (y / 2) as u32;
                        let r = hash_u32(
                            cell_x.wrapping_mul(73856093)
                                ^ cell_y.wrapping_mul(19349663)
                                ^ slow_step.wrapping_mul(83492791),
                        );
                        (r - 0.5) * amt * 1.1
                    }
                };

                let gated = delta * shadow_gate;
                px[0] = (px[0] + gated).clamp(0.0, 1.0);
                px[1] = (px[1] + gated).clamp(0.0, 1.0);
                px[2] = (px[2] + gated).clamp(0.0, 1.0);
            }
        });
}

fn ease(t: f32, kind: Easing) -> f32 {
    let t = t.clamp(0.0, 1.0);
    match kind {
        Easing::Linear => t,
        Easing::EaseIn => t * t,
        Easing::EaseOut => 1.0 - (1.0 - t) * (1.0 - t),
        Easing::EaseInOut => t * t * (3.0 - 2.0 * t),
        Easing::Step => {
            if t >= 1.0 {
                1.0
            } else {
                0.0
            }
        }
    }
}

pub fn sample_track(keyframes: &[Keyframe], frame: u32) -> Option<f32> {
    if keyframes.is_empty() {
        return None;
    }
    let mut sorted = keyframes.to_vec();
    sorted.sort_by_key(|k| k.frame);

    if frame <= sorted[0].frame {
        return Some(sorted[0].value);
    }
    if frame >= sorted.last().unwrap().frame {
        return Some(sorted.last().unwrap().value);
    }

    for win in sorted.windows(2) {
        let a = &win[0];
        let b = &win[1];
        if frame == b.frame {
            return Some(b.value);
        }
        if frame >= a.frame && frame < b.frame {
            if frame == a.frame {
                return Some(a.value);
            }
            let span = (b.frame - a.frame).max(1) as f32;
            let f = ease((frame - a.frame) as f32 / span, a.easing);
            return Some(a.value + (b.value - a.value) * f);
        }
    }
    Some(sorted.last().unwrap().value)
}

/// Evaluates all timeline keyframe tracks at `frame_index` to produce an effective `PipelineConfig`.
pub fn evaluate_config_at_frame(base: &PipelineConfig, frame_index: u32) -> PipelineConfig {
    if base.timeline.tracks.is_empty() {
        return base.clone();
    }
    let mut cfg = base.clone();
    for track in &base.timeline.tracks {
        let Some(val) = sample_track(&track.keyframes, frame_index) else {
            continue;
        };
        match track.param {
            AnimatableParam::Brightness => cfg.pre_adjust.brightness = val.clamp(-1.0, 1.0),
            AnimatableParam::Contrast => cfg.pre_adjust.contrast = val.clamp(-1.0, 1.0),
            AnimatableParam::Threshold => cfg.algorithm.threshold = val.clamp(-0.5, 0.5),
            AnimatableParam::Scale => cfg.algorithm.scale = val.round().clamp(1.0, 32.0) as u32,
            AnimatableParam::Depth => cfg.color.depth = val.round().clamp(2.0, 32.0) as u32,
            AnimatableParam::GlitchAmount => cfg.algorithm.glitch_amount = val.clamp(0.0, 1.0),
            AnimatableParam::Angle => cfg.algorithm.angle = val.rem_euclid(180.0),
            AnimatableParam::CharOffset => cfg.ascii.char_offset = val.clamp(-1.0, 1.0),
            AnimatableParam::DrawProgress => cfg.plotter.draw_progress = val.clamp(0.0, 1.0),
            AnimatableParam::CompositorOpacity => {
                cfg.compositor.opacity = val.clamp(0.0, 1.0);
            }
            AnimatableParam::FxMix => {
                let clamped = val.clamp(0.0, 1.0);
                if let Some(fx_id) = track.target_fx_id.as_deref() {
                    if let Some(layer) = cfg.effect_stack.iter_mut().find(|l| l.id == fx_id) {
                        layer.mix = clamped;
                    }
                } else if let Some(layer) = cfg.effect_stack.first_mut() {
                    layer.mix = clamped;
                }
            }
            AnimatableParam::CameraZoom => {
                cfg.camera.enabled = true;
                cfg.camera.zoom = val.clamp(0.5, 3.0);
            }
        }
    }
    cfg
}

/// Computes the smoothstep crossfade weight (`0..1`) blending a tail frame (`from`) into a head frame (`to`).
#[inline]
pub fn seamless_blend_weight(index_in_blend: u32, blend_frames: u32) -> f32 {
    if blend_frames == 0 {
        return 1.0;
    }
    let u = ((index_in_blend + 1) as f32 / (blend_frames + 1) as f32).clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

/// Computes the effective overlap blend length (in frames) for `LoopMode::SeamlessCrossfade`.
pub fn effective_loop_blend(span: u32, requested_blend: u32, is_video: bool) -> u32 {
    if span < 4 || requested_blend == 0 {
        return 0;
    }
    let max_blend = if is_video {
        (span / 3).max(2)
    } else {
        (span / 2).max(2)
    };
    requested_blend.clamp(2, max_blend)
}

/// Generates a Ping-Pong (boomerang) frame sequence over `start..=end` without duplicating endpoints.
pub fn ping_pong_sequence(start: u32, end: u32) -> Vec<u32> {
    let end = end.max(start);
    let span = end - start + 1;
    if span <= 2 {
        return (start..=end).collect();
    }
    let mut seq = Vec::with_capacity((span * 2 - 2) as usize);
    for f in start..=end {
        seq.push(f);
    }
    for f in ((start + 1)..end).rev() {
        seq.push(f);
    }
    seq
}

/// Blends two RGBA8 frames (`from` -> `to`) with weight `weight_to` (`0.0 = from`, `1.0 = to`).
pub fn blend_frames_rgba(from: &ImageFrame, to: &ImageFrame, weight_to: f32) -> ImageFrame {
    let w = weight_to.clamp(0.0, 1.0);
    if w <= 1e-4 || from.rgba.len() != to.rgba.len() {
        return if w >= 0.5 { to.clone() } else { from.clone() };
    }
    if w >= 1.0 - 1e-4 {
        return to.clone();
    }
    let inv = 1.0 - w;
    let mut rgba = vec![0u8; to.rgba.len()];
    rgba.par_chunks_exact_mut(4)
        .zip(from.rgba.par_chunks_exact(4))
        .zip(to.rgba.par_chunks_exact(4))
        .for_each(|((out, a), b)| {
            out[0] = (a[0] as f32 * inv + b[0] as f32 * w).round().clamp(0.0, 255.0) as u8;
            out[1] = (a[1] as f32 * inv + b[1] as f32 * w).round().clamp(0.0, 255.0) as u8;
            out[2] = (a[2] as f32 * inv + b[2] as f32 * w).round().clamp(0.0, 255.0) as u8;
            out[3] = (a[3] as f32 * inv + b[3] as f32 * w).round().clamp(0.0, 255.0) as u8;
        });
    ImageFrame {
        width: to.width,
        height: to.height,
        rgba,
    }
}

fn snap_nonzero_int(val: &mut f32, max_val: f32) -> bool {
    if *val <= 1e-4 {
        return false;
    }
    let snapped = val.round().clamp(1.0, max_val);
    if (*val - snapped).abs() > 1e-4 {
        *val = snapped;
        true
    } else {
        false
    }
}

fn snap_step_divisor(step: &mut u32, total_frames: u32) -> bool {
    if *step <= 1 || total_frames == 0 || total_frames % *step == 0 {
        return false;
    }
    let next = if total_frames % 2 == 0 && *step >= 2 { 2 } else { 1 };
    if *step != next {
        *step = next;
        true
    } else {
        false
    }
}

/// Quantizes LFO syncs, animated FX speeds, temporal speed, generator speed, and keyframe track
/// endpoints so the entire `PipelineConfig` closes into a mathematically seamless loop over `total_frames`.
/// Returns the number of parameters adjusted.
pub fn snap_config_to_seamless_loop(cfg: &mut PipelineConfig) -> usize {
    let mut changes = 0usize;
    let total = cfg.timeline.total_frames.max(2);
    let end_frame = total - 1;

    // 1. LFO modulators -> LoopCycles with integer rate >= 1
    for m in &mut cfg.timeline.modulators {
        if let ModulatorSource::Lfo { sync, rate, .. } = &mut m.source {
            if *sync != LfoSync::LoopCycles {
                *sync = LfoSync::LoopCycles;
                changes += 1;
            }
            let snapped = rate.round().clamp(1.0, 16.0);
            if (*rate - snapped).abs() > 1e-4 {
                *rate = snapped;
                changes += 1;
            }
        }
    }

    // 2. Animated FX speeds & step divisors
    for layer in &mut cfg.effect_stack {
        match &mut layer.params {
            EffectParams::PixelDisintegrate {
                speed, step_frames, ..
            } => {
                if snap_nonzero_int(speed, 4.0) {
                    changes += 1;
                }
                if snap_step_divisor(step_frames, total) {
                    changes += 1;
                }
            }
            EffectParams::CoronaPulse { speed, .. }
            | EffectParams::EchoTrail { speed, .. }
            | EffectParams::AsciiOverlay { speed, .. }
            | EffectParams::Displacement { speed, .. }
            | EffectParams::SlitScan { speed, .. }
            | EffectParams::Diffraction { speed, .. }
            | EffectParams::NoirAtmosphere { speed, .. }
            | EffectParams::HeatFracture { speed, .. }
            | EffectParams::OilSlick { speed, .. }
            | EffectParams::Lichtenberg { speed, .. } => {
                if snap_nonzero_int(speed, 4.0) {
                    changes += 1;
                }
            }
            EffectParams::ScanlineMelt {
                speed, step_frames, ..
            } => {
                if snap_nonzero_int(speed, 4.0) {
                    changes += 1;
                }
                if snap_step_divisor(step_frames, total) {
                    changes += 1;
                }
            }
            EffectParams::PixelSort { drift_speed, .. } => {
                if snap_nonzero_int(drift_speed, 4.0) {
                    changes += 1;
                }
            }
            EffectParams::InkBleed { step_frames, .. }
            | EffectParams::Copyscan { step_frames, .. }
            | EffectParams::NtscVhs { step_frames, .. } => {
                if snap_step_divisor(step_frames, total) {
                    changes += 1;
                }
            }
            _ => {}
        }
    }

    // 3. Risograph step divisor, Generator speed, Temporal speed
    if cfg.mode == crate::types::RenderMode::Risograph
        && snap_step_divisor(&mut cfg.riso.step_frames, total)
    {
        changes += 1;
    }
    if cfg.generator.enabled && snap_nonzero_int(&mut cfg.generator.speed, 4.0) {
        changes += 1;
    }
    if cfg.temporal.enabled && snap_nonzero_int(&mut cfg.temporal.speed, 4.0) {
        changes += 1;
    }
    if cfg.camera.enabled {
        if !cfg.camera.seamless_loop {
            cfg.camera.seamless_loop = true;
            changes += 1;
        }
        if snap_nonzero_int(&mut cfg.camera.speed, 4.0) {
            changes += 1;
        }
    }

    // 4. Close every keyframe track so end_frame returns cleanly to start value (and dedupe per frame)
    let dedupe_clamped = |keyframes: &mut Vec<Keyframe>, max_f: u32| -> bool {
        keyframes.sort_by_key(|k| k.frame);
        let mut changed = false;
        let mut deduped: Vec<Keyframe> = Vec::with_capacity(keyframes.len());
        for mut kf in keyframes.drain(..) {
            if kf.frame > max_f {
                kf.frame = max_f;
                changed = true;
            }
            if let Some(prev) = deduped.last_mut() {
                if prev.frame == kf.frame {
                    *prev = kf;
                    changed = true;
                    continue;
                }
            }
            deduped.push(kf);
        }
        *keyframes = deduped;
        changed
    };

    for track in &mut cfg.timeline.tracks {
        if dedupe_clamped(&mut track.keyframes, end_frame) {
            changes += 1;
        }
        if track.keyframes.len() < 2 {
            continue;
        }
        let first_val = track.keyframes[0].value;
        let last = track.keyframes.last().unwrap().clone();
        if (last.value - first_val).abs() > 1e-4 {
            if last.frame == end_frame {
                // Shift the existing peak slightly earlier so we keep the motion arc and return smoothly to start
                let prev_frame = track.keyframes[track.keyframes.len() - 2].frame;
                let return_span = (total / 6).max(3).min(end_frame.saturating_sub(prev_frame + 1));
                if return_span >= 1 && end_frame > prev_frame + 1 {
                    if let Some(last_mut) = track.keyframes.last_mut() {
                        last_mut.frame = end_frame - return_span;
                        last_mut.easing = Easing::EaseInOut;
                    }
                    track.keyframes.push(Keyframe {
                        frame: end_frame,
                        value: first_val,
                        easing: Easing::EaseInOut,
                    });
                } else if let Some(last_mut) = track.keyframes.last_mut() {
                    last_mut.value = first_val;
                }
            } else {
                track.keyframes.push(Keyframe {
                    frame: end_frame,
                    value: first_val,
                    easing: Easing::EaseInOut,
                });
            }
            changes += 1;
        }
        let _ = dedupe_clamped(&mut track.keyframes, end_frame);
    }

    changes
}

#[cfg(test)]
mod snap_tests {
    use super::*;
    use crate::types::{AnimatableParam, KeyframeTrack};

    #[test]
    fn snap_config_deduplicates_clamped_out_of_range_keyframes() {
        let mut cfg = PipelineConfig::default();
        cfg.timeline.total_frames = 24;
        cfg.timeline.trim_start = 0;
        cfg.timeline.trim_end = 23;
        cfg.timeline.tracks = vec![KeyframeTrack {
            param: AnimatableParam::Brightness,
            target_fx_id: None,
            keyframes: vec![
                Keyframe { frame: 0, value: 0.0, easing: Easing::Linear },
                Keyframe { frame: 23, value: 0.2, easing: Easing::Linear },
                Keyframe { frame: 41, value: 0.5, easing: Easing::Linear },
                Keyframe { frame: 47, value: 0.8, easing: Easing::Linear },
            ],
        }];

        let changes = snap_config_to_seamless_loop(&mut cfg);
        assert!(changes > 0);
        let frames: Vec<u32> = cfg.timeline.tracks[0].keyframes.iter().map(|k| k.frame).collect();
        let mut unique = frames.clone();
        unique.dedup();
        assert_eq!(frames, unique, "keyframes must have unique ascending frames: {frames:?}");
        assert!(frames.iter().all(|&f| f <= 23));
    }
}
