import { useState } from "react";
import { FolderOpen, Layers, Play, X } from "lucide-react";
import type {
  BatchOutputFormat,
  BatchReport,
  BatchResizeMode,
  PipelineConfig,
} from "../types";
import {
  pickBatchInputImages,
  pickBatchOutputDirectory,
  runBatchJob,
} from "../lib/tauriBridge";
import { useModalDismiss } from "../lib/useDismissableLayer";

interface BatchModalProps {
  config: PipelineConfig;
  onNotify: (msg: string, isError?: boolean) => void;
  onClose: () => void;
}

export function BatchModal({ config, onNotify, onClose }: BatchModalProps) {
  const [inputPaths, setInputPaths] = useState<string[]>([]);
  const [outputDir, setOutputDir] = useState<string>("");
  const [formatKind, setFormatKind] = useState<
    | "png"
    | "jpg"
    | "webp"
    | "svg_black"
    | "svg_color"
    | "svg_riso_plates"
    | "svg_plotter"
    | "svg_mosaic"
    | "ascii_txt"
  >("png");
  const [normalize, setNormalize] = useState<boolean>(false);
  const [maxDim, setMaxDim] = useState<number>(1200);
  const [upscale, setUpscale] = useState<number>(1);
  const [running, setRunning] = useState<boolean>(false);
  const [report, setReport] = useState<BatchReport | null>(null);

  const handlePickInputs = async () => {
    const picked = await pickBatchInputImages();
    if (picked.length > 0) {
      setInputPaths(picked);
      setReport(null);
    }
  };

  const handlePickOutput = async () => {
    const dir = await pickBatchOutputDirectory();
    if (dir) setOutputDir(dir);
  };

  const handleRun = async () => {
    if (inputPaths.length === 0 || !outputDir) {
      onNotify("Select input images and an output directory first", true);
      return;
    }
    setRunning(true);
    setReport(null);
    try {
      const outputFormat: BatchOutputFormat =
        formatKind === "jpg"
          ? { format: "jpg", quality: 92 }
          : { format: formatKind };
      const resizeMode: BatchResizeMode = normalize
        ? { mode: "normalize_max_dim", max_dim: maxDim }
        : { mode: "keep_original" };

      const res = await runBatchJob({
        inputPaths,
        outputDir,
        config,
        resizeMode,
        outputFormat,
        upscaleFactor: upscale,
      });
      setReport(res);
      onNotify(
        `Batch complete: ${res.processed} processed, ${res.failed} failed`,
        res.failed > 0
      );
    } catch (err) {
      onNotify(`Batch failed: ${String(err)}`, true);
    } finally {
      setRunning(false);
    }
  };

  const { backdropProps, dialogRef } = useModalDismiss({ onClose, disabled: running });

  return (
    <div className="modal-backdrop" {...backdropProps}>
      <div
        ref={dialogRef}
        tabIndex={-1}
        className="modal-card modal-card-wide"
        role="dialog"
        aria-modal="true"
        aria-labelledby="batch-modal-title"
      >
        <div className="modal-header">
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <Layers size={15} />
            <h2 id="batch-modal-title" className="modal-title">
              Batch Processor
            </h2>
          </div>
          <button
            type="button"
            className="btn btn-icon btn-xs"
            onClick={onClose}
            disabled={running}
            title="Close (Esc)"
          >
            <X size={13} />
          </button>
        </div>

        <div className="form-row-2">
          <button className="btn" style={{ flex: 1 }} onClick={() => void handlePickInputs()}>
            <FolderOpen size={13} />
            <span>
              {inputPaths.length > 0
                ? `${inputPaths.length} Images Selected`
                : "Select Input Images…"}
            </span>
          </button>
          <button className="btn" style={{ flex: 1 }} onClick={() => void handlePickOutput()}>
            <FolderOpen size={13} />
            <span>{outputDir ? outputDir.split("/").pop() : "Select Output Folder…"}</span>
          </button>
        </div>

        <div className="control-row">
          <span className="control-label-line">Batch Output Format</span>
          <div className="mode-pills">
            {(
              [
                ["png", "PNG"],
                ["jpg", "JPG"],
                ["webp", "WebP"],
                ["svg_black", "SVG Ink"],
                ["svg_color", "SVG Color"],
                ["svg_riso_plates", "SVG Riso"],
                ["svg_plotter", "SVG Plot"],
                ["svg_mosaic", "SVG Mosaic"],
                ["ascii_txt", "ASCII .TXT"],
              ] as const
            ).map(([id, label]) => (
              <button
                key={id}
                className={`mode-pill ${formatKind === id ? "active" : ""}`}
                onClick={() => setFormatKind(id)}
              >
                {label}
              </button>
            ))}
          </div>
        </div>

        <button
          type="button"
          className="toggle-row"
          role="switch"
          aria-checked={normalize}
          onClick={() => setNormalize((v) => !v)}
        >
          <span>Normalize Mixed Image Dimensions (consistent dither density)</span>
          <span className={`toggle-pill ${normalize ? "on" : ""}`} />
        </button>

        {normalize && (
          <label className="control-row">
            <div className="control-label-line">
              <span>Max Edge Dimension</span>
              <span className="control-value">{maxDim} px</span>
            </div>
            <input
              type="range"
              min={256}
              max={2400}
              step={64}
              value={maxDim}
              onChange={(e) => setMaxDim(parseInt(e.target.value, 10))}
            />
          </label>
        )}

        {(formatKind === "png" || formatKind === "jpg" || formatKind === "webp") && (
          <div className="control-row">
            <span className="control-label-line">Raster Print Upscale</span>
            <div className="upscale-grid">
              {[1, 2, 3, 4].map((f) => (
                <button
                  key={f}
                  className={`mode-pill ${upscale === f ? "active" : ""}`}
                  onClick={() => setUpscale(f)}
                >
                  {f}×
                </button>
              ))}
            </div>
          </div>
        )}

        {report && (
          <div className="algo-desc">
            <strong>Processed:</strong> {report.processed} ·{" "}
            <strong>Failed:</strong> {report.failed} ·{" "}
            <strong>Total:</strong> {(report.totalBytes / 1024).toFixed(1)} KB
            {report.errors.length > 0 && (
              <ul
                className="batch-error-list"
                style={{
                  color: "var(--danger)",
                  margin: "6px 0 0",
                  paddingLeft: 16,
                  maxHeight: 110,
                  overflowY: "auto",
                  fontSize: 11,
                }}
              >
                {report.errors.map((errMsg, idx) => (
                  <li key={idx}>{errMsg}</li>
                ))}
              </ul>
            )}
          </div>
        )}

        <div className="modal-actions">
          <button className="btn" onClick={onClose} disabled={running}>
            Close
          </button>
          <button
            className="btn btn-primary"
            disabled={running || inputPaths.length === 0 || !outputDir}
            onClick={() => void handleRun()}
          >
            <Play size={12} />
            <span>{running ? "Processing Batch…" : `Run Batch (${inputPaths.length})`}</span>
          </button>
        </div>
      </div>
    </div>
  );
}
