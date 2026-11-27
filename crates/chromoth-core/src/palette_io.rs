use std::io::{Cursor, Read, Write};
use std::path::Path;

use serde::Serialize;
use serde_json::Value;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::palette_extract::sort_colors_by_luminance;
use crate::types::{DitherError, Palette, PaletteFileFormat};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub palettes: Vec<Palette>,
    pub skipped: Vec<String>,
}

pub fn slugify_id(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut prev_dash = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('_');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches('_').to_string();
    if trimmed.is_empty() {
        "custom_palette".to_string()
    } else {
        trimmed
    }
}

pub fn parse_hex_color(input: &str) -> Option<[u8; 3]> {
    let clean = input.trim().trim_start_matches('#');
    if clean.len() == 6 && clean.chars().all(|c| c.is_ascii_hexdigit()) {
        let r = u8::from_str_radix(&clean[0..2], 16).ok()?;
        let g = u8::from_str_radix(&clean[2..4], 16).ok()?;
        let b = u8::from_str_radix(&clean[4..6], 16).ok()?;
        Some([r, g, b])
    } else if clean.len() == 3 && clean.chars().all(|c| c.is_ascii_hexdigit()) {
        let r = u8::from_str_radix(&clean[0..1], 16).ok()? * 17;
        let g = u8::from_str_radix(&clean[1..2], 16).ok()? * 17;
        let b = u8::from_str_radix(&clean[2..3], 16).ok()? * 17;
        Some([r, g, b])
    } else {
        None
    }
}

pub fn format_hex_color(rgb: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2])
}

/// Imports one or more palettes from raw file bytes using the filename extension
/// (`.json`, `.hex`, `.gpl`, `.toml`, `.yaml`, `.yml`, `.zip`).
pub fn import_palette_bytes(filename: &str, bytes: &[u8]) -> Result<ImportReport, DitherError> {
    let path = Path::new(filename);
    let raw_stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Imported Palette");
    // For Omarchy `.../theme-name/colors.toml`, prefer the parent folder name over "Colors"
    let default_name = if raw_stem.eq_ignore_ascii_case("colors") {
        path.parent()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(raw_stem)
    } else {
        raw_stem
    };
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    match ext.as_str() {
        "zip" => import_zip(bytes),
        "hex" => {
            let text = std::str::from_utf8(bytes)
                .map_err(|e| DitherError::PaletteParseError(e.to_string()))?;
            let pal = parse_hex_file(text, default_name)?;
            Ok(ImportReport {
                palettes: vec![pal],
                skipped: vec![],
            })
        }
        "gpl" => {
            let text = std::str::from_utf8(bytes)
                .map_err(|e| DitherError::PaletteParseError(e.to_string()))?;
            let pal = parse_gpl_file(text, default_name)?;
            Ok(ImportReport {
                palettes: vec![pal],
                skipped: vec![],
            })
        }
        "toml" => {
            let text = std::str::from_utf8(bytes)
                .map_err(|e| DitherError::PaletteParseError(e.to_string()))?;
            let pal = parse_toml_palette(text, default_name)?;
            Ok(ImportReport {
                palettes: vec![pal],
                skipped: vec![],
            })
        }
        "yaml" | "yml" => {
            let text = std::str::from_utf8(bytes)
                .map_err(|e| DitherError::PaletteParseError(e.to_string()))?;
            let pal = parse_base_yaml_palette(text, default_name)?;
            Ok(ImportReport {
                palettes: vec![pal],
                skipped: vec![],
            })
        }
        "json" | "" => {
            let text = std::str::from_utf8(bytes)
                .map_err(|e| DitherError::PaletteParseError(e.to_string()))?;
            let palettes = parse_json_palettes(text, default_name)?;
            Ok(ImportReport {
                palettes,
                skipped: vec![],
            })
        }
        other => Err(DitherError::PaletteParseError(format!(
            "Unsupported palette extension '.{other}' (expected .json, .hex, .gpl, .toml, .yaml, .yml, or .zip)"
        ))),
    }
}

fn import_zip(bytes: &[u8]) -> Result<ImportReport, DitherError> {
    let reader = Cursor::new(bytes);
    let mut archive = ZipArchive::new(reader)
        .map_err(|e| DitherError::PaletteParseError(format!("Invalid ZIP archive: {e}")))?;

    let mut palettes = Vec::new();
    let mut skipped = Vec::new();

    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| DitherError::PaletteParseError(e.to_string()))?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().to_string();
        if name.starts_with("__MACOSX/")
            || Path::new(&name)
                .file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|f| f.starts_with('.'))
        {
            continue;
        }

        let ext = Path::new(&name)
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();

        if !matches!(ext.as_str(), "json" | "hex" | "gpl" | "toml" | "yaml" | "yml") {
            continue;
        }

        const MAX_PALETTE_ENTRY_BYTES: u64 = 2 * 1024 * 1024;
        if i >= 128 {
            skipped.push("archive entry limit (128) exceeded".into());
            break;
        }
        let mut buf = Vec::new();
        if entry.take(MAX_PALETTE_ENTRY_BYTES + 1).read_to_end(&mut buf).is_err() {
            skipped.push(format!("{name}: unreadable"));
            continue;
        }
        if buf.len() as u64 > MAX_PALETTE_ENTRY_BYTES {
            skipped.push(format!("{name}: exceeds 2 MiB safety limit"));
            continue;
        }

        match import_palette_bytes(&name, &buf) {
            Ok(mut rep) => {
                palettes.append(&mut rep.palettes);
                skipped.append(&mut rep.skipped);
            }
            Err(err) => skipped.push(format!("{name}: {err}")),
        }
    }

    if palettes.is_empty() {
        return Err(DitherError::PaletteParseError(
            "No valid .json, .hex, .gpl, .toml, or .yaml/.yml palettes found in ZIP archive".into(),
        ));
    }

    Ok(ImportReport { palettes, skipped })
}

fn parse_hex_file(text: &str, default_name: &str) -> Result<Palette, DitherError> {
    let mut colors = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("//")
            || trimmed.starts_with(';')
            || trimmed.starts_with("/*")
        {
            continue;
        }
        let token = trimmed.split_whitespace().next().unwrap_or("");
        if let Some(rgb) = parse_hex_color(token) {
            colors.push(rgb);
        }
    }
    if colors.len() < 2 {
        return Err(DitherError::PaletteParseError(
            "HEX palette must contain at least 2 valid colors".into(),
        ));
    }
    Ok(Palette {
        id: format!("user_{}", slugify_id(default_name)),
        name: humanize_stem(default_name),
        category: "Imported".into(),
        colors,
        builtin: false,
    })
}

fn parse_gpl_file(text: &str, default_name: &str) -> Result<Palette, DitherError> {
    let mut name = humanize_stem(default_name);
    let mut colors = Vec::new();

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed == "GIMP Palette" {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("Name:") {
            let n = rest.trim();
            if !n.is_empty() {
                name = n.to_string();
            }
            continue;
        }
        if trimmed.starts_with("Columns:") {
            continue;
        }

        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        if parts.len() >= 3 {
            if let (Ok(r), Ok(g), Ok(b)) = (
                parts[0].parse::<u8>(),
                parts[1].parse::<u8>(),
                parts[2].parse::<u8>(),
            ) {
                colors.push([r, g, b]);
            }
        }
    }

    if colors.len() < 2 {
        return Err(DitherError::PaletteParseError(
            "GPL palette must contain at least 2 valid RGB rows".into(),
        ));
    }

    Ok(Palette {
        id: format!("user_{}", slugify_id(&name)),
        name,
        category: "Imported".into(),
        colors,
        builtin: false,
    })
}

/// Strips unquoted `# ...` comments and surrounding quotes from a TOML/YAML scalar value.
fn clean_scalar_value(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix('"') {
        if let Some(end) = rest.find('"') {
            return rest[..end].trim().to_string();
        }
    }
    if let Some(rest) = trimmed.strip_prefix('\'') {
        if let Some(end) = rest.find('\'') {
            return rest[..end].trim().to_string();
        }
    }
    // Unquoted value: preserve leading `#` for hex values (`#112233 # comment`), strip trailing ` # ...`
    let mut val = trimmed;
    if let Some(pos) = val.find(" #") {
        val = &val[..pos];
    } else if let Some(pos) = val.find("\t#") {
        val = &val[..pos];
    }
    val.trim().to_string()
}

fn is_base16_or_24_key(key: &str) -> Option<u8> {
    let lower = key.to_ascii_lowercase();
    let hex_suffix = lower.strip_prefix("base")?;
    if hex_suffix.len() != 2 {
        return None;
    }
    let idx = u8::from_str_radix(hex_suffix, 16).ok()?;
    if idx <= 0x17 {
        Some(idx)
    } else {
        None
    }
}

fn dedup_preserve_order(colors: Vec<[u8; 3]>) -> Vec<[u8; 3]> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::with_capacity(colors.len());
    for c in colors {
        if seen.insert(c) {
            out.push(c);
        }
    }
    out
}

/// Parses Omarchy `colors.toml` (`background`, `foreground`, `accent`, `cursor`, `color0`..`color15`)
/// as well as TOML-formatted Base16/Base24 palettes (`base00`..`base17`).
fn parse_toml_palette(text: &str, default_name: &str) -> Result<Palette, DitherError> {
    let mut explicit_name: Option<String> = None;
    let mut explicit_system: Option<String> = None;
    let mut base_slots: Vec<(u8, [u8; 3])> = Vec::new();
    let mut other_colors: Vec<[u8; 3]> = Vec::new();

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('[') {
            continue;
        }
        let Some((k_raw, v_raw)) = trimmed.split_once('=') else {
            continue;
        };
        let key = k_raw.trim().trim_matches('"').trim_matches('\'');
        let val = clean_scalar_value(v_raw);

        match key.to_ascii_lowercase().as_str() {
            "name" | "scheme" | "title" if !val.is_empty() => {
                explicit_name = Some(val);
            }
            "system" if !val.is_empty() => {
                explicit_system = Some(val.to_ascii_lowercase());
            }
            "author" | "variant" | "slug" | "description" | "version" | "font" | "opacity"
            | "scale" | "size" | "padding" | "margin" | "radius" | "blur" => {}
            _ => {
                // Require `#`-prefixed hex or full 6-digit hex on unlisted keys so plain
                // numeric/word metadata like `opacity = 100` or `font = "fed"` is never parsed as a color.
                let trimmed_val = val.trim();
                let looks_like_color = trimmed_val.starts_with('#')
                    || (trimmed_val.len() == 6
                        && trimmed_val.chars().all(|c| c.is_ascii_hexdigit()));
                if looks_like_color {
                    if let Some(rgb) = parse_hex_color(trimmed_val) {
                        if let Some(slot) = is_base16_or_24_key(key) {
                            base_slots.push((slot, rgb));
                        } else {
                            other_colors.push(rgb);
                        }
                    }
                }
            }
        }
    }

    let name = explicit_name.unwrap_or_else(|| humanize_stem(default_name));

    let (category, mut colors) = if !base_slots.is_empty() {
        base_slots.sort_by_key(|(slot, _)| *slot);
        let has_base24 = explicit_system.as_deref() == Some("base24")
            || base_slots.iter().any(|(slot, _)| *slot >= 0x10);
        let cat = if has_base24 { "Base24" } else { "Base16" };
        let cols = dedup_preserve_order(base_slots.into_iter().map(|(_, c)| c).collect());
        (cat.to_string(), cols)
    } else {
        let cols = dedup_preserve_order(other_colors);
        ("Omarchy".to_string(), cols)
    };

    if colors.len() < 2 {
        return Err(DitherError::PaletteParseError(
            "TOML palette must contain at least 2 distinct valid hex colors".into(),
        ));
    }

    sort_colors_by_luminance(&mut colors);

    Ok(Palette {
        id: format!("user_{}", slugify_id(&name)),
        name,
        category,
        colors,
        builtin: false,
    })
}

/// Parses Base16 and Base24 YAML schemes (both Tinted Theming 0.11+ `system`/`name`/`palette:`
/// and legacy `scheme:` flat `base00`..`base17` files).
fn parse_base_yaml_palette(text: &str, default_name: &str) -> Result<Palette, DitherError> {
    let mut explicit_name: Option<String> = None;
    let mut explicit_system: Option<String> = None;
    let mut base_slots: Vec<(u8, [u8; 3])> = Vec::new();
    let mut fallback_colors: Vec<[u8; 3]> = Vec::new();

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed == "---" {
            continue;
        }
        let Some((k_raw, v_raw)) = trimmed.split_once(':') else {
            continue;
        };
        let key = k_raw.trim().trim_matches('"').trim_matches('\'');
        let val = clean_scalar_value(v_raw);
        if val.is_empty() {
            continue;
        }

        match key.to_ascii_lowercase().as_str() {
            "name" | "scheme" | "title" => {
                explicit_name = Some(val);
            }
            "system" => {
                explicit_system = Some(val.to_ascii_lowercase());
            }
            "author" | "variant" | "slug" | "description" => {}
            _ => {
                if let Some(rgb) = parse_hex_color(&val) {
                    if let Some(slot) = is_base16_or_24_key(key) {
                        base_slots.push((slot, rgb));
                    } else {
                        fallback_colors.push(rgb);
                    }
                }
            }
        }
    }

    let name = explicit_name.unwrap_or_else(|| humanize_stem(default_name));
    let (category, mut colors) = if !base_slots.is_empty() {
        base_slots.sort_by_key(|(slot, _)| *slot);
        let has_base24 = explicit_system.as_deref() == Some("base24")
            || base_slots.iter().any(|(slot, _)| *slot >= 0x10);
        let cat = if has_base24 { "Base24" } else { "Base16" };
        let cols = dedup_preserve_order(base_slots.into_iter().map(|(_, c)| c).collect());
        (cat.to_string(), cols)
    } else {
        ("Imported".to_string(), dedup_preserve_order(fallback_colors))
    };

    if colors.len() < 2 {
        return Err(DitherError::PaletteParseError(
            "YAML palette must contain at least 2 distinct valid Base16/Base24 hex colors".into(),
        ));
    }

    sort_colors_by_luminance(&mut colors);

    Ok(Palette {
        id: format!("user_{}", slugify_id(&name)),
        name,
        category,
        colors,
        builtin: false,
    })
}

fn parse_json_palettes(text: &str, default_name: &str) -> Result<Vec<Palette>, DitherError> {
    let val: Value = serde_json::from_str(text)
        .map_err(|e| DitherError::PaletteParseError(format!("Invalid JSON: {e}")))?;

    match val {
        Value::Array(items) => {
            // Could be a bare array of hex/rgb colors OR an array of palette objects
            if let Some(colors) = try_parse_color_array(&items) {
                if colors.len() >= 2 {
                    return Ok(vec![Palette {
                        id: format!("user_{}", slugify_id(default_name)),
                        name: humanize_stem(default_name),
                        category: "Imported".into(),
                        colors,
                        builtin: false,
                    }]);
                }
            }
            let mut out = Vec::new();
            for (idx, item) in items.iter().enumerate() {
                let fallback = format!("{default_name}_{}", idx + 1);
                if let Ok(pal) = parse_json_palette_obj(item, &fallback) {
                    out.push(pal);
                }
            }
            if out.is_empty() {
                Err(DitherError::PaletteParseError(
                    "JSON array contained no valid palettes".into(),
                ))
            } else {
                Ok(out)
            }
        }
        Value::Object(ref map) => {
            if let Some(Value::Array(arr)) = map.get("palettes") {
                let mut out = Vec::new();
                for (idx, item) in arr.iter().enumerate() {
                    let fallback = format!("{default_name}_{}", idx + 1);
                    if let Ok(pal) = parse_json_palette_obj(item, &fallback) {
                        out.push(pal);
                    }
                }
                if out.is_empty() {
                    return Err(DitherError::PaletteParseError(
                        "JSON 'palettes' array contained no valid palettes".into(),
                    ));
                }
                return Ok(out);
            }
            Ok(vec![parse_json_palette_obj(&val, default_name)?])
        }
        _ => Err(DitherError::PaletteParseError(
            "Expected JSON object or array".into(),
        )),
    }
}

fn parse_json_palette_obj(val: &Value, default_name: &str) -> Result<Palette, DitherError> {
    let obj = val
        .as_object()
        .ok_or_else(|| DitherError::PaletteParseError("Expected palette object".into()))?;

    let name = obj
        .get("name")
        .or_else(|| obj.get("title"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| humanize_stem(default_name));

    let category = obj
        .get("category")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Imported".into());

    let colors_val = obj
        .get("colors")
        .or_else(|| obj.get("palette"))
        .or_else(|| obj.get("swatches"))
        .and_then(|v| v.as_array())
        .ok_or_else(|| DitherError::PaletteParseError("Missing 'colors' array".into()))?;

    let colors = try_parse_color_array(colors_val).ok_or_else(|| {
        DitherError::PaletteParseError("Failed to parse color entries in 'colors'".into())
    })?;

    if colors.len() < 2 {
        return Err(DitherError::PaletteParseError(
            "Palette must contain at least 2 colors".into(),
        ));
    }

    let id = obj
        .get("id")
        .and_then(|v| v.as_str())
        .map(slugify_id)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("user_{}", slugify_id(&name)));

    Ok(Palette {
        id,
        name,
        category,
        colors,
        builtin: false,
    })
}

fn try_parse_color_array(items: &[Value]) -> Option<Vec<[u8; 3]>> {
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        match item {
            Value::String(s) => out.push(parse_hex_color(s)?),
            Value::Array(arr) if arr.len() >= 3 => {
                let r = arr[0].as_u64()?.min(255) as u8;
                let g = arr[1].as_u64()?.min(255) as u8;
                let b = arr[2].as_u64()?.min(255) as u8;
                out.push([r, g, b]);
            }
            Value::Object(obj) => {
                if let Some(hex) = obj.get("hex").and_then(|v| v.as_str()) {
                    out.push(parse_hex_color(hex)?);
                } else {
                    let r = obj.get("r")?.as_u64()?.min(255) as u8;
                    let g = obj.get("g")?.as_u64()?.min(255) as u8;
                    let b = obj.get("b")?.as_u64()?.min(255) as u8;
                    out.push([r, g, b]);
                }
            }
            _ => return None,
        }
    }
    Some(out)
}

fn humanize_stem(stem: &str) -> String {
    stem.replace(['_', '-'], " ")
        .split_whitespace()
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Exports a single palette to `.json`, `.hex`, or `.gpl` bytes.
pub fn export_palette_bytes(
    palette: &Palette,
    format: PaletteFileFormat,
) -> Result<Vec<u8>, DitherError> {
    if palette.colors.is_empty() {
        return Err(DitherError::EmptyPalette);
    }

    match format {
        PaletteFileFormat::Json => {
            #[derive(Serialize)]
            #[serde(rename_all = "camelCase")]
            struct ExportJson<'a> {
                version: u32,
                id: &'a str,
                name: &'a str,
                category: &'a str,
                colors: Vec<String>,
            }
            let payload = ExportJson {
                version: 1,
                id: &palette.id,
                name: &palette.name,
                category: &palette.category,
                colors: palette.colors.iter().map(|&c| format_hex_color(c)).collect(),
            };
            serde_json::to_vec_pretty(&payload)
                .map_err(|e| DitherError::EncodeError(e.to_string()))
        }
        PaletteFileFormat::Hex => {
            let mut s = String::new();
            for &c in &palette.colors {
                s.push_str(&format!("{:02x}{:02x}{:02x}\n", c[0], c[1], c[2]));
            }
            Ok(s.into_bytes())
        }
        PaletteFileFormat::Gpl => {
            let mut s = format!("GIMP Palette\nName: {}\nColumns: 8\n#\n", palette.name);
            for (idx, &c) in palette.colors.iter().enumerate() {
                s.push_str(&format!(
                    "{:3} {:3} {:3}\tColor {}\n",
                    c[0],
                    c[1],
                    c[2],
                    idx + 1
                ));
            }
            Ok(s.into_bytes())
        }
    }
}

/// Exports a collection of palettes into a single portable `.zip` bundle of `.json` files.
pub fn export_palettes_zip_bytes(palettes: &[Palette]) -> Result<Vec<u8>, DitherError> {
    if palettes.is_empty() {
        return Err(DitherError::EmptyPalette);
    }
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut cursor);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let mut used = std::collections::HashSet::new();

        for pal in palettes {
            let base = slugify_id(&pal.name);
            let mut entry_name = format!("{base}.json");
            let mut suffix = 2usize;
            while !used.insert(entry_name.clone()) {
                entry_name = format!("{base}_{suffix}.json");
                suffix += 1;
            }
            let data = export_palette_bytes(pal, PaletteFileFormat::Json)?;
            zip.start_file(entry_name, opts)
                .map_err(|e| DitherError::EncodeError(e.to_string()))?;
            zip.write_all(&data)?;
        }
        zip.finish()
            .map_err(|e| DitherError::EncodeError(e.to_string()))?;
    }
    Ok(cursor.into_inner())
}
