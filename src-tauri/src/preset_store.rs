use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};

use chromoth_core::palette_io::slugify_id;
use chromoth_core::{builtin_presets, Preset};

use crate::palette_store::migrate_legacy_store_file;

pub struct PresetStore {
    storage_path: PathBuf,
    user_presets: Vec<Preset>,
}

impl PresetStore {
    pub fn load(config_dir: PathBuf) -> Self {
        let storage_path = config_dir.join("presets.json");
        migrate_legacy_store_file(&config_dir, &storage_path, "presets.json");
        let user_presets = read_presets_file(&storage_path);
        Self {
            storage_path,
            user_presets,
        }
    }

    pub fn all_presets(&self) -> Vec<Preset> {
        let mut all = self.user_presets.clone();
        all.extend(builtin_presets());
        all
    }

    pub fn find(&self, id: &str) -> Option<Preset> {
        self.user_presets
            .iter()
            .find(|p| p.id == id)
            .cloned()
            .or_else(|| builtin_presets().into_iter().find(|p| p.id == id))
    }

    pub fn upsert(&mut self, mut preset: Preset) -> Result<Preset, String> {
        let name = preset.name.trim().to_string();
        if name.is_empty() {
            return Err("Preset name cannot be empty".into());
        }
        preset.name = name;
        preset.category = if preset.category.trim().is_empty() {
            "User".into()
        } else {
            preset.category.trim().to_string()
        };
        preset.builtin = false;

        let builtin_ids: HashSet<String> = builtin_presets().into_iter().map(|p| p.id).collect();
        if preset.id.trim().is_empty() || builtin_ids.contains(&preset.id) {
            preset.id = self.unique_id(&preset.name, &builtin_ids);
        }

        let mut next = self.user_presets.clone();
        if let Some(existing) = next.iter_mut().find(|p| p.id == preset.id) {
            *existing = preset.clone();
        } else {
            next.insert(0, preset.clone());
        }

        persist_presets(&self.storage_path, &next)?;
        self.user_presets = next;
        Ok(preset)
    }

    pub fn delete(&mut self, id: &str) -> Result<(), String> {
        let mut next = self.user_presets.clone();
        let before = next.len();
        next.retain(|p| p.id != id);
        if next.len() == before {
            return Err("Preset not found or is a read-only built-in preset".into());
        }
        persist_presets(&self.storage_path, &next)?;
        self.user_presets = next;
        Ok(())
    }

    fn unique_id(&self, name: &str, builtin_ids: &HashSet<String>) -> String {
        let base = format!("preset_{}", slugify_id(name));
        let mut candidate = base.clone();
        let mut n = 2usize;
        while builtin_ids.contains(&candidate)
            || self.user_presets.iter().any(|p| p.id == candidate)
        {
            candidate = format!("{base}_{n}");
            n += 1;
        }
        candidate
    }
}

fn persist_presets(storage_path: &Path, presets: &[Preset]) -> Result<(), String> {
    if let Some(parent) = storage_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create config directory: {e}"))?;
    }
    let json = serde_json::to_vec_pretty(presets)
        .map_err(|e| format!("Failed to serialize presets: {e}"))?;
    let tmp = storage_path.with_extension(format!("json.{}.tmp", std::process::id()));
    let mut file = std::fs::File::create(&tmp)
        .map_err(|e| format!("Failed to create temporary preset store: {e}"))?;
    file.write_all(&json)
        .map_err(|e| format!("Failed to write temporary preset store: {e}"))?;
    let _ = file.sync_all();
    drop(file);
    std::fs::rename(&tmp, storage_path)
        .map_err(|e| format!("Failed to commit preset store: {e}"))?;
    Ok(())
}

fn backup_corrupt_store(path: &Path, reason: &str) {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let backup = path.with_extension(format!("json.corrupt.{ts}.bak"));
    eprintln!(
        "[chromoth-store] backing up unreadable preset store {} -> {} ({reason})",
        path.display(),
        backup.display()
    );
    let _ = std::fs::copy(path, &backup);
}

fn read_presets_file(path: &Path) -> Vec<Preset> {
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
    if let Ok(mut parsed) = serde_json::from_slice::<Vec<Preset>>(&raw) {
        for p in &mut parsed {
            p.builtin = false;
        }
        return parsed;
    }

    match serde_json::from_slice::<Vec<serde_json::Value>>(&raw) {
        Ok(values) => {
            backup_corrupt_store(path, "partial entry parse failure");
            let mut recovered = Vec::new();
            for (idx, val) in values.into_iter().enumerate() {
                match serde_json::from_value::<Preset>(val) {
                    Ok(mut p) => {
                        p.builtin = false;
                        recovered.push(p);
                    }
                    Err(e) => {
                        eprintln!(
                            "[chromoth-store] skipped incompatible preset entry #{idx} in {}: {e}",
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
