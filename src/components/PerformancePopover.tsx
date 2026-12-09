import { useEffect, useRef } from "react";
import type { ComputeBackend, GpuBackendInfo, HwVideoProbe, PreviewQualityTier } from "../types";

interface PerformancePopoverProps {
  gpuInfo: GpuBackendInfo | null;
  hwVideoProbe: HwVideoProbe | null;
  previewTier: PreviewQualityTier;
  renderMs: number | null;
  onChangeBackend: (backend: ComputeBackend) => void;
  onChangePreviewTier: (tier: PreviewQualityTier) => void;
  onClearVram: () => void;
  onClose: () => void;
}

export function PerformancePopover({
  gpuInfo,
  hwVideoProbe,
  previewTier,
  renderMs,
  onChangeBackend,
  onChangePreviewTier,
  onClearVram,
  onClose,
}: PerformancePopoverProps) {
  const activePref: ComputeBackend = gpuInfo?.activePreference ?? "auto";
  const gpuActive = Boolean(gpuInfo?.available && activePref !== "cpu");
  const panelRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    const onPointerDown = (e: PointerEvent) => {
      const target = e.target as HTMLElement | null;
      if (
        panelRef.current &&
        target &&
        !panelRef.current.contains(target) &&
        !target.closest(".vp-gpu-btn")
      ) {
        onClose();
      }
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("pointerdown", onPointerDown, true);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("pointerdown", onPointerDown, true);
    };
  }, [onClose]);

  return (
    <div
      ref={panelRef}
      className="perf-popover"
      role="dialog"
      aria-label="Compute and GPU Performance"
      onPointerDown={(e) => e.stopPropagation()}
    >
      <div className="perf-head">
        <div className="perf-title">
          <span className={`vp-gpu-dot ${gpuActive ? "" : "is-cpu"}`} />
          <span>COMPUTE &amp; TELEMETRY</span>
        </div>
        <button type="button" onClick={onClose} className="perf-close">
          ESC
        </button>
      </div>

      <div className="perf-card">
        <div className="perf-row">
          <span>ADAPTER</span>
          <span>
            {gpuInfo?.available ? `${gpuInfo.backend} · ${gpuInfo.driver}` : "CPU Fallback"}
          </span>
        </div>
        <div className="perf-adapter">
          {gpuInfo?.name ?? "Detecting hardware adapter…"}
        </div>
        {gpuInfo && !gpuInfo.available && gpuInfo.error && (
          <div className="perf-warn">Fallback active: {gpuInfo.error}</div>
        )}
        <div className="perf-row is-divided">
          <span>LAST FRAME</span>
          <span className="perf-val-acid">
            {renderMs !== null
              ? `${renderMs.toFixed(1)} ms (${Math.min(240, Math.round(1000 / Math.max(renderMs, 0.5)))} fps)`
              : "—"}
          </span>
        </div>
        {hwVideoProbe && (
          <div className="perf-row">
            <span>VIDEO ENCODE</span>
            <span className={hwVideoProbe.hardwareAvailable ? "perf-val-cyan" : ""}>
              {hwVideoProbe.codec}
            </span>
          </div>
        )}
      </div>

      <div className="perf-section">
        <div className="perf-label">Compute Backend</div>
        <div className="perf-seg-grid">
          {(
            [
              { id: "auto", label: "AUTO" },
              { id: "gpu", label: "VULKAN" },
              { id: "cpu", label: "CPU REF" },
            ] as { id: ComputeBackend; label: string }[]
          ).map((opt) => (
            <button
              key={opt.id}
              type="button"
              onClick={() => onChangeBackend(opt.id)}
              className={`perf-seg-btn ${activePref === opt.id ? "is-active" : ""}`}
            >
              {opt.label}
            </button>
          ))}
        </div>
      </div>

      <div className="perf-section">
        <div className="perf-label">Preview Resolution Tier</div>
        <div className="perf-seg-grid">
          {(
            [
              { id: "fast", label: "FAST 640p" },
              { id: "light", label: "LIGHT 960p" },
              { id: "hd", label: "HD 1600p" },
            ] as { id: PreviewQualityTier; label: string }[]
          ).map((opt) => (
            <button
              key={opt.id}
              type="button"
              onClick={() => onChangePreviewTier(opt.id)}
              className={`perf-seg-btn ${previewTier === opt.id ? "is-active-cyan" : ""}`}
            >
              {opt.label}
            </button>
          ))}
        </div>
      </div>

      <div className="perf-foot">
        <span>
          Max Tex: {gpuInfo?.maxTextureDimension2d ? `${gpuInfo.maxTextureDimension2d}px` : "—"}
        </span>
        <button type="button" onClick={onClearVram} className="perf-action-btn">
          CLEAR VRAM POOLS
        </button>
      </div>
    </div>
  );
}
