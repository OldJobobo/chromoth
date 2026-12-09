import { useCallback, useEffect, useRef, useState } from "react";
import {
  ChevronDown,
  ChevronRight,
  ChevronUp,
  Columns2,
  Film,
  Maximize2,
  Minus,
  PanelBottom,
  PanelRight,
  Pause,
  Pin,
  Play,
  Plus,
} from "lucide-react";
import type {
  GpuBackendInfo,
  PreviewQualityTier,
  RenderPreviewResponse,
  SampleFootageDescriptor,
  SourceInfo,
} from "../types";
import {
  computeFitTransform,
  computeSplitRatio,
  type ViewportTransform,
  zoomAroundCenterOffset,
} from "../lib/viewportGeometry";

interface ViewportProps {
  source: SourceInfo | null;
  preview: RenderPreviewResponse | null;
  isRendering: boolean;
  splitCompare: boolean;
  previewTier: PreviewQualityTier;
  gpuInfo: GpuBackendInfo | null;
  sampleFootage: SampleFootageDescriptor[];
  activeFootageId: string | null;
  loadingFootageId: string | null;
  pinnedMediaLabel: string | null;
  showRack: boolean;
  rackLayout: "side" | "bottom";
  showTimeline: boolean;
  isPlaying: boolean;
  currentFrame: number;
  totalFrames: number;
  externalDragOver?: boolean;
  onToggleSplit: () => void;
  onChangePreviewTier: (tier: PreviewQualityTier) => void;
  onTogglePerfPopover: () => void;
  onSelectSampleFootage: (id: string) => void;
  onPinCurrentMedia: () => void;
  onRestorePinnedMedia: () => void;
  onToggleRack: () => void;
  onToggleRackLayout: () => void;
  onToggleTimeline: () => void;
  onTogglePlay: () => void;
  onDropFile: (file: File) => void;
  onDropPath?: (path: string) => void;
}

export function Viewport({
  source,
  preview,
  isRendering,
  splitCompare,
  previewTier,
  gpuInfo,
  sampleFootage,
  activeFootageId,
  loadingFootageId,
  pinnedMediaLabel,
  showRack,
  rackLayout,
  showTimeline,
  isPlaying,
  currentFrame,
  totalFrames,
  externalDragOver = false,
  onToggleSplit,
  onChangePreviewTier,
  onTogglePerfPopover,
  onSelectSampleFootage,
  onPinCurrentMedia,
  onRestorePinnedMedia,
  onToggleRack,
  onToggleRackLayout,
  onToggleTimeline,
  onTogglePlay,
  onDropFile,
  onDropPath,
}: ViewportProps) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const frameRef = useRef<HTMLDivElement | null>(null);
  const outputCanvasRef = useRef<HTMLCanvasElement | null>(null);
  const splitCanvasRef = useRef<HTMLCanvasElement | null>(null);
  const outBufferCanvasRef = useRef<HTMLCanvasElement | null>(null);
  const origBufferCanvasRef = useRef<HTMLCanvasElement | null>(null);
  const origImgRef = useRef<HTMLImageElement | null>(null);
  const outImgRef = useRef<HTMLImageElement | null>(null);
  const splitHandleRef = useRef<HTMLDivElement | null>(null);
  const splitRatioRef = useRef(0.5);
  const splitRafRef = useRef<number | null>(null);

  const [transform, setTransform] = useState<ViewportTransform>({
    zoom: 1,
    panX: 0,
    panY: 0,
  });
  const [isPanning, setIsPanning] = useState(false);
  const [splitRatio, setSplitRatio] = useState(0.5);
  const [isDraggingSplit, setIsDraggingSplit] = useState(false);
  const [isFileDragOver, setIsFileDragOver] = useState(false);

  const panStartRef = useRef<{
    pointerId: number;
    x: number;
    y: number;
    panX: number;
    panY: number;
  } | null>(null);
  const splitPointerIdRef = useRef<number | null>(null);
  const transformRef = useRef(transform);
  transformRef.current = transform;

  const fitToViewport = useCallback(() => {
    const el = containerRef.current;
    if (!el || !source) return;
    const rect = el.getBoundingClientRect();
    setTransform(
      computeFitTransform(
        { width: rect.width, height: rect.height },
        { width: source.width, height: source.height },
        36
      )
    );
  }, [source]);

  useEffect(() => {
    if (!source) return;
    const id = window.requestAnimationFrame(() => fitToViewport());
    return () => window.cancelAnimationFrame(id);
  }, [source?.sourceId, showRack, rackLayout, showTimeline, fitToViewport]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (
        e.target instanceof HTMLInputElement ||
        e.target instanceof HTMLTextAreaElement ||
        e.target instanceof HTMLSelectElement ||
        (e.target instanceof HTMLElement && e.target.isContentEditable)
      ) {
        return;
      }
      if (
        document.querySelector(
          ".modal-backdrop, .pb-popover, .rk-up-popover, .tl-dd-menu, .tl-add-menu"
        )
      ) {
        return;
      }
      if (e.key === "f" || e.key === "F") {
        fitToViewport();
      } else if (e.key === "1") {
        setTransform({ zoom: 1, panX: 0, panY: 0 });
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [fitToViewport]);

  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;
    const onNativeWheel = (e: WheelEvent) => {
      if (!source) return;
      if ((e.target as HTMLElement | null)?.closest(".vp-float-tl, .vp-float-tr, .vp-float-bl, .vp-float-br")) {
        return;
      }
      e.preventDefault();
      const rect = el.getBoundingClientRect();
      const offsetX = e.clientX - (rect.left + rect.width / 2);
      const offsetY = e.clientY - (rect.top + rect.height / 2);
      const rawDelta =
        e.deltaMode === 1
          ? e.deltaY * 32
          : e.deltaMode === 2
          ? e.deltaY * 120
          : e.deltaY;
      const clamped = Math.max(-140, Math.min(140, rawDelta));
      const factor = Math.exp(-clamped * 0.0024);
      setTransform((prev) =>
        zoomAroundCenterOffset(prev, prev.zoom * factor, offsetX, offsetY)
      );
    };
    el.addEventListener("wheel", onNativeWheel, { passive: false });
    return () => el.removeEventListener("wheel", onNativeWheel);
  }, [source]);

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0 || isDraggingSplit) return;
    if (
      (e.target as HTMLElement | null)?.closest(
        ".vp-float-tl, .vp-float-tr, .vp-float-bl, .vp-float-br, .split-handle, button, input, select"
      )
    ) {
      return;
    }
    e.preventDefault();
    setIsPanning(true);
    document.body.classList.add("is-vp-dragging");
    panStartRef.current = {
      pointerId: e.pointerId,
      x: e.clientX,
      y: e.clientY,
      panX: transformRef.current.panX,
      panY: transformRef.current.panY,
    };
  };

  const handleDoubleClick = (e: React.MouseEvent<HTMLDivElement>) => {
    if (
      (e.target as HTMLElement | null)?.closest(
        ".vp-float-tl, .vp-float-tr, .vp-float-bl, .vp-float-br, .split-handle, button, input, select"
      )
    ) {
      return;
    }
    fitToViewport();
  };

  const hasRawOutput = Boolean(preview?.rgba && preview.width > 0 && preview.height > 0);
  const hasRawOriginal = Boolean(
    preview?.originalRgba &&
      (preview.originalWidth ?? 0) > 0 &&
      (preview.originalHeight ?? 0) > 0
  );
  const displaySrc = preview?.dataUrl || source?.originalDataUrl || "";
  const activeOriginalSrc = preview?.originalDataUrl || source?.originalDataUrl || "";
  const isPixelated = transform.zoom >= 1;

  const drawSplitCanvas = useCallback(
    (ratio: number) => {
      const canvas = splitCanvasRef.current;
      if (!canvas || !source) return;
      const origBuf = origBufferCanvasRef.current;
      const outBuf = outBufferCanvasRef.current;
      const origImg = origImgRef.current;
      const outImg = outImgRef.current;

      const outSrc: CanvasImageSource | null =
        outBuf && outBuf.width > 0 && outBuf.height > 0
          ? outBuf
          : outImg && outImg.complete && outImg.naturalWidth > 0
          ? outImg
          : null;
      const outW =
        outBuf && outBuf.width > 0
          ? outBuf.width
          : outImg && outImg.complete && outImg.naturalWidth > 0
          ? outImg.naturalWidth
          : 0;
      const outH =
        outBuf && outBuf.height > 0
          ? outBuf.height
          : outImg && outImg.complete && outImg.naturalHeight > 0
          ? outImg.naturalHeight
          : 0;

      const origSrc: CanvasImageSource | null =
        origBuf && origBuf.width > 0 && origBuf.height > 0
          ? origBuf
          : origImg && origImg.complete && origImg.naturalWidth > 0
          ? origImg
          : null;
      const origW =
        origBuf && origBuf.width > 0
          ? origBuf.width
          : origImg && origImg.complete && origImg.naturalWidth > 0
          ? origImg.naturalWidth
          : 0;
      const origH =
        origBuf && origBuf.height > 0
          ? origBuf.height
          : origImg && origImg.complete && origImg.naturalHeight > 0
          ? origImg.naturalHeight
          : 0;

      const w = outW > 0 ? outW : origW > 0 ? origW : Math.min(source.width, 1600);
      const h = outH > 0 ? outH : origH > 0 ? origH : Math.min(source.height, 1600);
      if (canvas.width !== w || canvas.height !== h) {
        canvas.width = w;
        canvas.height = h;
      }
      const ctx = canvas.getContext("2d", { alpha: true });
      if (!ctx) return;
      ctx.imageSmoothingEnabled = false;
      ctx.clearRect(0, 0, w, h);

      const splitX = Math.max(0, Math.min(w, Math.round(w * ratio)));

      if (origSrc && origW > 0 && origH > 0 && splitX > 0) {
        const sx = Math.round((splitX / w) * origW);
        ctx.drawImage(origSrc, 0, 0, sx, origH, 0, 0, splitX, h);
      }
      if (outSrc && outW > 0 && outH > 0 && splitX < w) {
        const sx = Math.round((splitX / w) * outW);
        ctx.drawImage(outSrc, sx, 0, outW - sx, outH, splitX, 0, w - splitX, h);
      }
    },
    [source]
  );

  useEffect(() => {
    if (!hasRawOutput || !preview?.rgba) {
      outBufferCanvasRef.current = null;
      origBufferCanvasRef.current = null;
      return;
    }
    const w = preview.width;
    const h = preview.height;
    const imgData = new ImageData(
      preview.rgba as Uint8ClampedArray<ArrayBuffer>,
      w,
      h
    );

    if (!splitCompare) {
      outBufferCanvasRef.current = null;
      origBufferCanvasRef.current = null;
      const canvas = outputCanvasRef.current;
      if (canvas) {
        if (canvas.width !== w || canvas.height !== h) {
          canvas.width = w;
          canvas.height = h;
        }
        const ctx = canvas.getContext("2d", { alpha: true });
        if (ctx) {
          ctx.putImageData(imgData, 0, 0);
        }
      }
      return;
    }

    let outBuf = outBufferCanvasRef.current;
    if (!outBuf) {
      outBuf = document.createElement("canvas");
      outBufferCanvasRef.current = outBuf;
    }
    if (outBuf.width !== w || outBuf.height !== h) {
      outBuf.width = w;
      outBuf.height = h;
    }
    const obCtx = outBuf.getContext("2d", { alpha: true });
    if (obCtx) {
      obCtx.putImageData(imgData, 0, 0);
    }

    if (hasRawOriginal && preview.originalRgba) {
      const ow = preview.originalWidth ?? 0;
      const oh = preview.originalHeight ?? 0;
      if (ow > 0 && oh > 0) {
        let origBuf = origBufferCanvasRef.current;
        if (!origBuf) {
          origBuf = document.createElement("canvas");
          origBufferCanvasRef.current = origBuf;
        }
        if (origBuf.width !== ow || origBuf.height !== oh) {
          origBuf.width = ow;
          origBuf.height = oh;
        }
        const origCtx = origBuf.getContext("2d", { alpha: true });
        if (origCtx) {
          origCtx.putImageData(
            new ImageData(preview.originalRgba as Uint8ClampedArray<ArrayBuffer>, ow, oh),
            0,
            0
          );
        }
      } else {
        origBufferCanvasRef.current = null;
      }
    } else {
      origBufferCanvasRef.current = null;
    }

    drawSplitCanvas(splitRatioRef.current);
  }, [hasRawOutput, hasRawOriginal, preview, splitCompare, drawSplitCanvas]);

  useEffect(() => {
    if (!splitCompare || hasRawOriginal) return;
    if (!activeOriginalSrc) {
      origImgRef.current = null;
      return;
    }
    let cancelled = false;
    const img = new Image();
    img.onload = () => {
      if (cancelled) return;
      origImgRef.current = img;
      drawSplitCanvas(splitRatioRef.current);
    };
    img.src = activeOriginalSrc;
    return () => {
      cancelled = true;
    };
  }, [activeOriginalSrc, splitCompare, hasRawOriginal, drawSplitCanvas]);

  useEffect(() => {
    if (!splitCompare || hasRawOutput) return;
    if (!displaySrc) {
      outImgRef.current = null;
      return;
    }
    let cancelled = false;
    const img = new Image();
    img.onload = () => {
      if (cancelled) return;
      outImgRef.current = img;
      drawSplitCanvas(splitRatioRef.current);
    };
    img.src = displaySrc;
    return () => {
      cancelled = true;
    };
  }, [displaySrc, splitCompare, hasRawOutput, drawSplitCanvas]);

  useEffect(() => {
    if (splitCompare) {
      splitRatioRef.current = splitRatio;
      drawSplitCanvas(splitRatio);
    }
  }, [splitCompare, splitRatio, drawSplitCanvas]);

  useEffect(() => {
    if (!isPanning && !isDraggingSplit) return;

    const endInteraction = () => {
      if (splitRafRef.current !== null) {
        window.cancelAnimationFrame(splitRafRef.current);
        splitRafRef.current = null;
      }
      if (isDraggingSplit) {
        setSplitRatio(splitRatioRef.current);
      }
      setIsPanning(false);
      setIsDraggingSplit(false);
      panStartRef.current = null;
      splitPointerIdRef.current = null;
      document.body.classList.remove("is-vp-dragging");
    };

    const onMove = (e: PointerEvent) => {
      if (e.buttons === 0) {
        endInteraction();
        return;
      }
      if (isDraggingSplit && frameRef.current) {
        if (splitPointerIdRef.current !== null && e.pointerId !== splitPointerIdRef.current) {
          return;
        }
        const rect = frameRef.current.getBoundingClientRect();
        const nextRatio = computeSplitRatio(e.clientX, rect.left, rect.width);
        splitRatioRef.current = nextRatio;
        if (splitRafRef.current === null) {
          splitRafRef.current = window.requestAnimationFrame(() => {
            splitRafRef.current = null;
            drawSplitCanvas(splitRatioRef.current);
            if (splitHandleRef.current && source) {
              const px = Math.round(source.width * splitRatioRef.current);
              splitHandleRef.current.style.transform = `translate3d(${px}px, 0, 0)`;
            }
          });
        }
      } else if (isPanning && panStartRef.current) {
        if (e.pointerId !== panStartRef.current.pointerId) return;
        const dx = e.clientX - panStartRef.current.x;
        const dy = e.clientY - panStartRef.current.y;
        const basePanX = panStartRef.current.panX;
        const basePanY = panStartRef.current.panY;
        setTransform((prev) => ({
          ...prev,
          panX: basePanX + dx,
          panY: basePanY + dy,
        }));
      }
    };

    const onUp = (e: PointerEvent) => {
      if (isPanning && panStartRef.current && e.pointerId !== panStartRef.current.pointerId) {
        return;
      }
      if (
        isDraggingSplit &&
        splitPointerIdRef.current !== null &&
        e.pointerId !== splitPointerIdRef.current
      ) {
        return;
      }
      endInteraction();
    };

    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", endInteraction);
    window.addEventListener("blur", endInteraction);
    return () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", endInteraction);
      window.removeEventListener("blur", endInteraction);
      document.body.classList.remove("is-vp-dragging");
    };
  }, [isPanning, isDraggingSplit, drawSplitCanvas, source]);

  const handleDragOver = (e: React.DragEvent<HTMLDivElement>) => {
    e.preventDefault();
    if (e.dataTransfer) {
      e.dataTransfer.dropEffect = "copy";
    }
    setIsFileDragOver(true);
  };

  const handleDragLeave = (e: React.DragEvent<HTMLDivElement>) => {
    if (e.currentTarget.contains(e.relatedTarget as Node | null)) {
      return;
    }
    setIsFileDragOver(false);
  };

  const handleDrop = (e: React.DragEvent<HTMLDivElement>) => {
    e.preventDefault();
    setIsFileDragOver(false);
    const file = e.dataTransfer.files?.[0];
    if (file) {
      onDropFile(file);
      return;
    }
    const uriList =
      e.dataTransfer.getData("text/uri-list") || e.dataTransfer.getData("text/plain");
    if (uriList && onDropPath) {
      const firstLine = uriList
        .split(/\r?\n/)
        .map((s) => s.trim())
        .find((s) => s && !s.startsWith("#"));
      if (firstLine?.startsWith("file://")) {
        try {
          const decoded = decodeURIComponent(firstLine.replace(/^file:\/\//i, ""));
          onDropPath(decoded);
        } catch {
          onDropPath(firstLine.replace(/^file:\/\//i, ""));
        }
      }
    }
  };

  return (
    <main
      ref={containerRef}
      className={`viewport ${isPanning ? "is-panning" : ""}`}
      onPointerDown={handlePointerDown}
      onDoubleClick={handleDoubleClick}
      onDragOver={handleDragOver}
      onDragLeave={handleDragLeave}
      onDrop={handleDrop}
    >
      {source && (
        <div className="viewport-stage">
          <div
            ref={frameRef}
            className="canvas-frame"
            style={{
              width: source.width,
              height: source.height,
              transform: `translate(${transform.panX}px, ${transform.panY}px) scale(${transform.zoom})`,
              transformOrigin: "center center",
            }}
          >
            {splitCompare && source.originalDataUrl ? (
              <>
                <canvas
                  ref={splitCanvasRef}
                  className={`canvas-img ${isPixelated ? "pixelated" : ""}`}
                />
                <div className="split-badge left">ORIGINAL</div>
                <div className="split-badge right">OUTPUT</div>
                <div
                  ref={splitHandleRef}
                  className="split-handle"
                  style={{
                    left: 0,
                    transform: `translate3d(${Math.round(source.width * splitRatio)}px, 0, 0)`,
                  }}
                  onPointerDown={(e) => {
                    if (e.button !== 0) return;
                    e.preventDefault();
                    e.stopPropagation();
                    splitRatioRef.current = splitRatio;
                    splitPointerIdRef.current = e.pointerId;
                    document.body.classList.add("is-vp-dragging");
                    setIsDraggingSplit(true);
                  }}
                >
                  <div className="split-knob">↔</div>
                </div>
              </>
            ) : hasRawOutput ? (
              <canvas
                ref={outputCanvasRef}
                className={`canvas-img ${isPixelated ? "pixelated" : ""}`}
              />
            ) : (
              displaySrc && (
                <img
                  className={`canvas-img ${isPixelated ? "pixelated" : ""}`}
                  src={displaySrc}
                  alt="Chromoth output"
                  decoding="sync"
                  draggable={false}
                />
              )
            )}
          </div>
        </div>
      )}

      <div className="vp-hud-top">
        {source && (
          <div className="vp-float-tl">
            <span className={`vp-live-dot ${isRendering ? "is-busy" : ""}`} />
            <span className="vp-file" title={source.name}>{source.name}</span>
            <span className="vp-sep vp-meta-dim">/</span>
            <span className="vp-meta-dim">
              {source.width}×{source.height}
            </span>
            {preview && (
              <>
                <span className="vp-sep vp-meta-grid">·</span>
                <span className="vp-meta-grid">
                  GRID {preview.gridWidth}×{preview.gridHeight}
                </span>
                <span className="vp-sep">·</span>
                <span className="vp-ms">
                  {Math.min(240, Math.round(1000 / Math.max(preview.renderMs, 0.5)))} FPS ·{" "}
                  {preview.renderMs.toFixed(1)}ms
                </span>
              </>
            )}
            <span className="vp-div" />
            <button
              type="button"
              className="vp-gpu-btn"
              onClick={onTogglePerfPopover}
              title="Compute backend, Vulkan GPU telemetry & VRAM pool controls"
            >
              <span
                className={`vp-gpu-dot ${
                  gpuInfo?.available && gpuInfo.activePreference !== "cpu" ? "" : "is-cpu"
                }`}
              />
              <span>
                {gpuInfo?.available && gpuInfo.activePreference !== "cpu"
                  ? `GPU · ${gpuInfo.name.replace(/\(.*?\)/g, "").replace(/AMD Radeon /i, "").trim().slice(0, 14)}`
                  : "CPU"}
              </span>
            </button>
          </div>
        )}

        <div className="vp-float-tr">
        <button
          className={`vp-pill-btn ${splitCompare ? "is-acid" : ""}`}
          onClick={onToggleSplit}
          title="Before / After Split Wipe (B)"
        >
          <Columns2 size={11} />
          <span>SPLIT</span>
        </button>

        <div className="vp-tier-group" role="group" aria-label="Preview Resolution Tier">
          {(
            [
              { id: "fast", label: "FAST", title: "Fast 640px preview tier" },
              { id: "light", label: "LIGHT", title: "Balanced 960px preview tier" },
              { id: "hd", label: "HD", title: "Full 1600px WYSIWYG preview tier" },
            ] as { id: PreviewQualityTier; label: string; title: string }[]
          ).map((t) => (
            <button
              key={t.id}
              type="button"
              className={`vp-pill-btn ${previewTier === t.id ? "is-acid" : ""}`}
              onClick={() => onChangePreviewTier(t.id)}
              title={t.title}
            >
              <span>{t.label}</span>
            </button>
          ))}
        </div>

        <span className="vp-div" />

        <button
          className="vp-pill-icon"
          onClick={() =>
            setTransform((p) => zoomAroundCenterOffset(p, p.zoom / 1.25, 0, 0))
          }
          title="Zoom out"
        >
          <Minus size={11} />
        </button>
        <span className="vp-zoom">{Math.round(transform.zoom * 100)}%</span>
        <button
          className="vp-pill-icon"
          onClick={() =>
            setTransform((p) => zoomAroundCenterOffset(p, p.zoom * 1.25, 0, 0))
          }
          title="Zoom in"
        >
          <Plus size={11} />
        </button>
        <button
          className="vp-pill-btn"
          onClick={fitToViewport}
          title="Fit artwork to viewport (F)"
        >
          <Maximize2 size={10} />
          <span>FIT</span>
        </button>
        <button
          className="vp-pill-btn"
          onClick={() => setTransform({ zoom: 1, panX: 0, panY: 0 })}
          title="Actual 1:1 pixels (1)"
        >
          1:1
        </button>

        <span className="vp-div" />

        <button
          className={`vp-pill-btn ${showTimeline ? "is-acid" : ""}`}
          onClick={onToggleTimeline}
          title="Toggle Keyframe Timeline (T)"
        >
          <Film size={11} />
          <span>TIMELINE</span>
        </button>

        <button
          className="vp-pill-icon"
          onClick={onToggleRackLayout}
          title={
            rackLayout === "side"
              ? "Switch Rack to Horizontal Bottom Dock"
              : "Switch Rack to Vertical Side Tower"
          }
        >
          {rackLayout === "side" ? <PanelBottom size={12} /> : <PanelRight size={12} />}
        </button>

        <button
          className={`vp-pill-btn ${showRack ? "is-acid" : ""}`}
          onClick={onToggleRack}
          title="Show/hide Modular Rack for full-screen canvas (R)"
        >
          <span>RACK</span>
          {rackLayout === "side" ? (
            showRack ? <ChevronRight size={11} /> : <ChevronUp size={11} />
          ) : showRack ? (
            <ChevronDown size={11} />
          ) : (
            <ChevronUp size={11} />
          )}
        </button>
        </div>
      </div>

      <div className="vp-hud-bottom">
        {!showRack && source && (
          <div className="vp-float-bl">
            <button
              className={`vp-pill-btn ${isPlaying ? "is-acid" : ""}`}
              onClick={onTogglePlay}
            >
              {isPlaying ? <Pause size={11} /> : <Play size={11} />}
              <span>{isPlaying ? "PAUSE" : "PLAY"}</span>
            </button>
            <span className="vp-zoom">
              F{String(currentFrame + 1).padStart(3, "0")}/{totalFrames}
            </span>
            <button className="vp-pill-btn" onClick={onToggleRack}>
              OPEN RACK (R)
            </button>
          </div>
        )}

        {sampleFootage.length > 0 && (
          <div
            className="vp-float-br"
            role="toolbar"
            aria-label="Sample Footage Quick-Swap Strip"
          >
            <span className="vp-footage-label">FOOTAGE</span>
            {sampleFootage.map((item) => {
              const isActive = activeFootageId === item.id;
              const isLoading = loadingFootageId === item.id;
              return (
                <button
                  key={item.id}
                  type="button"
                  disabled={Boolean(loadingFootageId)}
                  onClick={() => onSelectSampleFootage(item.id)}
                  title={`${item.name}${item.animated ? " (48f loop)" : ""}: ${item.description}`}
                  className={`vp-footage-btn ${isActive ? "is-acid" : ""} ${
                    isLoading ? "is-loading" : ""
                  }`}
                >
                  <span>{isLoading ? "…" : item.shortLabel}</span>
                  {item.animated && !isLoading && (
                    <span className="vp-footage-loop-tag">48f</span>
                  )}
                </button>
              );
            })}
            {(pinnedMediaLabel || (source && activeFootageId === null)) && (
              <>
                <span className="vp-div" />
                {pinnedMediaLabel ? (
                  <button
                    type="button"
                    disabled={Boolean(loadingFootageId)}
                    onClick={onRestorePinnedMedia}
                    title={`Switch back to your media: ${pinnedMediaLabel} (full resolution / full video)`}
                    className={`vp-footage-btn is-pinned ${
                      activeFootageId === null ? "is-acid" : ""
                    }`}
                  >
                    <Pin size={10} />
                    <span className="vp-footage-pin-text">{pinnedMediaLabel}</span>
                  </button>
                ) : (
                  <button
                    type="button"
                    disabled={!source || Boolean(loadingFootageId)}
                    onClick={onPinCurrentMedia}
                    title="Pin your current loaded image/video so you can A/B test it against sample plates in 1 click"
                    className="vp-footage-btn"
                  >
                    <Pin size={10} />
                    <span>PIN</span>
                  </button>
                )}
              </>
            )}
          </div>
        )}
      </div>

      {(isFileDragOver || externalDragOver) && (
        <div className="drop-overlay">DROP IMAGE OR VIDEO INTO CHROMOTH</div>
      )}
    </main>
  );
}
