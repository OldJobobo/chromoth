import { invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import type {
  AnimationExportFormat,
  AnimationExportResponse,
  AudioTrackInfo,
  BatchOutputFormat,
  BatchReport,
  BatchResizeMode,
  ClipboardCopyResponse,
  ComputeBackend,
  CustomShape,
  CvModelId,
  CvModelInfo,
  EngineMetadata,
  ExportFormat,
  ExportResponse,
  ExtractPaletteResponse,
  GpuBackendInfo,
  HwEncodeMode,
  HwVideoProbe,
  ImportPalettesResponse,
  LoadedCubeLut,
  OpenProjectResponse,
  Palette,
  PaletteExtractionMethod,
  PaletteFileFormat,
  PipelineConfig,
  Preset,
  PrintMarksConfig,
  RenderPreviewResponse,
  SampleFootageDescriptor,
  SavePaletteResponse,
  SavePresetResponse,
  SourceInfo,
  SvgExportMode,
  SvgExportResponse,
} from "../types";

export async function getMetadata(): Promise<EngineMetadata> {
  return invoke<EngineMetadata>("get_metadata");
}

export async function getStartupFile(): Promise<string | null> {
  return invoke<string | null>("get_startup_file");
}

export async function clearStartupFile(): Promise<void> {
  return invoke<void>("clear_startup_file");
}

export async function syncUiState(
  splitCompare: boolean,
  showTimeline: boolean
): Promise<void> {
  return invoke<void>("sync_ui_state", { splitCompare, showTimeline });
}

export async function syncPlayhead(
  sourceId: number,
  frameIndex: number
): Promise<void> {
  return invoke<void>("sync_playhead", { sourceId, frameIndex });
}

export async function saveUserPreset(preset: Preset): Promise<SavePresetResponse> {
  return invoke<SavePresetResponse>("save_user_preset", { preset });
}

export async function deleteUserPreset(presetId: string): Promise<Preset[]> {
  return invoke<Preset[]>("delete_user_preset", { presetId });
}

export async function openImportPresetDialog(): Promise<SavePresetResponse | null> {
  const selected = await open({
    multiple: false,
    title: "Import Chromoth Preset (.json)",
    filters: [{ name: "Chromoth Preset", extensions: ["json"] }],
  });
  if (!selected || typeof selected !== "string") {
    return null;
  }
  return invoke<SavePresetResponse>("import_preset_file", { path: selected });
}

export async function exportPresetWithDialog(
  preset: Preset
): Promise<{ path: string; bytesWritten: number } | null> {
  const stem =
    preset.name
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-|-$/g, "") || "preset";
  const path = await save({
    title: "Export Chromoth Preset",
    defaultPath: `${stem}.json`,
    filters: [{ name: "Chromoth Preset", extensions: ["json"] }],
  });
  if (!path) return null;
  const bytesWritten = await invoke<number>("export_preset_file", {
    presetId: preset.id,
    path,
  });
  return { path, bytesWritten };
}

export async function saveUserPalette(palette: Palette): Promise<SavePaletteResponse> {
  return invoke<SavePaletteResponse>("save_user_palette", { palette });
}

export async function deleteUserPalette(paletteId: string): Promise<Palette[]> {
  return invoke<Palette[]>("delete_user_palette", { paletteId });
}

export async function openImportPaletteDialog(): Promise<ImportPalettesResponse | null> {
  const selected = await open({
    multiple: false,
    title: "Import Palette or Palette Pack",
    filters: [
      {
        name: "Palette Files",
        extensions: ["json", "zip", "hex", "gpl", "toml", "yaml", "yml"],
      },
    ],
  });
  if (!selected || typeof selected !== "string") {
    return null;
  }
  return invoke<ImportPalettesResponse>("import_palette_file", { path: selected });
}

export async function exportPaletteWithDialog(
  palette: Palette,
  format: PaletteFileFormat
): Promise<{ path: string; bytesWritten: number } | null> {
  const stem = palette.name.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "") || "palette";
  const path = await save({
    title: `Export Palette (${format.toUpperCase()})`,
    defaultPath: `${stem}.${format}`,
    filters: [{ name: `${format.toUpperCase()} Palette`, extensions: [format] }],
  });
  if (!path) return null;
  const bytesWritten = await invoke<number>("export_palette_file", {
    paletteId: palette.id || null,
    palette,
    path,
    format,
  });
  return { path, bytesWritten };
}

export async function exportUserPalettesZipWithDialog(): Promise<{
  path: string;
  bytesWritten: number;
} | null> {
  const path = await save({
    title: "Export User Palette Pack (ZIP)",
    defaultPath: "chromoth-palettes.zip",
    filters: [{ name: "ZIP Archive", extensions: ["zip"] }],
  });
  if (!path) return null;
  const bytesWritten = await invoke<number>("export_user_palettes_zip", { path });
  return { path, bytesWritten };
}

export async function extractPaletteFromActive(
  sourceId: number,
  count: number,
  method: PaletteExtractionMethod
): Promise<ExtractPaletteResponse> {
  return invoke<ExtractPaletteResponse>("extract_palette_from_active", {
    sourceId,
    count,
    method,
  });
}

export async function extractPaletteFromReferenceDialog(
  count: number,
  method: PaletteExtractionMethod
): Promise<ExtractPaletteResponse | null> {
  const selected = await open({
    multiple: false,
    title: "Select Reference Image for Palette Extraction",
    filters: [
      {
        name: "Images",
        extensions: ["png", "jpg", "jpeg", "webp", "bmp", "gif", "tif", "tiff"],
      },
    ],
  });
  if (!selected || typeof selected !== "string") {
    return null;
  }
  return invoke<ExtractPaletteResponse>("extract_palette_from_path", {
    path: selected,
    count,
    method,
  });
}

export async function extractPaletteFromClipboard(
  count: number,
  method: PaletteExtractionMethod
): Promise<ExtractPaletteResponse> {
  return invoke<ExtractPaletteResponse>("extract_palette_from_clipboard", {
    count,
    method,
  });
}

export async function loadSampleImage(
  width = 960,
  height = 680
): Promise<SourceInfo> {
  return invoke<SourceInfo>("load_sample_image", { width, height });
}

export async function loadGeneratorCanvas(
  width = 1024,
  height = 1024
): Promise<SourceInfo> {
  return invoke<SourceInfo>("load_generator_canvas", { width, height });
}

export async function loadImagePath(path: string): Promise<SourceInfo> {
  return invoke<SourceInfo>("load_image_path", { path });
}

export async function loadVideoPath(
  path: string,
  expertMode = false
): Promise<SourceInfo> {
  return invoke<SourceInfo>("load_video_path", { path, expertMode });
}

export async function openProjectPath(path: string): Promise<OpenProjectResponse> {
  return invoke<OpenProjectResponse>("open_project_file", { path });
}

export async function openImageDialog(): Promise<SourceInfo | null> {
  const selected = await open({
    multiple: false,
    title: "Open Image in Chromoth",
    filters: [
      {
        name: "Images",
        extensions: ["png", "jpg", "jpeg", "webp", "bmp", "gif", "tif", "tiff"],
      },
    ],
  });
  if (!selected || typeof selected !== "string") {
    return null;
  }
  return invoke<SourceInfo>("load_image_path", { path: selected });
}

export async function loadImageBytes(
  bytes: Uint8Array,
  name: string
): Promise<SourceInfo> {
  return invoke<SourceInfo>("load_image_bytes", {
    bytes: Array.from(bytes),
    name,
  });
}

export async function pasteClipboardImage(): Promise<SourceInfo> {
  return invoke<SourceInfo>("paste_clipboard_image");
}

export async function openVideoDialog(expertMode = false): Promise<SourceInfo | null> {
  const selected = await open({
    multiple: false,
    title: "Open Video in Chromoth",
    filters: [
      {
        name: "Videos",
        extensions: ["mp4", "mov", "webm", "mkv", "avi", "gif"],
      },
    ],
  });
  if (!selected || typeof selected !== "string") {
    return null;
  }
  return invoke<SourceInfo>("load_video_path", {
    path: selected,
    expertMode,
  });
}

export async function openAudioDialog(
  fps = 24,
  totalFrames = 240,
  expectedSourceId?: number
): Promise<AudioTrackInfo | null> {
  const selected = await open({
    multiple: false,
    title: "Import Audio Track for Reactivity",
    filters: [
      {
        name: "Audio / Video",
        extensions: ["mp3", "wav", "flac", "ogg", "m4a", "aac", "mp4", "mov", "webm"],
      },
    ],
  });
  if (!selected || typeof selected !== "string") {
    return null;
  }
  return invoke<AudioTrackInfo>("load_audio_path", {
    path: selected,
    fps,
    totalFrames,
    expectedSourceId,
  });
}

export async function clearAudioTrack(): Promise<void> {
  return invoke<void>("clear_audio_track");
}

const RAW_PREVIEW_HEADER_LEN = 64;
const RAW_FLAG_STALE = 1 << 0;
const RAW_FLAG_APPROX_FEEDBACK = 1 << 1;
const RAW_FLAG_HAS_ORIGINAL = 1 << 2;

export function decodeRawPreviewPacket(raw: ArrayBuffer | Uint8Array): RenderPreviewResponse {
  const bytes = raw instanceof Uint8Array ? raw : new Uint8Array(raw);
  if (bytes.byteLength < RAW_PREVIEW_HEADER_LEN) {
    throw new Error(`Invalid raw preview packet: too short (${bytes.byteLength} bytes)`);
  }
  if (
    bytes[0] !== 0x43 ||
    bytes[1] !== 0x52 ||
    bytes[2] !== 0x50 ||
    bytes[3] !== 0x52
  ) {
    throw new Error("Invalid raw preview packet: bad magic header");
  }
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const version = view.getUint32(4, true);
  if (version !== 1) {
    throw new Error(`Unsupported raw preview packet version: ${version}`);
  }
  const flags = view.getUint32(8, true);
  const width = view.getUint32(12, true);
  const height = view.getUint32(16, true);
  const gridWidth = view.getUint32(20, true);
  const gridHeight = view.getUint32(24, true);
  const origWidth = view.getUint32(28, true);
  const origHeight = view.getUint32(32, true);
  const sourceId = Number(view.getBigUint64(40, true));
  const generation = Number(view.getBigUint64(48, true));
  const renderMs = view.getFloat64(56, true);

  const stale = (flags & RAW_FLAG_STALE) !== 0;
  const isApproximateFeedback = (flags & RAW_FLAG_APPROX_FEEDBACK) !== 0;
  const hasOriginal = (flags & RAW_FLAG_HAS_ORIGINAL) !== 0;

  if (stale) {
    return {
      sourceId,
      generation,
      stale: true,
      dataUrl: "",
      rgba: null,
      width: 0,
      height: 0,
      gridWidth,
      gridHeight,
      renderMs,
      isApproximateFeedback,
      originalDataUrl: null,
      originalRgba: null,
      originalWidth: 0,
      originalHeight: 0,
    };
  }

  const outLen = width * height * 4;
  const origLen = hasOriginal ? origWidth * origHeight * 4 : 0;
  const expected = RAW_PREVIEW_HEADER_LEN + outLen + origLen;
  if (bytes.byteLength < expected) {
    throw new Error(
      `Truncated raw preview packet: expected ${expected} bytes, got ${bytes.byteLength}`
    );
  }

  const rgba =
    outLen > 0
      ? new Uint8ClampedArray(bytes.buffer, bytes.byteOffset + RAW_PREVIEW_HEADER_LEN, outLen)
      : null;
  const originalRgba =
    origLen > 0
      ? new Uint8ClampedArray(
          bytes.buffer,
          bytes.byteOffset + RAW_PREVIEW_HEADER_LEN + outLen,
          origLen
        )
      : null;

  return {
    sourceId,
    generation,
    stale: false,
    dataUrl: "",
    rgba,
    width,
    height,
    gridWidth,
    gridHeight,
    renderMs,
    isApproximateFeedback,
    originalDataUrl: null,
    originalRgba,
    originalWidth: hasOriginal ? origWidth : 0,
    originalHeight: hasOriginal ? origHeight : 0,
  };
}

export async function renderPreview(params: {
  sourceId: number;
  generation: number;
  config: PipelineConfig;
  frameIndex?: number;
  maxPreviewDim?: number;
  includeOriginal?: boolean;
}): Promise<RenderPreviewResponse> {
  const raw = await invoke<ArrayBuffer>("render_preview_raw", {
    request: params,
  });
  return decodeRawPreviewPacket(raw);
}

export async function copyRenderedToClipboard(
  sourceId: number,
  config: PipelineConfig,
  frameIndex = 0
): Promise<ClipboardCopyResponse> {
  return invoke<ClipboardCopyResponse>("copy_rendered_to_clipboard", {
    sourceId,
    config,
    frameIndex,
  });
}

export async function pickAnimationExportPath(
  defaultStem: string,
  format: AnimationExportFormat,
  defaultDir?: string | null
): Promise<string | null> {
  if (format === "png_sequence") {
    const dir = await open({
      directory: true,
      multiple: false,
      defaultPath: defaultDir ?? undefined,
      title: "Select Output Folder for PNG Sequence",
    });
    return typeof dir === "string" ? dir : null;
  }
  const fileName = `${defaultStem}-chromoth.${format}`;
  const defaultPath = defaultDir ? `${defaultDir.replace(/\/$/, "")}/${fileName}` : fileName;
  const path = await save({
    title: `Export ${format.toUpperCase()} Animation`,
    defaultPath,
    filters: [{ name: format.toUpperCase(), extensions: [format] }],
  });
  return path ?? null;
}

export async function cancelAnimationExport(): Promise<void> {
  return invoke<void>("cancel_animation_export");
}

export async function exportAsciiTxtWithDialog(
  sourceId: number,
  stem: string,
  config: PipelineConfig,
  frameIndex = 0
): Promise<{ path: string; bytesWritten: number } | null> {
  const path = await save({
    title: "Export ASCII Character Grid (.txt)",
    defaultPath: `${stem}-ascii.txt`,
    filters: [{ name: "Plain Text", extensions: ["txt"] }],
  });
  if (!path) return null;
  const bytesWritten = await invoke<number>("export_ascii_txt", {
    sourceId,
    path,
    config,
    frameIndex,
  });
  return { path, bytesWritten };
}

export async function importCustomShapeDialog(): Promise<CustomShape | null> {
  const selected = await open({
    multiple: false,
    title: "Import Custom Shape Image (PNG/JPG)",
    filters: [{ name: "Images", extensions: ["png", "jpg", "jpeg", "webp", "bmp"] }],
  });
  if (!selected || typeof selected !== "string") {
    return null;
  }
  return invoke<CustomShape>("import_custom_shape", { path: selected });
}

export async function exportSvgWithDialog(params: {
  sourceId: number;
  stem: string;
  config: PipelineConfig;
  mode: SvgExportMode;
  frameIndex: number;
}): Promise<SvgExportResponse | null> {
  const path = await save({
    title: "Export Vector SVG (Print / Embroidery)",
    defaultPath: `${params.stem}-vector.svg`,
    filters: [{ name: "SVG Vector", extensions: ["svg"] }],
  });
  if (!path) return null;
  return invoke<SvgExportResponse>("export_svg_file", {
    sourceId: params.sourceId,
    path,
    config: params.config,
    mode: params.mode,
    frameIndex: params.frameIndex,
  });
}

export async function saveProjectWithDialog(
  sourceId: number,
  stem: string,
  config: PipelineConfig
): Promise<{ path: string; bytesWritten: number } | null> {
  const path = await save({
    title: "Save Chromoth Project (.chromoth)",
    defaultPath: `${stem}.chromoth`,
    filters: [{ name: "Chromoth Project", extensions: ["chromoth"] }],
  });
  if (!path) return null;
  const bytesWritten = await invoke<number>("save_project_file", {
    sourceId,
    path,
    config,
  });
  return { path, bytesWritten };
}

export async function openProjectWithDialog(): Promise<OpenProjectResponse | null> {
  const selected = await open({
    multiple: false,
    title: "Open Chromoth Project (.chromoth / .dproj)",
    filters: [{ name: "Chromoth Project", extensions: ["chromoth", "dproj"] }],
  });
  if (!selected || typeof selected !== "string") return null;
  return invoke<OpenProjectResponse>("open_project_file", { path: selected });
}

export async function pickBatchInputImages(): Promise<string[]> {
  const selected = await open({
    multiple: true,
    title: "Select Images for Batch Processing",
    filters: [
      {
        name: "Images",
        extensions: ["png", "jpg", "jpeg", "webp", "bmp", "gif", "tif", "tiff"],
      },
    ],
  });
  if (!selected) return [];
  return Array.isArray(selected) ? selected : [selected];
}

export async function pickBatchOutputDirectory(): Promise<string | null> {
  const selected = await open({
    directory: true,
    multiple: false,
    title: "Select Output Directory for Batch Export",
  });
  return typeof selected === "string" ? selected : null;
}

export async function runBatchJob(params: {
  inputPaths: string[];
  outputDir: string;
  config: PipelineConfig;
  resizeMode: BatchResizeMode;
  outputFormat: BatchOutputFormat;
  upscaleFactor: number;
}): Promise<BatchReport> {
  return invoke<BatchReport>("run_batch_job", { request: params });
}

export async function getHwVideoProbe(): Promise<HwVideoProbe> {
  return invoke<HwVideoProbe>("get_hw_video_probe");
}

export async function exportAnimation(params: {
  sourceId: number;
  path: string;
  config: PipelineConfig;
  format: AnimationExportFormat;
  fps: number;
  startFrame: number;
  endFrame: number;
  hwEncode?: HwEncodeMode;
}): Promise<AnimationExportResponse> {
  return invoke<AnimationExportResponse>("export_animation", {
    request: params,
  });
}

export async function pickExportPath(
  defaultStem: string,
  format: ExportFormat
): Promise<string | null> {
  const ext = format.format === "jpg" ? "jpg" : format.format;
  const label =
    format.format === "png"
      ? "PNG Image"
      : format.format === "jpg"
      ? "JPEG Image"
      : "WebP Image";
  const path = await save({
    title: "Export Chromoth Image",
    defaultPath: `${defaultStem}-chromoth.${ext}`,
    filters: [{ name: label, extensions: [ext] }],
  });
  return path ?? null;
}

export async function exportRenderedImage(params: {
  sourceId: number;
  path: string;
  config: PipelineConfig;
  format: ExportFormat;
  upscaleFactor: number;
  frameIndex?: number;
  printMarks?: PrintMarksConfig | null;
}): Promise<ExportResponse> {
  return invoke<ExportResponse>("export_rendered_image", {
    request: params,
  });
}

export async function getCvModelsStatus(): Promise<CvModelInfo[]> {
  return invoke<CvModelInfo[]>("get_cv_models_status");
}

export async function installCvModel(model: CvModelId): Promise<CvModelInfo> {
  return invoke<CvModelInfo>("install_cv_model", { model });
}

export async function openImportCubeLutDialog(): Promise<LoadedCubeLut | null> {
  const selected = await open({
    multiple: false,
    title: "Import 3D LUT (.cube)",
    filters: [{ name: "3D LUT (.cube)", extensions: ["cube", "CUBE"] }],
  });
  if (!selected || typeof selected !== "string") {
    return null;
  }
  return invoke<LoadedCubeLut>("read_lut_cube_file", { path: selected });
}

export async function getGpuBackendInfo(): Promise<GpuBackendInfo> {
  return invoke<GpuBackendInfo>("get_gpu_backend_info");
}

export async function setComputeBackendPref(backend: ComputeBackend): Promise<GpuBackendInfo> {
  return invoke<GpuBackendInfo>("set_compute_backend_pref", { backend });
}

export async function clearGpuVramPools(): Promise<void> {
  return invoke<void>("clear_gpu_vram_pools");
}

export async function listSampleFootage(): Promise<SampleFootageDescriptor[]> {
  return invoke<SampleFootageDescriptor[]>("list_sample_footage");
}

export async function loadSampleFootage(
  id: string,
  width?: number,
  height?: number
): Promise<SourceInfo> {
  return invoke<SourceInfo>("load_sample_footage", { id, width, height });
}

export async function pinCurrentSource(): Promise<string> {
  return invoke<string>("pin_current_source");
}

export async function restorePinnedSource(): Promise<SourceInfo> {
  return invoke<SourceInfo>("restore_pinned_source");
}
