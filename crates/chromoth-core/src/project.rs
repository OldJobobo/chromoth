use std::io::{Cursor, Read, Write};

use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::pipeline::{decode_image_bytes, encode_png_bytes};
use crate::types::{DitherError, ImageFrame, Palette, PipelineConfig};

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProjectManifest {
    format: String,
    version: u32,
    source_name: String,
    config: PipelineConfig,
    embedded_palette: Option<Palette>,
}

#[derive(Debug, Clone)]
pub struct LoadedProject {
    pub source_name: String,
    pub source: ImageFrame,
    pub config: PipelineConfig,
    pub embedded_palette: Option<Palette>,
}

/// Bundles source media + full pipeline config + optional custom palette into a self-contained `.chromoth` ZIP.
pub fn save_project_bytes(
    source: &ImageFrame,
    source_name: &str,
    config: &PipelineConfig,
    embedded_palette: Option<Palette>,
) -> Result<Vec<u8>, DitherError> {
    let manifest = ProjectManifest {
        format: "chromoth_project".into(),
        version: 2,
        source_name: source_name.to_string(),
        config: config.clone(),
        embedded_palette,
    };
    let manifest_bytes =
        serde_json::to_vec_pretty(&manifest).map_err(|e| DitherError::EncodeError(e.to_string()))?;
    let source_png = encode_png_bytes(source)?;

    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut cursor);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        zip.start_file("project.json", opts)
            .map_err(|e| DitherError::EncodeError(e.to_string()))?;
        zip.write_all(&manifest_bytes)?;

        // PNG is already compressed; store cleanly
        let store = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        zip.start_file("source.png", store)
            .map_err(|e| DitherError::EncodeError(e.to_string()))?;
        zip.write_all(&source_png)?;

        zip.finish()
            .map_err(|e| DitherError::EncodeError(e.to_string()))?;
    }

    Ok(cursor.into_inner())
}

const MAX_MANIFEST_BYTES: u64 = 16 * 1024 * 1024;
const MAX_SOURCE_PNG_BYTES: u64 = 256 * 1024 * 1024;

fn read_zip_entry_capped<R: Read>(
    entry: R,
    max_bytes: u64,
    label: &str,
) -> Result<Vec<u8>, DitherError> {
    let mut buf = Vec::new();
    entry
        .take(max_bytes + 1)
        .read_to_end(&mut buf)?;
    if buf.len() as u64 > max_bytes {
        return Err(DitherError::DecodeError(format!(
            "{label} exceeds maximum allowed size of {} MiB",
            max_bytes / (1024 * 1024)
        )));
    }
    Ok(buf)
}

/// Restores a self-contained `.chromoth` (or legacy `.dproj`) project bundle.
pub fn load_project_bytes(bytes: &[u8]) -> Result<LoadedProject, DitherError> {
    let reader = Cursor::new(bytes);
    let mut archive = ZipArchive::new(reader)
        .map_err(|e| DitherError::DecodeError(format!("Invalid project archive: {e}")))?;

    let manifest_buf = {
        let entry = archive
            .by_name("project.json")
            .map_err(|e| DitherError::DecodeError(format!("Missing project.json: {e}")))?;
        read_zip_entry_capped(entry, MAX_MANIFEST_BYTES, "project.json")?
    };
    let manifest: ProjectManifest = serde_json::from_slice(&manifest_buf)
        .map_err(|e| DitherError::DecodeError(format!("Corrupt project.json: {e}")))?;

    let png_buf = {
        let entry = archive
            .by_name("source.png")
            .map_err(|e| DitherError::DecodeError(format!("Missing source.png: {e}")))?;
        read_zip_entry_capped(entry, MAX_SOURCE_PNG_BYTES, "source.png")?
    };
    let source = decode_image_bytes(&png_buf)?;

    Ok(LoadedProject {
        source_name: manifest.source_name,
        source,
        config: manifest.config,
        embedded_palette: manifest.embedded_palette,
    })
}
