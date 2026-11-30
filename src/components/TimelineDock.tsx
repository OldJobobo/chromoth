import { useEffect, useMemo, useRef, useState } from "react";
import {
  Activity,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  Diamond,
  Film,
  Music,
  Pause,
  Play,
  Plus,
  Repeat,
  Trash2,
  Waves,
  X,
  Zap,
} from "lucide-react";
import type {
  AnimatableParam,
  AudioBand,
  AudioTrackInfo,
  Easing,
  EffectModParam,
  Keyframe,
  LastAnimExport,
  LfoSync,
  LfoWaveform,
  LoopMode,
  Modulator,
  PipelineConfig,
  SourceInfo,
  TemporalPattern,
} from "../types";
import { snapConfigToSeamlessLoop } from "../lib/loopUtils";
import {
  applyDitherFadesToUserTracks,
  detectDitherFadeFlags,
  inferDitherFadeFrames,
  resizeTimelineTracksWithFades,
  stripDitherFadesFromConfig,
  syncDitherFadeOnKeyMove,
  syncDitherFadeOnKeyRelease,
} from "../lib/ditherFade";
import { isImeComposing, useDismissablePopover } from "../lib/useDismissableLayer";

interface TimelineDockProps {
  source: SourceInfo | null;
  config: PipelineConfig;
  currentFrame: number;
  isPlaying: boolean;
  isAnimExporting: boolean;
  lastAnimExport: LastAnimExport | null;
  audioTrack: AudioTrackInfo | null;
  cachedFrames?: Set<number>;
  onSeekFrame: (frame: number) => void;
  onTogglePlay: () => void;
  onChangeConfig: (updater: (prev: PipelineConfig) => PipelineConfig) => void;
  onSnapLoop?: () => void;
  onOpenAnimExport: () => void;
  onQuickReExportAnim: () => void;
  onImportAudio: () => void;
  onClearAudio: () => void;
}

const TEMPORAL_PATTERNS: { id: TemporalPattern; label: string }[] = [
  { id: "blue_noise_shift", label: "1. Blue-Noise Shift" },
  { id: "bayer_phase_offset", label: "2. Bayer Phase" },
  { id: "crt_scanline_roll", label: "3. CRT Scanline Roll" },
  { id: "interlaced_flicker", label: "4. Interlaced Flicker" },
  { id: "analog_film_grain", label: "5. Analog Film Grain" },
  { id: "simplex_drift", label: "6. Simplex Drift" },
  { id: "wave_interference", label: "7. Wave Interference" },
  { id: "checker_strobe", label: "8. Checker Strobe" },
  { id: "seeded_jitter", label: "9. Stepped Jitter" },
];

interface ParamSpec {
  id: AnimatableParam;
  label: string;
  min: number;
  max: number;
  step: number;
  format: (v: number) => string;
  read: (cfg: PipelineConfig) => number;
}

const PARAM_SPECS: ParamSpec[] = [
  {
    id: "brightness",
    label: "Brightness",
    min: -1,
    max: 1,
    step: 0.02,
    format: (v) => `${v >= 0 ? "+" : ""}${v.toFixed(2)}`,
    read: (c) => c.preAdjust.brightness,
  },
  {
    id: "contrast",
    label: "Contrast",
    min: -1,
    max: 1,
    step: 0.02,
    format: (v) => v.toFixed(2),
    read: (c) => Math.max(-1, Math.min(1, c.preAdjust.contrast)),
  },
  {
    id: "threshold",
    label: "Threshold",
    min: -0.5,
    max: 0.5,
    step: 0.01,
    format: (v) => v.toFixed(2),
    read: (c) => c.algorithm.threshold,
  },
  {
    id: "scale",
    label: "Pixel Scale",
    min: 1,
    max: 16,
    step: 1,
    format: (v) => `${Math.round(v)}×`,
    read: (c) => c.algorithm.scale,
  },
  {
    id: "depth",
    label: "Color Depth",
    min: 2,
    max: 16,
    step: 1,
    format: (v) => `${Math.round(v)}C`,
    read: (c) => c.color.depth,
  },
  {
    id: "glitch_amount",
    label: "Glitch Amt",
    min: 0,
    max: 1,
    step: 0.02,
    format: (v) => `${Math.round(v * 100)}%`,
    read: (c) => c.algorithm.glitchAmount,
  },
  {
    id: "angle",
    label: "Screen Angle",
    min: 0,
    max: 180,
    step: 1,
    format: (v) => `${Math.round(v)}°`,
    read: (c) => c.algorithm.angle,
  },
  {
    id: "draw_progress",
    label: "Plotter Draw",
    min: 0,
    max: 1,
    step: 0.02,
    format: (v) => `${Math.round(v * 100)}%`,
    read: (c) => c.plotter?.drawProgress ?? 1,
  },
  {
    id: "compositor_opacity",
    label: "Comp Opacity",
    min: 0,
    max: 1,
    step: 0.02,
    format: (v) => `${Math.round(v * 100)}%`,
    read: (c) => c.compositor?.opacity ?? 1,
  },
  {
    id: "camera_zoom",
    label: "Camera Zoom",
    min: 0.5,
    max: 3.0,
    step: 0.05,
    format: (v) => `${v.toFixed(2)}×`,
    read: (c) => c.camera?.zoom ?? 1,
  },
];

function shortFxTrackName(kind: string): string {
  return kind
    .replace(/_/g, " ")
    .replace(/\b\w/g, (m) => m.toUpperCase());
}

function trackKey(param: AnimatableParam, targetFxId?: string | null): string {
  return param === "fx_mix" ? `fx_mix:${targetFxId ?? ""}` : param;
}

function trackMatches(
  tr: { param: AnimatableParam; targetFxId?: string | null },
  param: AnimatableParam,
  targetFxId?: string | null
): boolean {
  if (tr.param !== param) return false;
  if (param === "fx_mix") {
    return (tr.targetFxId ?? null) === (targetFxId ?? null);
  }
  return true;
}

function resolveTrackSpec(
  param: AnimatableParam,
  targetFxId: string | null | undefined,
  cfg: PipelineConfig
): ParamSpec {
  if (param === "fx_mix") {
    const idx = cfg.effectStack.findIndex((l) => l.id === targetFxId);
    const layer = idx >= 0 ? cfg.effectStack[idx] : cfg.effectStack[0];
    const label = layer
      ? `FX${(idx >= 0 ? idx : 0) + 1} ${shortFxTrackName(layer.params.kind)} Mix`
      : "FX Mix";
    return {
      id: "fx_mix",
      label,
      min: 0,
      max: 1,
      step: 0.02,
      format: (v) => `${Math.round(v * 100)}%`,
      read: (c) => {
        const l = c.effectStack.find((x) => x.id === targetFxId) ?? c.effectStack[0];
        return l?.mix ?? 1;
      },
    };
  }
  return getSpec(param);
}

const EASINGS: { id: Easing; label: string }[] = [
  { id: "linear", label: "Linear" },
  { id: "ease_in", label: "Ease In" },
  { id: "ease_out", label: "Ease Out" },
  { id: "ease_in_out", label: "Ease In/Out" },
  { id: "step", label: "Step" },
];

function getSpec(param: AnimatableParam): ParamSpec {
  return PARAM_SPECS.find((p) => p.id === param) ?? PARAM_SPECS[0];
}

export function easeT(t: number, kind: Easing): number {
  const x = Math.max(0, Math.min(1, t));
  switch (kind) {
    case "linear":
      return x;
    case "ease_in":
      return x * x;
    case "ease_out":
      return 1 - (1 - x) * (1 - x);
    case "ease_in_out":
      // Exact cubic smoothstep matching crates/chromoth-core/src/temporal.rs
      return x * x * (3 - 2 * x);
    case "step":
      return x >= 1 ? 1 : 0;
  }
}

export function sampleTrackValue(kfs: Keyframe[], frame: number): number | null {
  if (kfs.length === 0) return null;
  const sorted = [...kfs].sort((a, b) => a.frame - b.frame);
  if (frame <= sorted[0].frame) return sorted[0].value;
  if (frame >= sorted[sorted.length - 1].frame) {
    return sorted[sorted.length - 1].value;
  }
  for (let i = 0; i < sorted.length - 1; i++) {
    const a = sorted[i];
    const b = sorted[i + 1];
    if (frame === b.frame) return b.value;
    if (frame >= a.frame && frame < b.frame) {
      if (frame === a.frame) return a.value;
      const span = Math.max(1, b.frame - a.frame);
      const t = easeT((frame - a.frame) / span, a.easing);
      return a.value + (b.value - a.value) * t;
    }
  }
  return sorted[sorted.length - 1].value;
}

function DarkDropdown<T extends string | number>({
  value,
  options,
  title,
  formatFallback,
  onChange,
}: {
  value: T;
  options: { value: T; label: string }[];
  title?: string;
  formatFallback?: (value: T) => string;
  onChange: (value: T) => void;
}) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement | null>(null);
  const btnRef = useRef<HTMLButtonElement | null>(null);
  const optionRefs = useRef<(HTMLButtonElement | null)[]>([]);

  const exactIdx = options.findIndex((o) => o.value === value);
  const active = exactIdx >= 0 ? options[exactIdx] : null;
  const [highlightedIdx, setHighlightedIdx] = useState<number>(Math.max(0, exactIdx));

  useEffect(() => {
    if (open) {
      const startIdx = exactIdx >= 0 ? exactIdx : 0;
      setHighlightedIdx(startIdx);
    }
  }, [open, exactIdx]);

  useDismissablePopover({
    open,
    onClose: () => setOpen(false),
    isInside: (target) => Boolean(ref.current && target instanceof Node && ref.current.contains(target)),
    returnFocusRef: btnRef,
  });

  const commitIndex = (idx: number) => {
    const opt = options[idx];
    if (opt) {
      onChange(opt.value);
    }
    setOpen(false);
    btnRef.current?.focus({ preventScroll: true });
  };

  const focusOption = (idx: number) => {
    setHighlightedIdx(idx);
    optionRefs.current[idx]?.focus({ preventScroll: true });
  };

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (isImeComposing(e)) return;
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      if (options.length === 0) return;
      if (!open) {
        const startIdx = exactIdx >= 0 ? exactIdx : 0;
        setHighlightedIdx(startIdx);
        setOpen(true);
        window.requestAnimationFrame(() => {
          optionRefs.current[startIdx]?.focus({ preventScroll: true });
        });
        return;
      }
      const delta = e.key === "ArrowDown" ? 1 : -1;
      const focusedIdx = optionRefs.current.findIndex((el) => el === document.activeElement);
      const baseIdx = focusedIdx >= 0 ? focusedIdx : highlightedIdx;
      const nextIdx = (baseIdx + delta + options.length) % options.length;
      focusOption(nextIdx);
    } else if (e.key === "Home" && open && options.length > 0) {
      e.preventDefault();
      focusOption(0);
    } else if (e.key === "End" && open && options.length > 0) {
      e.preventDefault();
      focusOption(options.length - 1);
    } else if ((e.key === "Enter" || e.key === " ") && open) {
      // Allow Enter/Space on the trigger button to toggle, and on an option or open menu to commit highlighted choice
      const focusedIdx = optionRefs.current.findIndex((el) => el === document.activeElement);
      if (focusedIdx >= 0) {
        e.preventDefault();
        commitIndex(focusedIdx);
      } else if (e.key === "Enter" && options[highlightedIdx]) {
        e.preventDefault();
        commitIndex(highlightedIdx);
      }
    }
  };

  return (
    <div className="tl-dd-anchor" ref={ref} onKeyDown={handleKeyDown}>
      <button
        ref={btnRef}
        type="button"
        className={`timeline-select tl-dd-btn ${open ? "is-open" : ""}`}
        title={title}
        aria-expanded={open}
        aria-haspopup="listbox"
        onClick={() => setOpen((v) => !v)}
      >
        <span>{active?.label ?? (formatFallback ? formatFallback(value) : String(value))}</span>
        <ChevronDown size={11} className="tl-dd-chev" />
      </button>
      {open && (
        <div className="tl-dd-menu" role="listbox">
          {options.map((opt, idx) => (
            <button
              ref={(el) => {
                optionRefs.current[idx] = el;
              }}
              type="button"
              role="option"
              aria-selected={opt.value === value}
              key={String(opt.value)}
              className={`tl-dd-item ${opt.value === value ? "is-selected" : ""} ${
                idx === highlightedIdx ? "is-highlighted" : ""
              }`}
              onMouseEnter={() => setHighlightedIdx(idx)}
              onFocus={() => setHighlightedIdx(idx)}
              onClick={() => commitIndex(idx)}
            >
              {opt.label}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

const LFO_WAVEFORMS: { id: LfoWaveform; label: string }[] = [
  { id: "sine", label: "SIN" },
  { id: "triangle", label: "TRI" },
  { id: "saw", label: "SAW" },
  { id: "square", label: "SQR" },
  { id: "random_step", label: "S&H" },
  { id: "perlin", label: "PERLIN" },
];

const LFO_SYNCS: { id: LfoSync; label: string }[] = [
  { id: "loop_cycles", label: "LOOP" },
  { id: "free_hz", label: "HZ" },
  { id: "quarter", label: "1/4" },
  { id: "half", label: "1/2" },
  { id: "bar1", label: "1 BAR" },
  { id: "bar2", label: "2 BAR" },
];

const AUDIO_BANDS: { id: AudioBand; label: string }[] = [
  { id: "bass", label: "BASS" },
  { id: "mid", label: "MID" },
  { id: "treble", label: "HI" },
  { id: "rms", label: "RMS" },
];

const FX_MOD_SLOTS: { id: EffectModParam; label: string }[] = [
  { id: "mix", label: "MIX" },
  { id: "primary", label: "MAIN" },
  { id: "secondary", label: "SUB" },
  { id: "scale", label: "SCALE" },
  { id: "angle", label: "ANGLE" },
  { id: "speed", label: "SPEED" },
];

export function computeLfoCycles(
  sync: LfoSync,
  rate: number,
  bpm: number,
  frameIndex: number,
  totalFrames: number,
  fps: number
): number {
  const safeFps = Math.max(1, Math.min(120, fps));
  const safeTotal = Math.max(1, totalFrames);
  const timeSec = frameIndex / safeFps;
  const beatsPerSec = Math.max(40, Math.min(240, bpm)) / 60;
  switch (sync) {
    case "loop_cycles":
      return ((frameIndex % safeTotal) / safeTotal) * Math.max(0.25, Math.min(16, rate));
    case "free_hz":
      return timeSec * Math.max(0.05, Math.min(16, rate));
    case "quarter":
      return timeSec * beatsPerSec;
    case "half":
      return timeSec * beatsPerSec * 0.5;
    case "bar1":
      return timeSec * beatsPerSec * 0.25;
    case "bar2":
      return timeSec * beatsPerSec * 0.125;
  }
}

function evalModSparkline(mod: Modulator, totalFrames: number, fps: number, audio: AudioTrackInfo | null): string {
  const samples = 28;
  const pts: string[] = [];
  for (let i = 0; i < samples; i++) {
    const u = i / (samples - 1);
    const fidx = Math.round(u * Math.max(1, totalFrames - 1));
    let v = 0;
    if (mod.source.kind === "lfo") {
      const cyc = computeLfoCycles(
        mod.source.sync,
        mod.source.rate,
        mod.source.bpm,
        fidx,
        totalFrames,
        fps
      );
      const p = (((cyc + mod.source.phase) % 1) + 1) % 1;
      switch (mod.source.waveform) {
        case "sine":
          v = Math.sin(p * Math.PI * 2);
          break;
        case "triangle":
          v = 1 - 4 * Math.abs(p - 0.5);
          break;
        case "saw":
          v = p * 2 - 1;
          break;
        case "square":
          v = p < 0.5 ? 1 : -1;
          break;
        case "random_step":
          v = Math.sin(Math.floor(p * 4) * 12.9898) * 0.9;
          break;
        case "perlin":
          v = Math.sin(p * Math.PI * 2) * 0.65 + Math.cos(p * Math.PI * 4.3) * 0.35;
          break;
      }
    } else if (audio && audio.envelopes.length > 0) {
      const env = audio.envelopes[Math.min(fidx, audio.envelopes.length - 1)];
      const raw =
        mod.source.band === "bass"
          ? env.bass
          : mod.source.band === "mid"
          ? env.mid
          : mod.source.band === "treble"
          ? env.treble
          : env.rms;
      v = Math.min(1, raw * mod.source.gain) * 2 - 1;
    }
    const x = (u * 56).toFixed(1);
    const y = (10 - v * mod.depth * 8).toFixed(1);
    pts.push(`${x},${y}`);
  }
  return pts.join(" ");
}

export function TimelineDock({
  source,
  config,
  currentFrame,
  isPlaying,
  isAnimExporting,
  lastAnimExport,
  audioTrack,
  cachedFrames,
  onSeekFrame,
  onTogglePlay,
  onChangeConfig,
  onSnapLoop,
  onOpenAnimExport,
  onQuickReExportAnim,
  onImportAudio,
  onClearAudio,
}: TimelineDockProps) {
  const [showModulators, setShowModulators] = useState(false);
  const [fadeFrames, setFadeFrames] = useState<number>(12);
  const tl = config.timeline;
  const tracksRef = useRef(tl.tracks);
  tracksRef.current = tl.tracks;
  const lastFrame = Math.max(0, tl.totalFrames - 1);
  const maxFrame = Math.max(1, lastFrame);

  const [selectedKf, setSelectedKf] = useState<{
    param: AnimatableParam;
    targetFxId?: string | null;
    frame: number;
  } | null>(null);
  const [addTrackOpen, setAddTrackOpen] = useState(false);
  const addTrackRef = useRef<HTMLDivElement | null>(null);
  const addTrackBtnRef = useRef<HTMLButtonElement | null>(null);

  // Drag state for moving a keyframe diamond horizontally or scrubbing ruler
  const dragRef = useRef<
    | { kind: "scrub"; rect: DOMRect; lastFrame: number }
    | {
        kind: "key";
        param: AnimatableParam;
        targetFxId?: string | null;
        origFrame: number;
        curFrame: number;
        rect: DOMRect;
      }
    | null
  >(null);

  useDismissablePopover({
    open: addTrackOpen,
    onClose: () => setAddTrackOpen(false),
    isInside: (target) =>
      Boolean(addTrackRef.current && target instanceof Node && addTrackRef.current.contains(target)),
    returnFocusRef: addTrackBtnRef,
  });

  // Global pointer drag handler for smooth scrubbing & keyframe moving
  useEffect(() => {
    const frameFromX = (clientX: number, rect: DOMRect) => {
      const ratio = Math.max(0, Math.min(1, (clientX - rect.left) / Math.max(1, rect.width)));
      return Math.round(ratio * lastFrame);
    };

    const finishDrag = () => {
      if (!dragRef.current) return;
      dragRef.current = null;
      document.body.classList.remove("is-scrubbing");
    };

    const onMove = (e: PointerEvent) => {
      const d = dragRef.current;
      if (!d) return;
      // WebKitGTK safety net: end drag if mouse button was released outside window
      if (e.pointerType === "mouse" && e.buttons === 0) {
        finishDrag();
        return;
      }
      const targetFrame = frameFromX(e.clientX, d.rect);
      if (d.kind === "scrub") {
        if (targetFrame !== d.lastFrame) {
          d.lastFrame = targetFrame;
          onSeekFrame(targetFrame);
        }
      } else if (d.kind === "key" && targetFrame !== d.curFrame) {
        const fromFrame = d.curFrame;
        const curTr = tracksRef.current.find((tr) =>
          trackMatches(tr, d.param, d.targetFxId)
        );
        if (
          curTr?.keyframes.some(
            (k) => k.frame === targetFrame && k.frame !== fromFrame
          )
        ) {
          return;
        }
        d.curFrame = targetFrame;
        onChangeConfig((prev) => {
          let moved = false;
          const nextTracks = prev.timeline.tracks.map((tr) => {
            if (!trackMatches(tr, d.param, d.targetFxId)) return tr;
            if (tr.keyframes.some((k) => k.frame === targetFrame)) return tr;
            const moving = tr.keyframes.find((k) => k.frame === fromFrame);
            if (!moving) return tr;
            moved = true;
            const others = tr.keyframes.filter((k) => k.frame !== fromFrame);
            return {
              ...tr,
              keyframes: [...others, { ...moving, frame: targetFrame }].sort(
                (a, b) => a.frame - b.frame
              ),
            };
          });
          if (!moved) return prev;
          const nextDitherFade = syncDitherFadeOnKeyMove(
            prev.timeline.ditherFade,
            d.param,
            fromFrame,
            targetFrame
          );
          return {
            ...prev,
            timeline: {
              ...prev.timeline,
              tracks: nextTracks,
              ...(nextDitherFade !== prev.timeline.ditherFade
                ? { ditherFade: nextDitherFade }
                : {}),
            },
          };
        });
        setSelectedKf({ param: d.param, targetFxId: d.targetFxId, frame: targetFrame });
        onSeekFrame(targetFrame);
      }
    };

    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", finishDrag);
    window.addEventListener("pointercancel", finishDrag);
    window.addEventListener("blur", finishDrag);
    return () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", finishDrag);
      window.removeEventListener("pointercancel", finishDrag);
      window.removeEventListener("blur", finishDrag);
      document.body.classList.remove("is-scrubbing");
    };
  }, [lastFrame, onChangeConfig, onSeekFrame]);

  const startScrub = (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    e.preventDefault();
    const rect = e.currentTarget.getBoundingClientRect();
    const ratio = Math.max(0, Math.min(1, (e.clientX - rect.left) / Math.max(1, rect.width)));
    const target = Math.round(ratio * lastFrame);
    dragRef.current = { kind: "scrub", rect, lastFrame: target };
    document.body.classList.add("is-scrubbing");
    onSeekFrame(target);
  };

  // Resolve currently selected keyframe object (if still present)
  const activeKeyObj = useMemo(() => {
    if (!selectedKf) return null;
    const track = tl.tracks.find((t) =>
      trackMatches(t, selectedKf.param, selectedKf.targetFxId)
    );
    const kf = track?.keyframes.find((k) => k.frame === selectedKf.frame);
    if (!track || !kf) return null;
    return {
      param: track.param,
      targetFxId: track.targetFxId ?? null,
      kf,
      spec: resolveTrackSpec(track.param, track.targetFxId, config),
    };
  }, [selectedKf, tl.tracks, config]);

  const upsertKeyframe = (
    param: AnimatableParam,
    rawFrame: number,
    explicitValue?: number,
    targetFxId?: string | null
  ) => {
    const frame = Math.max(0, Math.min(lastFrame, rawFrame));
    const spec = resolveTrackSpec(param, targetFxId, config);
    const existingTrack = tl.tracks.find((t) => trackMatches(t, param, targetFxId));
    const value =
      explicitValue ??
      (existingTrack ? sampleTrackValue(existingTrack.keyframes, frame) : null) ??
      spec.read(config);

    onChangeConfig((prev) => {
      const tracks = [...prev.timeline.tracks];
      const idx = tracks.findIndex((t) => trackMatches(t, param, targetFxId));
      if (idx >= 0) {
        const filtered = tracks[idx].keyframes.filter((k) => k.frame !== frame);
        tracks[idx] = {
          ...tracks[idx],
          keyframes: [
            ...filtered,
            { frame, value, easing: "ease_in_out" as const },
          ].sort((a, b) => a.frame - b.frame),
        };
      } else {
        // Adding a brand-new track seeds distinct keys within [0, lastFrame]
        const baseVal = spec.read(prev);
        const clampedFrame = Math.max(0, Math.min(lastFrame, frame));
        const midVal =
          param === "fx_mix"
            ? Math.max(0.25, baseVal)
            : param === "scale"
            ? Math.min(spec.max, Math.max(1, baseVal + 3))
            : param === "depth"
            ? Math.max(2, baseVal - 2)
            : param === "compositor_opacity"
            ? 0.25
            : param === "camera_zoom"
            ? Math.min(spec.max, Number((baseVal + 0.35).toFixed(2)))
            : Math.min(spec.max, baseVal + (spec.max - spec.min) * 0.22);
        const endVal = param === "fx_mix" ? 0 : baseVal;
        let keyframes: Keyframe[];
        if (lastFrame <= 0) {
          keyframes = [{ frame: 0, value: baseVal, easing: "ease_in_out" as const }];
        } else if (lastFrame === 1) {
          keyframes = [
            { frame: 0, value: endVal, easing: "ease_in_out" as const },
            { frame: 1, value: midVal, easing: "ease_in_out" as const },
          ];
        } else {
          const midFrame =
            clampedFrame > 0 && clampedFrame < lastFrame
              ? clampedFrame
              : Math.round(lastFrame / 2);
          keyframes = [
            { frame: 0, value: endVal, easing: "ease_in_out" as const },
            { frame: midFrame, value: midVal, easing: "ease_in_out" as const },
            { frame: lastFrame, value: endVal, easing: "ease_in_out" as const },
          ];
        }
        tracks.push({
          param,
          ...(param === "fx_mix" ? { targetFxId: targetFxId ?? null } : {}),
          keyframes,
        });
      }
      const nextDitherFade =
        idx >= 0
          ? syncDitherFadeOnKeyRelease(prev.timeline.ditherFade, param, frame)
          : prev.timeline.ditherFade;
      return {
        ...prev,
        timeline: {
          ...prev.timeline,
          tracks,
          ...(nextDitherFade !== prev.timeline.ditherFade
            ? { ditherFade: nextDitherFade }
            : {}),
        },
      };
    });

    const clampedFrame = Math.max(0, Math.min(lastFrame, frame));
    const targetF =
      existingTrack || lastFrame <= 0
        ? clampedFrame
        : lastFrame === 1
        ? 1
        : clampedFrame > 0 && clampedFrame < lastFrame
        ? clampedFrame
        : Math.round(lastFrame / 2);
    setSelectedKf({ param, targetFxId: targetFxId ?? null, frame: targetF });
    onSeekFrame(targetF);
  };

  const updateSelectedKey = (patch: Partial<Keyframe>) => {
    if (!activeKeyObj) return;
    const { param, targetFxId, kf } = activeKeyObj;
    const nextFrame = patch.frame !== undefined ? Math.max(0, Math.min(lastFrame, patch.frame)) : kf.frame;
    if (patch.frame !== undefined && nextFrame !== kf.frame) {
      const trNow = tl.tracks.find((t) => trackMatches(t, param, targetFxId));
      if (trNow?.keyframes.some((k) => k.frame === nextFrame)) {
        return;
      }
    }
    const editedContent = patch.value !== undefined || patch.easing !== undefined;
    onChangeConfig((prev) => {
      let moved = false;
      const nextTracks = prev.timeline.tracks.map((tr) => {
        if (!trackMatches(tr, param, targetFxId)) return tr;
        if (
          nextFrame !== kf.frame &&
          tr.keyframes.some((k) => k.frame === nextFrame)
        ) {
          return tr;
        }
        if (nextFrame !== kf.frame) moved = true;
        const others = tr.keyframes.filter((k) => k.frame !== kf.frame);
        return {
          ...tr,
          keyframes: [...others, { ...kf, ...patch, frame: nextFrame }].sort(
            (a, b) => a.frame - b.frame
          ),
        };
      });
      let nextDitherFade = moved
        ? syncDitherFadeOnKeyMove(prev.timeline.ditherFade, param, kf.frame, nextFrame)
        : prev.timeline.ditherFade;
      if (editedContent) {
        nextDitherFade = syncDitherFadeOnKeyRelease(nextDitherFade, param, nextFrame);
      }
      return {
        ...prev,
        timeline: {
          ...prev.timeline,
          tracks: nextTracks,
          ...(nextDitherFade !== prev.timeline.ditherFade
            ? { ditherFade: nextDitherFade }
            : {}),
        },
      };
    });
    setSelectedKf({ param, targetFxId, frame: nextFrame });
    if (patch.frame !== undefined) {
      onSeekFrame(nextFrame);
    }
  };

  const deleteSelectedKey = () => {
    if (!activeKeyObj) return;
    const { param, targetFxId, kf } = activeKeyObj;
    onChangeConfig((prev) => {
      const nextDitherFade = syncDitherFadeOnKeyRelease(
        prev.timeline.ditherFade,
        param,
        kf.frame
      );
      return {
        ...prev,
        timeline: {
          ...prev.timeline,
          tracks: prev.timeline.tracks
            .map((tr) =>
              !trackMatches(tr, param, targetFxId)
                ? tr
                : { ...tr, keyframes: tr.keyframes.filter((k) => k.frame !== kf.frame) }
            )
            .filter((tr) => tr.keyframes.length > 0),
          ...(nextDitherFade !== prev.timeline.ditherFade
            ? { ditherFade: nextDitherFade }
            : {}),
        },
      };
    });
    setSelectedKf(null);
  };

  const removeTrack = (param: AnimatableParam, targetFxId?: string | null) => {
    onChangeConfig((prev) => {
      let nextDitherFade = prev.timeline.ditherFade;
      if (nextDitherFade && (param === "brightness" || param === "scale")) {
        const nextB = param === "brightness" ? [] : nextDitherFade.brightnessFrames;
        const nextS = param === "scale" ? [] : nextDitherFade.scaleFrames;
        const nextRB = param === "brightness" ? [] : nextDitherFade.replacedBrightness;
        const nextRS = param === "scale" ? [] : nextDitherFade.replacedScale;
        nextDitherFade =
          nextB.length === 0 && nextS.length === 0
            ? null
            : {
                ...nextDitherFade,
                brightnessFrames: nextB,
                scaleFrames: nextS,
                replacedBrightness: nextRB,
                replacedScale: nextRS,
              };
      }
      return {
        ...prev,
        timeline: {
          ...prev.timeline,
          tracks: prev.timeline.tracks.filter(
            (tr) => !trackMatches(tr, param, targetFxId)
          ),
          ...(prev.timeline.ditherFade !== undefined ? { ditherFade: nextDitherFade } : {}),
        },
      };
    });
    if (selectedKf && trackMatches(selectedKf, param, targetFxId)) {
      setSelectedKf(null);
    }
  };

  // Auto-generate smooth overlapping crossfade Mix tracks across all enabled Post-FX layers
  const applyCrossfadeFxCascade = () => {
    const layers = config.effectStack.filter((l) => l.enabled);
    if (layers.length < 2) return;
    const start = tl.trimStart;
    const end = Math.max(start + 1, tl.trimEnd);
    const span = end - start;
    const n = layers.length;
    const seg = span / n;
    const xfade = Math.max(2, Math.round(seg * 0.35));

    const fxTracks = layers.map((layer, i) => {
      const segStart = Math.round(start + i * seg);
      const segEnd = i === n - 1 ? end : Math.round(start + (i + 1) * seg);
      const kfs: Keyframe[] = [];
      const pushKf = (frame: number, value: number) => {
        const clamped = Math.max(start, Math.min(end, frame));
        if (!kfs.some((k) => k.frame === clamped)) {
          kfs.push({ frame: clamped, value, easing: "ease_in_out" });
        }
      };

      if (i === 0) {
        pushKf(start, 1.0);
        pushKf(Math.max(start + 1, segEnd - xfade), 1.0);
        pushKf(Math.min(end, segEnd + xfade), 0.0);
        if (segEnd + xfade < end) pushKf(end, 0.0);
      } else if (i === n - 1) {
        pushKf(start, 0.0);
        pushKf(Math.max(start + 1, segStart - xfade), 0.0);
        pushKf(Math.min(end - 1, segStart + xfade), 1.0);
        pushKf(end, 1.0);
      } else {
        pushKf(start, 0.0);
        pushKf(Math.max(start + 1, segStart - xfade), 0.0);
        pushKf(Math.min(end - 1, segStart + xfade), 1.0);
        pushKf(Math.max(segStart + xfade + 1, segEnd - xfade), 1.0);
        pushKf(Math.min(end, segEnd + xfade), 0.0);
        if (segEnd + xfade < end) pushKf(end, 0.0);
      }
      kfs.sort((a, b) => a.frame - b.frame);
      return {
        param: "fx_mix" as const,
        targetFxId: layer.id,
        keyframes: kfs,
      };
    });

    const activeLayerIds = new Set(layers.map((l) => l.id));
    onChangeConfig((prev) => ({
      ...prev,
      timeline: {
        ...prev.timeline,
        tracks: [
          ...prev.timeline.tracks.filter(
            (t) => !(t.param === "fx_mix" && t.targetFxId && activeLayerIds.has(t.targetFxId))
          ),
          ...fxTracks,
        ],
      },
    }));
    setSelectedKf({
      param: "fx_mix",
      targetFxId: layers[0].id,
      frame: fxTracks[0].keyframes[1]?.frame ?? start,
    });
  };

  // Detect whether Dither In / Dither Out intro/outro fades are currently active
  const { hasDitherIn, hasDitherOut } = useMemo(
    () => detectDitherFadeFlags(config),
    [config]
  );

  // Infer fade duration from existing ditherFade frames if an older project omitted `fadeFrames`
  const activeFadeFrames = useMemo(
    () => inferDitherFadeFrames(config, fadeFrames),
    [config, fadeFrames]
  );

  // Non-destructively apply/toggle Dither In and/or Dither Out over a configurable transition window,
  // storing fade ownership & displaced user keyframes inside `timeline.ditherFade` so it stays
  // StrictMode-pure, survives timeline unmount/remount, and never leaks across projects.
  const rebuildDitherFades = (
    enableIn: boolean,
    enableOut: boolean,
    durFrames: number
  ) => {
    const start0 = Math.max(0, tl.trimStart);
    const end0 = Math.max(start0, tl.trimEnd);
    const span0 = end0 - start0;
    if (span0 < 1 && (enableIn || enableOut)) {
      return;
    }
    const effOut0 = span0 < 2 && enableIn ? false : enableOut;
    const maxSingle0 =
      enableIn && effOut0 ? Math.max(1, Math.floor(span0 / 2)) : Math.max(1, span0);
    const len0 =
      durFrames < 0 ? maxSingle0 : Math.max(1, Math.min(durFrames, maxSingle0));
    const focusFrame: number | null =
      span0 < 1
        ? null
        : enableIn
        ? Math.min(end0, start0 + len0)
        : effOut0
        ? Math.max(start0, end0 - len0)
        : null;

    onChangeConfig((prev) => {
      const stripped = stripDitherFadesFromConfig(prev);
      const includeBrightness = stripped.hadActiveFade ? stripped.hadBrightnessTrack : true;
      const includeScale = stripped.hadActiveFade ? stripped.hadScaleTrack : true;
      const { tracks, ditherFade } = applyDitherFadesToUserTracks(
        prev,
        stripped.otherTracks,
        stripped.baseBrightnessKfs,
        stripped.baseScaleKfs,
        enableIn,
        enableOut,
        durFrames,
        { includeBrightness, includeScale }
      );
      return {
        ...prev,
        timeline: {
          ...prev.timeline,
          tracks,
          ditherFade,
        },
      };
    });

    if (focusFrame !== null) {
      setSelectedKf({ param: "brightness", frame: focusFrame });
    } else if (
      selectedKf?.param === "brightness" ||
      selectedKf?.param === "scale"
    ) {
      setSelectedKf(null);
    }
  };

  const toggleDitherTransition = (kind: "in" | "out") => {
    const span = Math.max(0, tl.trimEnd - tl.trimStart);
    let nextIn = kind === "in" ? !hasDitherIn : hasDitherIn;
    let nextOut = kind === "out" ? !hasDitherOut : hasDitherOut;
    if (span < 1 && (nextIn || nextOut)) {
      return;
    }
    // On a 2-frame trim (span < 2), In and Out cannot both fit cleanly, so keep them mutually exclusive
    if (span < 2) {
      if (kind === "in" && nextIn) nextOut = false;
      if (kind === "out" && nextOut) nextIn = false;
    }
    rebuildDitherFades(nextIn, nextOut, activeFadeFrames);
  };

  const availableToAdd = PARAM_SPECS.filter(
    (s) => !tl.tracks.some((t) => t.param === s.id)
  );
  const availableFxMixTracks = config.effectStack
    .map((layer, idx) => ({ layer, idx }))
    .filter(
      ({ layer }) =>
        !tl.tracks.some((t) => t.param === "fx_mix" && t.targetFxId === layer.id)
    );
  const hasAnyAddableTrack =
    availableToAdd.length > 0 || availableFxMixTracks.length > 0;
  const hasFxCrossfade = tl.tracks.some((t) => t.param === "fx_mix");

  const playheadPct = (Math.min(currentFrame, maxFrame) / maxFrame) * 100;

  // Frame ruler ticks (start, 25%, 50%, 75%, end — aligned to exact diamond frame positions)
  const rulerTicks =
    lastFrame <= 0
      ? [{ pct: 0, frame: 1 }]
      : Array.from(
          new Set([0, 0.25, 0.5, 0.75, 1].map((r) => Math.round(r * lastFrame)))
        )
          .sort((a, b) => a - b)
          .map((f) => ({
            pct: (f / maxFrame) * 100,
            frame: f + 1,
          }));

  return (
    <section className="timeline-dock tl-nle">
      {/* Row 1: Transport + Temporal + Add Track + Export */}
      <div className="timeline-row">
        <div className="timeline-group">
          <button
            className="btn btn-icon btn-xs"
            onClick={() => onSeekFrame(Math.max(tl.trimStart, currentFrame - 1))}
            title="Previous frame"
          >
            <ChevronLeft size={13} />
          </button>
          <button
            className={`btn btn-xs ${isPlaying ? "btn-primary" : "btn-active"}`}
            onClick={onTogglePlay}
            disabled={!source}
            title="Play / Pause live timeline preview (Space)"
          >
            {isPlaying ? <Pause size={12} /> : <Play size={12} />}
            <span>{isPlaying ? "Pause" : "Play"}</span>
          </button>
          <button
            className="btn btn-icon btn-xs"
            onClick={() => onSeekFrame(Math.min(tl.trimEnd, currentFrame + 1))}
            title="Next frame"
          >
            <ChevronRight size={13} />
          </button>
          <span className="timeline-counter">
            F{String(currentFrame + 1).padStart(3, "0")} / {tl.totalFrames}
          </span>
          <DarkDropdown
            value={Number(tl.fps.toFixed(3))}
            title="Playback & export FPS"
            formatFallback={(fps) => `${fps} fps`}
            options={Array.from(new Set([12, 15, 24, 30, 60, Number(tl.fps.toFixed(3))]))
              .filter((fps) => fps > 0)
              .sort((a, b) => a - b)
              .map((fps) => ({
                value: fps,
                label: `${fps} fps`,
              }))}
            onChange={(fps) =>
              onChangeConfig((prev) => ({
                ...prev,
                timeline: { ...prev.timeline, fps },
              }))
            }
          />
          {!source?.isVideo && (
            <DarkDropdown
              value={tl.totalFrames}
              title="Still-image animation length"
              formatFallback={(n) => `${n} frames`}
              options={Array.from(new Set([24, 48, 72, 96, 120, 240, tl.totalFrames]))
                .filter((n) => n > 0)
                .sort((a, b) => a - b)
                .map((n) => ({
                  value: n,
                  label: `${n} frames`,
                }))}
              onChange={(total) => {
                if (total === tl.totalFrames) return;
                const nextEnd = Math.max(0, total - 1);
                onChangeConfig((prev) => {
                  if (prev.timeline.totalFrames === total) return prev;
                  const resized = resizeTimelineTracksWithFades(prev, nextEnd, activeFadeFrames);
                  return {
                    ...prev,
                    timeline: {
                      ...prev.timeline,
                      totalFrames: total,
                      trimStart: 0,
                      trimEnd: nextEnd,
                      tracks: resized.tracks,
                      ...(resized.ditherFade !== undefined
                        ? { ditherFade: resized.ditherFade }
                        : {}),
                    },
                  };
                });
                if (selectedKf && selectedKf.frame > nextEnd) {
                  setSelectedKf({ ...selectedKf, frame: nextEnd });
                }
                if (currentFrame >= total) {
                  onSeekFrame(nextEnd);
                }
              }}
            />
          )}

          {/* Force Seamless Loop Controls */}
          <DarkDropdown<LoopMode>
            value={tl.loopMode ?? "normal"}
            title="Loop mode for live playback and video/GIF export"
            options={[
              { value: "normal", label: "Loop: Linear" },
              { value: "seamless_crossfade", label: "Loop: Crossfade" },
              { value: "ping_pong", label: "Loop: Ping-Pong" },
            ]}
            onChange={(loopMode) =>
              onChangeConfig((prev) => ({
                ...prev,
                timeline: {
                  ...prev.timeline,
                  loopMode,
                  loopBlendFrames: prev.timeline.loopBlendFrames ?? 16,
                },
              }))
            }
          />
          {(tl.loopMode ?? "normal") === "seamless_crossfade" && (
            <DarkDropdown<number>
              value={tl.loopBlendFrames ?? 16}
              title="Crossfade overlap frames blending tail seamlessly into frame 1"
              options={[6, 8, 12, 16, 24, 32].map((b) => ({
                value: b,
                label: `Blend ${b}f`,
              }))}
              onChange={(loopBlendFrames) =>
                onChangeConfig((prev) => ({
                  ...prev,
                  timeline: { ...prev.timeline, loopBlendFrames },
                }))
              }
            />
          )}
          <button
            className="btn btn-xs"
            onClick={() => {
              if (onSnapLoop) {
                onSnapLoop();
              } else {
                onChangeConfig((prev) => snapConfigToSeamlessLoop(prev).config);
              }
            }}
            title="Snap all LFOs to LOOP sync, quantize FX/generator speeds to integer cycles, and close every keyframe track back to its start value"
          >
            <Repeat size={11} />
            <span>Snap Loop</span>
          </button>
        </div>

        {/* Temporal Variation Controls */}
        <div className="timeline-group">
          <button
            className={`btn btn-xs ${config.temporal.enabled ? "btn-active" : ""}`}
            onClick={() =>
              onChangeConfig((prev) => ({
                ...prev,
                temporal: { ...prev.temporal, enabled: !prev.temporal.enabled },
              }))
            }
            title="Toggle Temporal Variation"
          >
            <Waves size={12} />
            <span>Temporal: {config.temporal.enabled ? "ON" : "OFF"}</span>
          </button>

          {config.temporal.enabled && (
            <DarkDropdown
              value={config.temporal.pattern}
              title="Temporal Variation pattern"
              options={TEMPORAL_PATTERNS.map((p) => ({
                value: p.id,
                label: p.label,
              }))}
              onChange={(pattern) =>
                onChangeConfig((prev) => ({
                  ...prev,
                  temporal: { ...prev.temporal, pattern },
                }))
              }
            />
          )}
        </div>

        {/* Track Management & Export */}
        <div className="timeline-group">
          <div className="tl-dd-anchor" ref={addTrackRef}>
            <button
              ref={addTrackBtnRef}
              type="button"
              className="btn btn-xs btn-active"
              aria-expanded={addTrackOpen}
              aria-haspopup="menu"
              onClick={() => setAddTrackOpen((v) => !v)}
              disabled={!hasAnyAddableTrack}
              title="Add a keyframe animation track (Engine or FX Mix)"
            >
              <Plus size={11} />
              <span>Add Track</span>
            </button>
            {addTrackOpen && (
              <div className="tl-dd-menu tl-dd-right">
                {availableToAdd.map((spec) => (
                  <button
                    key={spec.id}
                    className="tl-dd-item"
                    onClick={() => {
                      upsertKeyframe(spec.id, currentFrame);
                      setAddTrackOpen(false);
                    }}
                  >
                    + {spec.label}
                  </button>
                ))}
                {availableFxMixTracks.map(({ layer, idx }) => (
                  <button
                    key={`fx_mix:${layer.id}`}
                    className="tl-dd-item"
                    onClick={() => {
                      upsertKeyframe("fx_mix", currentFrame, undefined, layer.id);
                      setAddTrackOpen(false);
                    }}
                  >
                    + FX{idx + 1} · {shortFxTrackName(layer.params.kind)} Mix
                  </button>
                ))}
              </div>
            )}
          </div>

          {config.effectStack.filter((l) => l.enabled).length >= 2 && (
            <button
              className={`btn btn-xs ${hasFxCrossfade ? "btn-active" : ""}`}
              onClick={applyCrossfadeFxCascade}
              title="Auto-create overlapping Wet/Dry Mix crossfade keyframes across your enabled Post-FX layers"
            >
              Crossfade FX
            </button>
          )}

          <button
            className={`btn btn-xs ${hasDitherIn ? "btn-active" : ""}`}
            disabled={tl.trimEnd <= tl.trimStart && !hasDitherIn}
            onClick={() => toggleDitherTransition("in")}
            title={
              tl.trimEnd <= tl.trimStart && !hasDitherIn
                ? "Dither In requires at least 2 frames"
                : hasDitherIn
                ? "Dither In active — click to remove intro reveal (or drag diamonds on timeline)"
                : "Add a non-destructive Dither In reveal at start of clip (keeps other tracks & Dither Out)"
            }
          >
            Dither In
          </button>
          <button
            className={`btn btn-xs ${hasDitherOut ? "btn-active" : ""}`}
            disabled={tl.trimEnd <= tl.trimStart && !hasDitherOut}
            onClick={() => toggleDitherTransition("out")}
            title={
              tl.trimEnd <= tl.trimStart && !hasDitherOut
                ? "Dither Out requires at least 2 frames"
                : hasDitherOut
                ? "Dither Out active — click to remove outro dissolve (or drag diamonds on timeline)"
                : "Add a non-destructive Dither Out dissolve at end of clip (keeps other tracks & Dither In)"
            }
          >
            Dither Out
          </button>
          {(hasDitherIn || hasDitherOut) && (
            <DarkDropdown
              value={activeFadeFrames}
              title="Dither In / Out transition duration"
              formatFallback={(d) => (d < 0 ? "Fade Full" : `Fade ${d}f`)}
              options={[
                ...Array.from(
                  new Set([6, 12, 18, 24, 36, ...(activeFadeFrames > 0 ? [activeFadeFrames] : [])])
                )
                  .sort((a, b) => a - b)
                  .map((d) => ({ value: d, label: `Fade ${d}f` })),
                { value: -1, label: "Fade Full" },
              ]}
              onChange={(dur) => {
                setFadeFrames(dur);
                rebuildDitherFades(hasDitherIn, hasDitherOut, dur);
              }}
            />
          )}

          {tl.tracks.length > 0 && (
            <button
              className="btn btn-icon btn-xs"
              title="Clear all keyframe tracks"
              onClick={() => {
                onChangeConfig((prev) => ({
                  ...prev,
                  timeline: { ...prev.timeline, tracks: [], ditherFade: null },
                }));
                setSelectedKf(null);
              }}
            >
              <Trash2 size={11} />
            </button>
          )}

          <button
            className={`btn btn-xs ${showModulators || (tl.modulators?.length ?? 0) > 0 ? "btn-active" : ""}`}
            onClick={() => setShowModulators((v) => !v)}
            title="Toggle LFO & Audio Modulator patch strip"
          >
            <Activity size={11} />
            <span>MODS ({tl.modulators?.length ?? 0})</span>
          </button>

          <button
            className={`btn btn-xs ${audioTrack ? "btn-active" : ""}`}
            onClick={audioTrack ? onClearAudio : onImportAudio}
            title={
              audioTrack
                ? `Audio loaded: ${audioTrack.name} (click to clear)`
                : "Import audio track (.mp3/.wav/.flac) for beat-reactive modulation"
            }
          >
            <Music size={11} />
            <span>{audioTrack ? "AUDIO ×" : "AUDIO"}</span>
          </button>

          {lastAnimExport && (
            <button
              className="btn btn-primary btn-xs"
              onClick={onQuickReExportAnim}
              disabled={!source || isAnimExporting}
              title={`1-click re-export ${lastAnimExport.format.toUpperCase()} → ${lastAnimExport.path}`}
            >
              <Zap size={11} />
              <span>
                {isAnimExporting
                  ? "Rendering…"
                  : `Re-Export ${lastAnimExport.format === "png_sequence" ? "PNG" : lastAnimExport.format.toUpperCase()}`}
              </span>
            </button>
          )}

          <button
            className={`btn btn-xs ${lastAnimExport ? "" : "btn-primary"}`}
            onClick={onOpenAnimExport}
            disabled={!source}
            title="Choose video/GIF format, range & destination (Ctrl+Shift+E)"
          >
            <Film size={12} />
            <span>{lastAnimExport ? "Video…" : "Export Video"}</span>
          </button>
        </div>
      </div>

      {/* Row 2: Interactive Multi-Track Keyframe Lanes + Scrubbable Ruler */}
      <div className="tl-nle-grid">
        {/* Top Ruler Row */}
        <div className="tl-nle-head-cell">TRACKS ({tl.tracks.length})</div>
        <div
          className="tl-nle-ruler"
          onPointerDown={startScrub}
          title="Click or drag ruler to scrub playhead · Green bar indicates RAM-cached frames"
        >
          {cachedFrames && cachedFrames.size > 0 && (
            <div className="tl-cache-strip" aria-hidden="true">
              {Array.from({ length: Math.min(tl.totalFrames, 120) }, (_, i) => {
                const cells = Math.min(tl.totalFrames, 120);
                const fIdx = Math.min(
                  tl.totalFrames - 1,
                  Math.floor((i / cells) * tl.totalFrames)
                );
                return (
                  <span
                    key={i}
                    className={`tl-cache-cell ${cachedFrames.has(fIdx) ? "is-cached" : ""}`}
                  />
                );
              })}
            </div>
          )}
          {audioTrack && audioTrack.envelopes.length > 0 && (
            <div className="tl-audio-wave" aria-hidden="true">
              {Array.from({ length: 64 }, (_, i) => {
                const idx = Math.min(
                  audioTrack.envelopes.length - 1,
                  Math.floor((i / 64) * audioTrack.envelopes.length)
                );
                const env = audioTrack.envelopes[idx];
                const pct = Math.max(8, Math.round(env.rms * 100));
                return (
                  <span
                    key={i}
                    className="tl-wave-bar"
                    style={{ height: `${pct}%` }}
                  />
                );
              })}
            </div>
          )}
          {rulerTicks.map((tk) => (
            <span
              key={tk.frame}
              className="tl-ruler-tick"
              style={{ left: `${tk.pct}%` }}
            >
              F{tk.frame}
            </span>
          ))}
          <div className="tl-playhead-cap" style={{ left: `${playheadPct}%` }} />
        </div>

        {/* Empty State Quick-Add Row OR Track Rows */}
        {tl.tracks.length === 0 ? (
          <>
            <div className="tl-nle-empty-label">KEYFRAMES</div>
            <div
              className="tl-nle-empty-lane"
              onPointerDown={(e) => {
                if ((e.target as HTMLElement).closest("button")) return;
                startScrub(e);
              }}
            >
              <div className="tl-playhead-line" style={{ left: `${playheadPct}%` }} />
              <span className="tl-empty-hint">Animate a parameter:</span>
              {PARAM_SPECS.slice(0, 5).map((s) => (
                <button
                  key={s.id}
                  className="tl-quick-track-btn"
                  onClick={() => upsertKeyframe(s.id, currentFrame)}
                >
                  + {s.label}
                </button>
              ))}
            </div>
          </>
        ) : (
          tl.tracks.map((track) => {
            const spec = resolveTrackSpec(track.param, track.targetFxId, config);
            const curVal =
              sampleTrackValue(track.keyframes, currentFrame) ?? spec.read(config);
            const hasKeyHere = track.keyframes.some((k) => k.frame === currentFrame);
            const sortedKfs = [...track.keyframes].sort((a, b) => a.frame - b.frame);
            const firstPct = sortedKfs.length > 0 ? (sortedKfs[0].frame / maxFrame) * 100 : 0;
            const lastPct =
              sortedKfs.length > 0
                ? (sortedKfs[sortedKfs.length - 1].frame / maxFrame) * 100
                : 0;

            return (
              <div
                key={trackKey(track.param, track.targetFxId)}
                className="tl-nle-row-contents"
              >
                {/* Left Track Header */}
                <div className="tl-nle-track-hdr">
                  <span className="tl-track-name" title={spec.label}>
                    {spec.label}
                  </span>
                  <span className="tl-track-val">{spec.format(curVal)}</span>
                  <button
                    className={`tl-kf-drop-btn ${hasKeyHere ? "is-on" : ""}`}
                    title={
                      hasKeyHere
                        ? `Keyframe exists at F${currentFrame + 1} (click to select)`
                        : `Drop keyframe at F${currentFrame + 1}`
                    }
                    onClick={() => {
                      if (hasKeyHere) {
                        setSelectedKf({
                          param: track.param,
                          targetFxId: track.targetFxId ?? null,
                          frame: currentFrame,
                        });
                      } else {
                        upsertKeyframe(
                          track.param,
                          currentFrame,
                          undefined,
                          track.targetFxId
                        );
                      }
                    }}
                  >
                    <Diamond size={10} />
                  </button>
                  <button
                    className="tl-track-del-btn"
                    title={`Remove ${spec.label} track`}
                    onClick={() => removeTrack(track.param, track.targetFxId)}
                  >
                    <X size={11} />
                  </button>
                </div>

                {/* Right Track Lane with Draggable Keyframe Diamonds */}
                <div
                  className="tl-nle-lane"
                  onPointerDown={(e) => {
                    if ((e.target as HTMLElement).closest(".tl-kf-node")) return;
                    startScrub(e);
                  }}
                  onDoubleClick={(e) => {
                    const rect = e.currentTarget.getBoundingClientRect();
                    const ratio = Math.max(0, Math.min(1, (e.clientX - rect.left) / Math.max(1, rect.width)));
                    upsertKeyframe(
                      track.param,
                      Math.round(ratio * lastFrame),
                      undefined,
                      track.targetFxId
                    );
                  }}
                  title="Double-click lane to add keyframe · Drag diamonds left/right to move"
                >
                  {sortedKfs.length >= 2 && (
                    <div
                      className="tl-kf-span"
                      style={{
                        left: `${firstPct}%`,
                        width: `${Math.max(0, lastPct - firstPct)}%`,
                      }}
                    />
                  )}

                  <div className="tl-playhead-line" style={{ left: `${playheadPct}%` }} />

                  {sortedKfs.map((kf) => {
                    const isSel =
                      selectedKf !== null &&
                      trackMatches(selectedKf, track.param, track.targetFxId) &&
                      selectedKf.frame === kf.frame;
                    const pct = (kf.frame / maxFrame) * 100;
                    return (
                      <button
                        key={kf.frame}
                        type="button"
                        className={`tl-kf-node ${isSel ? "is-selected" : ""}`}
                        style={{ left: `${pct}%` }}
                        title={`${spec.label} = ${spec.format(kf.value)} @ F${kf.frame + 1} (${kf.easing}) — Click to edit, drag to move`}
                        onClick={(e) => {
                          e.stopPropagation();
                          setSelectedKf({
                            param: track.param,
                            targetFxId: track.targetFxId ?? null,
                            frame: kf.frame,
                          });
                          onSeekFrame(kf.frame);
                        }}
                        onPointerDown={(e) => {
                          if (e.button !== 0) return;
                          e.preventDefault();
                          e.stopPropagation();
                          const lane = e.currentTarget.parentElement;
                          if (!lane) return;
                          setSelectedKf({
                            param: track.param,
                            targetFxId: track.targetFxId ?? null,
                            frame: kf.frame,
                          });
                          onSeekFrame(kf.frame);
                          dragRef.current = {
                            kind: "key",
                            param: track.param,
                            targetFxId: track.targetFxId ?? null,
                            origFrame: kf.frame,
                            curFrame: kf.frame,
                            rect: lane.getBoundingClientRect(),
                          };
                          document.body.classList.add("is-scrubbing");
                        }}
                      />
                    );
                  })}
                </div>
              </div>
            );
          })
        )}
      </div>

      {/* Row 3: Selected Keyframe Inspector Bar (direct value, frame, easing & delete) */}
      {activeKeyObj && (
        <div className="tl-kf-inspector">
          <div className="tl-kfi-badge">
            <Diamond size={10} />
            <span>
              {activeKeyObj.spec.label.toUpperCase()} @ F{activeKeyObj.kf.frame + 1}
            </span>
          </div>

          <div className="tl-kfi-group">
            <span className="tl-kfi-lbl">FRAME</span>
            <button
              className="tl-kfi-nudge"
              onClick={() => updateSelectedKey({ frame: activeKeyObj.kf.frame - 1 })}
              disabled={activeKeyObj.kf.frame <= 0}
            >
              −
            </button>
            <span className="tl-kfi-num">{activeKeyObj.kf.frame + 1}</span>
            <button
              className="tl-kfi-nudge"
              onClick={() => updateSelectedKey({ frame: activeKeyObj.kf.frame + 1 })}
              disabled={activeKeyObj.kf.frame >= lastFrame}
            >
              +
            </button>
          </div>

          <label className="tl-kfi-slider">
            <span className="tl-kfi-lbl">VALUE</span>
            <input
              type="range"
              min={activeKeyObj.spec.min}
              max={activeKeyObj.spec.max}
              step={activeKeyObj.spec.step}
              value={activeKeyObj.kf.value}
              onChange={(e) =>
                updateSelectedKey({ value: parseFloat(e.target.value) })
              }
            />
            <span className="tl-kfi-num">
              {activeKeyObj.spec.format(activeKeyObj.kf.value)}
            </span>
          </label>

          <div className="tl-kfi-group">
            <span className="tl-kfi-lbl">EASE</span>
            {EASINGS.map((es) => (
              <button
                key={es.id}
                className={`tl-kfi-ease ${
                  activeKeyObj.kf.easing === es.id ? "is-on" : ""
                }`}
                onClick={() => updateSelectedKey({ easing: es.id })}
              >
                {es.label}
              </button>
            ))}
          </div>

          <button
            className="tl-kfi-del"
            onClick={deleteSelectedKey}
            title="Delete selected keyframe"
          >
            <Trash2 size={11} />
            <span>Delete Key</span>
          </button>
        </div>
      )}

      {/* Row 4: Collapsible Modular LFO & Audio-Reactive Patch Strip */}
      {showModulators && (
        <div className="tl-mod-strip">
          <div className="tl-mod-hdr">
            <span className="tl-mod-title">
              <Activity size={11} /> MODULATORS ({tl.modulators?.length ?? 0})
            </span>
            <div className="tl-mod-actions">
              <button
                className="btn btn-xs btn-active"
                onClick={() => {
                  const id = `mod_${Date.now().toString(36)}`;
                  const nextMod: Modulator = {
                    id,
                    enabled: true,
                    source: {
                      kind: "lfo",
                      waveform: "sine",
                      sync: "loop_cycles",
                      rate: 1,
                      bpm: 120,
                      phase: 0,
                    },
                    target:
                      config.effectStack.length > 0
                        ? { kind: "effect_param", layerIndex: 0, param: "primary" }
                        : { kind: "param", param: "contrast" },
                    depth: 0.45,
                    bias: 0,
                  };
                  onChangeConfig((prev) => ({
                    ...prev,
                    timeline: {
                      ...prev.timeline,
                      modulators: [...(prev.timeline.modulators ?? []), nextMod],
                    },
                  }));
                }}
              >
                <Plus size={10} /> LFO
              </button>
              <button
                className="btn btn-xs"
                onClick={() => {
                  const id = `aud_${Date.now().toString(36)}`;
                  const nextMod: Modulator = {
                    id,
                    enabled: true,
                    source: {
                      kind: "audio",
                      band: "bass",
                      gain: 1.2,
                      smooth: 0.25,
                    },
                    target:
                      config.effectStack.length > 0
                        ? { kind: "effect_param", layerIndex: 0, param: "primary" }
                        : { kind: "param", param: "brightness" },
                    depth: 0.55,
                    bias: 0,
                  };
                  onChangeConfig((prev) => ({
                    ...prev,
                    timeline: {
                      ...prev.timeline,
                      modulators: [...(prev.timeline.modulators ?? []), nextMod],
                    },
                  }));
                }}
              >
                <Music size={10} /> AUDIO
              </button>
            </div>
          </div>

          {(tl.modulators ?? []).length === 0 ? (
            <div className="tl-mod-empty">
              Patch an LFO or Audio band to automatically drive contrast, glitch, plotter draw, or any Post-FX knob across the timeline.
            </div>
          ) : (
            <div className="tl-mod-list">
              {(tl.modulators ?? []).map((mod) => {
                const updateMod = (updater: (m: Modulator) => Modulator) => {
                  onChangeConfig((prev) => ({
                    ...prev,
                    timeline: {
                      ...prev.timeline,
                      modulators: (prev.timeline.modulators ?? []).map((item) =>
                        item.id === mod.id ? updater(item) : item
                      ),
                    },
                  }));
                };
                const removeMod = () => {
                  onChangeConfig((prev) => ({
                    ...prev,
                    timeline: {
                      ...prev.timeline,
                      modulators: (prev.timeline.modulators ?? []).filter(
                        (item) => item.id !== mod.id
                      ),
                    },
                  }));
                };
                const targetVal =
                  mod.target.kind === "param"
                    ? `p:${mod.target.param}`
                    : `fx:${mod.target.layerIndex}:${mod.target.param}`;

                return (
                  <div
                    key={mod.id}
                    className={`tl-mod-row ${mod.enabled ? "" : "is-off"}`}
                  >
                    <button
                      className={`rk-chip-btn ${mod.enabled ? "is-on" : ""}`}
                      onClick={() => updateMod((m) => ({ ...m, enabled: !m.enabled }))}
                    >
                      {mod.source.kind === "lfo" ? "LFO" : "AUD"}
                    </button>

                    <svg className="tl-mod-scope" viewBox="0 0 56 20" width="56" height="20">
                      <line x1="0" y1="10" x2="56" y2="10" stroke="rgba(255,255,255,0.12)" strokeWidth="1" />
                      <polyline
                        fill="none"
                        stroke={mod.source.kind === "lfo" ? "#d0ff44" : "#ff845c"}
                        strokeWidth="1.5"
                        points={evalModSparkline(mod, tl.totalFrames, tl.fps, audioTrack)}
                      />
                    </svg>

                    {mod.source.kind === "lfo" ? (
                      <>
                        <select
                          className="rk-mini-sel"
                          value={mod.source.waveform}
                          onChange={(e) => {
                            const waveform = e.target.value as LfoWaveform;
                            updateMod((m) =>
                              m.source.kind === "lfo"
                                ? { ...m, source: { ...m.source, waveform } }
                                : m
                            );
                          }}
                        >
                          {LFO_WAVEFORMS.map((w) => (
                            <option key={w.id} value={w.id}>
                              {w.label}
                            </option>
                          ))}
                        </select>
                        <select
                          className="rk-mini-sel"
                          value={mod.source.sync}
                          onChange={(e) => {
                            const sync = e.target.value as LfoSync;
                            updateMod((m) =>
                              m.source.kind === "lfo"
                                ? { ...m, source: { ...m.source, sync } }
                                : m
                            );
                          }}
                        >
                          {LFO_SYNCS.map((s) => (
                            <option key={s.id} value={s.id}>
                              {s.label}
                            </option>
                          ))}
                        </select>
                        <label className="tl-mod-slider" title="Rate / Cycles">
                          <span>{mod.source.rate.toFixed(1)}×</span>
                          <input
                            type="range"
                            min={0.25}
                            max={8}
                            step={0.25}
                            value={mod.source.rate}
                            onChange={(e) => {
                              const rate = parseFloat(e.target.value);
                              updateMod((m) =>
                                m.source.kind === "lfo"
                                  ? { ...m, source: { ...m.source, rate } }
                                  : m
                              );
                            }}
                          />
                        </label>
                      </>
                    ) : (
                      <>
                        <select
                          className="rk-mini-sel"
                          value={mod.source.band}
                          onChange={(e) => {
                            const band = e.target.value as AudioBand;
                            updateMod((m) =>
                              m.source.kind === "audio"
                                ? { ...m, source: { ...m.source, band } }
                                : m
                            );
                          }}
                        >
                          {AUDIO_BANDS.map((b) => (
                            <option key={b.id} value={b.id}>
                              {b.label}
                            </option>
                          ))}
                        </select>
                        <label className="tl-mod-slider" title="Audio Input Gain">
                          <span>G {mod.source.gain.toFixed(1)}</span>
                          <input
                            type="range"
                            min={0.2}
                            max={3.5}
                            step={0.1}
                            value={mod.source.gain}
                            onChange={(e) => {
                              const gain = parseFloat(e.target.value);
                              updateMod((m) =>
                                m.source.kind === "audio"
                                  ? { ...m, source: { ...m.source, gain } }
                                  : m
                              );
                            }}
                          />
                        </label>
                      </>
                    )}

                    <span className="tl-mod-arrow">→</span>

                    <select
                      className="rk-mini-sel"
                      value={targetVal}
                      onChange={(e) => {
                        const v = e.target.value;
                        if (v.startsWith("p:")) {
                          updateMod((m) => ({
                            ...m,
                            target: { kind: "param", param: v.slice(2) as AnimatableParam },
                          }));
                        } else if (v.startsWith("fx:")) {
                          const [, li, slot] = v.split(":");
                          updateMod((m) => ({
                            ...m,
                            target: {
                              kind: "effect_param",
                              layerIndex: parseInt(li, 10),
                              param: slot as EffectModParam,
                            },
                          }));
                        }
                      }}
                    >
                      <optgroup label="Engine Params">
                        {PARAM_SPECS.map((ps) => (
                          <option key={ps.id} value={`p:${ps.id}`}>
                            {ps.label}
                          </option>
                        ))}
                      </optgroup>
                      {config.effectStack.length > 0 && (
                        <optgroup label="Post-FX Stack">
                          {config.effectStack.flatMap((layer, idx) =>
                            FX_MOD_SLOTS.map((slot) => (
                              <option
                                key={`${layer.id}_${slot.id}`}
                                value={`fx:${idx}:${slot.id}`}
                              >
                                FX{idx + 1} {layer.params.kind.toUpperCase()} · {slot.label}
                              </option>
                            ))
                          )}
                        </optgroup>
                      )}
                    </select>

                    <label className="tl-mod-slider" title="Modulation Depth">
                      <span>{Math.round(mod.depth * 100)}%</span>
                      <input
                        type="range"
                        min={-1}
                        max={1}
                        step={0.05}
                        value={mod.depth}
                        onChange={(e) =>
                          updateMod((m) => ({ ...m, depth: parseFloat(e.target.value) }))
                        }
                      />
                    </label>

                    <button
                      className="tl-track-del-btn"
                      title="Remove modulator"
                      onClick={removeMod}
                    >
                      <X size={11} />
                    </button>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      )}
    </section>
  );
}
