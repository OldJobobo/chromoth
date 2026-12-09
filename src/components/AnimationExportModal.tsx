import { useEffect, useMemo, useState } from "react";
import { Check, Film, FolderOpen, X, Zap } from "lucide-react";
import type {
  AnimationExportFormat,
  HwEncodeMode,
  HwVideoProbe,
  LastAnimExport,
  LoopMode,
  PipelineConfig,
  SourceInfo,
} from "../types";
import { effectiveLoopFrameCount } from "../lib/loopUtils";
import { getHwVideoProbe } from "../lib/tauriBridge";
import { useModalDismiss } from "../lib/useDismissableLayer";

interface AnimationExportModalProps {
  source: SourceInfo;
  config: PipelineConfig;
  isExporting: boolean;
  lastExport: LastAnimExport | null;
  onClose: () => void;
  onSwitchToStill: () => void;
  onChangeLoopSettings: (loopMode: LoopMode, loopBlendFrames: number) => void;
  onExport: (
    format: AnimationExportFormat,
    fps: number,
    startFrame: number,
    endFrame: number,
    directPath?: string,
    hwEncode?: HwEncodeMode
  ) => void;
}

const FORMATS: {
  id: AnimationExportFormat;
  label: string;
  ext: string;
  desc: string;
}[] = [
  { id: "mp4", label: "MP4 (H.264)", ext: "MP4", desc: "High-quality H.264 video via FFmpeg" },
  { id: "webm", label: "WebM (VP9)", ext: "WEBM", desc: "Web-optimized VP9 video" },
  { id: "gif", label: "Animated GIF", ext: "GIF", desc: "Crisp palettegen GIF without extra blur" },
  {
    id: "png_sequence",
    label: "PNG Sequence",
    ext: "PNG×N",
    desc: "Lossless numbered PNG frames preserving alpha",
  },
];

function formatShortLabel(fmt: AnimationExportFormat): string {
  switch (fmt) {
    case "mp4":
      return "MP4";
    case "webm":
      return "WebM";
    case "gif":
      return "GIF";
    case "png_sequence":
      return "PNG Seq";
  }
}

/**
 * Given a previous export path and a newly selected format, swap the file extension
 * cleanly (unless switching to/from png_sequence folder) so 1-click re-export works
 * seamlessly even when toggling MP4 <-> GIF <-> WebM.
 */
function adaptPathForFormat(
  last: LastAnimExport | null,
  targetFmt: AnimationExportFormat
): string | null {
  if (!last?.path) return null;
  if (targetFmt === "png_sequence") {
    return last.format === "png_sequence" ? last.path : null;
  }
  if (last.format === "png_sequence") {
    return null;
  }
  const replaced = last.path.replace(/\.(mp4|webm|gif)$/i, `.${targetFmt}`);
  return replaced.endsWith(`.${targetFmt}`) ? replaced : `${last.path}.${targetFmt}`;
}

function basename(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

export function AnimationExportModal({
  source,
  config,
  isExporting,
  lastExport,
  onClose,
  onSwitchToStill,
  onChangeLoopSettings,
  onExport,
}: AnimationExportModalProps) {
  const [format, setFormat] = useState<AnimationExportFormat>(
    lastExport?.format ?? "mp4"
  );
  const [fps, setFps] = useState<number>(() => Number(config.timeline.fps.toFixed(3)));
  const [startFrame, setStartFrame] = useState<number>(config.timeline.trimStart);
  const [endFrame, setEndFrame] = useState<number>(config.timeline.trimEnd);
  const [hwEncode, setHwEncode] = useState<HwEncodeMode>("auto");
  const [hwProbe, setHwProbe] = useState<HwVideoProbe | null>(null);

  useEffect(() => {
    let alive = true;
    getHwVideoProbe()
      .then((p) => {
        if (alive) setHwProbe(p);
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, []);

  const loopMode: LoopMode = config.timeline.loopMode ?? "normal";
  const loopBlendFrames: number = config.timeline.loopBlendFrames ?? 16;

  // Background video renders run in the corner HUD, so this dialog stays safely dismissible via X, Close, Escape, or backdrop.
  const { backdropProps, dialogRef } = useModalDismiss({ onClose, disabled: false });

  const frameCount = effectiveLoopFrameCount(
    startFrame,
    endFrame,
    loopMode,
    loopBlendFrames,
    source.isVideo
  );
  const durationSec = (frameCount / Math.max(1, fps)).toFixed(2);
  const quickPath = useMemo(
    () => adaptPathForFormat(lastExport, format),
    [lastExport, format]
  );

  return (
    <div className="modal-backdrop" {...backdropProps}>
      <div
        ref={dialogRef}
        tabIndex={-1}
        className="modal-card modal-card-wide exp-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="anim-export-modal-title"
      >
        <div className="exp-modal-hdr">
          <div className="exp-modal-title-wrap">
            <Film size={15} className="exp-modal-icon" />
            <h2 id="anim-export-modal-title" className="modal-title">
              Export Studio
            </h2>
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <div className="exp-mode-tabs" role="tablist">
              <button
                type="button"
                role="tab"
                aria-selected="false"
                className="exp-mode-tab"
                onClick={onSwitchToStill}
              >
                Still / Vector / Text
              </button>
              <button type="button" role="tab" aria-selected="true" className="exp-mode-tab is-active">
                Video / GIF / Seq
              </button>
            </div>
            <button
              type="button"
              className="btn btn-icon btn-xs"
              onClick={onClose}
              title="Close (Esc)"
              aria-label="Close export modal"
            >
              <X size={13} />
            </button>
          </div>
        </div>
        <div className="exp-modal-meta" style={{ alignSelf: "flex-start" }}>
          {source.width}×{source.height} · {frameCount}f @ {fps}fps ({durationSec}s)
        </div>

        <div className="exp-fmt-grid" role="radiogroup" aria-label="Export format">
          {FORMATS.map((f) => {
            const selected = format === f.id;
            return (
              <button
                key={f.id}
                type="button"
                role="radio"
                aria-checked={selected}
                className={`exp-fmt-card ${selected ? "is-selected" : ""}`}
                onClick={() => setFormat(f.id)}
              >
                <div className="exp-fmt-top">
                  <span className="exp-fmt-led" aria-hidden="true" />
                  <span className="exp-fmt-name">{f.label}</span>
                  {selected ? (
                    <span className="exp-fmt-check">
                      <Check size={11} strokeWidth={3} />
                      <span>SELECTED</span>
                    </span>
                  ) : (
                    <span className="exp-fmt-ext">{f.ext}</span>
                  )}
                </div>
                <span className="exp-fmt-desc">{f.desc}</span>
              </button>
            );
          })}
        </div>

        <div className="form-row-2">
          <label className="control-row" style={{ flex: 1 }}>
            <div className="control-label-line">
              <span>Start Frame</span>
              <span className="control-value">{startFrame + 1}</span>
            </div>
            <input
              type="range"
              min={0}
              max={Math.max(0, config.timeline.totalFrames - 1)}
              value={startFrame}
              onChange={(e) => {
                const v = parseInt(e.target.value, 10);
                setStartFrame(v);
                if (v > endFrame) setEndFrame(v);
              }}
            />
          </label>
          <label className="control-row" style={{ flex: 1 }}>
            <div className="control-label-line">
              <span>End Frame</span>
              <span className="control-value">{endFrame + 1}</span>
            </div>
            <input
              type="range"
              min={startFrame}
              max={Math.max(0, config.timeline.totalFrames - 1)}
              value={endFrame}
              onChange={(e) => setEndFrame(parseInt(e.target.value, 10))}
            />
          </label>
        </div>

        <label className="control-row">
          <div className="control-label-line">
            <span>Export Frame Rate</span>
            <span className="control-value">{fps} fps</span>
          </div>
          <input
            type="range"
            min={6}
            max={60}
            step="any"
            value={fps}
            onChange={(e) => {
              const raw = parseFloat(e.target.value);
              if (!Number.isFinite(raw)) return;
              // Keep exact fractional fps untouched unless user moves to a new position; snap drag to whole fps
              const rounded = Math.round(raw);
              setFps(Math.max(6, Math.min(60, rounded)));
            }}
            onKeyDown={(e) => {
              if (e.key === "ArrowRight" || e.key === "ArrowUp") {
                e.preventDefault();
                setFps((prev) => Number(Math.min(60, prev + 1).toFixed(3)));
              } else if (e.key === "ArrowLeft" || e.key === "ArrowDown") {
                e.preventDefault();
                setFps((prev) => Number(Math.max(6, prev - 1).toFixed(3)));
              }
            }}
          />
        </label>

        <div className="control-row">
          <div className="control-label-line">
            <span>Loop Mode</span>
            <span className="control-value">
              {loopMode === "seamless_crossfade"
                ? `Seamless Crossfade (${loopBlendFrames}f overlap)`
                : loopMode === "ping_pong"
                ? "Ping-Pong (Forward + Reverse)"
                : "Linear"}
            </span>
          </div>
          <div className="upscale-grid" style={{ gridTemplateColumns: "repeat(3, 1fr)" }}>
            {(
              [
                ["normal", "Linear"],
                ["seamless_crossfade", "Seamless Crossfade"],
                ["ping_pong", "Ping-Pong"],
              ] as [LoopMode, string][]
            ).map(([id, label]) => (
              <button
                type="button"
                key={id}
                className={`mode-pill ${loopMode === id ? "active" : ""}`}
                onClick={() => onChangeLoopSettings(id, loopBlendFrames)}
              >
                {label}
              </button>
            ))}
          </div>
          {loopMode === "seamless_crossfade" && (
            <label className="control-row" style={{ marginTop: 4 }}>
              <div className="control-label-line">
                <span>Seam Crossfade Overlap</span>
                <span className="control-value">{loopBlendFrames} frames</span>
              </div>
              <input
                type="range"
                min={4}
                max={48}
                step={2}
                value={loopBlendFrames}
                onChange={(e) =>
                  onChangeLoopSettings(loopMode, parseInt(e.target.value, 10))
                }
              />
            </label>
          )}
        </div>

        {format === "mp4" && (
          <div className="control-row">
            <div className="control-label-line">
              <span>H.264 Encoder</span>
              <span className="control-value">
                {hwEncode === "off"
                  ? "CPU libx264 (archival)"
                  : hwProbe?.hardwareAvailable
                  ? hwProbe.label
                  : "Auto (CPU libx264 fallback)"}
              </span>
            </div>
            <div className="upscale-grid" style={{ gridTemplateColumns: "repeat(2, 1fr)" }}>
              <button
                type="button"
                className={`mode-pill ${hwEncode === "auto" ? "active" : ""}`}
                onClick={() => setHwEncode("auto")}
              >
                Auto Hardware
              </button>
              <button
                type="button"
                className={`mode-pill ${hwEncode === "off" ? "active" : ""}`}
                onClick={() => setHwEncode("off")}
              >
                Software x264
              </button>
            </div>
          </div>
        )}

        {quickPath && (
          <div className="exp-dest-bar" title={quickPath}>
            <span className="exp-dest-lbl">TARGET</span>
            <span className="exp-dest-path">{basename(quickPath)}</span>
            <span className="exp-dest-full">{quickPath}</span>
          </div>
        )}

        {isExporting && (
          <div className="algo-desc">
            An export is already rendering in the background — watch or cancel it from the progress bar in the bottom corner.
          </div>
        )}

        <div className="modal-actions exp-modal-actions">
          <button type="button" className="btn" onClick={onClose}>
            Close
          </button>

          {quickPath ? (
            <>
              <button
                type="button"
                className="btn"
                disabled={isExporting}
                onClick={() => onExport(format, fps, startFrame, endFrame, undefined, hwEncode)}
                title="Pick a different output filename or folder"
              >
                <FolderOpen size={13} />
                <span>Save As…</span>
              </button>
              <button
                type="button"
                className="btn btn-primary"
                disabled={isExporting}
                onClick={() => onExport(format, fps, startFrame, endFrame, quickPath, hwEncode)}
                title={`Overwrite ${quickPath} directly (no file dialog)`}
              >
                <Zap size={13} />
                <span>Export {formatShortLabel(format)}</span>
              </button>
            </>
          ) : (
            <button
              type="button"
              className="btn btn-primary"
              disabled={isExporting}
              onClick={() => onExport(format, fps, startFrame, endFrame, undefined, hwEncode)}
            >
              <FolderOpen size={13} />
              <span>Choose Destination &amp; Export {formatShortLabel(format)}</span>
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
