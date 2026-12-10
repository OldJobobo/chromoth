import { useCallback, useEffect, useRef, useState } from "react";
import {
  ChevronDown,
  ChevronRight,
  ChevronUp,
  Columns2,
  Crop,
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
  CropMarkStyle,
  GpuBackendInfo,
  PreviewQualityTier,
  PrintMarksConfig,
  RenderPreviewResponse,
  RgbTriple,
  SampleFootageDescriptor,
  SourceInfo,
} from "../types";
import {
  buildPrintMarksSvgGeometry,
  computePrintSheetLayout,
  isPrintMarksActive,
} from "../lib/printMarksLayout";
import { useDismissablePopover } from "../lib/useDismissableLayer";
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
  printMarks: PrintMarksConfig;
  printMarksEnabled: boolean;
  onTogglePrintMarksEnabled: () => void;
  onChangePrintMarks: (updater: (prev: PrintMarksConfig) => PrintMarksConfig) => void;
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
  printMarks,
  printMarksEnabled,
  onTogglePrintMarksEnabled,
  onChangePrintMarks,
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
  const bleedCanvasRef = useRef<HTMLCanvasElement | null>(null);
  const origImgRef = useRef<HTMLImageElement | null>(null);
  const outImgRef = useRef<HTMLImageElement | null>(null);
  const mainImgRef = useRef<HTMLImageElement | null>(null);
  const splitHandleRef = useRef<HTMLDivElement | null>(null);
  const marksBtnRef = useRef<HTMLButtonElement | null>(null);
  const marksPopoverRef = useRef<HTMLDivElement | null>(null);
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
  const [showMarksPopover, setShowMarksPopover] = useState(false);

  const sheetActive = Boolean(source && printMarksEnabled && isPrintMarksActive(printMarks));
  const sheetLayout =
    source && sheetActive
      ? computePrintSheetLayout(source.width, source.height, printMarks)
      : null;
  const svgGeom = sheetLayout ? buildPrintMarksSvgGeometry(sheetLayout, printMarks) : null;

  useDismissablePopover({
    open: showMarksPopover,
    onClose: () => setShowMarksPopover(false),
    isInside: (target) =>
      target instanceof Node &&
      Boolean(
        marksBtnRef.current?.contains(target) || marksPopoverRef.current?.contains(target)
      ),
    returnFocusRef: marksBtnRef,
  });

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
    const fitW = sheetLayout ? sheetLayout.totalW : source.width;
    const fitH = sheetLayout ? sheetLayout.totalH : source.height;
    // Reserve breathing margin so floating top HUD pills never crowd the canvas
    setTransform(
      computeFitTransform(
        { width: rect.width, height: rect.height },
        { width: fitW, height: fitH },
        36
      )
    );
  }, [source, sheetLayout?.totalW, sheetLayout?.totalH]);

  // Auto-fit when a new source image is loaded, print sheet toggles, or rack/timeline changes
  useEffect(() => {
    if (!source) return;
    const id = window.requestAnimationFrame(() => fitToViewport());
    return () => window.cancelAnimationFrame(id);
  }, [
    source?.sourceId,
    showRack,
    rackLayout,
    showTimeline,
    sheetLayout?.totalW,
    sheetLayout?.totalH,
    fitToViewport,
  ]);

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
          ".modal-backdrop, .pb-popover, .rk-up-popover, .vp-marks-popover, .tl-dd-menu, .tl-add-menu"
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
      if (
        (e.target as HTMLElement | null)?.closest(
          ".vp-float-tl, .vp-float-tr, .vp-float-bl, .vp-float-br, .vp-marks-popover"
        )
      ) {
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
        ".vp-float-tl, .vp-float-tr, .vp-float-bl, .vp-float-br, .vp-marks-popover, .split-handle, button, input, select"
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
        ".vp-float-tl, .vp-float-tr, .vp-float-bl, .vp-float-br, .vp-marks-popover, .split-handle, button, input, select"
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

  const drawBleedCanvas = useCallback(
    (imgEl?: HTMLImageElement | null) => {
      const canvas = bleedCanvasRef.current;
      if (!canvas || !source || !sheetLayout || sheetLayout.bleedPx <= 0) return;
      const img = imgEl ?? (splitCompare ? outImgRef.current : mainImgRef.current);
      if (!img || !img.complete || img.naturalWidth === 0 || img.naturalHeight === 0) return;

      const pw = img.naturalWidth;
      const ph = img.naturalHeight;
      const bx = Math.max(1, Math.round(sheetLayout.bleedPx * (pw / Math.max(1, source.width))));
      const by = Math.max(1, Math.round(sheetLayout.bleedPx * (ph / Math.max(1, source.height))));
      const cw = Math.min(pw, bx);
      const ch = Math.min(ph, by);
      const targetW = pw + 2 * bx;
      const targetH = ph + 2 * by;

      if (canvas.width !== targetW || canvas.height !== targetH) {
        canvas.width = targetW;
        canvas.height = targetH;
      }
      const ctx = canvas.getContext("2d", { alpha: true });
      if (!ctx) return;
      ctx.imageSmoothingEnabled = !isPixelated;
      ctx.clearRect(0, 0, targetW, targetH);

      ctx.drawImage(img, 0, 0, pw, ph, bx, by, pw, ph);

      ctx.save();
      ctx.translate(bx, by);
      ctx.scale(-1, 1);
      ctx.drawImage(img, 0, 0, cw, ph, 0, 0, bx, ph);
      ctx.restore();

      ctx.save();
      ctx.translate(bx + pw, by);
      ctx.scale(-1, 1);
      ctx.drawImage(img, pw - cw, 0, cw, ph, -bx, 0, bx, ph);
      ctx.restore();

      ctx.save();
      ctx.translate(bx, by);
      ctx.scale(1, -1);
      ctx.drawImage(img, 0, 0, pw, ch, 0, 0, pw, by);
      ctx.restore();

      ctx.save();
      ctx.translate(bx, by + ph);
      ctx.scale(1, -1);
      ctx.drawImage(img, 0, ph - ch, pw, ch, 0, -by, pw, by);
      ctx.restore();

      ctx.save();
      ctx.translate(bx, by);
      ctx.scale(-1, -1);
      ctx.drawImage(img, 0, 0, cw, ch, 0, 0, bx, by);
      ctx.restore();

      ctx.save();
      ctx.translate(bx + pw, by);
      ctx.scale(-1, -1);
      ctx.drawImage(img, pw - cw, 0, cw, ch, -bx, 0, bx, by);
      ctx.restore();

      ctx.save();
      ctx.translate(bx, by + ph);
      ctx.scale(-1, -1);
      ctx.drawImage(img, 0, ph - ch, cw, ch, 0, -by, bx, by);
      ctx.restore();

      ctx.save();
      ctx.translate(bx + pw, by + ph);
      ctx.scale(-1, -1);
      ctx.drawImage(img, pw - cw, ph - ch, cw, ch, -bx, -by, bx, by);
      ctx.restore();
    },
    [source, sheetLayout, splitCompare, isPixelated]
  );

  useEffect(() => {
    if (sheetLayout && sheetLayout.bleedPx > 0) {
      drawBleedCanvas();
    }
  }, [displaySrc, sheetLayout, drawBleedCanvas]);

  // Atomic single-canvas split composite sized to the decoded preview (avoids 4K-6K full-source canvas clears)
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
      drawBleedCanvas(img);
    };
    img.src = displaySrc;
    return () => {
      cancelled = true;
    };
  }, [displaySrc, splitCompare, hasRawOutput, drawSplitCanvas, drawBleedCanvas]);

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
      {source && (() => {
        const canvasInner = (
          <div
            ref={frameRef}
            className={`canvas-frame ${sheetLayout ? "is-in-sheet" : ""}`}
            style={
              sheetLayout
                ? {
                    position: "absolute",
                    left: sheetLayout.trimX0,
                    top: sheetLayout.trimY0,
                    width: source.width,
                    height: source.height,
                  }
                : {
                    width: source.width,
                    height: source.height,
                    transform: `translate(${transform.panX}px, ${transform.panY}px) scale(${transform.zoom})`,
                    transformOrigin: "center center",
                  }
            }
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
                  ref={mainImgRef}
                  className={`canvas-img ${isPixelated ? "pixelated" : ""}`}
                  src={displaySrc}
                  alt="Chromoth output"
                  decoding="sync"
                  draggable={false}
                  onLoad={(e) => drawBleedCanvas(e.currentTarget)}
                />
              )
            )}
          </div>
        );

        return (
          <div className="viewport-stage">
            {sheetLayout && svgGeom ? (
              <div
                className="vp-print-sheet"
                style={{
                  width: sheetLayout.totalW,
                  height: sheetLayout.totalH,
                  backgroundColor: svgGeom.paperColor,
                  transform: `translate(${transform.panX}px, ${transform.panY}px) scale(${transform.zoom})`,
                  transformOrigin: "center center",
                }}
              >
                {sheetLayout.bleedPx > 0 && (
                  <canvas
                    ref={bleedCanvasRef}
                    className={`vp-bleed-canvas ${isPixelated ? "pixelated" : ""}`}
                    style={{
                      left: sheetLayout.bleedX0,
                      top: sheetLayout.bleedY0,
                      width: sheetLayout.bleedW,
                      height: sheetLayout.bleedH,
                    }}
                  />
                )}
                {canvasInner}
                <svg
                  className="vp-print-marks-svg"
                  viewBox={`0 0 ${sheetLayout.totalW} ${sheetLayout.totalH}`}
                  width={sheetLayout.totalW}
                  height={sheetLayout.totalH}
                  aria-hidden="true"
                >
                  {svgGeom.cropPaths.length > 0 && (
                    <g
                      stroke={svgGeom.markColor}
                      strokeWidth={svgGeom.strokeWidth}
                      fill="none"
                    >
                      {svgGeom.cropPaths.map((d, idx) => (
                        <path key={`crop_${idx}`} d={d} />
                      ))}
                    </g>
                  )}
                  {(svgGeom.registrationPaths.length > 0 ||
                    svgGeom.registrationCircles.length > 0) && (
                    <g
                      stroke={svgGeom.markColor}
                      strokeWidth={svgGeom.strokeWidth}
                      fill="none"
                    >
                      {svgGeom.registrationCircles.map((c, idx) => (
                        <circle key={`reg_c_${idx}`} cx={c.cx} cy={c.cy} r={c.r} />
                      ))}
                      {svgGeom.registrationPaths.map((d, idx) => (
                        <path key={`reg_p_${idx}`} d={d} />
                      ))}
                    </g>
                  )}
                  {svgGeom.trimBox && (
                    <rect
                      x={svgGeom.trimBox.x}
                      y={svgGeom.trimBox.y}
                      width={svgGeom.trimBox.width}
                      height={svgGeom.trimBox.height}
                      stroke="#00AEEF"
                      strokeWidth={Math.max(1, svgGeom.strokeWidth * 0.75)}
                      strokeDasharray="6 4"
                      fill="none"
                    />
                  )}
                </svg>
              </div>
            ) : (
              canvasInner
            )}
          </div>
        );
      })()}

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

        <button
          ref={marksBtnRef}
          className={`vp-pill-btn ${printMarksEnabled ? "is-acid" : ""}`}
          aria-expanded={showMarksPopover}
          aria-haspopup="dialog"
          onClick={() => setShowMarksPopover((v) => !v)}
          title="Live Print Marks, Bleed & Japanese Tonbo Sheet Preview"
        >
          <Crop size={11} />
          <span>MARKS</span>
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
      </div>

      {showMarksPopover && (
        <div
          ref={marksPopoverRef}
          className="vp-marks-popover"
          role="dialog"
          aria-label="Live Print Marks & Bleed Preview"
        >
          <div className="vp-marks-hdr">
            <span>PRINT SHEET PROOF</span>
            <button
              type="button"
              className={`rk-chip-btn ${printMarksEnabled ? "is-on" : ""}`}
              onClick={onTogglePrintMarksEnabled}
            >
              {printMarksEnabled ? "ON" : "OFF"}
            </button>
          </div>

          <div className="vp-marks-row">
            <span className="vp-marks-lbl">MARKS</span>
            <div className="vp-marks-pills">
              {(
                [
                  { id: "none", label: "NONE" },
                  { id: "standard", label: "STD" },
                  { id: "japanese_tonbo", label: "TONBO" },
                ] as { id: CropMarkStyle; label: string }[]
              ).map((opt) => (
                <button
                  key={opt.id}
                  type="button"
                  className={`rk-seg-btn ${printMarks.cropMarks === opt.id ? "is-acid" : ""}`}
                  onClick={() => {
                    onChangePrintMarks((p) => ({ ...p, cropMarks: opt.id }));
                    if (opt.id !== "none" && !printMarksEnabled) {
                      onTogglePrintMarksEnabled();
                    }
                  }}
                >
                  {opt.label}
                </button>
              ))}
            </div>
          </div>

          <div className="vp-marks-row">
            <div className="vp-marks-hdr">
              <span className="vp-marks-lbl">BLEED {printMarks.bleedMm.toFixed(1)}mm</span>
              <div className="vp-marks-pills">
                {[0, 3, 5].map((mm) => (
                  <button
                    key={mm}
                    type="button"
                    className={`rk-seg-btn ${printMarks.bleedMm === mm ? "is-acid" : ""}`}
                    onClick={() => {
                      onChangePrintMarks((p) => ({ ...p, bleedMm: mm }));
                      if (mm > 0 && !printMarksEnabled) {
                        onTogglePrintMarksEnabled();
                      }
                    }}
                  >
                    {mm}
                  </button>
                ))}
              </div>
            </div>
            <input
              type="range"
              min={0}
              max={15}
              step={0.5}
              value={printMarks.bleedMm}
              aria-label="Print bleed in millimeters"
              onChange={(e) => {
                const bleedMm = parseFloat(e.target.value);
                onChangePrintMarks((p) => ({ ...p, bleedMm }));
                if (bleedMm > 0 && !printMarksEnabled) {
                  onTogglePrintMarksEnabled();
                }
              }}
            />
          </div>

          <div className="vp-marks-row">
            <span className="vp-marks-lbl">DPI</span>
            <div className="vp-marks-pills">
              {[150, 300, 600].map((d) => (
                <button
                  key={d}
                  type="button"
                  className={`rk-seg-btn ${printMarks.dpi === d ? "is-acid" : ""}`}
                  onClick={() => onChangePrintMarks((p) => ({ ...p, dpi: d }))}
                >
                  {d}
                </button>
              ))}
            </div>
          </div>

          <div className="vp-marks-row vp-marks-inline">
            <button
              type="button"
              className={`rk-seg-btn ${printMarks.registrationMarks ? "is-acid" : ""}`}
              onClick={() =>
                onChangePrintMarks((p) => ({
                  ...p,
                  registrationMarks: !p.registrationMarks,
                }))
              }
            >
              REG MARKS
            </button>
            <button
              type="button"
              className={`rk-seg-btn ${printMarks.showTrimBox ? "is-acid" : ""}`}
              onClick={() => {
                const next = !printMarks.showTrimBox;
                onChangePrintMarks((p) => ({ ...p, showTrimBox: next }));
                if (next && !printMarksEnabled) {
                  onTogglePrintMarksEnabled();
                }
              }}
            >
              TRIM BOX
            </button>
          </div>

          <div className="vp-marks-row vp-marks-inline">
            <span className="vp-marks-lbl">SHEET</span>
            <div className="vp-marks-swatches">
              {(
                [
                  { label: "White", rgb: [255, 255, 255] },
                  { label: "Cream", rgb: [245, 239, 224] },
                  { label: "Newsprint", rgb: [227, 221, 206] },
                  { label: "Dark", rgb: [18, 20, 24] },
                ] as { label: string; rgb: RgbTriple }[]
              ).map((sw) => {
                const cur = printMarks.paperColor ?? [255, 255, 255];
                const active =
                  cur[0] === sw.rgb[0] && cur[1] === sw.rgb[1] && cur[2] === sw.rgb[2];
                return (
                  <button
                    key={sw.label}
                    type="button"
                    title={`${sw.label} sheet`}
                    aria-label={`${sw.label} paper sheet`}
                    className={`vp-marks-swatch ${active ? "is-active" : ""}`}
                    style={{
                      background: `rgb(${sw.rgb[0]}, ${sw.rgb[1]}, ${sw.rgb[2]})`,
                    }}
                    onClick={() =>
                      onChangePrintMarks((p) => ({ ...p, paperColor: sw.rgb }))
                    }
                  />
                );
              })}
            </div>
          </div>

          {source && (() => {
            const previewLayout = computePrintSheetLayout(
              source.width,
              source.height,
              printMarks
            );
            return (
              <div className="vp-marks-meta">
                Trim {source.width}×{source.height} · Sheet {previewLayout.totalW}×
                {previewLayout.totalH} px
              </div>
            );
          })()}
        </div>
      )}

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
