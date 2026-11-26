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

        entries.push(ModelEntry {
            id: uuid_v4(),
            name,
            filename,
            size,
            format: ext,
            path: path.to_string_lossy().to_string(),
            sha256: None,
        });
    }

    entries
}

pub fn default_models_dir() -> PathBuf {
    let home = dirs_next::home_dir().unwrap_or_else(|| PathBuf::from("."));
    home.join("LocModelOSS").join("models")
}

fn uuid_v4() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let t = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format!(
        "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
        (t.as_nanos() & 0xFFFF_FFFF) as u32,
        (t.as_nanos() >> 32 & 0xFFFF) as u16,
        (t.as_nanos() >> 48 & 0x0FFF) as u16,
        (0x8000 | (t.as_nanos() >> 60 & 0x3FFF)) as u16,
        (t.as_nanos() >> 74 & 0xFFFF_FFFF_FFFF) as u64,
    )
}
