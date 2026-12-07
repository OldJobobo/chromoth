import { memo, useEffect, useRef, useState } from "react";
import { useDismissablePopover } from "../lib/useDismissableLayer";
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
  printMarksEnabled?: boolean;
  lastAnimExport: LastAnimExport | null;
  animExportProgress: AnimationExportProgress | null;
  onFocusModule: (moduleKey: string) => void;
  onToggleGenerator: () => void;
  onToggleEffectEnabled: (id: string) => void;
  onAddEffect: (kind: EffectKind) => void;
  onAddEngineLayer?: (engine: import("../types").RenderMode) => void;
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
  { kind: "engine_layer", label: "Engine Mix Track (Layer Any Engine)", group: "MIX" },
  { kind: "scan_processor", label: "Scan Processor (Rutt-Etra 3D)", group: "SYNTH" },
  { kind: "crt_monitor", label: "CRT Monitor (Filmed Tube)", group: "SYNTH" },
  { kind: "analog_studio_chain", label: "Analog Studio Chain (Vidicon/VHS)", group: "SYNTH" },
  { kind: "signal_faults", label: "Signal Faults (Degauss/Sync/Wall)", group: "SYNTH" },
  { kind: "water_caustics", label: "Water Caustics", group: "SURFACE" },
  { kind: "liquid_chrome", label: "Liquid Chrome", group: "SURFACE" },
  { kind: "topographic_isolines", label: "Topographic Isolines", group: "SURFACE" },
  { kind: "domain_warped_smoke", label: "Domain-Warped Smoke", group: "SURFACE" },
  { kind: "crumpled_paper", label: "Crumpled Paper", group: "SURFACE" },
  { kind: "dithered_posterize", label: "Dithered Posterize", group: "SURFACE" },
  { kind: "pixel_sort", label: "Pixel Sort (Masked)", group: "TIME" },
  { kind: "slit_scan", label: "Slit-Scan (Temporal)", group: "TIME" },
  { kind: "datamosh", label: "Datamosh (Optical Flow)", group: "TIME" },
  { kind: "feedback_loop", label: "Feedback Loop (Tunnel)", group: "TIME" },
  { kind: "blob_track", label: "Blob Track (CV HUD)", group: "HUD" },
  { kind: "displacement", label: "Displacement (Glass/Warp)", group: "OPTICS" },
  { kind: "thermal", label: "Thermal / FLIR", group: "COLOR" },
  { kind: "low_poly", label: "Low Poly (Crystal)", group: "VECTOR" },
  { kind: "ntsc_vhs", label: "NTSC / VHS Signal", group: "ANALOG" },
  { kind: "letterpress", label: "Letterpress (Deboss)", group: "PRINT" },
  { kind: "pigment_pool", label: "Pigment Pool (Watercolor)", group: "PRINT" },
  { kind: "graphite_dry_brush", label: "Graphite / Dry Brush", group: "PRINT" },
  { kind: "paper_fold_edge", label: "Paper Fold & Deckle", group: "PRINT" },
  { kind: "ink_bleed", label: "Ink Bleed (Trash Press)", group: "PRINT" },
  { kind: "copyscan", label: "Copyscan (Photocopy)", group: "PRINT" },
  { kind: "scuff_scratches", label: "Scuff Scratches", group: "WEAR" },
  { kind: "print_wear", label: "Print Wear (Stain/Char/FP)", group: "WEAR" },
  { kind: "lenticular", label: "Lenticular / Fresnel", group: "OPTICS" },
  { kind: "diffraction", label: "Diffraction / Polarizer", group: "OPTICS" },
  { kind: "calcite_split", label: "Calcite Double-Image", group: "OPTICS" },
  { kind: "film_stock", label: "Film Stock & 3D LUT", group: "CINEMA" },
  { kind: "anamorphic_lens", label: "Anamorphic & Iris", group: "CINEMA" },
  { kind: "noir_atmosphere", label: "Noir & Rain Atmosphere", group: "CINEMA" },
  { kind: "heat_fracture", label: "Heat Mirage / Fracture", group: "CINEMA" },
  { kind: "display_optics", label: "Display & Dichroic Optics", group: "OPTICS" },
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
    case "letterpress":
      return "PRESS";
    case "pigment_pool":
      return "PIGMENT";
    case "graphite_dry_brush":
      return "GRAPHITE";
    case "paper_fold_edge":
      return "FOLD/EDGE";
    case "scuff_scratches":
      return "SCUFF";
    case "print_wear":
      return "WEAR";
    case "lenticular":
      return "LENS";
    case "diffraction":
      return "DIFFRACT";
    case "calcite_split":
      return "CALCITE";
    case "film_stock":
      return "FILM";
    case "anamorphic_lens":
      return "ANAMORPH";
    case "noir_atmosphere":
      return "NOIR";
    case "heat_fracture":
      return "HEAT/FX";
    case "display_optics":
      return "DISPLAY";
    case "water_caustics":
      return "CAUSTICS";
    case "liquid_chrome":
      return "CHROME";
    case "topographic_isolines":
      return "ISOLINES";
    case "domain_warped_smoke":
      return "SMOKE";
    case "crumpled_paper":
      return "CRUMPLE";
    case "dithered_posterize":
      return "POSTERIZE";
    case "scan_processor":
      return "RUTT-ETRA";
    case "crt_monitor":
      return "CRT TUBE";
    case "analog_studio_chain":
      return "VIDICON";
    case "signal_faults":
      return "FAULTS";
    case "engine_layer":
      return "ENGINE";
  }
}

function shortEngineBadge(mode: import("../types").RenderMode): string {
  switch (mode) {
    case "direct":
      return "DIRECT";
    case "dither":
      return "DITHER";
    case "analog_synth":
      return "SYNTH";
    case "cmyk_press":
      return "CMYK";
    case "mosaic":
      return "MOSAIC";
    case "ascii":
      return "ASCII";
    case "shape_shifter":
      return "SHAPE";
    case "risograph":
      return "RISO";
    case "plotter":
      return "PLOT";
  }
}

const ENGINE_TRACK_MENU: { id: import("../types").RenderMode; label: string; tag: string }[] = [
  { id: "analog_synth", label: "Analog Video Synth Track", tag: "SYNTH" },
  { id: "cmyk_press", label: "CMYK & Engraving Press Track", tag: "CMYK" },
  { id: "mosaic", label: "Geometric Mosaic Track", tag: "MOSAIC" },
  { id: "dither", label: "Dither Engine Track", tag: "DITHER" },
  { id: "plotter", label: "Pen Plotter Stroke Track", tag: "PLOT" },
  { id: "risograph", label: "Risograph Ink Track", tag: "RISO" },
  { id: "ascii", label: "ASCII Character Track", tag: "ASCII" },
  { id: "shape_shifter", label: "Shape Shifter Track", tag: "SHAPE" },
  { id: "direct", label: "Direct Tone Grade Track", tag: "DIRECT" },
];

function SignalChainBarImpl({
  source,
  config,
  algorithms,
  palettes,
  activeModule,
  agentAction,
  controlSocket,
  busyAction,
  printMarksEnabled = false,
  lastAnimExport,
  animExportProgress,
  onFocusModule,
  onToggleGenerator,
  onToggleEffectEnabled,
  onAddEffect,
  onAddEngineLayer,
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
  const [openMenu, setOpenMenu] = useState<"file" | "fx" | "engine" | "export" | null>(null);
  const closeMenus = () => setOpenMenu(null);
  const headerRef = useRef<HTMLElement | null>(null);
  const fxBtnRef = useRef<HTMLButtonElement | null>(null);
  const engineBtnRef = useRef<HTMLButtonElement | null>(null);
  const activeMenuTriggerRef = useRef<HTMLElement | null>(null);
  const [fxMenuPos, setFxMenuPos] = useState<{ top: number; left: number } | null>(null);
  const [engineMenuPos, setEngineMenuPos] = useState<{ top: number; left: number } | null>(null);

  const closeMenusForDialog = () => {
    const trigger = activeMenuTriggerRef.current;
    if (trigger && trigger.isConnected) {
      trigger.focus({ preventScroll: true });
    }
    setOpenMenu(null);
  };

  useEffect(() => {
    if (!openMenu) {
      activeMenuTriggerRef.current = null;
      setFxMenuPos(null);
      setEngineMenuPos(null);
      return;
    }
    const trigger = headerRef.current?.querySelector<HTMLElement>(
      `[data-pb-menu="${openMenu}"] button`
    );
    activeMenuTriggerRef.current = trigger ?? null;

    if (openMenu !== "fx" && openMenu !== "engine") {
      setFxMenuPos(null);
      setEngineMenuPos(null);
      return;
    }
    const updateMenuPos = () => {
      if (openMenu === "fx") {
        const rect = fxBtnRef.current?.getBoundingClientRect();
        if (!rect) return;
        const menuW = 240;
        const clampedLeft = Math.max(
          8,
          Math.min(window.innerWidth - menuW - 8, rect.right - menuW)
        );
        setFxMenuPos({ top: rect.bottom + 6, left: clampedLeft });
      } else if (openMenu === "engine") {
        const rect = engineBtnRef.current?.getBoundingClientRect();
        if (!rect) return;
        const menuW = 240;
        const clampedLeft = Math.max(
          8,
          Math.min(window.innerWidth - menuW - 8, rect.right - menuW)
        );
        setEngineMenuPos({ top: rect.bottom + 6, left: clampedLeft });
      }
    };
    updateMenuPos();
    window.addEventListener("resize", updateMenuPos);
    window.addEventListener("scroll", updateMenuPos, true);
    return () => {
      window.removeEventListener("resize", updateMenuPos);
      window.removeEventListener("scroll", updateMenuPos, true);
    };
  }, [openMenu]);

  useDismissablePopover({
    open: openMenu !== null,
    onClose: closeMenus,
    isInside: (target) =>
      Boolean(
        openMenu &&
          target instanceof Element &&
          target.closest(`[data-pb-menu="${openMenu}"]`)
      ),
    returnFocusRef: activeMenuTriggerRef,
  });

  const fileMenuOpen = openMenu === "file";
  const fxMenuOpen = openMenu === "fx";
  const engineMenuOpen = openMenu === "engine";
  const exportMenuOpen = openMenu === "export";

  const activeAlgo = algorithms.find((a) => a.id === config.algorithm.id);
  const activePalette = palettes.find((p) => p.id === config.color.paletteId);
  const activeRisoDrums = config.riso?.drums?.filter((d) => d.enabled).length ?? 0;
  const engineLabel =
    config.mode === "direct"
      ? "DIRECT · 24-BIT"
      : config.mode === "analog_synth"
      ? `SYNTH · ${(config.analogSynth?.mode ?? "rutt_etra").replace("_", " ").toUpperCase()}`
      : config.mode === "cmyk_press"
      ? `CMYK · ${(config.cmykPress?.screen ?? "rosette").replace("_", " ").toUpperCase()}`
      : config.mode === "mosaic"
      ? `MOSAIC · ${(config.mosaic?.style ?? "voronoi").replace("_", " ").toUpperCase()}`
      : config.mode === "dither"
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
    <header className="rack-patchbar" ref={headerRef}>
      <div className="pb-left">
        <div className="pb-brand">
          <span className="pb-led" />
          <span className="pb-title">CHROMOTH</span>
        </div>

        <div className="pb-dropdown-anchor" data-pb-menu="file">
          <button
            className={`rk-btn ${fileMenuOpen ? "is-acid" : ""}`}
            aria-expanded={fileMenuOpen}
            aria-haspopup="menu"
            onClick={() => setOpenMenu((v) => (v === "file" ? null : "file"))}
          >
            <span>FILE</span>
            <ChevronDown size={11} />
          </button>

          {fileMenuOpen && (
            <div className="pb-popover" role="menu">
              <button
                className="pb-pop-item"
                onClick={() => {
                  closeMenus();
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
                  closeMenus();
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
                  closeMenus();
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
                  closeMenus();
                  onSaveProject();
                }}
              >
                <Save size={13} />
                <span>Save Project (.chromoth)</span>
              </button>
              <button
                className="pb-pop-item"
                onClick={() => {
                  closeMenusForDialog();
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
                  closeMenus();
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
                  closeMenus();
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
                  closeMenus();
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
                  closeMenus();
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

      <div className="sc-center-wrap">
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

        {config.camera?.enabled && (
          <>
            <button
              className={`sc-node ${activeModule === "camera" ? "is-selected" : ""}`}
              onClick={() => onFocusModule("camera")}
              title="Focus Camera Motion module (pan, zoom, roll, handheld drift)"
            >
              <span className="sc-led" />
              <span>CAM</span>
            </button>
            <span className="sc-wire" aria-hidden="true" />
          </>
        )}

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
                {layer.params.kind === "engine_layer"
                  ? `+${shortEngineBadge(layer.params.engine)}`
                  : shortEffectLabel(layer.params.kind)}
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
      </nav>

      <div className="sc-actions">
        <div className="pb-dropdown-anchor" data-pb-menu="engine">
          <button
            ref={engineBtnRef}
            className={`sc-add is-engine ${engineMenuOpen ? "is-open" : ""}`}
            aria-expanded={engineMenuOpen}
            aria-haspopup="menu"
            onClick={() => setOpenMenu((v) => (v === "engine" ? null : "engine"))}
            title="Layer & mix a secondary Engine Track (keyframeable on Timeline)"
          >
            <Plus size={11} />
            <span>ENGINE</span>
          </button>
        </div>

        <div className="pb-dropdown-anchor" data-pb-menu="fx">
          <button
            ref={fxBtnRef}
            className={`sc-add ${fxMenuOpen ? "is-open" : ""}`}
            aria-expanded={fxMenuOpen}
            aria-haspopup="menu"
            onClick={() => setOpenMenu((v) => (v === "fx" ? null : "fx"))}
            title="Patch a new Post-FX module into the signal chain"
          >
            <Plus size={11} />
            <span>FX</span>
          </button>
        </div>
      </div>
      </div>

      {engineMenuOpen && (
        <div
          className="pb-popover pb-popover-fx"
          data-pb-menu="engine"
          role="menu"
          style={
            engineMenuPos
              ? { top: `${engineMenuPos.top}px`, left: `${engineMenuPos.left}px` }
              : { top: "48px", right: "16px" }
          }
        >
          <div className="pb-pop-title">LAYER / MIX ENGINE TRACK</div>
          {ENGINE_TRACK_MENU.map((item) => (
            <button
              key={item.id}
              className="pb-pop-item"
              onClick={() => {
                closeMenus();
                onAddEngineLayer?.(item.id);
              }}
            >
              <span>{item.label}</span>
              <kbd>{item.tag}</kbd>
            </button>
          ))}
        </div>
      )}

      {fxMenuOpen && (
        <div
          className="pb-popover pb-popover-fx"
          data-pb-menu="fx"
          role="menu"
          style={
            fxMenuPos
              ? { top: `${fxMenuPos.top}px`, left: `${fxMenuPos.left}px` }
              : { top: "48px", right: "16px" }
          }
        >
          <div className="pb-pop-title">PATCH POST-FX MODULE</div>
          {FX_MENU.map((item) => (
            <button
              key={item.kind}
              className="pb-pop-item"
              onClick={() => {
                closeMenus();
                onAddEffect(item.kind);
              }}
            >
              <span>{item.label}</span>
              <kbd>{item.group}</kbd>
            </button>
          ))}
        </div>
      )}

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

        <div className="pb-dropdown-anchor" data-pb-menu="export">
          <button
            className={`rk-btn rk-export ${exportMenuOpen ? "is-open" : ""}`}
            onClick={() => setOpenMenu((v) => (v === "export" ? null : "export"))}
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
                  closeMenus();
                  onQuickExportPng();
                }}
              >
                <ImageIcon size={13} />
                <span>Export PNG (Current Frame)…</span>
                {printMarksEnabled && (
                  <span
                    style={{
                      fontSize: 9,
                      fontWeight: 700,
                      letterSpacing: "0.06em",
                      padding: "1px 4px",
                      borderRadius: 3,
                      background: "var(--accent-dim)",
                      border: "1px solid var(--accent-border)",
                      color: "var(--accent)",
                    }}
                  >
                    MARKS
                  </span>
                )}
                <kbd>PNG</kbd>
              </button>
              <button
                className="pb-pop-item"
                onClick={() => {
                  closeMenusForDialog();
                  onOpenExport();
                }}
              >
                <Download size={13} />
                <span>Export Studio (PNG / SVG / Print Marks)…</span>
                <kbd>Ctrl+E</kbd>
              </button>
              <button
                className="pb-pop-item"
                disabled={busyAction === "copy"}
                onClick={() => {
                  closeMenus();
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
                  closeMenusForDialog();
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
                    closeMenus();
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
                  closeMenus();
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
                  closeMenus();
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
                  closeMenus();
                  onQuickExportSvg({ mode: "riso_plates", registrationMarks: true });
                }}
              >
                <FileCode2 size={13} />
                <span>SVG Risograph Spot Plates…</span>
                {printMarksEnabled && (
                  <span
                    style={{
                      fontSize: 9,
                      fontWeight: 700,
                      letterSpacing: "0.06em",
                      padding: "1px 4px",
                      borderRadius: 3,
                      background: "var(--accent-dim)",
                      border: "1px solid var(--accent-border)",
                      color: "var(--accent)",
                    }}
                  >
                    MARKS
                  </span>
                )}
                <kbd>RISO</kbd>
              </button>
              <button
                className="pb-pop-item"
                disabled={busyAction === "export"}
                onClick={() => {
                  closeMenus();
                  onQuickExportSvg({ mode: "plotter_strokes" });
                }}
              >
                <FileCode2 size={13} />
                <span>SVG Pen Plotter Strokes…</span>
                <kbd>PLOT</kbd>
              </button>
              <button
                className="pb-pop-item"
                disabled={busyAction === "export"}
                onClick={() => {
                  closeMenus();
                  onQuickExportSvg({ mode: "mosaic_polygons" });
                }}
              >
                <FileCode2 size={13} />
                <span>SVG Mosaic Polygons…</span>
                <kbd>MOS</kbd>
              </button>
              <button
                className="pb-pop-item"
                disabled={busyAction === "export"}
                onClick={() => {
                  closeMenus();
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
                  closeMenus();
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
                  closeMenusForDialog();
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

export const SignalChainBar = memo(SignalChainBarImpl, (prev, next) =>
  prev.source === next.source &&
  prev.config === next.config &&
  prev.algorithms === next.algorithms &&
  prev.palettes === next.palettes &&
  prev.activeModule === next.activeModule &&
  prev.agentAction === next.agentAction &&
  prev.controlSocket === next.controlSocket &&
  prev.busyAction === next.busyAction &&
  prev.lastAnimExport === next.lastAnimExport &&
  prev.animExportProgress === next.animExportProgress
);
