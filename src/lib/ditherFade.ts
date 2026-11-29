import type { AnimatableParam, DitherFadeState, Keyframe, KeyframeTrack, PipelineConfig } from "../types";
import { clampAndDedupeKeyframes } from "./loopUtils";

export const DITHER_DARK_BRIGHTNESS = -0.78;

const STANDARD_FADE_DISTANCES = [12, 6, 18, 24, 36];

export interface LegacyDitherMatch {
  hasIn: boolean;
  hasOut: boolean;
  brightnessDropFrames: number[];
  scaleDropFrames: number[];
  inferredFadeFrames: number | null;
  hasScaleMatch: boolean;
}

/**
 * Strictly identify legacy Dither In/Out generated pairs (projects saved before
 * `timeline.ditherFade` ownership metadata existed).
 *
 * Both `detectDitherFadeFlags` and `stripDitherFadesFromConfig` share this exact
 * matcher so a legacy fade is detected active if and only if toggling it off
 * cleanly removes those exact pairs without touching authored keys.
 */
export function findLegacyDitherPairs(config: PipelineConfig): LegacyDitherMatch {
  const empty: LegacyDitherMatch = {
    hasIn: false,
    hasOut: false,
    brightnessDropFrames: [],
    scaleDropFrames: [],
    inferredFadeFrames: null,
    hasScaleMatch: false,
  };
  const tl = config.timeline;
  const start = Math.max(0, tl.trimStart);
  const end = Math.max(start, tl.trimEnd);
  const span = end - start;
  if (span < 1) return empty;

  const bTrack = tl.tracks.find((t) => t.param === "brightness");
  if (!bTrack || bTrack.keyframes.length < 2) return empty;
  const bInRange = [...bTrack.keyframes]
    .filter((k) => k.frame >= start && k.frame <= end)
    .sort((a, b) => a.frame - b.frame);
  if (bInRange.length < 2) return empty;

  const sTrack = tl.tracks.find((t) => t.param === "scale");
  const sInRange = [...(sTrack?.keyframes ?? [])]
    .filter((k) => k.frame >= start && k.frame <= end)
    .sort((a, b) => a.frame - b.frame);

  const baseVal = config.preAdjust.brightness;
  const baseScale = config.algorithm.scale;
  const expectedCoarse = Math.min(12, baseScale + 4);
  const f32Eq = (a: number, b: number) => Math.fround(a) === Math.fround(b);
  const flatDarkBase = f32Eq(baseVal, DITHER_DARK_BRIGHTNESS);

  // Match exact f32-rounded generated values (-0.78 dark edge, base brightness, coarse/base scale)
  // so Rust f32 JSON round-trips match bit-for-bit while authored values like -0.77995 or 0.101 never match.
  const isBEdge = (k: Keyframe) =>
    k.easing === "ease_in_out" && f32Eq(k.value, DITHER_DARK_BRIGHTNESS);
  const isBHold = (k: Keyframe) =>
    k.easing === "ease_in_out" && f32Eq(k.value, baseVal);
  const isSEdge = (k: Keyframe) =>
    k.easing === "ease_in_out" && f32Eq(k.value, expectedCoarse);
  const isSHold = (k: Keyframe) =>
    k.easing === "ease_in_out" && f32Eq(k.value, baseScale);

  const halfSpan = Math.max(1, Math.floor(span / 2));
  const validSingleDistances = new Set<number>([
    ...STANDARD_FADE_DISTANCES.map((d) => Math.max(1, Math.min(d, span))),
    span,
  ]);
  const validDoubleDistances = new Set<number>([
    ...STANDARD_FADE_DISTANCES.map((d) => Math.max(1, Math.min(d, halfSpan))),
    halfSpan,
  ]);
  const preferredDistanceOrder = [
    ...STANDARD_FADE_DISTANCES,
    span,
    halfSpan,
  ];
  const distanceRank = (dist: number): number => {
    const idx = preferredDistanceOrder.indexOf(dist);
    return idx >= 0 ? idx : preferredDistanceOrder.length + dist;
  };

  const scaleHoldsByFrame = new Map<number, Keyframe>();
  for (const sk of sInRange) {
    if (isSHold(sk)) scaleHoldsByFrame.set(sk.frame, sk);
  }

  const pickSingleHold = (
    candidates: Keyframe[],
    edgeFrame: number,
    scaleEdgePresent: boolean
  ): { hold: Keyframe; scaleHold: Keyframe | null } | null => {
    const filtered = candidates.filter((k) => {
      const dist = Math.abs(k.frame - edgeFrame);
      if (!validSingleDistances.has(dist)) return false;
      if (flatDarkBase && !(scaleEdgePresent && scaleHoldsByFrame.has(k.frame))) return false;
      return true;
    });
    if (filtered.length === 0) return null;
    const joint = scaleEdgePresent
      ? filtered.filter((bh) => scaleHoldsByFrame.has(bh.frame))
      : [];
    const pool = joint.length > 0 ? joint : filtered;
    const ranked = [...pool].sort(
      (a, b) =>
        distanceRank(Math.abs(a.frame - edgeFrame)) -
        distanceRank(Math.abs(b.frame - edgeFrame))
    );
    const chosen = ranked[0];
    return {
      hold: chosen,
      scaleHold: scaleEdgePresent ? scaleHoldsByFrame.get(chosen.frame) ?? null : null,
    };
  };

  let hasIn = false;
  let hasOut = false;
  let hasScaleMatch = false;
  let inferredFadeFrames: number | null = null;
  const bDrop = new Set<number>();
  const sDrop = new Set<number>();

  const bFirst = bInRange[0];
  const bLast = bInRange[bInRange.length - 1];
  const inEdgeValid = bFirst.frame === start && isBEdge(bFirst);
  const outEdgeValid = span >= 2 && bLast.frame === end && isBEdge(bLast);
  const sFirst = inEdgeValid
    ? sInRange.find((k) => k.frame === bFirst.frame && isSEdge(k)) ?? null
    : null;
  const sLast = outEdgeValid
    ? sInRange.find((k) => k.frame === bLast.frame && isSEdge(k)) ?? null
    : null;

  // Never treat an opposing dark edge key as a hold key, except for a genuine full-length
  // fade at flat dark base (-0.78) corroborated by a Scale edge -> hold pair.
  const allowLastAsFullInHold =
    flatDarkBase && Boolean(sFirst) && scaleHoldsByFrame.has(bLast.frame) && !sLast;
  const allowFirstAsFullOutHold =
    flatDarkBase && Boolean(sLast) && scaleHoldsByFrame.has(bFirst.frame) && !sFirst;

  const inCandidates = inEdgeValid
    ? bInRange.filter(
        (k) =>
          k.frame > bFirst.frame &&
          !(outEdgeValid && k.frame === bLast.frame && !allowLastAsFullInHold) &&
          isBHold(k)
      )
    : [];
  const outCandidates = outEdgeValid
    ? [...bInRange]
        .reverse()
        .filter(
          (k) =>
            k.frame < bLast.frame &&
            !(inEdgeValid && k.frame === bFirst.frame && !allowFirstAsFullOutHold) &&
            isBHold(k)
        )
    : [];

  // Check whether Scale corroborates a single-sided fade on either end so a brightness-only
  // symmetric coincidence can never override a Scale-corroborated single fade (e.g. 36f In + authored f12 & f48).
  const hasScaleCorroboratedIn =
    Boolean(sFirst) &&
    inCandidates.some(
      (k) => validSingleDistances.has(k.frame - bFirst.frame) && scaleHoldsByFrame.has(k.frame)
    );
  const hasScaleCorroboratedOut =
    Boolean(sLast) &&
    outCandidates.some(
      (k) => validSingleDistances.has(bLast.frame - k.frame) && scaleHoldsByFrame.has(k.frame)
    );

  // When both edges exist, prefer a symmetric (inHold, outHold) pair sharing the same fade duration
  let matchedSymmetric = false;
  if (inCandidates.length > 0 && outCandidates.length > 0) {
    type SymPair = {
      inHold: Keyframe;
      outHold: Keyframe;
      dist: number;
      inScaleHold: Keyframe | null;
      outScaleHold: Keyframe | null;
      jointCount: number;
    };
    const symPairs: SymPair[] = [];
    for (const ih of inCandidates) {
      const inDist = ih.frame - bFirst.frame;
      if (!validDoubleDistances.has(inDist)) continue;
      for (const oh of outCandidates) {
        if (ih.frame > oh.frame) continue;
        const outDist = bLast.frame - oh.frame;
        if (inDist !== outDist) continue;
        const inSH = sFirst ? scaleHoldsByFrame.get(ih.frame) ?? null : null;
        const outSH = sLast ? scaleHoldsByFrame.get(oh.frame) ?? null : null;
        const jointCount = (inSH ? 1 : 0) + (outSH ? 1 : 0);
        // Genuine legacy In+Out fades either have Scale on BOTH sides (2) or NEITHER side (0).
        // A one-sided Scale match (1) indicates a single-sided fade plus an authored opposite endpoint.
        if (jointCount === 1) continue;
        if (jointCount === 0 && (flatDarkBase || hasScaleCorroboratedIn || hasScaleCorroboratedOut)) {
          continue;
        }
        symPairs.push({
          inHold: ih,
          outHold: oh,
          dist: inDist,
          inScaleHold: inSH,
          outScaleHold: outSH,
          jointCount,
        });
      }
    }
    if (symPairs.length > 0) {
      symPairs.sort((a, b) => {
        if (b.jointCount !== a.jointCount) return b.jointCount - a.jointCount;
        return distanceRank(a.dist) - distanceRank(b.dist);
      });
      const best = symPairs[0];
      hasIn = true;
      hasOut = true;
      matchedSymmetric = true;
      bDrop.add(bFirst.frame);
      bDrop.add(best.inHold.frame);
      bDrop.add(best.outHold.frame);
      bDrop.add(bLast.frame);
      inferredFadeFrames =
        best.dist >= halfSpan && !STANDARD_FADE_DISTANCES.includes(best.dist)
          ? -1
          : best.dist;
      if (sFirst && best.inScaleHold) {
        sDrop.add(sFirst.frame);
        sDrop.add(best.inScaleHold.frame);
        hasScaleMatch = true;
      }
      if (sLast && best.outScaleHold) {
        sDrop.add(sLast.frame);
        sDrop.add(best.outScaleHold.frame);
        hasScaleMatch = true;
      }
    }
  }

  if (!matchedSymmetric) {
    // A genuine legacy fade with both In and Out always shares one duration and is caught
    // by the symmetric matcher above. Therefore, the fallback matches AT MOST ONE side.
    const inPick =
      inCandidates.length > 0
        ? pickSingleHold(inCandidates, bFirst.frame, Boolean(sFirst))
        : null;

    const allowOut = bLast.frame === end && isBEdge(bLast);
    const sLastEff = allowOut
      ? sInRange.find((k) => k.frame === bLast.frame && isSEdge(k)) ?? null
      : null;
    const allowFirstEff =
      flatDarkBase && Boolean(sLastEff) && scaleHoldsByFrame.has(bFirst.frame) && !sFirst;
    const effOutCandidates = allowOut
      ? [...bInRange]
          .reverse()
          .filter(
            (k) =>
              k.frame < bLast.frame &&
              !(inEdgeValid && k.frame === bFirst.frame && !allowFirstEff) &&
              isBHold(k)
          )
      : [];
    const outPick =
      effOutCandidates.length > 0
        ? pickSingleHold(effOutCandidates, bLast.frame, Boolean(sLastEff))
        : null;

    let choose: "in" | "out" | null = null;
    if (inPick && !outPick) {
      choose = "in";
    } else if (outPick && !inPick) {
      choose = "out";
    } else if (inPick && outPick) {
      const inJoint = Boolean(sFirst && inPick.scaleHold);
      const outJoint = Boolean(sLastEff && outPick.scaleHold);
      if (inJoint !== outJoint) {
        choose = inJoint ? "in" : "out";
      } else {
        const inRank = distanceRank(inPick.hold.frame - bFirst.frame);
        const outRank = distanceRank(bLast.frame - outPick.hold.frame);
        choose = inRank <= outRank ? "in" : "out";
      }
    }

    if (choose === "in" && inPick) {
      hasIn = true;
      bDrop.add(bFirst.frame);
      bDrop.add(inPick.hold.frame);
      const dist = inPick.hold.frame - bFirst.frame;
      if (dist > 0) {
        inferredFadeFrames = dist >= span ? -1 : dist;
      }
      if (sFirst && inPick.scaleHold) {
        sDrop.add(sFirst.frame);
        sDrop.add(inPick.scaleHold.frame);
        hasScaleMatch = true;
      }
    } else if (choose === "out" && outPick) {
      hasOut = true;
      bDrop.add(bLast.frame);
      bDrop.add(outPick.hold.frame);
      const dist = bLast.frame - outPick.hold.frame;
      if (dist > 0) {
        inferredFadeFrames = dist >= span ? -1 : dist;
      }
      if (sLastEff && outPick.scaleHold) {
        sDrop.add(sLastEff.frame);
        sDrop.add(outPick.scaleHold.frame);
        hasScaleMatch = true;
      }
    }
  }

  return {
    hasIn,
    hasOut,
    brightnessDropFrames: Array.from(bDrop).sort((a, b) => a - b),
    scaleDropFrames: Array.from(sDrop).sort((a, b) => a - b),
    inferredFadeFrames,
    hasScaleMatch,
  };
}

export function detectDitherFadeFlags(config: PipelineConfig): {
  hasDitherIn: boolean;
  hasDitherOut: boolean;
} {
  const tl = config.timeline;
  const bTrack = tl.tracks.find((t) => t.param === "brightness");
  const sTrack = tl.tracks.find((t) => t.param === "scale");
  const span = Math.max(0, tl.trimEnd - tl.trimStart);

  if (tl.ditherFade === null) {
    return { hasDitherIn: false, hasDitherOut: false };
  }
  if (tl.ditherFade) {
    if (span < 1) {
      return { hasDitherIn: false, hasDitherOut: false };
    }
    const hasAnyGenBrightness =
      Boolean(bTrack) &&
      tl.ditherFade.brightnessFrames.some((f) => bTrack!.keyframes.some((k) => k.frame === f));
    const hasAnyGenScale =
      Boolean(sTrack) &&
      tl.ditherFade.scaleFrames.some((f) => sTrack!.keyframes.some((k) => k.frame === f));
    if (hasAnyGenBrightness || hasAnyGenScale) {
      const effIn = tl.ditherFade.inEnabled;
      const effOut = span < 2 && effIn ? false : tl.ditherFade.outEnabled;
      return { hasDitherIn: effIn, hasDitherOut: effOut };
    }
    return { hasDitherIn: false, hasDitherOut: false };
  }

  const legacy = findLegacyDitherPairs(config);
  return { hasDitherIn: legacy.hasIn, hasDitherOut: legacy.hasOut };
}

export function inferDitherFadeFrames(config: PipelineConfig, fallback: number): number {
  const tl = config.timeline;
  if (tl.ditherFade?.fadeFrames !== undefined) {
    return tl.ditherFade.fadeFrames;
  }
  if (tl.ditherFade === null) {
    return fallback;
  }
  if (tl.ditherFade) {
    const frames =
      tl.ditherFade.brightnessFrames.length >= 2
        ? tl.ditherFade.brightnessFrames
        : tl.ditherFade.scaleFrames;
    if (frames.length >= 2) {
      const span = Math.max(1, tl.trimEnd - tl.trimStart);
      const raw = tl.ditherFade.inEnabled
        ? frames[1] - frames[0]
        : frames[frames.length - 1] - frames[frames.length - 2];
      if (raw > 0) {
        return raw >= span ? -1 : raw;
      }
    }
    return fallback;
  }
  const legacy = findLegacyDitherPairs(config);
  return legacy.inferredFadeFrames ?? fallback;
}

/**
 * Keep `ditherFade` frame ownership synchronized when the user moves a keyframe
 * (via diamond drag or inspector frame nudge).
 */
export function syncDitherFadeOnKeyMove(
  ditherFade: DitherFadeState | null | undefined,
  param: AnimatableParam,
  fromFrame: number,
  toFrame: number
): DitherFadeState | null | undefined {
  if (!ditherFade || fromFrame === toFrame) return ditherFade;
  if (param !== "brightness" && param !== "scale") return ditherFade;

  const updateFrames = (frames: number[]): number[] => {
    if (!frames.includes(fromFrame)) return frames;
    const next = new Set(frames.map((f) => (f === fromFrame ? toFrame : f)));
    return Array.from(next).sort((a, b) => a - b);
  };

  if (param === "brightness") {
    const nextB = updateFrames(ditherFade.brightnessFrames);
    if (nextB === ditherFade.brightnessFrames) return ditherFade;
    return { ...ditherFade, brightnessFrames: nextB };
  }
  const nextS = updateFrames(ditherFade.scaleFrames);
  if (nextS === ditherFade.scaleFrames) return ditherFade;
  return { ...ditherFade, scaleFrames: nextS };
}

/**
 * Keep `ditherFade` frame ownership synchronized when the user deletes or explicitly
 * overwrites a single keyframe.
 */
export function syncDitherFadeOnKeyRelease(
  ditherFade: DitherFadeState | null | undefined,
  param: AnimatableParam,
  frame: number
): DitherFadeState | null | undefined {
  if (!ditherFade) return ditherFade;
  if (param !== "brightness" && param !== "scale") return ditherFade;

  const isB = param === "brightness";
  const curFrames = isB ? ditherFade.brightnessFrames : ditherFade.scaleFrames;
  if (!curFrames.includes(frame)) return ditherFade;

  const nextB = isB
    ? ditherFade.brightnessFrames.filter((f) => f !== frame)
    : ditherFade.brightnessFrames;
  const nextS = !isB
    ? ditherFade.scaleFrames.filter((f) => f !== frame)
    : ditherFade.scaleFrames;
  const nextRB = isB
    ? ditherFade.replacedBrightness.filter((k) => k.frame !== frame)
    : ditherFade.replacedBrightness;
  const nextRS = !isB
    ? ditherFade.replacedScale.filter((k) => k.frame !== frame)
    : ditherFade.replacedScale;

  if (nextB.length === 0 && nextS.length === 0) {
    return null;
  }
  return {
    ...ditherFade,
    brightnessFrames: nextB,
    scaleFrames: nextS,
    replacedBrightness: nextRB,
    replacedScale: nextRS,
  };
}

/**
 * Purely strip generated Dither In/Out fade keyframes (or strictly pair-matched legacy
 * fade keyframes) and restore any displaced user keyframes, returning clean user tracks.
 */
export function stripDitherFadesFromConfig(
  prev: PipelineConfig,
  _legacyHasIn?: boolean,
  _legacyHasOut?: boolean
): {
  otherTracks: KeyframeTrack[];
  baseBrightnessKfs: Keyframe[];
  baseScaleKfs: Keyframe[];
  hadActiveFade: boolean;
  hadBrightnessTrack: boolean;
  hadScaleTrack: boolean;
  inferredLegacyFadeFrames: number | null;
} {
  const otherTracks = prev.timeline.tracks.filter(
    (t) => t.param !== "brightness" && t.param !== "scale"
  );
  const prevMeta = prev.timeline.ditherFade;
  const bTrack = prev.timeline.tracks.find((t) => t.param === "brightness");
  const sTrack = prev.timeline.tracks.find((t) => t.param === "scale");

  const stripGenerated = (
    existingTrack: { keyframes: Keyframe[] } | undefined,
    genFrames: number[],
    replaced: Keyframe[]
  ): Keyframe[] => {
    const genSet = new Set(genFrames);
    const kept = (existingTrack?.keyframes ?? []).filter((k) => !genSet.has(k.frame));
    const byFrame = new Map<number, Keyframe>();
    for (const k of replaced) byFrame.set(k.frame, { ...k });
    for (const k of kept) byFrame.set(k.frame, { ...k });
    return Array.from(byFrame.values()).sort((a, b) => a.frame - b.frame);
  };

  if (prevMeta === null) {
    return {
      otherTracks,
      baseBrightnessKfs: [...(bTrack?.keyframes ?? [])].sort((a, b) => a.frame - b.frame),
      baseScaleKfs: [...(sTrack?.keyframes ?? [])].sort((a, b) => a.frame - b.frame),
      hadActiveFade: false,
      hadBrightnessTrack: false,
      hadScaleTrack: false,
      inferredLegacyFadeFrames: null,
    };
  }
  if (prevMeta) {
    const hadBrightnessTrack =
      prevMeta.brightnessFrames.length > 0 &&
      Boolean(bTrack && prevMeta.brightnessFrames.some((f) => bTrack.keyframes.some((k) => k.frame === f)));
    const hadScaleTrack =
      prevMeta.scaleFrames.length > 0 &&
      Boolean(sTrack && prevMeta.scaleFrames.some((f) => sTrack.keyframes.some((k) => k.frame === f)));
    const hadActiveFade = (prevMeta.inEnabled || prevMeta.outEnabled) && (hadBrightnessTrack || hadScaleTrack);

    return {
      otherTracks,
      baseBrightnessKfs: stripGenerated(
        bTrack,
        prevMeta.brightnessFrames,
        prevMeta.replacedBrightness
      ),
      baseScaleKfs: stripGenerated(
        sTrack,
        prevMeta.scaleFrames,
        prevMeta.replacedScale
      ),
      hadActiveFade,
      hadBrightnessTrack,
      hadScaleTrack,
      inferredLegacyFadeFrames: null,
    };
  }

  const legacy = findLegacyDitherPairs(prev);
  const bDropSet = new Set(legacy.brightnessDropFrames);
  const sDropSet = new Set(legacy.scaleDropFrames);
  const baseBrightnessKfs = [...(bTrack?.keyframes ?? [])]
    .filter((k) => !bDropSet.has(k.frame))
    .sort((a, b) => a.frame - b.frame);
  const baseScaleKfs = [...(sTrack?.keyframes ?? [])]
    .filter((k) => !sDropSet.has(k.frame))
    .sort((a, b) => a.frame - b.frame);

  return {
    otherTracks,
    baseBrightnessKfs,
    baseScaleKfs,
    hadActiveFade: legacy.hasIn || legacy.hasOut,
    hadBrightnessTrack: legacy.hasIn || legacy.hasOut,
    hadScaleTrack: legacy.hasScaleMatch,
    inferredLegacyFadeFrames: legacy.inferredFadeFrames,
  };
}

/**
 * Purely merge generated Dither In/Out fade keys onto clean user brightness/scale tracks.
 * Supports selectively omitting Brightness or Scale if the user explicitly removed one.
 */
export function applyDitherFadesToUserTracks(
  prev: PipelineConfig,
  otherTracks: KeyframeTrack[],
  baseBrightnessKfs: Keyframe[],
  baseScaleKfs: Keyframe[],
  rawEnableIn: boolean,
  rawEnableOut: boolean,
  durFrames: number,
  opts?: {
    start?: number;
    end?: number;
    includeBrightness?: boolean;
    includeScale?: boolean;
  }
): {
  tracks: KeyframeTrack[];
  ditherFade: DitherFadeState | null;
} {
  const start = Math.max(0, opts?.start ?? prev.timeline.trimStart);
  const end = Math.max(start, opts?.end ?? prev.timeline.trimEnd);
  const span = end - start;
  const includeBrightness = opts?.includeBrightness ?? true;
  const includeScale = opts?.includeScale ?? true;

  // A fade requires at least 2 frames (span >= 1). On a 1-frame clip, never emit fade keys.
  if (span < 1 || (!rawEnableIn && !rawEnableOut) || (!includeBrightness && !includeScale)) {
    const restoredTracks = [...otherTracks];
    if (baseBrightnessKfs.length > 0) {
      restoredTracks.push({ param: "brightness", keyframes: baseBrightnessKfs });
    }
    if (baseScaleKfs.length > 0) {
      restoredTracks.push({ param: "scale", keyframes: baseScaleKfs });
    }
    return { tracks: restoredTracks, ditherFade: null };
  }

  const enableIn = rawEnableIn;
  const enableOut = span < 2 && enableIn ? false : rawEnableOut;

  const baseVal = prev.preAdjust.brightness;
  const baseScale = prev.algorithm.scale;
  const coarseScale = Math.min(12, baseScale + 4);
  const maxSingle =
    enableIn && enableOut ? Math.max(1, Math.floor(span / 2)) : Math.max(1, span);
  const len =
    durFrames < 0 ? maxSingle : Math.max(1, Math.min(durFrames, maxSingle));

  const buildFadeKfs = (edgeVal: number, holdVal: number): Keyframe[] => {
    const kfs: Keyframe[] = [];
    const inEnd = Math.min(end, start + len);
    const outStart = Math.max(start, end - len);
    if (enableIn) {
      kfs.push({ frame: start, value: edgeVal, easing: "ease_in_out" });
      if (inEnd > start) {
        kfs.push({ frame: inEnd, value: holdVal, easing: "ease_in_out" });
      }
    }
    if (enableOut) {
      if (!enableIn || outStart > inEnd) {
        if (outStart < end) {
          kfs.push({ frame: outStart, value: holdVal, easing: "ease_in_out" });
        }
      }
      if (!kfs.some((k) => k.frame === end)) {
        kfs.push({ frame: end, value: edgeVal, easing: "ease_in_out" });
      }
    }
    return kfs.sort((a, b) => a.frame - b.frame);
  };

  const mergeNonDestructive = (
    userKfs: Keyframe[],
    fadeKfs: Keyframe[]
  ): { merged: Keyframe[]; replaced: Keyframe[] } => {
    const fadeFrameSet = new Set(fadeKfs.map((k) => k.frame));
    const replaced = userKfs.filter((k) => fadeFrameSet.has(k.frame)).map((k) => ({ ...k }));
    const preserved = userKfs.filter((k) => !fadeFrameSet.has(k.frame)).map((k) => ({ ...k }));
    const merged = [...preserved, ...fadeKfs].sort((a, b) => a.frame - b.frame);
    return { merged, replaced };
  };

  const nextTracks = [...otherTracks];
  let bFrames: number[] = [];
  let sFrames: number[] = [];
  let replacedB: Keyframe[] = [];
  let replacedS: Keyframe[] = [];

  if (includeBrightness) {
    const bFade = buildFadeKfs(DITHER_DARK_BRIGHTNESS, baseVal);
    const bMerged = mergeNonDestructive(baseBrightnessKfs, bFade);
    nextTracks.push({ param: "brightness", keyframes: bMerged.merged });
    bFrames = bFade.map((k) => k.frame);
    replacedB = bMerged.replaced;
  } else if (baseBrightnessKfs.length > 0) {
    nextTracks.push({ param: "brightness", keyframes: baseBrightnessKfs });
  }

  if (includeScale) {
    const sFade = buildFadeKfs(coarseScale, baseScale);
    const sMerged = mergeNonDestructive(baseScaleKfs, sFade);
    nextTracks.push({ param: "scale", keyframes: sMerged.merged });
    sFrames = sFade.map((k) => k.frame);
    replacedS = sMerged.replaced;
  } else if (baseScaleKfs.length > 0) {
    nextTracks.push({ param: "scale", keyframes: baseScaleKfs });
  }

  return {
    tracks: nextTracks,
    ditherFade: {
      inEnabled: enableIn,
      outEnabled: enableOut,
      fadeFrames: durFrames,
      brightnessFrames: bFrames,
      scaleFrames: sFrames,
      replacedBrightness: replacedB,
      replacedScale: replacedS,
    },
  };
}

/**
 * Resize timeline tracks (e.g. changing still length or importing a new video clip)
 * cleanly for BOTH current-metadata fades and legacy fades: clamps & deduplicates all
 * authored user keyframes into `[0, nextEnd]` and rebuilds ONLY the fade tracks that
 * were active on the new `[0, nextEnd]` range (disabling fades cleanly on 1-frame clips).
 */
export function resizeTimelineTracksWithFades(
  prev: PipelineConfig,
  nextEnd: number,
  fallbackFadeFrames = 12
): {
  tracks: KeyframeTrack[];
  ditherFade: DitherFadeState | null | undefined;
} {
  const { hasDitherIn, hasDitherOut } = detectDitherFadeFlags(prev);
  const prevFade = prev.timeline.ditherFade;

  if (!hasDitherIn && !hasDitherOut) {
    return {
      tracks: prev.timeline.tracks.map((tr) => {
        const c = clampAndDedupeKeyframes(tr.keyframes, nextEnd);
        return c.changed ? { ...tr, keyframes: c.keyframes } : tr;
      }),
      ditherFade: prevFade,
    };
  }

  const stripped = stripDitherFadesFromConfig(prev);
  const clampedOther = stripped.otherTracks.map((tr) => {
    const c = clampAndDedupeKeyframes(tr.keyframes, nextEnd);
    return c.changed ? { ...tr, keyframes: c.keyframes } : tr;
  });
  const clampedB = clampAndDedupeKeyframes(stripped.baseBrightnessKfs, nextEnd).keyframes;
  const clampedS = clampAndDedupeKeyframes(stripped.baseScaleKfs, nextEnd).keyframes;

  // A fade needs at least 2 frames (span >= 1); on a 1-frame clip disable fades cleanly.
  if (nextEnd < 1) {
    const restoredTracks = [...clampedOther];
    if (clampedB.length > 0) {
      restoredTracks.push({ param: "brightness", keyframes: clampedB });
    }
    if (clampedS.length > 0) {
      restoredTracks.push({ param: "scale", keyframes: clampedS });
    }
    return { tracks: restoredTracks, ditherFade: null };
  }

  const dur =
    stripped.inferredLegacyFadeFrames ?? inferDitherFadeFrames(prev, fallbackFadeFrames);
  return applyDitherFadesToUserTracks(
    prev,
    clampedOther,
    clampedB,
    clampedS,
    hasDitherIn,
    hasDitherOut,
    dur,
    {
      start: 0,
      end: nextEnd,
      includeBrightness: stripped.hadBrightnessTrack,
      includeScale: stripped.hadScaleTrack,
    }
  );
}
