import { useEffect, useRef, useState } from "react";
import { isImeComposing, useModalDismiss } from "../lib/useDismissableLayer";
import {
  ArrowLeft,
  ArrowRight,
  ArrowUpDown,
  ClipboardPaste,
  Download,
  FolderOpen,
  Image as ImageIcon,
  Pipette,
  Plus,
  RefreshCw,
  Save,
  Trash2,
  Upload,
  X,
} from "lucide-react";
import type {
  Palette,
  PaletteExtractionMethod,
  PaletteFileFormat,
  RgbTriple,
  SourceInfo,
} from "../types";
import {
  hexToRgb,
  moveSwatch,
  rgbToHex,
  sortSwatchesByLuminance,
} from "../lib/paletteUtils";
import {
  exportPaletteWithDialog,
  exportUserPalettesZipWithDialog,
  extractPaletteFromActive,
  extractPaletteFromClipboard,
  extractPaletteFromReferenceDialog,
} from "../lib/tauriBridge";

export type PaletteStudioTab = "extract" | "editor";

interface PaletteStudioModalProps {
  initialTab: PaletteStudioTab;
  initialPalette: Palette;
  source: SourceInfo | null;
  hasUserPalettes: boolean;
  onLivePreviewColors: (colors: RgbTriple[] | null) => void;
  onSavePalette: (palette: Palette) => Promise<void>;
  onDeletePalette: (paletteId: string) => Promise<void>;
  onImportPalette: () => Promise<void>;
  onNotify: (msg: string, isError?: boolean) => void;
  onClose: () => void;
}

const EXTRACTION_METHODS: {
  id: PaletteExtractionMethod;
  label: string;
  hint: string;
}[] = [
  {
    id: "retro_contrast",
    label: "Retro Contrast",
    hint: "Anchors deep shadows & highlights while preserving punchy accent hues.",
  },
  {
    id: "oklab_k_means",
    label: "OKLab K-Means",
    hint: "Perceptually balanced cluster centroids across the image.",
  },
  {
    id: "median_cut",
    label: "Median Cut",
    hint: "Crisp dominant graphic tones weighted by pixel area.",
  },
];

export function PaletteStudioModal({
  initialTab,
  initialPalette,
  source,
  hasUserPalettes,
  onLivePreviewColors,
  onSavePalette,
  onDeletePalette,
  onImportPalette,
  onNotify,
  onClose,
}: PaletteStudioModalProps) {
  const [tab, setTab] = useState<PaletteStudioTab>(initialTab);

  // --- Editor draft state ---
  const [draftId, setDraftId] = useState<string>(
    initialPalette.builtin ? "" : initialPalette.id
  );
  const [draftName, setDraftName] = useState<string>(
    initialPalette.builtin ? `${initialPalette.name} Copy` : initialPalette.name
  );
  const [draftCategory, setDraftCategory] = useState<string>(
    initialPalette.builtin ? "User" : initialPalette.category
  );
  const [draftColors, setDraftColors] = useState<RgbTriple[]>(
    initialPalette.colors.map((c) => [...c] as RgbTriple)
  );
  const [selectedIdx, setSelectedIdx] = useState<number>(0);
  const [hexInput, setHexInput] = useState<string>(
    rgbToHex(initialPalette.colors[0] ?? [0, 0, 0])
  );
  const [livePreview, setLivePreview] = useState<boolean>(true);
  const [isSaving, setIsSaving] = useState<boolean>(false);

  // --- Extractor state ---
  const [extractMethod, setExtractMethod] =
    useState<PaletteExtractionMethod>("retro_contrast");
  const [extractCount, setExtractCount] = useState<number>(5);
  const [extractBusy, setExtractBusy] = useState<boolean>(false);
  const [extractedColors, setExtractedColors] = useState<RgbTriple[] | null>(null);
  const [extractedSourceLabel, setExtractedSourceLabel] = useState<string>("");
  const [extractedName, setExtractedName] = useState<string>("Extracted Palette");

  // Push live canvas preview whenever draft/extracted colors update
  useEffect(() => {
    if (!livePreview) {
      onLivePreviewColors(null);
      return;
    }
    if (tab === "extract" && extractedColors && extractedColors.length >= 2) {
      onLivePreviewColors(extractedColors);
    } else if (tab === "editor" && draftColors.length >= 2) {
      onLivePreviewColors(draftColors);
    }
  }, [tab, livePreview, draftColors, extractedColors, onLivePreviewColors]);

  const didSaveRef = useRef(false);

  // Clear temporary live override on unmount (restores pre-studio colors/depth if not saved)
  useEffect(() => {
    return () => {
      if (!didSaveRef.current) {
        onLivePreviewColors(null);
      }
    };
  }, [onLivePreviewColors]);

  const hexEditingRef = useRef(false);

  // Keep hex text input synced with selected swatch whenever user isn't actively typing
  useEffect(() => {
    const safeIdx = Math.min(selectedIdx, Math.max(0, draftColors.length - 1));
    if (safeIdx !== selectedIdx) {
      setSelectedIdx(safeIdx);
      return;
    }
    if (draftColors[safeIdx] && !hexEditingRef.current) {
      setHexInput(rgbToHex(draftColors[safeIdx]));
    }
  }, [selectedIdx, draftColors]);

  const runExtraction = async (kind: "active" | "file" | "clipboard") => {
    setExtractBusy(true);
    try {
      let res = null;
      if (kind === "active") {
        if (!source) {
          onNotify("No active image loaded", true);
          return;
        }
        res = await extractPaletteFromActive(
          source.sourceId,
          extractCount,
          extractMethod
        );
      } else if (kind === "file") {
        res = await extractPaletteFromReferenceDialog(extractCount, extractMethod);
      } else {
        res = await extractPaletteFromClipboard(extractCount, extractMethod);
      }
      if (!res) return;
      setExtractedColors(res.colors);
      setExtractedSourceLabel(res.sourceLabel);
      const cleanStem = res.sourceLabel.replace(/\.[^.]+$/, "");
      setExtractedName(`${cleanStem} (${res.colors.length}c)`);
    } catch (err) {
      onNotify(`Extraction failed: ${String(err)}`, true);
    } finally {
      setExtractBusy(false);
    }
  };

  // Auto-run extraction on active image when opening on Extract tab
  useEffect(() => {
    if (initialTab === "extract" && source && !extractedColors) {
      void runExtraction("active");
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const updateSwatch = (idx: number, rgb: RgbTriple) => {
    setDraftColors((prev) => prev.map((c, i) => (i === idx ? rgb : c)));
  };

  const handleAddSwatch = () => {
    if (draftColors.length >= 32) return;
    const base = draftColors[selectedIdx] ?? [128, 128, 128];
    const next: RgbTriple = [
      Math.min(255, base[0] + 24),
      Math.min(255, base[1] + 24),
      Math.min(255, base[2] + 24),
    ];
    const insertAt = Math.min(draftColors.length, selectedIdx + 1);
    setDraftColors((prev) => [
      ...prev.slice(0, insertAt),
      next,
      ...prev.slice(insertAt),
    ]);
    setSelectedIdx(insertAt);
  };

  const handleRemoveSwatch = (idx: number) => {
    if (draftColors.length <= 2) {
      onNotify("A palette must keep at least 2 colors", true);
      return;
    }
    setDraftColors((prev) => prev.filter((_, i) => i !== idx));
    setSelectedIdx((prev) => Math.max(0, Math.min(prev, draftColors.length - 2)));
  };

  const handleSaveEditor = async () => {
    if (!draftName.trim()) {
      onNotify("Enter a palette name before saving", true);
      return;
    }
    setIsSaving(true);
    try {
      await onSavePalette({
        id: draftId,
        name: draftName.trim(),
        category: draftCategory.trim() || "User",
        colors: draftColors,
        builtin: false,
      });
      didSaveRef.current = true;
      onClose();
    } catch {
      // onSavePalette already surfaces error toast
    } finally {
      setIsSaving(false);
    }
  };

  const handleSaveExtracted = async () => {
    if (!extractedColors || extractedColors.length < 2) return;
    setIsSaving(true);
    try {
      await onSavePalette({
        id: "",
        name: extractedName.trim() || "Extracted Palette",
        category: "Extracted",
        colors: extractedColors,
        builtin: false,
      });
      didSaveRef.current = true;
      onClose();
    } catch {
      // onSavePalette already surfaces error toast
    } finally {
      setIsSaving(false);
    }
  };

  const handleSendExtractedToEditor = () => {
    if (!extractedColors || extractedColors.length < 2) return;
    setDraftId("");
    setDraftName(extractedName.trim() || "Extracted Palette");
    setDraftCategory("Extracted");
    setDraftColors(extractedColors);
    setSelectedIdx(0);
    setTab("editor");
  };

  const handleExportSingle = async (format: PaletteFileFormat) => {
    try {
      const target: Palette =
        tab === "extract" && extractedColors && extractedColors.length >= 2
          ? {
              id: "",
              name: extractedName.trim() || "Extracted Palette",
              category: "Extracted",
              colors: extractedColors,
              builtin: false,
            }
          : {
              id: draftId || initialPalette.id,
              name: draftName.trim() || initialPalette.name,
              category: draftCategory.trim() || initialPalette.category || "User",
              colors: draftColors,
              builtin: false,
            };
      const res = await exportPaletteWithDialog(target, format);
      if (res) {
        onNotify(`Exported ${format.toUpperCase()} (${res.bytesWritten} B)`);
      }
    } catch (err) {
      onNotify(`Export failed: ${String(err)}`, true);
    }
  };

  const handleExportZipPack = async () => {
    try {
      const res = await exportUserPalettesZipWithDialog();
      if (res) {
        onNotify(`Exported user palette ZIP (${(res.bytesWritten / 1024).toFixed(1)} KB)`);
      }
    } catch (err) {
      onNotify(String(err), true);
    }
  };

  const { backdropProps, dialogRef } = useModalDismiss({ onClose, disabled: isSaving });

  const activeMethodMeta = EXTRACTION_METHODS.find((m) => m.id === extractMethod)!;
  const activeSwatch = draftColors[selectedIdx] ?? [0, 0, 0];

  return (
    <div className="modal-backdrop" {...backdropProps}>
      <div
        ref={dialogRef}
        tabIndex={-1}
        className="modal-card modal-card-wide"
        role="dialog"
        aria-modal="true"
        aria-labelledby="palette-studio-modal-title"
      >
        <div className="modal-header">
          <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
            <h2 id="palette-studio-modal-title" className="modal-title">
              Palette Studio
            </h2>
            <div className="studio-tabs">
              <button
                className={`studio-tab ${tab === "extract" ? "active" : ""}`}
                onClick={() => setTab("extract")}
              >
                <Pipette size={12} />
                <span>Auto Extractor</span>
              </button>
              <button
                className={`studio-tab ${tab === "editor" ? "active" : ""}`}
                onClick={() => setTab("editor")}
              >
                <span>Swatch Editor &amp; Packs</span>
              </button>
            </div>
          </div>

          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <button
              className={`btn btn-xs ${livePreview ? "btn-active" : ""}`}
              onClick={() => setLivePreview((v) => !v)}
              title="Preview palette live on the canvas behind this window"
            >
              Live Preview: {livePreview ? "ON" : "OFF"}
            </button>
            <button
              type="button"
              className="btn btn-icon btn-xs"
              onClick={onClose}
              disabled={isSaving}
              title="Close (Esc)"
              aria-label="Close palette studio"
            >
              <X size={13} />
            </button>
          </div>
        </div>

        {tab === "extract" ? (
          <div className="studio-body">
            <div className="control-row">
              <div className="control-label-line">
                <span>Extraction Source</span>
                {extractedSourceLabel && (
                  <span className="control-value">{extractedSourceLabel}</span>
                )}
              </div>
              <div className="mode-pills">
                <button
                  className="btn btn-xs"
                  disabled={!source || extractBusy}
                  onClick={() => void runExtraction("active")}
                >
                  <ImageIcon size={12} />
                  <span>Active Image</span>
                </button>
                <button
                  className="btn btn-xs"
                  disabled={extractBusy}
                  onClick={() => void runExtraction("file")}
                >
                  <FolderOpen size={12} />
                  <span>Reference File…</span>
                </button>
                <button
                  className="btn btn-xs"
                  disabled={extractBusy}
                  onClick={() => void runExtraction("clipboard")}
                >
                  <ClipboardPaste size={12} />
                  <span>Clipboard Shot</span>
                </button>
              </div>
            </div>

            <div className="control-row">
              <div className="control-label-line">
                <span>Quantization Strategy</span>
              </div>
              <div className="mode-pills">
                {EXTRACTION_METHODS.map((m) => (
                  <button
                    key={m.id}
                    className={`mode-pill ${extractMethod === m.id ? "active" : ""}`}
                    onClick={() => setExtractMethod(m.id)}
                  >
                    {m.label}
                  </button>
                ))}
              </div>
              <div className="algo-desc">{activeMethodMeta.hint}</div>
            </div>

            <label className="control-row">
              <div className="control-label-line">
                <span>Swatch Count</span>
                <span className="control-value">{extractCount} colors</span>
              </div>
              <input
                type="range"
                min={2}
                max={16}
                step={1}
                value={extractCount}
                onChange={(e) => setExtractCount(parseInt(e.target.value, 10))}
              />
            </label>

            <div className="studio-preview-strip">
              {extractedColors ? (
                extractedColors.map((rgb, i) => (
                  <div
                    key={i}
                    className="studio-preview-chip"
                    style={{ backgroundColor: rgbToHex(rgb) }}
                    title={rgbToHex(rgb)}
                  >
                    <span className="chip-hex">{rgbToHex(rgb)}</span>
                  </div>
                ))
              ) : (
                <div className="studio-empty">
                  {extractBusy ? "Extracting palette…" : "Pick a source to extract swatches"}
                </div>
              )}
            </div>

            <div className="form-row-2">
              <label className="control-row" style={{ flex: 1 }}>
                <span className="control-label-line">Palette Name</span>
                <input
                  type="text"
                  className="search-input"
                  value={extractedName}
                  onChange={(e) => setExtractedName(e.target.value)}
                />
              </label>
              <button
                className="btn"
                style={{ alignSelf: "flex-end" }}
                disabled={!source || extractBusy}
                onClick={() => void runExtraction("active")}
                title="Re-run extraction on active image with current settings"
              >
                <RefreshCw size={13} />
                <span>Re-Extract</span>
              </button>
            </div>

            <div className="modal-actions">
              <button
                className="btn"
                disabled={!extractedColors}
                onClick={handleSendExtractedToEditor}
              >
                Tweak in Editor
              </button>
              <button
                className="btn btn-primary"
                disabled={!extractedColors || isSaving}
                onClick={() => void handleSaveExtracted()}
              >
                <Save size={13} />
                <span>{isSaving ? "Saving…" : "Save to Library"}</span>
              </button>
            </div>
          </div>
        ) : (
          <div className="studio-body">
            <div className="form-row-2">
              <label className="control-row" style={{ flex: 2 }}>
                <span className="control-label-line">Palette Name</span>
                <input
                  type="text"
                  className="search-input"
                  value={draftName}
                  onChange={(e) => setDraftName(e.target.value)}
                  placeholder="e.g. Riso Acid Nocturne"
                />
              </label>
              <label className="control-row" style={{ flex: 1 }}>
                <span className="control-label-line">Category</span>
                <input
                  type="text"
                  className="search-input"
                  value={draftCategory}
                  onChange={(e) => setDraftCategory(e.target.value)}
                  placeholder="User"
                />
              </label>
            </div>

            {/* Interactive Swatch Strip */}
            <div className="control-row">
              <div className="control-label-line">
                <span>Swatches ({draftColors.length} / 32)</span>
                <div style={{ display: "flex", gap: 4 }}>
                  <button
                    className="btn btn-xs"
                    onClick={() =>
                      setDraftColors((prev) => sortSwatchesByLuminance(prev))
                    }
                    title="Sort swatches dark to light"
                  >
                    <ArrowUpDown size={11} />
                    <span>Sort Lum</span>
                  </button>
                  <button
                    className="btn btn-xs"
                    onClick={() => setDraftColors((prev) => [...prev].reverse())}
                    title="Reverse swatch order"
                  >
                    Reverse
                  </button>
                  <button
                    className="btn btn-xs"
                    onClick={handleAddSwatch}
                    disabled={draftColors.length >= 32}
                    title="Add swatch"
                  >
                    <Plus size={11} />
                    <span>Add</span>
                  </button>
                </div>
              </div>

              <div className="editor-swatches">
                {draftColors.map((rgb, idx) => (
                  <button
                    key={idx}
                    className={`editor-swatch ${selectedIdx === idx ? "active" : ""}`}
                    style={{ backgroundColor: rgbToHex(rgb) }}
                    onClick={() => setSelectedIdx(idx)}
                    title={`#${idx + 1} ${rgbToHex(rgb)}`}
                  />
                ))}
              </div>
            </div>

            {/* Selected Swatch Inspector */}
            <div className="swatch-inspector">
              <input
                type="color"
                className="native-color-input"
                value={rgbToHex(activeSwatch)}
                onChange={(e) => {
                  const rgb = hexToRgb(e.target.value);
                  if (rgb) updateSwatch(selectedIdx, rgb);
                }}
              />
              <input
                type="text"
                className="search-input"
                style={{ width: 108, fontFamily: "var(--font-mono)" }}
                value={hexInput}
                onFocus={() => {
                  hexEditingRef.current = true;
                }}
                onChange={(e) => {
                  const raw = e.target.value;
                  setHexInput(raw);
                  // Only live-apply complete 6-digit hex so typing #123456 never rewrites #123 -> #112233 mid-entry
                  if (/^#?[0-9a-fA-F]{6}$/.test(raw.trim())) {
                    const rgb = hexToRgb(raw);
                    if (rgb) updateSwatch(selectedIdx, rgb);
                  }
                }}
                onBlur={() => {
                  hexEditingRef.current = false;
                  const rgb = hexToRgb(hexInput);
                  if (rgb) {
                    updateSwatch(selectedIdx, rgb);
                    setHexInput(rgbToHex(rgb));
                  } else {
                    setHexInput(rgbToHex(activeSwatch));
                  }
                }}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && !isImeComposing(e)) {
                    e.preventDefault();
                    const rgb = hexToRgb(hexInput);
                    if (rgb) {
                      updateSwatch(selectedIdx, rgb);
                      setHexInput(rgbToHex(rgb));
                    } else {
                      setHexInput(rgbToHex(activeSwatch));
                    }
                    hexEditingRef.current = false;
                  }
                }}
                placeholder="#rrggbb"
              />
              <button
                className="btn btn-icon btn-xs"
                disabled={selectedIdx <= 0}
                onClick={() => {
                  setDraftColors((prev) =>
                    moveSwatch(prev, selectedIdx, selectedIdx - 1)
                  );
                  setSelectedIdx((i) => Math.max(0, i - 1));
                }}
                title="Move swatch left"
              >
                <ArrowLeft size={12} />
              </button>
              <button
                className="btn btn-icon btn-xs"
                disabled={selectedIdx >= draftColors.length - 1}
                onClick={() => {
                  setDraftColors((prev) =>
                    moveSwatch(prev, selectedIdx, selectedIdx + 1)
                  );
                  setSelectedIdx((i) => Math.min(draftColors.length - 1, i + 1));
                }}
                title="Move swatch right"
              >
                <ArrowRight size={12} />
              </button>
              <button
                className="btn btn-icon btn-xs"
                disabled={draftColors.length <= 2}
                onClick={() => handleRemoveSwatch(selectedIdx)}
                title="Remove selected swatch"
              >
                <Trash2 size={12} />
              </button>
            </div>

            {/* Pack Import / Export Bar */}
            <div className="pack-bar">
              <span className="section-title">Import / Export</span>
              <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>
                <button className="btn btn-xs" onClick={() => void onImportPalette()}>
                  <Upload size={11} />
                  <span>Import .toml/.yaml/.json/.zip/.hex/.gpl</span>
                </button>
                <button
                  className="btn btn-xs"
                  onClick={() => void handleExportSingle("json")}
                >
                  <Download size={11} />
                  <span>.JSON</span>
                </button>
                <button
                  className="btn btn-xs"
                  onClick={() => void handleExportSingle("hex")}
                >
                  <Download size={11} />
                  <span>.HEX</span>
                </button>
                <button
                  className="btn btn-xs"
                  onClick={() => void handleExportSingle("gpl")}
                >
                  <Download size={11} />
                  <span>.GPL</span>
                </button>
                <button
                  className="btn btn-xs"
                  disabled={!hasUserPalettes}
                  onClick={() => void handleExportZipPack()}
                  title="Export all custom user palettes as a portable ZIP pack"
                >
                  <Download size={11} />
                  <span>User Pack .ZIP</span>
                </button>
              </div>
            </div>

            <div className="modal-actions" style={{ justifyContent: "space-between" }}>
              <div>
                {!initialPalette.builtin && draftId === initialPalette.id && (
                  <button
                    className="btn"
                    style={{ color: "var(--danger)" }}
                    disabled={isSaving}
                    onClick={async () => {
                      await onDeletePalette(initialPalette.id);
                      onClose();
                    }}
                  >
                    <Trash2 size={13} />
                    <span>Delete</span>
                  </button>
                )}
              </div>
              <div style={{ display: "flex", gap: 8 }}>
                <button className="btn" onClick={onClose} disabled={isSaving}>
                  Cancel
                </button>
                <button
                  className="btn btn-primary"
                  disabled={isSaving}
                  onClick={() => void handleSaveEditor()}
                >
                  <Save size={13} />
                  <span>
                    {draftId ? "Update Palette" : "Save New Palette"}
                  </span>
                </button>
              </div>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
