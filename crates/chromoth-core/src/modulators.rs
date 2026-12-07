use crate::types::{
    AnimatableParam, AudioBand, AudioFrameEnvelope, EffectModParam, EffectParams, LfoSync,
    LfoWaveform, Modulator, ModulatorSource, ModulatorTarget, PipelineConfig, TimelineConfig,
};

#[inline]
fn hash_step(n: i32, seed: u32) -> f32 {
    let mut x = (n as u32).wrapping_mul(374_761_393) ^ seed.wrapping_mul(668_265_263);
    x = (x ^ (x >> 13)).wrapping_mul(1_274_126_177);
    x ^= x >> 16;
    ((x & 0xFFFF) as f32 / 65535.0) * 2.0 - 1.0
}

#[inline]
fn smooth_perlin_1d(t: f32, period: i32, seed: u32) -> f32 {
    let i0 = t.floor() as i32;
    let f = t - i0 as f32;
    let u = f * f * (3.0 - 2.0 * f);
    let a = if period > 0 {
        hash_step(i0.rem_euclid(period), seed)
    } else {
        hash_step(i0, seed)
    };
    let b = if period > 0 {
        hash_step((i0 + 1).rem_euclid(period), seed)
    } else {
        hash_step(i0 + 1, seed)
    };
    a + (b - a) * u
}

/// Evaluates a single modulator at `frame_index`, returning a normalized signal
/// in `[-1.0..=1.0]` for LFOs or `[0.0..=1.0]` for Audio envelopes.
pub fn evaluate_modulator(
    m: &Modulator,
    frame_index: u32,
    fps: f32,
    total_frames: u32,
    audio: Option<&[AudioFrameEnvelope]>,
) -> f32 {
    if !m.enabled {
        return 0.0;
    }
    let fps_safe = fps.max(1.0);
    let total = total_frames.max(1) as f32;
    let time_sec = frame_index as f32 / fps_safe;

    match m.source {
        ModulatorSource::Lfo {
            waveform,
            sync,
            rate,
            bpm,
            phase,
        } => {
            let bpm_safe = bpm.clamp(40.0, 240.0);
            let beats_per_sec = bpm_safe / 60.0;
            let (cycles, loop_period) = match sync {
                LfoSync::LoopCycles => {
                    let cyc = rate.clamp(0.25, 16.0);
                    let pos = ((frame_index % total_frames.max(1)) as f32 / total) * cyc;
                    (pos, (cyc.round().max(1.0)) as i32)
                }
                LfoSync::FreeHz => (time_sec * rate.clamp(0.05, 16.0), 0),
                LfoSync::Quarter => (time_sec * beats_per_sec, 0),
                LfoSync::Half => (time_sec * beats_per_sec * 0.5, 0),
                LfoSync::Bar1 => (time_sec * beats_per_sec * 0.25, 0),
                LfoSync::Bar2 => (time_sec * beats_per_sec * 0.125, 0),
            };

            let p = (cycles + phase).rem_euclid(1.0);
            let seed = m.id.bytes().fold(42u32, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u32));

            match waveform {
                LfoWaveform::Sine => (p * std::f32::consts::TAU).sin(),
                LfoWaveform::Triangle => 1.0 - 4.0 * (p - 0.5).abs(),
                LfoWaveform::Saw => p * 2.0 - 1.0,
                LfoWaveform::Square => {
                    if p < 0.5 {
                        1.0
                    } else {
                        -1.0
                    }
                }
                LfoWaveform::RandomStep => {
                    let step_idx = ((cycles + phase) * 4.0).floor() as i32;
                    let wrap = if loop_period > 0 { loop_period * 4 } else { 0 };
                    let idx = if wrap > 0 { step_idx.rem_euclid(wrap) } else { step_idx };
                    hash_step(idx, seed)
                }
                LfoWaveform::Perlin => {
                    let wrap = if loop_period > 0 { loop_period * 4 } else { 0 };
                    smooth_perlin_1d((cycles + phase) * 4.0, wrap, seed)
                }
            }
        }
        ModulatorSource::Audio { band, gain, smooth } => {
            let Some(envs) = audio else {
                return 0.0;
            };
            if envs.is_empty() {
                return 0.0;
            }
            let read_band = |e: &AudioFrameEnvelope| match band {
                AudioBand::Bass => e.bass,
                AudioBand::Mid => e.mid,
                AudioBand::Treble => e.treble,
                AudioBand::Rms => e.rms,
            };
            let idx = (frame_index as usize).min(envs.len() - 1);
            let sm = smooth.clamp(0.0, 0.92);
            let val = if sm > 0.02 && idx > 0 {
                let win = ((sm * 6.0).round() as usize).clamp(1, 8);
                let start = idx.saturating_sub(win);
                let mut acc = 0.0f32;
                let mut w_sum = 0.0f32;
                for (k, i) in (start..=idx).enumerate() {
                    let w = (k + 1) as f32;
                    acc += read_band(&envs[i]) * w;
                    w_sum += w;
                }
                acc / w_sum.max(1.0)
            } else {
                read_band(&envs[idx])
            };
            (val * gain.clamp(0.2, 4.0)).clamp(0.0, 1.0)
        }
    }
}

/// Remaps FX modulator `layer_index` references and removes `fx_mix` tracks when an FX layer is deleted.
pub fn remap_timeline_on_fx_remove(
    timeline: &mut TimelineConfig,
    removed_idx: usize,
    removed_id: &str,
) {
    timeline.tracks.retain(|t| {
        !(t.param == AnimatableParam::FxMix && t.target_fx_id.as_deref() == Some(removed_id))
    });
    timeline.modulators.retain(|m| {
        !matches!(
            m.target,
            ModulatorTarget::EffectParam { layer_index, .. } if layer_index == removed_idx
        )
    });
    for m in &mut timeline.modulators {
        if let ModulatorTarget::EffectParam { layer_index, .. } = &mut m.target {
            if *layer_index > removed_idx {
                *layer_index -= 1;
            }
        }
    }
}

/// Remaps FX modulator `layer_index` references when an FX layer moves from `from_idx` to `to_idx`.
pub fn remap_timeline_on_fx_move(
    timeline: &mut TimelineConfig,
    from_idx: usize,
    to_idx: usize,
) {
    if from_idx == to_idx {
        return;
    }
    for m in &mut timeline.modulators {
        if let ModulatorTarget::EffectParam { layer_index, .. } = &mut m.target {
            let li = *layer_index;
            if li == from_idx {
                *layer_index = to_idx;
            } else if from_idx < to_idx && li > from_idx && li <= to_idx {
                *layer_index = li - 1;
            } else if to_idx < from_idx && li >= to_idx && li < from_idx {
                *layer_index = li + 1;
            }
        }
    }
}

/// Removes all FX-targeted modulators and `fx_mix` keyframe tracks when the FX stack is cleared.
pub fn clear_fx_timeline_targets(timeline: &mut TimelineConfig) {
    timeline
        .tracks
        .retain(|t| t.param != AnimatableParam::FxMix);
    timeline
        .modulators
        .retain(|m| !matches!(m.target, ModulatorTarget::EffectParam { .. }));
}

/// Evaluates all enabled modulators in `cfg.timeline.modulators` and applies their offsets
/// onto top-level parameters and Post-FX layer parameters in `cfg`.
pub fn apply_modulators_to_config(
    cfg: &mut PipelineConfig,
    frame_index: u32,
    audio: Option<&[AudioFrameEnvelope]>,
) {
    if cfg.timeline.modulators.is_empty() {
        return;
    }
    let fps = cfg.timeline.fps;
    let total_frames = cfg.timeline.total_frames;
    let mods = cfg.timeline.modulators.clone();

    for m in &mods {
        if !m.enabled || m.depth.abs() < 1e-4 {
            continue;
        }
        let raw = evaluate_modulator(m, frame_index, fps, total_frames, audio);
        let delta = raw * m.depth.clamp(-1.0, 1.0) + m.bias.clamp(-0.5, 0.5);

        match &m.target {
            ModulatorTarget::Param { param } => match param {
                AnimatableParam::Brightness => {
                    cfg.pre_adjust.brightness = (cfg.pre_adjust.brightness + delta * 0.65).clamp(-1.0, 1.0);
                }
                AnimatableParam::Contrast => {
                    cfg.pre_adjust.contrast = (cfg.pre_adjust.contrast + delta * 0.65).clamp(-1.0, 1.0);
                }
                AnimatableParam::Threshold => {
                    cfg.algorithm.threshold = (cfg.algorithm.threshold + delta * 0.35).clamp(-0.5, 0.5);
                }
                AnimatableParam::Scale => {
                    let s = cfg.algorithm.scale as f32 + delta * 6.0;
                    cfg.algorithm.scale = s.round().clamp(1.0, 32.0) as u32;
                }
                AnimatableParam::Depth => {
                    let d = cfg.color.depth as f32 + delta * 8.0;
                    cfg.color.depth = d.round().clamp(2.0, 32.0) as u32;
                }
                AnimatableParam::GlitchAmount => {
                    cfg.algorithm.glitch_amount = (cfg.algorithm.glitch_amount + delta * 0.6).clamp(0.0, 1.0);
                }
                AnimatableParam::Angle => {
                    cfg.algorithm.angle = (cfg.algorithm.angle + delta * 90.0).rem_euclid(180.0);
                }
                AnimatableParam::CharOffset => {
                    cfg.ascii.char_offset = (cfg.ascii.char_offset + delta * 0.6).clamp(-1.0, 1.0);
                }
                AnimatableParam::DrawProgress => {
                    cfg.plotter.draw_progress = (cfg.plotter.draw_progress + delta * 0.6).clamp(0.0, 1.0);
                }
                AnimatableParam::CompositorOpacity => {
                    cfg.compositor.opacity = (cfg.compositor.opacity + delta * 0.85).clamp(0.0, 1.0);
                }
                AnimatableParam::FxMix => {
                    if let Some(layer) = cfg.effect_stack.first_mut() {
                        layer.mix = (layer.mix + delta * 0.85).clamp(0.0, 1.0);
                    }
                }
                AnimatableParam::CameraZoom => {
                    cfg.camera.enabled = true;
                    cfg.camera.zoom = (cfg.camera.zoom + delta * 0.65).clamp(0.5, 3.0);
                }
            },
            ModulatorTarget::EffectParam { layer_index, param } => {
                if let Some(layer) = cfg.effect_stack.get_mut(*layer_index) {
                    if *param == EffectModParam::Mix {
                        layer.mix = (layer.mix + delta * 0.85).clamp(0.0, 1.0);
                    } else {
                        modulate_effect_params(&mut layer.params, *param, delta);
                    }
                }
            }
        }
    }
}

fn modulate_effect_params(params: &mut EffectParams, slot: EffectModParam, delta: f32) {
    match params {
        EffectParams::EpsilonGlow {
            threshold,
            intensity,
            radius,
            ..
        } => match slot {
            EffectModParam::Primary => *intensity = (*intensity + delta * 1.4).clamp(0.0, 3.0),
            EffectModParam::Secondary => *threshold = (*threshold + delta * 0.4).clamp(0.0, 1.0),
            EffectModParam::Scale => *radius = (*radius + delta * 24.0).clamp(1.0, 64.0),
            _ => *intensity = (*intensity + delta * 1.4).clamp(0.0, 3.0),
        },
        EffectParams::ChromaticAberration {
            offset_x,
            offset_y,
            radial,
            ..
        } => match slot {
            EffectModParam::Primary => *offset_x = (*offset_x + delta * 14.0).clamp(-20.0, 20.0),
            EffectModParam::Secondary => *offset_y = (*offset_y + delta * 14.0).clamp(-20.0, 20.0),
            _ => *radial = (*radial + delta * 0.6).clamp(0.0, 1.0),
        },
        EffectParams::JpegGlitch {
            amount,
            corrupt,
            chroma_bleed,
        } => match slot {
            EffectModParam::Primary => *amount = (*amount + delta * 0.6).clamp(0.0, 1.0),
            EffectModParam::Secondary => *corrupt = (*corrupt + delta * 0.6).clamp(0.0, 1.0),
            _ => *chroma_bleed = (*chroma_bleed + delta * 0.6).clamp(0.0, 1.0),
        },
        EffectParams::Blur { radius, mix } => match slot {
            EffectModParam::Secondary => *mix = (*mix + delta * 0.6).clamp(0.0, 1.0),
            _ => *radius = (*radius + delta * 14.0).clamp(0.5, 32.0),
        },
        EffectParams::Sharpen { amount, radius } => match slot {
            EffectModParam::Scale => *radius = (*radius + delta * 4.0).clamp(0.5, 8.0),
            _ => *amount = (*amount + delta * 1.4).clamp(0.0, 3.0),
        },
        EffectParams::Tint { opacity, .. } => {
            *opacity = (*opacity + delta * 0.6).clamp(0.0, 1.0);
        }
        EffectParams::Lick {
            strength,
            length,
            angle,
        } => match slot {
            EffectModParam::Scale => *length = (*length + delta * 18.0).clamp(2.0, 40.0),
            EffectModParam::Angle => *angle = (*angle + delta * 90.0).rem_euclid(180.0),
            _ => *strength = (*strength + delta * 0.6).clamp(0.0, 1.0),
        },
        EffectParams::StressRelief {
            strength,
            scale,
            grain,
        } => match slot {
            EffectModParam::Scale => *scale = (*scale + delta * 8.0).clamp(1.0, 20.0),
            EffectModParam::Secondary => *grain = (*grain + delta * 0.6).clamp(0.0, 1.0),
            _ => *strength = (*strength + delta * 0.6).clamp(0.0, 1.0),
        },
        EffectParams::PixelDisintegrate {
            amount,
            distance,
            angle,
            speed,
            ..
        } => match slot {
            EffectModParam::Scale => *distance = (*distance + delta * 30.0).clamp(2.0, 80.0),
            EffectModParam::Angle => *angle = (*angle + delta * 90.0).rem_euclid(360.0),
            EffectModParam::Speed => *speed = (*speed + delta * 1.5).clamp(0.0, 4.0),
            _ => *amount = (*amount + delta * 0.6).clamp(0.0, 1.0),
        },
        EffectParams::CoronaPulse {
            intensity,
            radius,
            threshold,
            speed,
            ..
        } => match slot {
            EffectModParam::Secondary => *threshold = (*threshold + delta * 0.4).clamp(0.05, 0.95),
            EffectModParam::Scale => *radius = (*radius + delta * 28.0).clamp(4.0, 72.0),
            EffectModParam::Speed => *speed = (*speed + delta * 1.5).clamp(0.25, 4.0),
            _ => *intensity = (*intensity + delta * 1.2).clamp(0.0, 2.5),
        },
        EffectParams::ScanlineMelt {
            amount,
            wavelength,
            chroma_split,
            speed,
            ..
        } => match slot {
            EffectModParam::Scale => *wavelength = (*wavelength + delta * 20.0).clamp(4.0, 64.0),
            EffectModParam::Secondary => *chroma_split = (*chroma_split + delta * 6.0).clamp(0.0, 12.0),
            EffectModParam::Speed => *speed = (*speed + delta * 1.5).clamp(0.25, 4.0),
            _ => *amount = (*amount + delta * 0.6).clamp(0.0, 1.0),
        },
        EffectParams::EchoTrail {
            amount,
            distance,
            angle,
            speed,
            ..
        } => match slot {
            EffectModParam::Scale => *distance = (*distance + delta * 36.0).clamp(4.0, 96.0),
            EffectModParam::Angle => *angle = (*angle + delta * 90.0).rem_euclid(360.0),
            EffectModParam::Speed => *speed = (*speed + delta * 1.5).clamp(0.25, 4.0),
            _ => *amount = (*amount + delta * 0.6).clamp(0.0, 1.0),
        },
        EffectParams::AsciiOverlay {
            opacity,
            min_lum,
            speed,
            ..
        } => match slot {
            EffectModParam::Secondary => *min_lum = (*min_lum + delta * 0.4).clamp(0.0, 0.9),
            EffectModParam::Speed => *speed = (*speed + delta * 1.5).clamp(0.0, 4.0),
            _ => *opacity = (*opacity + delta * 0.6).clamp(0.0, 1.0),
        },
        EffectParams::InkBleed {
            strength,
            spread,
            boil,
            ..
        } => match slot {
            EffectModParam::Scale => *spread = (*spread + delta * 6.0).clamp(1.0, 12.0),
            EffectModParam::Secondary => *boil = (*boil + delta * 0.6).clamp(0.0, 1.0),
            _ => *strength = (*strength + delta * 0.6).clamp(0.0, 1.0),
        },
        EffectParams::Copyscan {
            contrast,
            toner_noise,
            flicker,
            ..
        } => match slot {
            EffectModParam::Secondary => *toner_noise = (*toner_noise + delta * 0.6).clamp(0.0, 1.0),
            EffectModParam::Speed => *flicker = (*flicker + delta * 0.6).clamp(0.0, 1.0),
            _ => *contrast = (*contrast + delta * 0.6).clamp(0.0, 1.0),
        },
        EffectParams::NtscVhs {
            chroma_bleed,
            tape_jitter,
            crt_curve,
            ..
        } => match slot {
            EffectModParam::Secondary => *tape_jitter = (*tape_jitter + delta * 0.6).clamp(0.0, 1.0),
            EffectModParam::Scale => *crt_curve = (*crt_curve + delta * 0.6).clamp(0.0, 1.0),
            _ => *chroma_bleed = (*chroma_bleed + delta * 0.6).clamp(0.0, 1.0),
        },
        EffectParams::BlobTrack {
            threshold, opacity, ..
        } => match slot {
            EffectModParam::Secondary => *opacity = (*opacity + delta * 0.6).clamp(0.0, 1.0),
            _ => *threshold = (*threshold + delta * 0.45).clamp(0.1, 0.95),
        },
        EffectParams::Displacement {
            strength,
            scale,
            angle,
            speed,
            refract_chroma,
            ..
        } => match slot {
            EffectModParam::Secondary => {
                *refract_chroma = (*refract_chroma + delta * 0.6).clamp(0.0, 1.0)
            }
            EffectModParam::Scale => *scale = (*scale + delta * 32.0).clamp(4.0, 96.0),
            EffectModParam::Angle => *angle = (*angle + delta * 90.0).rem_euclid(180.0),
            EffectModParam::Speed => *speed = (*speed + delta * 1.5).clamp(0.0, 4.0),
            EffectModParam::Primary | EffectModParam::Mix => {
                *strength = (*strength + delta * 0.6).clamp(0.0, 1.0)
            }
        },
        EffectParams::Thermal {
            shift,
            contrast,
            contours,
            ..
        } => match slot {
            EffectModParam::Secondary => *contrast = (*contrast + delta * 0.9).clamp(0.4, 2.5),
            EffectModParam::Scale => *contours = (*contours + delta * 0.6).clamp(0.0, 1.0),
            _ => *shift = (*shift + delta * 0.85).clamp(-1.0, 1.0),
        },
        EffectParams::LowPoly {
            cell_size,
            wireframe,
            jitter,
            ..
        } => match slot {
            EffectModParam::Secondary => *wireframe = (*wireframe + delta * 0.6).clamp(0.0, 1.0),
            EffectModParam::Primary => *jitter = (*jitter + delta * 0.6).clamp(0.0, 1.0),
            _ => *cell_size = (*cell_size + delta * 24.0).clamp(8.0, 80.0),
        },
        EffectParams::PixelSort {
            low_threshold,
            high_threshold,
            mix,
            drift_speed,
            ..
        } => match slot {
            EffectModParam::Secondary => {
                *high_threshold = (*high_threshold + delta * 0.45).clamp(0.05, 1.0)
            }
            EffectModParam::Speed => *drift_speed = (*drift_speed + delta * 1.5).clamp(0.0, 4.0),
            EffectModParam::Scale => *mix = (*mix + delta * 0.6).clamp(0.0, 1.0),
            _ => *low_threshold = (*low_threshold + delta * 0.45).clamp(0.0, 0.95),
        },
        EffectParams::SlitScan {
            time_depth,
            frequency,
            speed,
            mix,
            ..
        } => match slot {
            EffectModParam::Scale => *frequency = (*frequency + delta * 3.0).clamp(0.5, 8.0),
            EffectModParam::Speed => *speed = (*speed + delta * 1.5).clamp(0.0, 4.0),
            EffectModParam::Secondary => *mix = (*mix + delta * 0.6).clamp(0.0, 1.0),
            _ => *time_depth = (*time_depth + delta * 0.6).clamp(0.0, 1.0),
        },
        EffectParams::Datamosh {
            amount,
            decay,
            chroma_smear,
            ..
        } => match slot {
            EffectModParam::Secondary => *decay = (*decay + delta * 0.5).clamp(0.0, 0.98),
            EffectModParam::Scale => *chroma_smear = (*chroma_smear + delta * 0.6).clamp(0.0, 1.0),
            _ => *amount = (*amount + delta * 0.6).clamp(0.0, 1.0),
        },
        EffectParams::FeedbackLoop {
            decay,
            zoom,
            rotation,
            hue_drift,
            ..
        } => match slot {
            EffectModParam::Secondary => *hue_drift = (*hue_drift + delta * 0.8).clamp(-1.0, 1.0),
            EffectModParam::Scale => *zoom = (*zoom + delta * 0.08).clamp(-0.12, 0.12),
            EffectModParam::Angle => *rotation = (*rotation + delta * 12.0).clamp(-15.0, 15.0),
            _ => *decay = (*decay + delta * 0.5).clamp(0.0, 0.96),
        },
        EffectParams::Letterpress {
            impression,
            meniscus,
            paper_tooth,
            light_angle,
            ..
        } => match slot {
            EffectModParam::Secondary => *meniscus = (*meniscus + delta * 0.6).clamp(0.0, 1.0),
            EffectModParam::Scale => *paper_tooth = (*paper_tooth + delta * 0.6).clamp(0.0, 1.0),
            EffectModParam::Angle => *light_angle = (*light_angle + delta * 180.0).rem_euclid(360.0),
            _ => *impression = (*impression + delta * 0.6).clamp(0.0, 1.0),
        },
        EffectParams::PigmentPool {
            edge_gather,
            bloom_amount,
            scale,
            ..
        } => match slot {
            EffectModParam::Secondary => {
                *bloom_amount = (*bloom_amount + delta * 0.6).clamp(0.0, 1.0)
            }
            EffectModParam::Scale => *scale = (*scale + delta * 1.2).clamp(0.3, 3.0),
            _ => *edge_gather = (*edge_gather + delta * 0.6).clamp(0.0, 1.0),
        },
        EffectParams::GraphiteDryBrush {
            tooth_scale,
            pressure,
            angle,
            bristle_skip,
            ..
        } => match slot {
            EffectModParam::Secondary => {
                *bristle_skip = (*bristle_skip + delta * 0.6).clamp(0.0, 1.0)
            }
            EffectModParam::Scale => *tooth_scale = (*tooth_scale + delta * 1.2).clamp(0.3, 3.0),
            EffectModParam::Angle => *angle = (*angle + delta * 90.0).rem_euclid(180.0),
            _ => *pressure = (*pressure + delta * 0.6).clamp(0.1, 1.0),
        },
        EffectParams::PaperFoldEdge {
            crease_depth,
            deckle_edge,
            fiber_spread,
            light_angle,
            ..
        } => match slot {
            EffectModParam::Secondary => {
                *deckle_edge = (*deckle_edge + delta * 0.6).clamp(0.0, 1.0)
            }
            EffectModParam::Scale => *fiber_spread = (*fiber_spread + delta * 0.6).clamp(0.0, 1.0),
            EffectModParam::Angle => *light_angle = (*light_angle + delta * 180.0).rem_euclid(360.0),
            _ => *crease_depth = (*crease_depth + delta * 0.6).clamp(0.0, 1.0),
        },
        EffectParams::ScuffScratches {
            density,
            depth,
            angle,
            burr_sheen,
            ..
        } => match slot {
            EffectModParam::Secondary => *depth = (*depth + delta * 0.6).clamp(0.0, 1.0),
            EffectModParam::Scale => *burr_sheen = (*burr_sheen + delta * 0.6).clamp(0.0, 1.0),
            EffectModParam::Angle => *angle = (*angle + delta * 90.0).rem_euclid(180.0),
            _ => *density = (*density + delta * 0.6).clamp(0.0, 1.0),
        },
        EffectParams::PrintWear {
            amount,
            scale,
            warmth,
            ..
        } => match slot {
            EffectModParam::Secondary => *warmth = (*warmth + delta * 0.6).clamp(0.0, 1.0),
            EffectModParam::Scale => *scale = (*scale + delta * 1.2).clamp(0.3, 3.0),
            _ => *amount = (*amount + delta * 0.75).clamp(0.0, 1.0),
        },
        EffectParams::Lenticular {
            pitch,
            refraction,
            angle,
            sheen,
            ..
        } => match slot {
            EffectModParam::Secondary => *sheen = (*sheen + delta * 0.6).clamp(0.0, 1.0),
            EffectModParam::Scale => *pitch = (*pitch + delta * 24.0).clamp(6.0, 64.0),
            EffectModParam::Angle => *angle = (*angle + delta * 90.0).rem_euclid(180.0),
            _ => *refraction = (*refraction + delta * 0.6).clamp(0.0, 1.0),
        },
        EffectParams::Diffraction {
            pitch,
            intensity,
            angle,
            phase,
            speed,
            ..
        } => match slot {
            EffectModParam::Secondary => *phase = (*phase + delta * 0.8).rem_euclid(1.0),
            EffectModParam::Scale => *pitch = (*pitch + delta * 1.2).clamp(0.3, 3.0),
            EffectModParam::Angle => *angle = (*angle + delta * 90.0).rem_euclid(180.0),
            EffectModParam::Speed => *speed = (*speed + delta * 1.5).clamp(0.0, 4.0),
            _ => *intensity = (*intensity + delta * 0.6).clamp(0.0, 1.0),
        },
        EffectParams::CalciteSplit {
            separation,
            angle,
            balance,
            dispersion,
        } => match slot {
            EffectModParam::Secondary => *dispersion = (*dispersion + delta * 0.6).clamp(0.0, 1.0),
            EffectModParam::Scale => *balance = (*balance + delta * 0.6).clamp(0.0, 1.0),
            EffectModParam::Angle => *angle = (*angle + delta * 180.0).rem_euclid(360.0),
            _ => *separation = (*separation + delta * 22.0).clamp(0.0, 48.0),
        },
        EffectParams::FilmStock {
            halation,
            grain,
            gate_weave,
            split_balance,
            ..
        } => match slot {
            EffectModParam::Secondary => *grain = (*grain + delta * 0.6).clamp(0.0, 1.0),
            EffectModParam::Scale => *split_balance = (*split_balance + delta * 0.6).clamp(0.0, 1.0),
            EffectModParam::Speed => *gate_weave = (*gate_weave + delta * 0.6).clamp(0.0, 1.0),
            _ => *halation = (*halation + delta * 0.6).clamp(0.0, 1.0),
        },
        EffectParams::AnamorphicLens {
            flare_intensity,
            pro_mist,
            tilt_shift,
            focus_y,
            iris_open,
            ..
        } => match slot {
            EffectModParam::Secondary => *pro_mist = (*pro_mist + delta * 0.6).clamp(0.0, 1.0),
            EffectModParam::Scale => *tilt_shift = (*tilt_shift + delta * 0.6).clamp(0.0, 1.0),
            EffectModParam::Angle => *focus_y = (*focus_y + delta * 0.5).clamp(0.0, 1.0),
            EffectModParam::Speed => *iris_open = (*iris_open + delta * 0.7).clamp(0.0, 1.0),
            _ => *flare_intensity = (*flare_intensity + delta * 0.85).clamp(0.0, 1.5),
        },
        EffectParams::NoirAtmosphere {
            intensity,
            scale,
            angle,
            warmth,
            speed,
            ..
        } => match slot {
            EffectModParam::Secondary => *warmth = (*warmth + delta * 0.6).clamp(0.0, 1.0),
            EffectModParam::Scale => *scale = (*scale + delta * 1.2).clamp(0.3, 3.0),
            EffectModParam::Angle => *angle = (*angle + delta * 90.0).rem_euclid(180.0),
            EffectModParam::Speed => *speed = (*speed + delta * 1.5).clamp(0.0, 4.0),
            _ => *intensity = (*intensity + delta * 0.6).clamp(0.0, 1.0),
        },
        EffectParams::HeatFracture {
            amount,
            scale,
            speed,
            ..
        } => match slot {
            EffectModParam::Scale => *scale = (*scale + delta * 1.2).clamp(0.3, 3.0),
            EffectModParam::Speed => *speed = (*speed + delta * 1.5).clamp(0.0, 4.0),
            _ => *amount = (*amount + delta * 0.6).clamp(0.0, 1.0),
        },
        EffectParams::DisplayOptics {
            pitch,
            intensity,
            angle,
            ..
        } => match slot {
            EffectModParam::Scale => *pitch = (*pitch + delta * 14.0).clamp(4.0, 32.0),
            EffectModParam::Angle => *angle = (*angle + delta * 90.0).rem_euclid(180.0),
            _ => *intensity = (*intensity + delta * 0.6).clamp(0.0, 1.0),
        },
        EffectParams::WaterCaustics {
            intensity,
            scale,
            chromatic,
            speed,
            ..
        } => match slot {
            EffectModParam::Secondary => *chromatic = (*chromatic + delta * 0.6).clamp(0.0, 1.0),
            EffectModParam::Scale => *scale = (*scale + delta * 1.2).clamp(0.3, 3.0),
            EffectModParam::Speed => *speed = (*speed + delta * 1.5).clamp(0.0, 4.0),
            _ => *intensity = (*intensity + delta * 0.6).clamp(0.0, 1.0),
        },
        EffectParams::LiquidChrome {
            amount,
            scale,
            specular,
            speed,
            ..
        } => match slot {
            EffectModParam::Secondary => *specular = (*specular + delta * 0.8).clamp(0.0, 1.5),
            EffectModParam::Scale => *scale = (*scale + delta * 1.2).clamp(0.3, 3.0),
            EffectModParam::Speed => *speed = (*speed + delta * 1.5).clamp(0.0, 4.0),
            _ => *amount = (*amount + delta * 0.6).clamp(0.0, 1.0),
        },
        EffectParams::TopographicIsolines {
            levels,
            line_width,
            elevation_warp,
            speed,
            mix,
            ..
        } => match slot {
            EffectModParam::Secondary => {
                *elevation_warp = (*elevation_warp + delta * 0.6).clamp(0.0, 1.0)
            }
            EffectModParam::Scale => {
                *levels = ((*levels as f32) + delta * 12.0).round().clamp(4.0, 32.0) as u32
            }
            EffectModParam::Speed => *speed = (*speed + delta * 1.5).clamp(0.0, 4.0),
            EffectModParam::Mix => *mix = (*mix + delta * 0.6).clamp(0.0, 1.0),
            _ => *line_width = (*line_width + delta * 1.2).clamp(0.4, 3.5),
        },
        EffectParams::DomainWarpedSmoke {
            density,
            scale,
            turbulence,
            speed,
            ..
        } => match slot {
            EffectModParam::Secondary => *turbulence = (*turbulence + delta * 0.6).clamp(0.0, 1.0),
            EffectModParam::Scale => *scale = (*scale + delta * 1.2).clamp(0.3, 3.0),
            EffectModParam::Speed => *speed = (*speed + delta * 1.5).clamp(0.0, 4.0),
            _ => *density = (*density + delta * 0.6).clamp(0.0, 1.0),
        },
        EffectParams::CrumpledPaper {
            depth,
            scale,
            light_angle,
            sheen,
            ..
        } => match slot {
            EffectModParam::Secondary => *sheen = (*sheen + delta * 0.6).clamp(0.0, 1.0),
            EffectModParam::Scale => *scale = (*scale + delta * 1.2).clamp(0.3, 3.0),
            EffectModParam::Angle => *light_angle = (*light_angle + delta * 180.0).rem_euclid(360.0),
            _ => *depth = (*depth + delta * 0.6).clamp(0.0, 1.0),
        },
        EffectParams::DitheredPosterize {
            levels,
            dither_strength,
            contour_bias,
            mix,
        } => match slot {
            EffectModParam::Secondary => {
                *contour_bias = (*contour_bias + delta * 0.6).clamp(0.0, 1.0)
            }
            EffectModParam::Scale => {
                *levels = ((*levels as f32) + delta * 6.0).round().clamp(2.0, 16.0) as u32
            }
            EffectModParam::Mix => *mix = (*mix + delta * 0.6).clamp(0.0, 1.0),
            _ => *dither_strength = (*dither_strength + delta * 0.6).clamp(0.0, 1.0),
        },
        EffectParams::ScanProcessor {
            lines,
            elevation,
            tilt_x,
            beam_glow,
            ..
        } => match slot {
            EffectModParam::Secondary => *beam_glow = (*beam_glow + delta * 1.0).clamp(0.0, 2.0),
            EffectModParam::Scale => {
                *lines = ((*lines as f32) + delta * 64.0).round().clamp(24.0, 240.0) as u32
            }
            EffectModParam::Angle => *tilt_x = (*tilt_x + delta * 30.0).clamp(-45.0, 45.0),
            _ => *elevation = (*elevation + delta * 1.0).clamp(0.0, 2.0),
        },
        EffectParams::CrtMonitor {
            tilt_x,
            phosphor,
            colour_fringe,
            scanline_count,
            roll_speed,
            ..
        } => match slot {
            EffectModParam::Secondary => {
                *colour_fringe = (*colour_fringe + delta * 0.6).clamp(0.0, 1.0)
            }
            EffectModParam::Scale => {
                *scanline_count =
                    ((*scanline_count as f32) + delta * 140.0).round().clamp(110.0, 540.0) as u32
            }
            EffectModParam::Angle => *tilt_x = (*tilt_x + delta * 20.0).clamp(-25.0, 25.0),
            EffectModParam::Speed => *roll_speed = (*roll_speed + delta * 2.0).clamp(-4.0, 4.0),
            _ => *phosphor = (*phosphor + delta * 0.6).clamp(0.0, 1.0),
        },
        EffectParams::AnalogStudioChain {
            tube_light,
            tape_copies,
            carrier_comets,
            tube_lines,
            lens_aperture,
            ..
        } => match slot {
            EffectModParam::Secondary => {
                *carrier_comets = (*carrier_comets + delta * 0.6).clamp(0.0, 1.0)
            }
            EffectModParam::Scale => {
                *tube_lines =
                    ((*tube_lines as f32) + delta * 100.0).round().clamp(80.0, 360.0) as u32
            }
            EffectModParam::Angle => {
                *lens_aperture = (*lens_aperture + delta * 0.6).clamp(0.0, 1.0)
            }
            EffectModParam::Speed => {
                *tape_copies = ((*tape_copies as f32) + delta * 4.0).round().clamp(0.0, 8.0) as u32
            }
            _ => *tube_light = (*tube_light + delta * 1.2).clamp(0.2, 3.0),
        },
        EffectParams::SignalFaults {
            amount,
            scale,
            angle,
            speed,
            ..
        } => match slot {
            EffectModParam::Secondary | EffectModParam::Scale => {
                *scale = (*scale + delta * 1.5).clamp(0.1, 4.0)
            }
            EffectModParam::Angle => *angle = (*angle + delta * 120.0).clamp(-180.0, 180.0),
            EffectModParam::Speed => *speed = (*speed + delta * 1.5).clamp(0.0, 4.0),
            _ => *amount = (*amount + delta * 0.6).clamp(0.0, 1.0),
        },
        EffectParams::EngineLayer { mask_threshold, .. } => {
            *mask_threshold = (*mask_threshold + delta * 0.5).clamp(0.0, 1.0);
        }
        EffectParams::DarkroomPrint {
            exposure,
            contrast,
            chemistry,
            paper_tooth,
            warmth,
            ..
        } => match slot {
            EffectModParam::Secondary => *contrast = (*contrast + delta * 0.6).clamp(-0.5, 1.0),
            EffectModParam::Scale => *chemistry = (*chemistry + delta * 0.6).clamp(0.0, 1.0),
            EffectModParam::Angle => *warmth = (*warmth + delta * 1.0).clamp(-1.0, 1.0),
            EffectModParam::Speed => *paper_tooth = (*paper_tooth + delta * 0.6).clamp(0.0, 1.0),
            _ => *exposure = (*exposure + delta * 0.8).clamp(-1.0, 1.0),
        },
        EffectParams::Vignette {
            amount,
            midpoint,
            roundness,
            feather,
            ..
        } => match slot {
            EffectModParam::Secondary => *midpoint = (*midpoint + delta * 0.5).clamp(0.1, 0.95),
            EffectModParam::Scale => *feather = (*feather + delta * 0.5).clamp(0.05, 1.0),
            EffectModParam::Angle => *roundness = (*roundness + delta * 0.6).clamp(0.0, 1.0),
            _ => *amount = (*amount + delta * 0.6).clamp(0.0, 1.0),
        },
        EffectParams::LensDistortion {
            strength,
            fisheye,
            zoom,
            chromatic,
        } => match slot {
            EffectModParam::Secondary => *fisheye = (*fisheye + delta * 0.6).clamp(0.0, 1.0),
            EffectModParam::Scale => *zoom = (*zoom + delta * 0.6).clamp(0.5, 2.0),
            EffectModParam::Speed => *chromatic = (*chromatic + delta * 0.6).clamp(0.0, 1.0),
            _ => *strength = (*strength + delta * 0.9).clamp(-1.0, 1.0),
        },
        EffectParams::MotionBlur {
            amount,
            angle,
            center_x,
            center_y,
            ..
        } => match slot {
            EffectModParam::Secondary => *center_x = (*center_x + delta * 0.4).clamp(0.0, 1.0),
            EffectModParam::Scale => *center_y = (*center_y + delta * 0.4).clamp(0.0, 1.0),
            EffectModParam::Angle => *angle = (*angle + delta * 180.0).rem_euclid(360.0),
            _ => *amount = (*amount + delta * 0.6).clamp(0.0, 1.0),
        },
        EffectParams::SelectiveColor {
            tolerance,
            softness,
            desaturate_bg,
            boost_target,
            ..
        } => match slot {
            EffectModParam::Secondary => {
                *desaturate_bg = (*desaturate_bg + delta * 0.6).clamp(0.0, 1.0);
            }
            EffectModParam::Scale => *softness = (*softness + delta * 0.3).clamp(0.02, 0.6),
            EffectModParam::Speed => *boost_target = (*boost_target + delta * 0.7).clamp(-0.5, 1.0),
            _ => *tolerance = (*tolerance + delta * 0.4).clamp(0.03, 0.8),
        },
        EffectParams::OilSlick {
            thickness,
            swirl,
            scale,
            iridescence,
            speed,
            ..
        } => match slot {
            EffectModParam::Secondary => *swirl = (*swirl + delta * 0.6).clamp(0.0, 1.0),
            EffectModParam::Scale => *scale = (*scale + delta * 1.2).clamp(0.3, 3.0),
            EffectModParam::Angle => *thickness = (*thickness + delta * 1.2).clamp(0.2, 3.0),
            EffectModParam::Speed => *speed = (*speed + delta * 1.5).clamp(0.0, 4.0),
            _ => *iridescence = (*iridescence + delta * 0.6).clamp(0.0, 1.0),
        },
        EffectParams::Lichtenberg {
            branching,
            thickness,
            growth,
            glow,
            speed,
            ..
        } => match slot {
            EffectModParam::Secondary => *glow = (*glow + delta * 0.8).clamp(0.0, 1.5),
            EffectModParam::Scale => *branching = (*branching + delta * 0.6).clamp(0.1, 1.0),
            EffectModParam::Angle => *thickness = (*thickness + delta * 2.5).clamp(0.5, 6.0),
            EffectModParam::Speed => *speed = (*speed + delta * 1.5).clamp(0.0, 4.0),
            _ => *growth = (*growth + delta * 0.6).clamp(0.05, 1.0),
        },
    }
}
