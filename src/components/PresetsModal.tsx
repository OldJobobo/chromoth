import { useMemo, useState } from "react";
import { BookmarkPlus, Download, Trash2, Upload, X } from "lucide-react";
import type { PipelineConfig, Preset } from "../types";
import { exportPresetWithDialog } from "../lib/tauriBridge";
import { isImeComposing, useModalDismiss } from "../lib/useDismissableLayer";

interface PresetsModalProps {
  presets: Preset[];
  currentConfig: PipelineConfig;
  onApplyPreset: (preset: Preset) => void;
  onSavePreset: (preset: Preset) => Promise<void>;
  onDeletePreset: (presetId: string) => Promise<void>;
  onImportPreset: () => Promise<void>;
  onNotify: (msg: string, isError?: boolean) => void;
  onClose: () => void;
}

export function PresetsModal({
  presets,
  currentConfig,
  onApplyPreset,
  onSavePreset,
  onDeletePreset,
  onImportPreset,
  onNotify,
  onClose,
}: PresetsModalProps) {
  const [search, setSearch] = useState("");
  const [category, setCategory] = useState("All");
  const [newName, setNewName] = useState("");
  const [newCategory, setNewCategory] = useState("User");
  const [newDesc, setNewDesc] = useState("");
  const [saving, setSaving] = useState(false);

  const categories = useMemo(() => {
    const seen = new Set<string>();
    const list: string[] = [];
    for (const p of presets) {
      if (!seen.has(p.category)) {
        seen.add(p.category);
        list.push(p.category);
      }
    }
    return list;
  }, [presets]);

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    return presets.filter((p) => {
      if (category !== "All" && p.category !== category) return false;
      if (!q) return true;
      return (
        p.name.toLowerCase().includes(q) ||
        p.description.toLowerCase().includes(q) ||
        p.config.algorithm.id.toLowerCase().includes(q)
      );
    });
  }, [presets, category, search]);

  const handleSaveCurrent = async () => {
    if (!newName.trim()) {
      onNotify("Enter a preset name first", true);
      return;
    }
    setSaving(true);
    try {
      await onSavePreset({
        id: "",
        name: newName.trim(),
        category: newCategory.trim() || "User",
        description: newDesc.trim() || `Custom ${currentConfig.algorithm.id} recipe`,
        config: currentConfig,
        builtin: false,
      });
      setNewName("");
      setNewDesc("");
    } finally {
      setSaving(false);
    }
  };

  const handleExport = async (preset: Preset) => {
    try {
      const res = await exportPresetWithDialog(preset);
      if (res) {
        onNotify(`Exported "${preset.name}" (${res.bytesWritten} B)`);
      }
    } catch (err) {
      onNotify(`Export failed: ${String(err)}`, true);
    }
  };

  const { backdropProps, dialogRef } = useModalDismiss({ onClose, disabled: saving });

  return (
    <div className="modal-backdrop" {...backdropProps}>
      <div
        ref={dialogRef}
        tabIndex={-1}
        className="modal-card modal-card-wide"
        role="dialog"
        aria-modal="true"
        aria-labelledby="presets-modal-title"
      >
        <div className="modal-header">
          <h2 id="presets-modal-title" className="modal-title">
            Presets Library ({presets.length})
          </h2>
          <div style={{ display: "flex", gap: 6 }}>
            <button
              type="button"
              className="btn btn-xs"
              disabled={saving}
              onClick={() => void onImportPreset()}
            >
              <Upload size={12} />
              <span>Import .JSON</span>
            </button>
            <button
              type="button"
              className="btn btn-icon btn-xs"
              onClick={onClose}
              disabled={saving}
              title="Close (Esc)"
              aria-label="Close presets modal"
            >
              <X size={13} />
            </button>
          </div>
        </div>

        {/* Save current pipeline state as preset */}
        <div className="preset-save-box">
          <div className="form-row-2">
            <input
              type="text"
              className="search-input"
              style={{ flex: 2 }}
              placeholder="Save current setup as preset…"
              value={newName}
              onChange={(e) => setNewName(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && !isImeComposing(e) && newName.trim() && !saving) {
                  e.preventDefault();
                  void handleSaveCurrent();
                }
              }}
            />
            <input
              type="text"
              className="search-input"
              style={{ flex: 1 }}
              placeholder="Category"
              value={newCategory}
              onChange={(e) => setNewCategory(e.target.value)}
            />
            <button
              className="btn btn-primary"
              disabled={saving || !newName.trim()}
              onClick={() => void handleSaveCurrent()}
            >
              <BookmarkPlus size={13} />
              <span>Save</span>
            </button>
          </div>
          <input
            type="text"
            className="search-input"
            placeholder="Optional description or notes…"
            value={newDesc}
            onChange={(e) => setNewDesc(e.target.value)}
          />
        </div>

        <div className="chip-row">
          <button
            className={`chip ${category === "All" ? "active" : ""}`}
            onClick={() => setCategory("All")}
          >
            All ({presets.length})
          </button>
          {categories.map((cat) => (
            <button
              key={cat}
              className={`chip ${category === cat ? "active" : ""}`}
              onClick={() => setCategory(cat)}
            >
              {cat}
            </button>
          ))}
        </div>

        <input
          type="text"
          className="search-input"
          placeholder="Search presets by name, algorithm, or notes…"
          value={search}
          onChange={(e) => setSearch(e.target.value)}
        />

        <div className="preset-list">
          {filtered.length === 0 ? (
            <div className="empty-search-state">
              <span>No presets match{search.trim() ? ` "${search.trim()}"` : ""}{category !== "All" ? ` in ${category}` : ""}.</span>
              {(search.trim() || category !== "All") && (
                <button
                  type="button"
                  className="btn btn-xs"
                  onClick={() => {
                    setSearch("");
                    setCategory("All");
                  }}
                >
                  Clear filter
                </button>
              )}
            </div>
          ) : (
            filtered.map((preset) => (
            <div key={preset.id} className="preset-card">
              <div
                className="preset-card-main"
                role="button"
                tabIndex={saving ? -1 : 0}
                aria-disabled={saving}
                onClick={() => {
                  if (saving) return;
                  onApplyPreset(preset);
                  onClose();
                }}
                onKeyDown={(e) => {
                  if (saving || isImeComposing(e)) return;
                  if (e.key === "Enter" || e.key === " ") {
                    e.preventDefault();
                    onApplyPreset(preset);
                    onClose();
                  }
                }}
              >
                <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                  <span className="preset-title">{preset.name}</span>
                  <span className="preset-cat-pill">{preset.category}</span>
                  {!preset.builtin && <span className="user-badge">USER</span>}
                </div>
                <div className="preset-desc">{preset.description}</div>
              </div>

              <div className="preset-card-actions">
                <button
                  className="btn btn-icon btn-xs"
                  title="Export preset as .json"
                  onClick={() => void handleExport(preset)}
                >
                  <Download size={12} />
                </button>
                {!preset.builtin && (
                  <button
                    className="btn btn-icon btn-xs"
                    style={{ color: "var(--danger)" }}
                    title="Delete user preset"
                    onClick={() => void onDeletePreset(preset.id)}
                  >
                    <Trash2 size={12} />
                  </button>
                )}
              </div>
            </div>
            ))
          )}
        </div>
      </div>
    </div>
  );
}
