use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelEntry {
    pub id: String,
    pub name: String,
    pub filename: String,
    pub size: u64,
    pub format: String,
    pub path: String,
    pub sha256: Option<String>,
    pub hf_repo_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ModelManifest {
    pub models_dir: String,
    pub models: Vec<ModelEntry>,
}

pub fn scan_models_dir(dir: &Path) -> Vec<ModelEntry> {
    let mut entries = Vec::new();

    let read = match std::fs::read_dir(dir) {
        Ok(r) => r,
        Err(_) => return entries,
    };

    for entry in read.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }

        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();

        if ext != "gguf" && ext != "safetensors" {
            continue;
        }

        let filename = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("unknown")
            .to_string();

        let name = path
            .file_stem()
            .and_then(|n| n.to_str())
            .unwrap_or("unknown")
            .to_string();

        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);

        let hf_repo_id = read_hf_meta(&path);

        entries.push(ModelEntry {
            id: path_id(&path),
            name,
            filename,
            size,
            format: ext,
            path: path.to_string_lossy().to_string(),
            sha256: None,
            hf_repo_id,
        });
    }

    entries
}

pub fn default_models_dir() -> PathBuf {
    crate::config::models_dir()
}

fn read_hf_meta(model_path: &Path) -> Option<String> {
    let meta_path = model_path.with_extension("gguf.meta.json");
    let content = std::fs::read_to_string(&meta_path).ok()?;
    let v: serde_json::Value = serde_json::from_str(&content).ok()?;
    v["hf_repo_id"].as_str().map(|s| s.to_string())
}

pub fn delete_sidecar(model_path: &Path) {
    let meta = model_path.with_extension("gguf.meta.json");
    let _ = std::fs::remove_file(&meta);
}

/// Same file, same id, so a list refresh keeps the UI's selection.
pub fn path_id(path: &Path) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    path.to_string_lossy().to_lowercase().hash(&mut h);
    format!("m-{:016x}", h.finish())
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delete_sidecar_removes_meta_json() {
        let d = std::env::temp_dir().join(format!("anymodel-sidecar-del-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let model = d.join("test-Q4_K_M.gguf");
        std::fs::write(&model, b"GGUF").unwrap();
        let meta = d.join("test-Q4_K_M.gguf.meta.json");
        std::fs::write(&meta, r#"{"hf_repo_id":"org/repo"}"#).unwrap();
        assert!(meta.exists());
        delete_sidecar(&model);
        assert!(!meta.exists(), "sidecar should be deleted");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn delete_sidecar_ok_when_no_meta() {
        let d = std::env::temp_dir().join(format!("anymodel-sidecar-nop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let model = d.join("local-model.gguf");
        std::fs::write(&model, b"GGUF").unwrap();
        delete_sidecar(&model);
        let _ = std::fs::remove_dir_all(d);
    }

    /// Refreshing the list must not change ids, or the UI loses track of the
    /// running model and any open panel.
    #[test]
    fn ids_are_stable_across_scans() {
        let d = std::env::temp_dir().join(format!("anymodel-scan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a-Q4_K_M.gguf"), b"GGUF").unwrap();
        std::fs::write(d.join("b-Q8_0.gguf"), b"GGUF").unwrap();
        let ids = |v: Vec<ModelEntry>| {
            let mut v: Vec<(String, String)> = v.into_iter().map(|e| (e.path, e.id)).collect();
            v.sort();
            v
        };
        let first = ids(scan_models_dir(&d));
        std::thread::sleep(std::time::Duration::from_millis(5));
        let second = ids(scan_models_dir(&d));
        assert_eq!(first, second);
        assert_ne!(first[0].1, first[1].1);
        let _ = std::fs::remove_dir_all(d);
    }
}
