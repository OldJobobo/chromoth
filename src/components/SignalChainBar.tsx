import { useEffect, useRef, useState } from "react";
import {
  Bookmark,
  Bot,
  ChevronDown,
  ClipboardCopy,
  ClipboardPaste,
  Download,
  FileCode2,
  FileText,
  Film,
  FolderOpen,
  FolderUp,
  Image as ImageIcon,
  Layers,
  Plus,
  Save,
  Sparkles,
  Zap,
} from "lucide-react";
import type {
  AlgorithmDescriptor,
  AnimationExportProgress,
  EffectKind,
  LastAnimExport,
  Palette,
  PipelineConfig,
  SourceInfo,
  SvgExportMode,
} from "../types";

export interface SignalChainBarProps {
  source: SourceInfo | null;
  config: PipelineConfig;
  algorithms: AlgorithmDescriptor[];
  palettes: Palette[];
  activeModule: string;
  agentAction: string | null;
  controlSocket: string;
  busyAction: string | null;
  lastAnimExport: LastAnimExport | null;
  animExportProgress: AnimationExportProgress | null;
  onFocusModule: (moduleKey: string) => void;
  onToggleGenerator: () => void;
  onToggleEffectEnabled: (id: string) => void;
  onAddEffect: (kind: EffectKind) => void;
  onOpenFile: () => void;
  onOpenVideo: () => void;
  onOpenProject: () => void;
  onSaveProject: () => void;
  onOpenBatch: () => void;
  onPasteClipboard: () => void;
  onCopyClipboard: () => void;
  onLoadSample: () => void;
  onNewGeneratorCanvas: () => void;
  onOpenPresets: () => void;
  onOpenExport: () => void;
  onQuickExportPng: () => void;
  onQuickExportSvg: (mode: SvgExportMode) => void;
  onExportAsciiTxt: () => void;
  onOpenAnimExport: () => void;
  onQuickReExportAnim: () => void;
  onCopyAgentInfo: () => void;
}

const FX_MENU: { kind: EffectKind; label: string; group: string }[] = [
  { kind: "pixel_sort", label: "Pixel Sort (Masked)", group: "TIME" },
  { kind: "slit_scan", label: "Slit-Scan (Temporal)", group: "TIME" },
  { kind: "datamosh", label: "Datamosh (Optical Flow)", group: "TIME" },
  { kind: "feedback_loop", label: "Feedback Loop (Tunnel)", group: "TIME" },
  { kind: "blob_track", label: "Blob Track (CV HUD)", group: "HUD" },
  { kind: "displacement", label: "Displacement (Glass/Warp)", group: "OPTICS" },
  { kind: "thermal", label: "Thermal / FLIR", group: "COLOR" },
  { kind: "low_poly", label: "Low Poly (Crystal)", group: "VECTOR" },
  { kind: "ntsc_vhs", label: "NTSC / VHS Signal", group: "ANALOG" },
  { kind: "ink_bleed", label: "Ink Bleed (Trash Press)", group: "PRINT" },
  { kind: "copyscan", label: "Copyscan (Photocopy)", group: "PRINT" },
  { kind: "pixel_disintegrate", label: "Pixel Disintegrate", group: "ANIM" },
  { kind: "corona_pulse", label: "Corona Pulse", group: "ANIM" },
  { kind: "scanline_melt", label: "Scanline Melt", group: "ANIM" },
  { kind: "echo_trail", label: "Echo Trail", group: "ANIM" },
  { kind: "ascii_overlay", label: "ASCII Overlay", group: "ANIM" },
  { kind: "epsilon_glow", label: "Epsilon Glow", group: "OPTICS" },
  { kind: "chromatic_aberration", label: "Chromatic Aberration", group: "OPTICS" },
  { kind: "jpeg_glitch", label: "JPEG Glitch", group: "GLITCH" },
  { kind: "lick", label: "Lick (Wet Smear)", group: "MEDIA" },
  { kind: "stress_relief", label: "Stress Relief", group: "MEDIA" },
  { kind: "tint", label: "Tint / Wash", group: "COLOR" },
  { kind: "blur", label: "Blur", group: "FILTER" },
  { kind: "sharpen", label: "Sharpen", group: "FILTER" },
];

function shortEffectLabel(kind: EffectKind): string {
  switch (kind) {
    case "ink_bleed":
      return "INK BLEED";
    case "copyscan":
      return "COPYSCAN";
    case "ntsc_vhs":
      return "NTSC/VHS";
    case "blob_track":
      return "BLOB HUD";
    case "displacement":
      return "DISPLACE";
    case "thermal":
      return "THERMAL";
    case "low_poly":
      return "LOW POLY";
    case "pixel_sort":
      return "PX SORT";
    case "slit_scan":
      return "SLIT-SCAN";
    case "datamosh":
      return "DATAMOSH";
    case "feedback_loop":
      return "FEEDBACK";
    case "epsilon_glow":
      return "GLOW";
    case "chromatic_aberration":
      return "CHROMA";
    case "jpeg_glitch":
      return "JPEG";
    case "blur":
      return "BLUR";
    case "sharpen":
      return "SHARP";
    case "tint":
      return "TINT";
    case "lick":
      return "LICK";
    case "stress_relief":
      return "STRESS";
    case "pixel_disintegrate":
      return "DISINTEGRATE";
    case "corona_pulse":
      return "CORONA";
    case "scanline_melt":
      return "MELT";
    case "echo_trail":
      return "ECHO";
    case "ascii_overlay":
      return "ASCII FX";
  }
}

export function SignalChainBar({
  source,
  config,
  algorithms,
  palettes,
  activeModule,
  agentAction,
  controlSocket,
  busyAction,
  lastAnimExport,
  animExportProgress,
  onFocusModule,
  onToggleGenerator,
  onToggleEffectEnabled,
  onAddEffect,
  onOpenFile,
  onOpenVideo,
  onOpenProject,
  onSaveProject,
  onOpenBatch,
  onPasteClipboard,
  onCopyClipboard,
  onLoadSample,
  onNewGeneratorCanvas,
  onOpenPresets,
  onOpenExport,
  onQuickExportPng,
  onQuickExportSvg,
  onExportAsciiTxt,
  onOpenAnimExport,
  onQuickReExportAnim,
  onCopyAgentInfo,
}: SignalChainBarProps) {
  const [fileMenuOpen, setFileMenuOpen] = useState(false);
  const [fxMenuOpen, setFxMenuOpen] = useState(false);
  const [exportMenuOpen, setExportMenuOpen] = useState(false);
  const barRef = useRef<HTMLElement | null>(null);

  useEffect(() => {
    const onDocDown = (e: MouseEvent) => {
      if (barRef.current && !barRef.current.contains(e.target as Node)) {
        setFileMenuOpen(false);
        setFxMenuOpen(false);
        setExportMenuOpen(false);
      }
    };
    window.addEventListener("mousedown", onDocDown);
    return () => window.removeEventListener("mousedown", onDocDown);
  }, []);

  const activeAlgo = algorithms.find((a) => a.id === config.algorithm.id);
  const activePalette = palettes.find((p) => p.id === config.color.paletteId);
  const activeRisoDrums = config.riso?.drums?.filter((d) => d.enabled).length ?? 0;
  const engineLabel =
    config.mode === "dither"
      ? (activeAlgo?.name ?? config.algorithm.id).toUpperCase()
      : config.mode === "ascii"
      ? `ASCII · ${config.ascii.cellSize}PX`
      : config.mode === "risograph"
      ? `RISO · ${activeRisoDrums} DRUM${activeRisoDrums === 1 ? "" : "S"}`
      : config.mode === "plotter"
      ? `PLOT · ${(config.plotter?.algorithm ?? "line_raster").replace("_", " ").toUpperCase()}`
      : `SHAPES · ${config.shapeShifter.distribution.toUpperCase()}`;

  const paletteCount = config.color.customColors?.length ?? activePalette?.colors.length ?? config.color.depth;
  const compActive =
    config.compositor &&
    (config.compositor.blend !== "normal" ||
      config.compositor.opacity < 0.99 ||
      config.compositor.mask !== "none");

  return (
    <header className="rack-patchbar" ref={barRef}>
      {/* Left: Brand + File Menu */}
      <div className="pb-left">
        <div className="pb-brand">
          <span className="pb-led" />
          <span className="pb-title">CHROMOTH</span>
        </div>

        <div className="pb-dropdown-anchor">
          <button
            className={`rk-btn ${fileMenuOpen ? "is-acid" : ""}`}
            onClick={() => {
              setFileMenuOpen((v) => !v);
              setFxMenuOpen(false);
            }}
          >
            <span>FILE</span>
            <ChevronDown size={11} />
          </button>

          {fileMenuOpen && (
            <div className="pb-popover">
              <button
                className="pb-pop-item"
                onClick={() => {
                  setFileMenuOpen(false);
                  onOpenFile();
                }}
              >
                <FolderOpen size={13} />
                <span>Open Image…</span>
                <kbd>Ctrl+O</kbd>
              </button>
              <button
                className="pb-pop-item"
                onClick={() => {
                  setFileMenuOpen(false);
                  onOpenVideo();
                }}
              >
                <Film size={13} />
                <span>Import Video / GIF…</span>
                <kbd>FFmpeg</kbd>
              </button>
              <div className="pb-pop-sep" />
              <button
                className="pb-pop-item"
                onClick={() => {
                  setFileMenuOpen(false);
                  onOpenProject();
                }}
              >
                <FolderUp size={13} />
                <span>Open Project (.chromoth)</span>
              </button>
              <button
                className="pb-pop-item"
                disabled={!source}
                onClick={() => {
                  setFileMenuOpen(false);
                  onSaveProject();
                }}
              >
                <Save size={13} />
                <span>Save Project (.chromoth)</span>
              </button>
              <button
                className="pb-pop-item"
                onClick={() => {
                  setFileMenuOpen(false);
                  onOpenBatch();
                }}
              >
                <Layers size={13} />
                <span>Batch Process…</span>
              </button>
              <div className="pb-pop-sep" />
              <button
                className="pb-pop-item"
                onClick={() => {
                  setFileMenuOpen(false);
                  onPasteClipboard();
                }}
              >
                <ClipboardPaste size={13} />
                <span>Paste from Clipboard</span>
                <kbd>Ctrl+V</kbd>
              </button>
              <button
                className="pb-pop-item"
                disabled={!source}
                onClick={() => {
                  setFileMenuOpen(false);
                  onCopyClipboard();
                }}
              >
                <ClipboardCopy size={13} />
                <span>Copy Rendered Frame</span>
                <kbd>Ctrl+C</kbd>
              </button>
              <button
                className="pb-pop-item"
                onClick={() => {
                  setFileMenuOpen(false);
                  onNewGeneratorCanvas();
                }}
              >
                <Sparkles size={13} />
                <span>New Generator Canvas…</span>
                <kbd>LIVE</kbd>
              </button>
              <button
                className="pb-pop-item"
                onClick={() => {
                  setFileMenuOpen(false);
                  onLoadSample();
                }}
              >
                <Sparkles size={13} />
                <span>Calibration Card</span>
              </button>
            </div>
          )}
        </div>
      </div>

      {/* Center: Interactive Signal-Chain Patchbar */}
      <nav className="signal-chain" aria-label="Signal Pipeline">
        <button
          className={`sc-node ${activeModule === "source" && config.generator?.enabled ? "is-selected" : ""} ${
            config.generator?.enabled ? "" : "is-bypassed"
          }`}
          onClick={() => {
            if (config.generator?.enabled) {
              onFocusModule("source");
            } else {
              onToggleGenerator();
            }
          }}
          title={
            config.generator?.enabled
              ? "Focus Live Generator module in rack"
              : "Enable Live Kinetic Type & Procedural Generator module"
          }
        >
          <span className="sc-led" />
          <span>{config.generator?.enabled ? "GEN" : "MEDIA"}</span>
        </button>

        <span className="sc-wire" aria-hidden="true" />

        <button
          className={`sc-node ${activeModule === "tone" ? "is-selected" : ""}`}
          onClick={() => onFocusModule("tone")}
          title="Focus Pre-Tone module"
        >
          <span className="sc-led" />
          <span>TONE</span>
        </button>

        <span className="sc-wire" aria-hidden="true" />

        <button
          className={`sc-node ${activeModule === "engine" ? "is-selected" : ""}`}
          onClick={() => onFocusModule("engine")}
          title="Focus active Dither / ASCII / Shape Shifter engine"
        >
          <span className="sc-led" />
          <span>{engineLabel}</span>
        </button>

        <span className="sc-wire" aria-hidden="true" />

        <button
          className={`sc-node ${activeModule === "palette" ? "is-selected" : ""}`}
          onClick={() => onFocusModule("palette")}
          title="Focus Palette Bank"
        >
          <span className="sc-led" />
          <span>PALETTE ({paletteCount})</span>
        </button>

        {config.effectStack.map((layer) => (
          <div key={layer.id} className="sc-fx-wrap">
            <span className="sc-wire" aria-hidden="true" />
            <div
              className={`sc-node is-fx ${layer.enabled ? "" : "is-bypassed"} ${
                activeModule === layer.id ? "is-selected" : ""
              }`}
            >
              <button
                className="sc-led-btn"
                title={layer.enabled ? "Click to bypass FX" : "Click to enable FX"}
                onClick={(e) => {
                  e.stopPropagation();
                  onToggleEffectEnabled(layer.id);
                }}
              >
                <span className="sc-led" />
              </button>
              <button
                className="sc-label-btn"
                onClick={() => onFocusModule(layer.id)}
                title={`Focus ${layer.params.kind}`}
              >
                {shortEffectLabel(layer.params.kind)}
              </button>
            </div>
          </div>
        ))}

        <span className="sc-wire" aria-hidden="true" />

        <button
          className={`sc-node ${activeModule === "compositor" ? "is-selected" : ""} ${
            compActive ? "" : "is-bypassed"
          }`}
          onClick={() => onFocusModule("compositor")}
          title="Focus Output Compositor & Mask"
        >
          <span className="sc-led" />
          <span>
            {compActive
              ? `MIX · ${config.compositor.blend.toUpperCase()}`
              : "MIX"}
          </span>
        </button>

        <span className="sc-wire" aria-hidden="true" />

        <div className="pb-dropdown-anchor">
          <button
            className={`sc-add ${fxMenuOpen ? "is-open" : ""}`}
            onClick={() => {
              setFxMenuOpen((v) => !v);
              setFileMenuOpen(false);
            }}
            title="Patch a new Post-FX module into the signal chain"
          >
            <Plus size={11} />
            <span>FX</span>
          </button>

          {fxMenuOpen && (
            <div className="pb-popover pb-popover-fx">
              <div className="pb-pop-title">PATCH POST-FX MODULE</div>
              {FX_MENU.map((item) => (
                <button
                  key={item.kind}
                  className="pb-pop-item"
                  onClick={() => {
                    setFxMenuOpen(false);
                    onAddEffect(item.kind);
                  }}
                >
                  <span>{item.label}</span>
                  <kbd>{item.group}</kbd>
                </button>
              ))}
            </div>
          )}
        </div>
      </nav>

      {/* Right: Presets + Agent LED + Export */}
      <div className="pb-right">
        <button className="rk-btn" onClick={onOpenPresets} title="Presets (P)">
          <Bookmark size={12} />
          <span>PRESETS</span>
        </button>

        <button
          className={`rk-btn rk-agent ${agentAction ? "is-pulsing" : ""}`}
          onClick={onCopyAgentInfo}
          title={`Live Agent Control on ${controlSocket} — click to copy socket`}
        >
          <span className="agent-led" />
          <Bot size={12} />
          <span>{agentAction ? agentAction.toUpperCase() : "AGENT"}</span>
        </button>

        <div className="pb-dropdown-anchor">
          <button
            className={`rk-btn rk-export ${exportMenuOpen ? "is-open" : ""}`}
            onClick={() => {
              setExportMenuOpen((v) => !v);
              setFileMenuOpen(false);
              setFxMenuOpen(false);
            }}
            disabled={!source}
            title="Export PNG, JPG, WebP, SVG, Riso Plates, Plotter Strokes, ASCII .txt, MP4, WebM, GIF, or PNG Sequence"
            aria-expanded={exportMenuOpen}
            aria-haspopup="menu"
          >
            {busyAction === "anim_export" ? (
              <>
                <Film size={12} />
                <span>
                  {animExportProgress?.phase === "encoding"
                    ? "ENCODING…"
                    : `${Math.round(animExportProgress?.percent ?? 0)}%`}
                </span>
              </>
            ) : (
              <>
                <Download size={12} />
                <span>{busyAction === "export" ? "EXPORTING…" : "EXPORT"}</span>
              </>
            )}
            <ChevronDown size={11} />
          </button>

          {exportMenuOpen && (
            <div className="pb-popover pb-popover-export" role="menu">
              <div className="pb-pop-title">EXPORT ASSETS</div>

              <div className="pb-pop-section">Still Image</div>
              <button
                className="pb-pop-item is-accent-item"
                disabled={busyAction === "export"}
                onClick={() => {
                  setExportMenuOpen(false);
                  onQuickExportPng();
                }}
              >
                <ImageIcon size={13} />
                <span>Export PNG (Current Frame)…</span>
                <kbd>PNG</kbd>
              </button>
              <button
                className="pb-pop-item"
                onClick={() => {
                  setExportMenuOpen(false);
                  onOpenExport();
                }}
              >
                <Download size={13} />
                <span>Image &amp; Vector Studio (PNG / JPG / WebP / SVG)…</span>
                <kbd>Ctrl+E</kbd>
              </button>
              <button
                className="pb-pop-item"
                disabled={busyAction === "copy"}
                onClick={() => {
                  setExportMenuOpen(false);
                  onCopyClipboard();
                }}
              >
                <ClipboardCopy size={13} />
                <span>Copy Frame to Clipboard</span>
                <kbd>Ctrl+C</kbd>
              </button>

              <div className="pb-pop-sep" />
              <div className="pb-pop-section">Video &amp; Motion</div>
              <button
                className="pb-pop-item"
                onClick={() => {
                  setExportMenuOpen(false);
                  onOpenAnimExport();
                }}
              >
                <Film size={13} />
                <span>Export Video / GIF / PNG Sequence…</span>
                <kbd>Ctrl+⇧+E</kbd>
              </button>
              {lastAnimExport && (
                <button
                  className="pb-pop-item"
                  disabled={busyAction === "anim_export"}
                  onClick={() => {
                    setExportMenuOpen(false);
                    onQuickReExportAnim();
                  }}
                  title={`Quick overwrite ${lastAnimExport.path}`}
                >
                  <Zap size={13} />
                  <span>
                    Quick Re-Export{" "}
                    {lastAnimExport.path.split(/[\\/]/).pop() ?? lastAnimExport.format.toUpperCase()}
                  </span>
                  <kbd>FAST</kbd>
                </button>
              )}

              <div className="pb-pop-sep" />
              <div className="pb-pop-section">Print, Vector &amp; Text</div>
              <button
                className="pb-pop-item"
                disabled={busyAction === "export"}
                onClick={() => {
                  setExportMenuOpen(false);
                  onQuickExportSvg({ mode: "black_embroidery", threshold: 0.5, invert: false });
                }}
              >
                <FileCode2 size={13} />
                <span>SVG Ink / Embroidery Paths…</span>
                <kbd>SVG</kbd>
              </button>
              <button
                className="pb-pop-item"
                disabled={busyAction === "export"}
                onClick={() => {
                  setExportMenuOpen(false);
                  onQuickExportSvg({ mode: "color_layers" });
                }}
              >
                <FileCode2 size={13} />
                <span>SVG Color Layers…</span>
                <kbd>SVG</kbd>
              </button>
              <button
                className="pb-pop-item"
                disabled={busyAction === "export"}
                onClick={() => {
                  setExportMenuOpen(false);
                  onQuickExportSvg({ mode: "riso_plates", registrationMarks: true });
                }}
              >
                <FileCode2 size={13} />
                <span>SVG Risograph Spot Plates…</span>
                <kbd>RISO</kbd>
              </button>
              <button
                className="pb-pop-item"
                disabled={busyAction === "export"}
                onClick={() => {
                  setExportMenuOpen(false);
                  onQuickExportSvg({ mode: "plotter_strokes" });
                }}
              >
                <FileCode2 size={13} />
                <span>SVG Pen Plotter Strokes…</span>
                <kbd>PLOT</kbd>
              </button>
              <button
                className="pb-pop-item"
                onClick={() => {
                  setExportMenuOpen(false);
                  onExportAsciiTxt();
                }}
              >
                <FileText size={13} />
                <span>ASCII Character Grid…</span>
                <kbd>.TXT</kbd>
              </button>

              <div className="pb-pop-sep" />
              <div className="pb-pop-section">Project &amp; Batch</div>
              <button
                className="pb-pop-item"
                onClick={() => {
                  setExportMenuOpen(false);
                  onSaveProject();
                }}
              >
                <Save size={13} />
                <span>Save Project Bundle…</span>
                <kbd>.CHROMOTH</kbd>
              </button>
              <button
                className="pb-pop-item"
                onClick={() => {
                  setExportMenuOpen(false);
                  onOpenBatch();
                }}
              >
                <Layers size={13} />
                <span>Batch Export Folder…</span>
                <kbd>BATCH</kbd>
              </button>
            </div>
          )}
        </div>
      </div>
    </header>
  );
}
