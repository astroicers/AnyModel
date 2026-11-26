mod gpu;
mod models;
mod sidecar;

use gpu::GpuDevice;
use models::{ModelEntry, ModelManifest};
use sidecar::SidecarManager;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::State;

struct AppState {
    sidecar: Mutex<SidecarManager>,
    models_dir: Mutex<PathBuf>,
}

#[tauri::command]
fn detect_gpu() -> Vec<GpuDevice> {
    gpu::detect_gpus()
}

#[tauri::command]
fn get_app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

#[tauri::command]
fn scan_models(state: State<AppState>) -> ModelManifest {
    let dir = state.models_dir.lock().unwrap();
    let entries = models::scan_models_dir(&dir);
    ModelManifest {
        models_dir: dir.to_string_lossy().to_string(),
        models: entries,
    }
}

#[tauri::command]
fn set_models_dir(state: State<AppState>, path: String) -> Result<(), String> {
    let p = PathBuf::from(&path);
    if !p.exists() {
        std::fs::create_dir_all(&p).map_err(|e| format!("Cannot create directory: {e}"))?;
    }
    *state.models_dir.lock().unwrap() = p;
    Ok(())
}

#[tauri::command]
fn add_model(state: State<AppState>, path: String) -> Result<ModelEntry, String> {
    let model_path = PathBuf::from(&path);
    if !model_path.exists() {
        return Err("File not found".into());
    }

    let ext = model_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    if ext != "gguf" && ext != "safetensors" {
        return Err("Unsupported format. Use .gguf or .safetensors files".into());
    }

    let filename = model_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("unknown")
        .to_string();

    let name = model_path
        .file_stem()
        .and_then(|n| n.to_str())
        .unwrap_or("unknown")
        .to_string();

    let size = std::fs::metadata(&model_path)
        .map(|m| m.len())
        .unwrap_or(0);

    // Copy or symlink to models dir
    let models_dir = state.models_dir.lock().unwrap();
    let dest = models_dir.join(&filename);
    if !dest.exists() && model_path != dest {
        // Create symlink instead of copying (saves disk space)
        #[cfg(target_os = "windows")]
        {
            let _ = std::os::windows::fs::symlink_file(&model_path, &dest);
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = std::os::unix::fs::symlink(&model_path, &dest);
        }
    }

    Ok(ModelEntry {
        id: format!("{:016x}", std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()),
        name,
        filename,
        size,
        format: ext,
        path: model_path.to_string_lossy().to_string(),
        sha256: None,
    })
}

#[tauri::command]
async fn start_engine(
    state: State<'_, AppState>,
    model_path: String,
    gpu_layers: i32,
    port: u16,
) -> Result<String, String> {
    {
        let mut mgr = state.sidecar.lock().unwrap();
        *mgr = SidecarManager::new(port);
    }

    let model = PathBuf::from(&model_path);
    let mut mgr = state.sidecar.lock().unwrap();
    // Use block_on workaround since Mutex guard isn't Send
    tokio::task::block_in_place(|| {
        tokio::runtime::Handle::current().block_on(
            mgr.start_llama_server(model, gpu_layers)
        )
    })?;

    let base = mgr.api_base();
    Ok(base)
}

#[tauri::command]
async fn stop_engine(state: State<'_, AppState>) -> Result<(), String> {
    let mut mgr = state.sidecar.lock().unwrap();
    if !mgr.is_running() {
        return Err("Engine is not running".into());
    }
    tokio::task::block_in_place(|| {
        tokio::runtime::Handle::current().block_on(
            mgr.stop_llama_server()
        )
    })?;
    Ok(())
}

#[tauri::command]
fn engine_status(state: State<AppState>) -> serde_json::Value {
    let mgr = state.sidecar.lock().unwrap();
    serde_json::json!({
        "running": mgr.is_running(),
        "api_base": mgr.api_base(),
    })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let models_dir = models::default_models_dir();
    let _ = std::fs::create_dir_all(&models_dir);

    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .manage(AppState {
            sidecar: Mutex::new(SidecarManager::new(7860)),
            models_dir: Mutex::new(models_dir),
        })
        .invoke_handler(tauri::generate_handler![
            detect_gpu,
            get_app_version,
            scan_models,
            set_models_dir,
            add_model,
            start_engine,
            stop_engine,
            engine_status,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
