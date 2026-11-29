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
  Play,
  Plus,
} from "lucide-react";
import type { RenderPreviewResponse, SourceInfo } from "../types";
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
  playbackProxy: boolean;
  showRack: boolean;
  rackLayout: "side" | "bottom";
  showTimeline: boolean;
  isPlaying: boolean;
  currentFrame: number;
  totalFrames: number;
  externalDragOver?: boolean;
  onToggleSplit: () => void;
  onTogglePlaybackProxy: () => void;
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
  playbackProxy,
  showRack,
  rackLayout,
  showTimeline,
  isPlaying,
  currentFrame,
  totalFrames,
  externalDragOver = false,
  onToggleSplit,
  onTogglePlaybackProxy,
  onToggleRack,
  onToggleRackLayout,
  onToggleTimeline,
  onTogglePlay,
  onDropFile,
  onDropPath,
}: ViewportProps) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const frameRef = useRef<HTMLDivElement | null>(null);
  const splitCanvasRef = useRef<HTMLCanvasElement | null>(null);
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
    // Reserve breathing margin so floating top HUD pills never crowd the canvas
    setTransform(
      computeFitTransform(
        { width: rect.width, height: rect.height },
        { width: source.width, height: source.height },
        36
      )
    );
  }, [source]);

  // Auto-fit when a new source image is loaded or when rack/timeline visibility or orientation toggles
  useEffect(() => {
    if (!source) return;
    const id = window.requestAnimationFrame(() => fitToViewport());
    return () => window.cancelAnimationFrame(id);
  }, [source?.sourceId, showRack, rackLayout, showTimeline, fitToViewport]);

  // Keyboard shortcuts for viewport: F (fit), 1 (100%)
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
      // Never zoom/fit canvas while a modal dialog or popup menu is open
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

  // Native non-passive wheel zoom with smooth proportional deltaY scaling (works cleanly on mice & trackpads)
  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;
    const onNativeWheel = (e: WheelEvent) => {
      if (!source) return;
      if ((e.target as HTMLElement | null)?.closest(".vp-float-tl, .vp-float-tr, .vp-float-bl")) {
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
        ".vp-float-tl, .vp-float-tr, .vp-float-bl, .split-handle, button, input, select"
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
        ".vp-float-tl, .vp-float-tr, .vp-float-bl, .split-handle, button, input, select"
      )
    ) {
      return;
    }
    fitToViewport();
  };

  const displaySrc = preview?.dataUrl || source?.originalDataUrl || "";
  const activeOriginalSrc = preview?.originalDataUrl || source?.originalDataUrl || "";
  const isPixelated = transform.zoom >= 1;

  // Atomic single-canvas split composite sized to the decoded preview (avoids 4K-6K full-source canvas clears)
  const drawSplitCanvas = useCallback(
    (ratio: number) => {
      const canvas = splitCanvasRef.current;
      if (!canvas || !source) return;
      const orig = origImgRef.current;
      const out = outImgRef.current;
      const w =
        out && out.complete && out.naturalWidth > 0
          ? out.naturalWidth
          : orig && orig.complete && orig.naturalWidth > 0
          ? orig.naturalWidth
          : Math.min(source.width, 1600);
      const h =
        out && out.complete && out.naturalHeight > 0
          ? out.naturalHeight
          : orig && orig.complete && orig.naturalHeight > 0
          ? orig.naturalHeight
          : Math.min(source.height, 1600);
      if (canvas.width !== w || canvas.height !== h) {
        canvas.width = w;
        canvas.height = h;
      }
      const ctx = canvas.getContext("2d", { alpha: true });
      if (!ctx) return;
      ctx.imageSmoothingEnabled = false;
      ctx.clearRect(0, 0, w, h);

      const splitX = Math.max(0, Math.min(w, Math.round(w * ratio)));

      if (orig && orig.complete && orig.naturalWidth > 0 && splitX > 0) {
        const sx = Math.round((splitX / w) * orig.naturalWidth);
        ctx.drawImage(orig, 0, 0, sx, orig.naturalHeight, 0, 0, splitX, h);
      }
      if (out && out.complete && out.naturalWidth > 0 && splitX < w) {
        const sx = Math.round((splitX / w) * out.naturalWidth);
        ctx.drawImage(
          out,
          sx,
          0,
          out.naturalWidth - sx,
          out.naturalHeight,
          splitX,
          0,
          w - splitX,
          h
        );
      }
    },
    [source]
  );

  // Decode & cache frame-matched original image ONLY when splitCompare is active
  useEffect(() => {
    if (!splitCompare) return;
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
  }, [activeOriginalSrc, splitCompare, drawSplitCanvas]);

  // Decode & cache rendered output image ONLY when splitCompare is active (eliminates 2x decode overhead on every live frame!)
  useEffect(() => {
    if (!splitCompare) return;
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
  }, [displaySrc, splitCompare, drawSplitCanvas]);

  // Redraw immediately whenever split view toggles on or ratio updates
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
      // Safety net for WebKitGTK if mouse button was released outside the window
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
          const decoded = decodeURIComponent(firstLine.replace(/^file:\/\//, ""));
          onDropPath(decoded);
        } catch {
          onDropPath(firstLine.replace(/^file:\/\//, ""));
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

      {/* Floating Top-Left Compact Telemetry Pill */}
      {source && (
        <div className="vp-float-tl">
          <span className={`vp-live-dot ${isRendering ? "is-busy" : ""}`} />
          <span className="vp-file">{source.name}</span>
          <span className="vp-sep">/</span>
          <span>
            {source.width}×{source.height}
          </span>
          {preview && (
            <>
              <span className="vp-sep">·</span>
              <span>
                GRID {preview.gridWidth}×{preview.gridHeight}
              </span>
              <span className="vp-sep">·</span>
              <span className="vp-ms">{preview.renderMs.toFixed(1)}ms</span>
            </>
          )}
        </div>
      )}

      {/* Floating Top-Right Compact View & Surface Controls */}
      <div className="vp-float-tr">
        <button
          className={`vp-pill-btn ${splitCompare ? "is-acid" : ""}`}
          onClick={onToggleSplit}
          title="Before / After Split Wipe (B)"
        >
          <Columns2 size={11} />
          <span>SPLIT</span>
        </button>

        <button
          className={`vp-pill-btn ${playbackProxy ? "is-acid" : ""}`}
          onClick={onTogglePlaybackProxy}
          title={
            playbackProxy
              ? "Proxy Playback (768px draft) — click for full 1600px WYSIWYG playback"
              : "Full HD Playback (1600px WYSIWYG) — click for 768px fast proxy playback"
          }
        >
          <span>{playbackProxy ? "PROXY" : "HD"}</span>
        </button>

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

      {/* Minimal Floating Bottom-Left Transport Pill when Rack is hidden */}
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

      {(isFileDragOver || externalDragOver) && (
        <div className="drop-overlay">DROP IMAGE OR VIDEO INTO CHROMOTH</div>
      )}
    </main>
  );
}
