import { useEffect, useRef, useState } from "react";
import { X } from "lucide-react";
import type {
  CropMarkStyle,
  ExportFormat,
  PrintMarksConfig,
  RgbTriple,
  SourceInfo,
  SvgExportMode,
} from "../types";
import { computePrintSheetLayout, isPrintMarksActive } from "../lib/printMarksLayout";
import { useModalDismiss } from "../lib/useDismissableLayer";

interface ExportModalProps {
  source: SourceInfo;
  isExporting: boolean;
  printMarks: PrintMarksConfig;
  printMarksEnabled: boolean;
  onChangePrintMarks: (updater: (prev: PrintMarksConfig) => PrintMarksConfig) => void;
  onTogglePrintMarksEnabled: () => void;
  onClose: () => void;
  onSwitchToVideo: () => void;
  onExportRaster: (
    format: ExportFormat,
    upscaleFactor: number,
    printMarks?: PrintMarksConfig | null
  ) => void;
  onExportSvg: (mode: SvgExportMode) => void;
  onExportAsciiTxt: () => Promise<boolean> | void;
}

const UPSCALE_OPTIONS = [1, 2, 3, 4, 8];
const CROP_MARK_OPTIONS: { id: CropMarkStyle; label: string }[] = [
  { id: "none", label: "None" },
  { id: "standard", label: "Standard" },
  { id: "japanese_tonbo", label: "Japanese Tonbo" },
];
const BLEED_QUICK_MM = [0, 3, 5];
const DPI_OPTIONS = [150, 300, 600];
const PAPER_SWATCHES: { id: string; label: string; rgb: RgbTriple }[] = [
  { id: "white", label: "White", rgb: [255, 255, 255] },
  { id: "cream", label: "Cream", rgb: [245, 239, 224] },
  { id: "newsprint", label: "Newsprint", rgb: [227, 221, 206] },
  { id: "dark", label: "Dark", rgb: [18, 20, 24] },
];

export function ExportModal({
  source,
  isExporting,
  printMarks,
  printMarksEnabled,
  onChangePrintMarks,
  onTogglePrintMarksEnabled,
  onClose,
  onSwitchToVideo,
  onExportRaster,
  onExportSvg,
  onExportAsciiTxt,
}: ExportModalProps) {
  const [kind, setKind] = useState<
    | "png"
    | "jpg"
    | "webp"
    | "svg_black"
    | "svg_color"
    | "svg_riso"
    | "svg_plotter"
    | "svg_mosaic"
    | "ascii_txt"
  >("png");
  const [jpgQuality, setJpgQuality] = useState(92);
  const [upscale, setUpscale] = useState(1);
  const [svgThreshold, setSvgThreshold] = useState(0.5);
  const [svgInvert, setSvgInvert] = useState(false);

  const isSvg =
    kind === "svg_black" ||
    kind === "svg_color" ||
    kind === "svg_riso" ||
    kind === "svg_plotter" ||
    kind === "svg_mosaic";
  const isText = kind === "ascii_txt";
  const isRaster = !isSvg && !isText;
  const marksConfigActive = isPrintMarksActive(printMarks);
  const marksActive = isRaster ? printMarksEnabled && marksConfigActive : marksConfigActive;

  const mountedRef = useRef(true);
  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  const handleSave = async () => {
    if (isExporting) return;
    if (kind === "ascii_txt") {
      const saved = await onExportAsciiTxt();
      if (saved && mountedRef.current) onClose();
    } else if (kind === "svg_black") {
      onExportSvg({
        mode: "black_embroidery",
        threshold: svgThreshold,
        invert: svgInvert,
      });
    } else if (kind === "svg_color") {
      onExportSvg({ mode: "color_layers" });
    } else if (kind === "svg_riso") {
      onExportSvg({
        mode: "riso_plates",
        registrationMarks: printMarks.registrationMarks,
        cropMarks: printMarks.cropMarks,
        bleedMm: printMarks.bleedMm,
        dpi: printMarks.dpi,
        showTrimBox: printMarks.showTrimBox,
      });
    } else if (kind === "svg_plotter") {
      onExportSvg({ mode: "plotter_strokes" });
    } else if (kind === "svg_mosaic") {
      onExportSvg({ mode: "mosaic_polygons" });
    } else {
      const format: ExportFormat =
        kind === "jpg" ? { format: "jpg", quality: jpgQuality } : { format: kind };
      onExportRaster(format, upscale, marksActive ? printMarks : null);
    }
  };

  const { backdropProps, dialogRef } = useModalDismiss({ onClose, disabled: isExporting });

  const MAX_EXPORT_MIB = 1024;
  const estExportW = source.width * upscale;
  const estExportH = source.height * upscale;
  const estLayout = computePrintSheetLayout(estExportW, estExportH, printMarks);
  const sheetW = marksActive ? estLayout.totalW : estExportW;
  const sheetH = marksActive ? estLayout.totalH : estExportH;
  const estExportMib = (sheetW * sheetH * 4) / (1024 * 1024);
  const exceedsMemoryBudget = isRaster && estExportMib > MAX_EXPORT_MIB;

  return (
    <div className="modal-backdrop" {...backdropProps}>
      <div
        ref={dialogRef}
        tabIndex={-1}
        className="modal-card modal-card-wide"
        role="dialog"
        aria-modal="true"
        aria-labelledby="export-modal-title"
      >
        <div className="exp-modal-hdr">
          <h2 id="export-modal-title" className="modal-title">
            Export Studio
          </h2>
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <div className="exp-mode-tabs" role="tablist">
              <button type="button" role="tab" aria-selected="true" className="exp-mode-tab is-active">
                Still / Vector / Text
              </button>
              <button
                type="button"
                role="tab"
                aria-selected="false"
                className="exp-mode-tab"
                disabled={isExporting}
                onClick={onSwitchToVideo}
              >
                Video / GIF / Seq
              </button>
            </div>
            <button
              type="button"
              className="btn btn-icon btn-xs"
              onClick={onClose}
              disabled={isExporting}
              title="Close (Esc)"
              aria-label="Close export modal"
            >
              <X size={13} />
            </button>
          </div>
        </div>

        <div className="control-row">
          <div className="control-label-line">
            <span>Output Format</span>
          </div>
          <div className="upscale-grid" style={{ gridTemplateColumns: "repeat(3, 1fr)" }}>
            {(
              [
                ["png", "PNG"],
                ["jpg", "JPG"],
                ["webp", "WebP"],
                ["ascii_txt", "ASCII .TXT"],
                ["svg_black", "SVG Ink"],
                ["svg_color", "SVG Color"],
                ["svg_riso", "SVG Riso"],
                ["svg_plotter", "SVG Plot"],
                ["svg_mosaic", "SVG Mosaic"],
              ] as const
            ).map(([id, label]) => (
              <button
                type="button"
                key={id}
                className={`mode-pill ${kind === id ? "active" : ""}`}
                onClick={() => setKind(id)}
              >
                {label}
              </button>
            ))}
          </div>
        </div>

        {kind === "ascii_txt" && (
          <div className="algo-desc">
            Exports the current frame as a plain-text monospace ASCII art grid (<code>.txt</code>) using your active ASCII charset and cell size.
          </div>
        )}

        {kind === "svg_black" && (
          <>
            <div className="algo-desc">
              Exports a single watertight merged orthogonal <code>&lt;path&gt;</code> in pure black—optimized for screen printing, plotters, and embroidery digitizers.
            </div>
            <label className="control-row">
              <div className="control-label-line">
                <span>Ink Luminance Cutoff</span>
                <span className="control-value">{Math.round(svgThreshold * 100)}%</span>
              </div>
              <input
                type="range"
                min={0.1}
                max={0.9}
                step={0.05}
                value={svgThreshold}
                onChange={(e) => setSvgThreshold(parseFloat(e.target.value))}
              />
            </label>
            <button
              type="button"
              className="toggle-row"
              role="switch"
              aria-checked={svgInvert}
              onClick={() => setSvgInvert((v) => !v)}
            >
              <span>Trace Light Pixels Instead of Dark Ink</span>
              <span className={`toggle-pill ${svgInvert ? "on" : ""}`} />
            </button>
          </>
        )}

        {kind === "svg_color" && (
          <div className="algo-desc">
            Separates every distinct palette color into its own merged <code>&lt;g&gt;&lt;path/&gt;&lt;/g&gt;</code> vector layer with zero overlapping pixel seams.
          </div>
        )}

        {kind === "svg_riso" && (
          <div className="algo-desc">
            Separates each active Risograph drum into its own labeled <code>&lt;g id="drum_..."&gt;</code> spot-color plate with multiply overprint — ready for physical print &amp; screen production.
          </div>
        )}

        {kind === "svg_plotter" && (
          <div className="algo-desc">
            Exports true stroke-based vector primitives (<code>&lt;path fill="none" stroke="..."/&gt;</code> and <code>&lt;circle/&gt;</code>) sorted by nearest-neighbor travel distance for AxiDraw &amp; pen plotters.
          </div>
        )}

        {kind === "svg_mosaic" && (
          <div className="algo-desc">
            Exports clean vector polygon facets (<code>Voronoi</code>, <code>Delaunay</code>, <code>Stained Glass</code>, or <code>Isometric</code> 3D prisms) with active Mosaic grout &amp; Palette Bank colors.
          </div>
        )}

        {kind === "jpg" && (
          <label className="control-row">
            <div className="control-label-line">
              <span>JPEG Quality</span>
              <span className="control-value">{jpgQuality}%</span>
            </div>
            <input
              type="range"
              min={40}
              max={100}
              step={1}
              value={jpgQuality}
              onChange={(e) => setJpgQuality(parseInt(e.target.value, 10))}
            />
          </label>
        )}

        {isRaster && (
          <div className="control-row">
            <div className="control-label-line">
              <span>Lossless Nearest-Neighbor Print Scale</span>
              <span className="control-value">
                {estExportW} × {estExportH} px
                {marksActive ? ` · Sheet ${sheetW} × ${sheetH} px` : ""} (~{estExportMib.toFixed(0)} MiB)
              </span>
            </div>
            <div className="upscale-grid">
              {UPSCALE_OPTIONS.map((factor) => {
                const factorW = source.width * factor;
                const factorH = source.height * factor;
                const factorLayout = computePrintSheetLayout(factorW, factorH, printMarks);
                const factorSheetW = marksActive ? factorLayout.totalW : factorW;
                const factorSheetH = marksActive ? factorLayout.totalH : factorH;
                const factorMib = (factorSheetW * factorSheetH * 4) / (1024 * 1024);
                const overLimit = factorMib > MAX_EXPORT_MIB;
                return (
                  <button
                    type="button"
                    key={factor}
                    className={`mode-pill ${upscale === factor ? "active" : ""}`}
                    disabled={overLimit}
                    title={
                      overLimit
                        ? `${factorSheetW}×${factorSheetH} (~${factorMib.toFixed(0)} MiB) exceeds ${MAX_EXPORT_MIB} MiB budget`
                        : `${factorW}×${factorH} px${marksActive ? ` (sheet ${factorSheetW}×${factorSheetH})` : ""}`
                    }
                    onClick={() => setUpscale(factor)}
                  >
                    {factor}×
                  </button>
                );
              })}
            </div>
            {exceedsMemoryBudget && (
              <div className="algo-desc" style={{ color: "var(--coral)" }}>
                Selected scale (~{estExportMib.toFixed(0)} MiB RGBA) exceeds the {MAX_EXPORT_MIB} MiB safety limit. Choose a lower scale.
              </div>
            )}
          </div>
        )}

        {(isRaster || kind === "svg_riso") && (
          <div className="control-row" style={{ gap: 8 }}>
            <div className="control-label-line">
              <span>Print Marks &amp; Bleed</span>
              <span className="control-value">
                {marksActive
                  ? `${printMarks.bleedMm.toFixed(1)}mm bleed · ${printMarks.dpi} DPI`
                  : "Off (exact image bounds)"}
              </span>
            </div>

            {isRaster ? (
              <button
                type="button"
                className="toggle-row"
                role="switch"
                aria-checked={printMarksEnabled}
                onClick={() => {
                  if (!printMarksEnabled && !marksConfigActive) {
                    onChangePrintMarks((prev) => ({ ...prev, cropMarks: "standard" }));
                  }
                  onTogglePrintMarksEnabled();
                }}
              >
                <span>Include Print Marks &amp; Bleed</span>
                <span className={`toggle-pill ${printMarksEnabled ? "on" : ""}`} />
              </button>
            ) : (
              <button
                type="button"
                className="toggle-row"
                role="switch"
                aria-checked={printMarksEnabled}
                onClick={onTogglePrintMarksEnabled}
              >
                <span>Live Canvas Preview</span>
                <span className={`toggle-pill ${printMarksEnabled ? "on" : ""}`} />
              </button>
            )}

            <div className="mode-pills">
              {CROP_MARK_OPTIONS.map((opt) => (
                <button
                  type="button"
                  key={opt.id}
                  className={`mode-pill ${printMarks.cropMarks === opt.id ? "active" : ""}`}
                  onClick={() => {
                    onChangePrintMarks((prev) => ({ ...prev, cropMarks: opt.id }));
                    if (isRaster && opt.id !== "none" && !printMarksEnabled) {
                      onTogglePrintMarksEnabled();
                    }
                  }}
                >
                  {opt.label}
                </button>
              ))}
            </div>

            <label className="control-row">
              <div className="control-label-line">
                <span>Bleed</span>
                <div style={{ display: "flex", alignItems: "center", gap: 4 }}>
                  {BLEED_QUICK_MM.map((mm) => (
                    <button
                      type="button"
                      key={mm}
                      className={`mode-pill ${printMarks.bleedMm === mm ? "active" : ""}`}
                      style={{ height: 20, padding: "0 7px", fontSize: 10 }}
                      onClick={() => {
                        onChangePrintMarks((prev) => ({ ...prev, bleedMm: mm }));
                        if (isRaster && mm > 0 && !printMarksEnabled) {
                          onTogglePrintMarksEnabled();
                        }
                      }}
                    >
                      {mm}mm
                    </button>
                  ))}
                  <span className="control-value" style={{ minWidth: 44, textAlign: "right" }}>
                    {printMarks.bleedMm.toFixed(1)} mm
                  </span>
                </div>
              </div>
              <input
                type="range"
                min={0}
                max={15}
                step={0.5}
                value={printMarks.bleedMm}
                onChange={(e) => {
                  const nextBleed = parseFloat(e.target.value);
                  onChangePrintMarks((prev) => ({ ...prev, bleedMm: nextBleed }));
                  if (isRaster && nextBleed > 0 && !printMarksEnabled) {
                    onTogglePrintMarksEnabled();
                  }
                }}
              />
            </label>

            <div className="control-row">
              <div className="control-label-line">
                <span>Print DPI</span>
                <span className="control-value">{printMarks.dpi} DPI</span>
              </div>
              <div className="mode-pills">
                {DPI_OPTIONS.map((d) => (
                  <button
                    type="button"
                    key={d}
                    className={`mode-pill ${printMarks.dpi === d ? "active" : ""}`}
                    onClick={() => onChangePrintMarks((prev) => ({ ...prev, dpi: d }))}
                  >
                    {d} DPI
                  </button>
                ))}
              </div>
            </div>

            {isRaster && (
              <div className="control-row">
                <div className="control-label-line">
                  <span>Sheet Paper</span>
                  <span className="control-value">
                    {PAPER_SWATCHES.find((s) => {
                      const cur = printMarks.paperColor ?? [255, 255, 255];
                      return (
                        s.rgb[0] === cur[0] &&
                        s.rgb[1] === cur[1] &&
                        s.rgb[2] === cur[2]
                      );
                    })?.label ?? "Custom"}
                  </span>
                </div>
                <div className="upscale-grid" style={{ gridTemplateColumns: "repeat(4, 1fr)" }}>
                  {PAPER_SWATCHES.map((swatch) => {
                    const cur = printMarks.paperColor ?? [255, 255, 255];
                    const isActive =
                      swatch.rgb[0] === cur[0] &&
                      swatch.rgb[1] === cur[1] &&
                      swatch.rgb[2] === cur[2];
                    return (
                      <button
                        type="button"
                        key={swatch.id}
                        className={`mode-pill ${isActive ? "active" : ""}`}
                        style={{
                          display: "inline-flex",
                          alignItems: "center",
                          justifyContent: "center",
                          gap: 5,
                        }}
                        onClick={() =>
                          onChangePrintMarks((prev) => ({ ...prev, paperColor: swatch.rgb }))
                        }
                      >
                        <span
                          className="swatch"
                          style={{
                            width: 10,
                            height: 10,
                            background: `rgb(${swatch.rgb[0]}, ${swatch.rgb[1]}, ${swatch.rgb[2]})`,
                          }}
                        />
                        <span>{swatch.label}</span>
                      </button>
                    );
                  })}
                </div>
              </div>
            )}

            {printMarks.cropMarks !== "none" && (
              <button
                type="button"
                className="toggle-row"
                role="switch"
                aria-checked={printMarks.registrationMarks}
                onClick={() =>
                  onChangePrintMarks((prev) => ({
                    ...prev,
                    registrationMarks: !prev.registrationMarks,
                  }))
                }
              >
                <span>Registration Crosshairs</span>
                <span className={`toggle-pill ${printMarks.registrationMarks ? "on" : ""}`} />
              </button>
            )}

            <button
              type="button"
              className="toggle-row"
              role="switch"
              aria-checked={printMarks.showTrimBox}
              onClick={() => {
                const nextTrim = !printMarks.showTrimBox;
                onChangePrintMarks((prev) => ({ ...prev, showTrimBox: nextTrim }));
                if (isRaster && nextTrim && !printMarksEnabled) {
                  onTogglePrintMarksEnabled();
                }
              }}
            >
              <span>Show Trim Box Guide</span>
              <span className={`toggle-pill ${printMarks.showTrimBox ? "on" : ""}`} />
            </button>
          </div>
        )}

        <div className="modal-actions">
          <button type="button" className="btn" onClick={onClose} disabled={isExporting}>
            Cancel
          </button>
          <button
            type="button"
            className="btn btn-primary"
            disabled={isExporting || exceedsMemoryBudget}
            onClick={() => void handleSave()}
          >
            {isExporting
              ? "Exporting…"
              : isText
              ? "Save ASCII .TXT…"
              : isSvg
              ? "Save Vector SVG…"
              : `Save ${kind.toUpperCase()}…`}
          </button>
        </div>
      </div>
    </div>
  );
}
