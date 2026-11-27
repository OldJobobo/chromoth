use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};

use chromoth_core::palette_io::slugify_id;
use chromoth_core::{builtin_palettes, Palette};

pub struct PaletteStore {
    storage_path: PathBuf,
    user_palettes: Vec<Palette>,
}

impl PaletteStore {
    pub fn load(config_dir: PathBuf) -> Self {
        let storage_path = config_dir.join("palettes.json");
        migrate_legacy_store_file(&config_dir, &storage_path, "palettes.json");
        let user_palettes = read_palettes_file(&storage_path);
        Self {
            storage_path,
            user_palettes,
        }
    }

    pub fn user_palettes(&self) -> &[Palette] {
        &self.user_palettes
    }

    pub fn all_palettes(&self) -> Vec<Palette> {
        let mut all = self.user_palettes.clone();
        all.extend(builtin_palettes());
        all
    }

    pub fn find(&self, id: &str) -> Option<Palette> {
        self.user_palettes
            .iter()
            .find(|p| p.id == id)
            .cloned()
            .or_else(|| builtin_palettes().into_iter().find(|p| p.id == id))
    }

    pub fn upsert(&mut self, mut palette: Palette) -> Result<Palette, String> {
        if palette.colors.len() < 2 {
            return Err("Palette must contain at least 2 colors".into());
        }
        let name = palette.name.trim().to_string();
        if name.is_empty() {
            return Err("Palette name cannot be empty".into());
        }
        palette.name = name;
        palette.category = if palette.category.trim().is_empty() {
            "User".into()
        } else {
            palette.category.trim().to_string()
        };
        palette.builtin = false;

        let builtin_ids: HashSet<String> = builtin_palettes().into_iter().map(|p| p.id).collect();
        if palette.id.trim().is_empty() || builtin_ids.contains(&palette.id) {
            palette.id = self.unique_id(&palette.name, &builtin_ids);
        }

        let mut next = self.user_palettes.clone();
        if let Some(existing) = next.iter_mut().find(|p| p.id == palette.id) {
            *existing = palette.clone();
        } else {
            next.insert(0, palette.clone());
        }

        persist_palettes(&self.storage_path, &next)?;
        self.user_palettes = next;
        Ok(palette)
    }

    pub fn delete(&mut self, id: &str) -> Result<(), String> {
        let mut next = self.user_palettes.clone();
        let before = next.len();
        next.retain(|p| p.id != id);
        if next.len() == before {
            return Err("Palette not found or is a read-only built-in palette".into());
        }
        persist_palettes(&self.storage_path, &next)?;
        self.user_palettes = next;
        Ok(())
    }

    pub fn import_many(&mut self, incoming: Vec<Palette>) -> Result<Vec<Palette>, String> {
        let builtin_ids: HashSet<String> = builtin_palettes().into_iter().map(|p| p.id).collect();
        let mut next = self.user_palettes.clone();
        let mut added = Vec::with_capacity(incoming.len());

        for mut pal in incoming {
            if pal.colors.len() < 2 {
                continue;
            }
            pal.builtin = false;
            if pal.category.trim().is_empty() {
                pal.category = "Imported".into();
            }
            pal.id = unique_id_in(&next, &pal.name, &builtin_ids);
            next.insert(0, pal.clone());
            added.push(pal);
        }

        persist_palettes(&self.storage_path, &next)?;
        self.user_palettes = next;
        Ok(added)
    }

    fn unique_id(&self, name: &str, builtin_ids: &HashSet<String>) -> String {
        unique_id_in(&self.user_palettes, name, builtin_ids)
    }
}

fn unique_id_in(list: &[Palette], name: &str, builtin_ids: &HashSet<String>) -> String {
    let base = format!("user_{}", slugify_id(name));
    let mut candidate = base.clone();
    let mut n = 2usize;
    while builtin_ids.contains(&candidate) || list.iter().any(|p| p.id == candidate) {
        candidate = format!("{base}_{n}");
        n += 1;
    }
    candidate
}

fn persist_palettes(storage_path: &Path, palettes: &[Palette]) -> Result<(), String> {
    if let Some(parent) = storage_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create config directory: {e}"))?;
    }
    let json = serde_json::to_vec_pretty(palettes)
        .map_err(|e| format!("Failed to serialize palettes: {e}"))?;
    let tmp = storage_path.with_extension(format!("json.{}.tmp", std::process::id()));
    let mut file = std::fs::File::create(&tmp)
        .map_err(|e| format!("Failed to create temporary palette store: {e}"))?;
    file.write_all(&json)
        .map_err(|e| format!("Failed to write temporary palette store: {e}"))?;
    let _ = file.sync_all();
    drop(file);
    std::fs::rename(&tmp, storage_path)
        .map_err(|e| format!("Failed to commit palette store: {e}"))?;
    Ok(())
}

/// Copies legacy `studio.ditherlab.app/<filename>` into the renamed `studio.chromoth.app` config dir
/// if the new file doesn't exist yet so user palettes/presets survive the app rename.
pub(crate) fn migrate_legacy_store_file(config_dir: &Path, target: &Path, filename: &str) {
    if target.exists() {
        return;
    }
    let Some(parent) = config_dir.parent() else {
        return;
    };
    let legacy = parent.join("studio.ditherlab.app").join(filename);
    if !legacy.exists() {
        return;
    }
    if std::fs::create_dir_all(config_dir).is_ok() {
        if let Err(e) = std::fs::copy(&legacy, target) {
            eprintln!(
                "[chromoth-store] failed to migrate {} -> {}: {e}",
                legacy.display(),
                target.display()
            );
        }
    }
}

fn backup_corrupt_store(path: &Path, reason: &str) {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let backup = path.with_extension(format!("json.corrupt.{ts}.bak"));
    eprintln!(
        "[chromoth-store] backing up unreadable store {} -> {} ({reason})",
        path.display(),
        backup.display()
    );
    let _ = std::fs::copy(path, &backup);
}

fn read_palettes_file(path: &Path) -> Vec<Palette> {
    if !path.exists() {
        return Vec::new();
    }
    let raw = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("[chromoth-store] failed to read {}: {e}", path.display());
            return Vec::new();
        }
    };
    if let Ok(mut parsed) = serde_json::from_slice::<Vec<Palette>>(&raw) {
        for p in &mut parsed {
            p.builtin = false;
        }
        return parsed;
    }

    // Fallback: parse entry-by-entry so one bad/future entry never wipes all other saved palettes
    match serde_json::from_slice::<Vec<serde_json::Value>>(&raw) {
        Ok(values) => {
            backup_corrupt_store(path, "partial entry parse failure");
            let mut recovered = Vec::new();
            for (idx, val) in values.into_iter().enumerate() {
                match serde_json::from_value::<Palette>(val) {
                    Ok(mut p) => {
                        p.builtin = false;
                        recovered.push(p);
                    }
                    Err(e) => {
                        eprintln!(
                            "[chromoth-store] skipped incompatible palette entry #{idx} in {}: {e}",
                            path.display()
                        );
                    }
                }
            }
            recovered
        }
        Err(e) => {
            backup_corrupt_store(path, &e.to_string());
            Vec::new()
        }
    }
}
