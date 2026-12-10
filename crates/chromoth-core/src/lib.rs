pub mod adjust;
pub mod algorithms;
pub mod analog_synth_fx;
pub mod ascii;
pub mod batch;
pub mod cinema_fx;
pub mod control;
pub mod effects;
pub mod engines;
pub mod generators;
pub mod gpu_bridge;
pub mod hud;
pub mod hw_video;
pub mod modulators;
pub mod onnx_cv;
pub mod palette;
pub mod palette_extract;
pub mod palette_io;
pub mod pipeline;
pub mod plotter;
pub mod preset;
pub mod print_fx;
pub mod print_marks;
pub mod project;
pub mod risograph;
pub mod sample;
pub mod shape_shifter;
pub mod surface_fx;
pub mod temporal;
pub mod types;
pub mod vector_export;
pub mod wear_optics_fx;

pub use adjust::{compute_spatial_scale, CANONICAL_REF_DIM};
pub use algorithms::{algorithm_registry, AlgorithmDescriptor};
pub use ascii::{ascii_charsets, render_ascii_text, AsciiCharset};
pub use batch::{run_batch_processing, BatchOutputFormat, BatchReport, BatchResizeMode};
pub use cinema_fx::{apply_camera_motion, Lut3D};
pub use control::{
    apply_config_patch, build_effect_layer, default_control_socket_path, engine_schema_json,
    merge_json_patch, validate_pipeline_config, ControlRequest, ControlResponse,
};
pub use effects::{effect_params_kind, EffectStageProfile, VideoFrameContext};
pub use engines::export_mosaic_to_svg;
pub use generators::render_generator_frame;
pub use gpu_bridge::{
    clear_gpu_pools, effect_supports_gpu, get_compute_backend, plan_hybrid_effect_stack,
    probe_gpu_backend, set_compute_backend, should_use_gpu_for_size, ComputeBackend,
    GpuBackendInfo, StackSegment, GPU_AUTO_MIN_PIXELS,
};
pub use hw_video::{
    build_rawvideo_mp4_ffmpeg_command, probe_hw_h264_encoder, resolve_h264_encoder, HwEncodeMode,
    HwH264Encoder, HwVideoProbe,
};
pub use modulators::{
    apply_modulators_to_config, clear_fx_timeline_targets, evaluate_modulator,
    remap_timeline_on_fx_move, remap_timeline_on_fx_remove,
};
pub use onnx_cv::{
    cv_models_dir, cv_models_status, download_cv_model, CvModelId, CvModelInfo, NeuralDetection,
};
pub use palette::{builtin_palettes, find_palette, find_palette_in};
pub use palette_extract::{extract_palette, sort_colors_by_luminance};
pub use palette_io::{
    export_palette_bytes, export_palettes_zip_bytes, import_palette_bytes, ImportReport,
};
pub use pipeline::{
    config_needs_sequential_frames, decode_image_bytes, encode_png_bytes, export_image_to_path,
    export_image_to_path_with_marks, read_regular_file_bounded, render_frame, render_frame_at_time,
    render_frame_deterministic, render_frame_profiled, render_frame_with_context,
    render_frame_with_palettes, validate_export_memory_budget, write_bytes_atomic, StageProfile,
    FEEDBACK_EXPORT_LOOKBACK_FRAMES, MAX_EXPORT_RGBA_BYTES,
};
pub use plotter::{
    generate_plotter_drawing, generate_plotter_drawing_with_palette, resolve_plotter_colors,
    PlotterCircle, PlotterPolyline, ResolvedPlotterColors, VectorDrawing,
};
pub use preset::{
    builtin_presets, export_preset_bytes, import_preset_bytes, Preset, MAX_PRESET_FILE_BYTES,
};
pub use print_marks::{
    apply_print_marks_to_frame, compute_print_sheet_layout, PrintSheetLayout,
};
pub use project::{
    load_project_bytes, load_project_file, save_project_bytes, LoadedProject,
    MAX_PROJECT_ARCHIVE_BYTES,
};
pub use risograph::{resolve_riso_drums, riso_ink_catalog, RisoInkSpec};
pub use sample::{
    generate_sample_footage_frame, generate_sample_image, sample_footage_catalog,
    SampleFootageDescriptor,
};
pub use shape_shifter::import_shape_mask_from_image;
pub use temporal::{
    apply_temporal_variation, blend_frames_rgba, effective_loop_blend, evaluate_config_at_frame,
    ping_pong_sequence, sample_track, seamless_blend_weight, snap_config_to_seamless_loop,
};
pub use types::*;
pub use vector_export::{
    export_frame_to_svg, export_plotter_to_svg, export_plotter_to_svg_with_context,
    export_plotter_to_svg_with_palettes, export_riso_plates_to_svg,
    export_riso_plates_to_svg_with_context, export_riso_plates_to_svg_with_palettes,
    export_riso_plates_to_svg_with_print_marks, SvgExportMode, SvgExportResult,
};
