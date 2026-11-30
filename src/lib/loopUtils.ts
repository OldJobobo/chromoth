import type { EffectParams, Keyframe, LoopMode, PipelineConfig } from "../types";

/**
 * Clamp all keyframes into `[0, endFrame]`, sort ascending by frame, and ensure
 * at most one keyframe exists per frame (later entries win on collision).
 */
export function clampAndDedupeKeyframes(
  keyframes: Keyframe[],
  endFrame: number
): { keyframes: Keyframe[]; changed: boolean } {
  let changed = false;
  const maxFrame = Math.max(0, endFrame);
  const byFrame = new Map<number, Keyframe>();
  const sorted = [...keyframes].sort((a, b) => a.frame - b.frame);
  for (const kf of sorted) {
    const clamped = Math.max(0, Math.min(maxFrame, Math.round(kf.frame)));
    if (clamped !== kf.frame) {
      changed = true;
    }
    if (byFrame.has(clamped)) {
      changed = true;
    }
    byFrame.set(clamped, clamped === kf.frame ? { ...kf } : { ...kf, frame: clamped });
  }
  const result = Array.from(byFrame.values()).sort((a, b) => a.frame - b.frame);
  return { keyframes: result, changed };
}

export function effectiveLoopBlend(
  span: number,
  requestedBlend: number,
  isVideo: boolean
): number {
  if (span < 4 || requestedBlend <= 0) return 0;
  const maxBlend = isVideo ? Math.max(2, Math.floor(span / 3)) : Math.max(2, Math.floor(span / 2));
  return Math.max(2, Math.min(maxBlend, Math.round(requestedBlend)));
}

export function effectiveLoopFrameCount(
  startFrame: number,
  endFrame: number,
  loopMode: LoopMode | undefined,
  loopBlendFrames: number | undefined,
  isVideo: boolean
): number {
  const span = Math.max(1, endFrame - startFrame + 1);
  if (loopMode === "ping_pong") {
    return span <= 2 ? span : Math.min(1200, span * 2 - 2);
  }
  if (loopMode === "seamless_crossfade" && isVideo) {
    const blend = effectiveLoopBlend(span, loopBlendFrames ?? 16, true);
    return Math.max(1, span - blend);
  }
  return span;
}

function snapNonZeroInt(v: number, maxVal: number): { value: number; changed: boolean } {
  if (v <= 1e-4) return { value: v, changed: false };
  const snapped = Math.max(1, Math.min(maxVal, Math.round(v)));
  return { value: snapped, changed: Math.abs(v - snapped) > 1e-4 };
}

function snapStepDivisor(step: number, totalFrames: number): { value: number; changed: boolean } {
  if (step <= 1 || totalFrames <= 0 || totalFrames % step === 0) {
    return { value: step, changed: false };
  }
  const next = totalFrames % 2 === 0 && step >= 2 ? 2 : 1;
  return { value: next, changed: next !== step };
}

/**
 * Quantizes LFOs to LOOP sync (integer cycles), animated FX/generator/temporal speeds
 * to integer cycle multipliers, step divisors to divide totalFrames evenly, and closes
 * every keyframe track so the end keyframe returns smoothly to its starting value.
 */
export function snapConfigToSeamlessLoop(prev: PipelineConfig): {
  config: PipelineConfig;
  changes: number;
} {
  let changes = 0;
  const total = Math.max(2, prev.timeline.totalFrames);
  const endFrame = total - 1;

  // 1. LFO Modulators -> loop_cycles + integer rate >= 1
  const nextMods = prev.timeline.modulators?.map((m) => {
    if (m.source.kind !== "lfo") return m;
    let nextSync = m.source.sync;
    let nextRate = m.source.rate;
    if (nextSync !== "loop_cycles") {
      nextSync = "loop_cycles";
      changes += 1;
    }
    const snappedRate = Math.max(1, Math.min(16, Math.round(nextRate)));
    if (Math.abs(nextRate - snappedRate) > 1e-4) {
      nextRate = snappedRate;
      changes += 1;
    }
    return {
      ...m,
      source: { ...m.source, sync: nextSync, rate: nextRate },
    };
  });

  // 2. Animated FX speeds & step divisors
  const nextEffects = prev.effectStack.map((layer) => {
    const p: EffectParams = { ...layer.params };
    switch (p.kind) {
      case "pixel_disintegrate":
      case "scanline_melt": {
        const s = snapNonZeroInt(p.speed, 4);
        if (s.changed) {
          p.speed = s.value;
          changes += 1;
        }
        const st = snapStepDivisor(p.stepFrames, total);
        if (st.changed) {
          p.stepFrames = st.value;
          changes += 1;
        }
        break;
      }
      case "corona_pulse":
      case "echo_trail":
      case "ascii_overlay":
      case "displacement":
      case "slit_scan":
      case "diffraction":
      case "noir_atmosphere":
      case "heat_fracture": {
        const s = snapNonZeroInt(p.speed, 4);
        if (s.changed) {
          p.speed = s.value;
          changes += 1;
        }
        break;
      }
      case "pixel_sort": {
        const s = snapNonZeroInt(p.driftSpeed, 4);
        if (s.changed) {
          p.driftSpeed = s.value;
          changes += 1;
        }
        break;
      }
      case "ink_bleed":
      case "copyscan":
      case "ntsc_vhs": {
        const st = snapStepDivisor(p.stepFrames ?? 1, total);
        if (st.changed) {
          p.stepFrames = st.value;
          changes += 1;
        }
        break;
      }
    }
    return { ...layer, params: p };
  });

  // 3. Riso step divisor, Generator speed, Temporal speed
  let nextRiso = prev.riso;
  if (prev.mode === "risograph") {
    const st = snapStepDivisor(prev.riso.stepFrames ?? 2, total);
    if (st.changed) {
      nextRiso = { ...prev.riso, stepFrames: st.value };
      changes += 1;
    }
  }

  let nextGenerator = prev.generator;
  if (prev.generator?.enabled) {
    const s = snapNonZeroInt(prev.generator.speed, 4);
    if (s.changed) {
      nextGenerator = { ...prev.generator, speed: s.value };
      changes += 1;
    }
  }

  let nextTemporal = prev.temporal;
  if (prev.temporal.enabled) {
    const s = snapNonZeroInt(prev.temporal.speed, 4);
    if (s.changed) {
      nextTemporal = { ...prev.temporal, speed: s.value };
      changes += 1;
    }
  }

  let nextCamera = prev.camera;
  if (prev.camera?.enabled) {
    let camChanged = false;
    let nextSpeed = prev.camera.speed;
    let nextSeamless = prev.camera.seamlessLoop;
    const s = snapNonZeroInt(prev.camera.speed, 4);
    if (s.changed) {
      nextSpeed = s.value;
      camChanged = true;
      changes += 1;
    }
    if (!nextSeamless) {
      nextSeamless = true;
      camChanged = true;
      changes += 1;
    }
    if (camChanged) {
      nextCamera = { ...prev.camera, speed: nextSpeed, seamlessLoop: nextSeamless };
    }
  }

  // 4. Close every keyframe track so endFrame returns cleanly to start value (and dedupe per frame)
  const nextTracks = prev.timeline.tracks.map((track) => {
    const clamped = clampAndDedupeKeyframes(track.keyframes, endFrame);
    if (clamped.changed) {
      changes += 1;
    }
    const kfs = clamped.keyframes;
    if (kfs.length < 2) {
      return clamped.changed ? { ...track, keyframes: kfs } : track;
    }
    const firstVal = kfs[0].value;
    const last = kfs[kfs.length - 1];
    if (Math.abs(last.value - firstVal) > 1e-4) {
      if (last.frame === endFrame) {
        const prevFrame = kfs[kfs.length - 2].frame;
        const returnSpan = Math.min(
          Math.max(3, Math.floor(total / 6)),
          Math.max(0, endFrame - (prevFrame + 1))
        );
        if (returnSpan >= 1 && endFrame > prevFrame + 1) {
          kfs[kfs.length - 1] = {
            ...last,
            frame: endFrame - returnSpan,
            easing: "ease_in_out",
          };
          kfs.push({ frame: endFrame, value: firstVal, easing: "ease_in_out" });
        } else {
          kfs[kfs.length - 1] = { ...last, value: firstVal };
        }
      } else {
        kfs.push({ frame: endFrame, value: firstVal, easing: "ease_in_out" });
      }
      changes += 1;
    }
    const deduped = clampAndDedupeKeyframes(kfs, endFrame).keyframes;
    return { ...track, keyframes: deduped };
  });

  return {
    config: {
      ...prev,
      riso: nextRiso,
      generator: nextGenerator,
      temporal: nextTemporal,
      ...(nextCamera !== undefined ? { camera: nextCamera } : {}),
      effectStack: nextEffects,
      timeline: {
        ...prev.timeline,
        tracks: nextTracks,
        ...(nextMods !== undefined ? { modulators: nextMods } : {}),
      },
    },
    changes,
  };
}
