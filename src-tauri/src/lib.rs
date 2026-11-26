mod gpu;
mod huggingface;
mod models;
mod pipeline;
mod python_env;
mod sidecar;

use gpu::GpuDevice;
use models::{ModelEntry, ModelManifest};
use python_env::PythonEnvStatus;
use sidecar::SidecarManager;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{Emitter, State};

fn validate_user_path(path: &str) -> Result<PathBuf, String> {
    let p = PathBuf::from(path);
    let canonical = p.canonicalize().map_err(|_| format!("Path not found: {path}"))?;
    if let Some(home) = dirs_next::home_dir() {
        if canonical.starts_with(&home) {
            return Ok(canonical);
        }
    }
    for drive in &["C:\\", "D:\\", "E:\\", "F:\\"] {
        let drive_path = Path::new(drive);
        if canonical.starts_with(drive_path) {
            let win_dir = Path::new("C:\\Windows");
            let prog_dir = Path::new("C:\\Program Files");
            let prog86_dir = Path::new("C:\\Program Files (x86)");
            if canonical.starts_with(win_dir)
                || canonical.starts_with(prog_dir)
                || canonical.starts_with(prog86_dir)
            {
                return Err("Access to system directories is not allowed".into());
            }
            return Ok(canonical);
        }
    }
    Err("Path is outside allowed directories".into())
}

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
fn scan_models(state: State<AppState>) -> Result<ModelManifest, String> {
    let dir = state.models_dir.lock().map_err(|e| format!("Lock error: {e}"))?;
    let entries = models::scan_models_dir(&dir);
    Ok(ModelManifest {
        models_dir: dir.to_string_lossy().to_string(),
        models: entries,
    })
}

#[tauri::command]
fn set_models_dir(state: State<AppState>, path: String) -> Result<(), String> {
    let p = PathBuf::from(&path);
    if !p.exists() {
        std::fs::create_dir_all(&p).map_err(|e| format!("Cannot create directory: {e}"))?;
    }
    *state.models_dir.lock().map_err(|e| format!("Lock error: {e}"))? = p;
    Ok(())
}

#[tauri::command]
fn add_model(state: State<AppState>, path: String) -> Result<ModelEntry, String> {
    let model_path = validate_user_path(&path)?;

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

    let models_dir = state.models_dir.lock().map_err(|e| format!("Lock error: {e}"))?;
    let dest = models_dir.join(&filename);
    if !dest.exists() && model_path != dest {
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
        id: format!(
            "{:016x}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ),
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
        let mut mgr = state.sidecar.lock().map_err(|e| format!("Lock error: {e}"))?;
        *mgr = SidecarManager::new(port);
    }

    let model = PathBuf::from(&model_path);
    let mut mgr = state.sidecar.lock().map_err(|e| format!("Lock error: {e}"))?;
    tokio::task::block_in_place(|| {
        tokio::runtime::Handle::current().block_on(mgr.start_llama_server(model, gpu_layers))
    })?;

    let base = mgr.api_base();
    Ok(base)
}

#[tauri::command]
async fn stop_engine(state: State<'_, AppState>) -> Result<(), String> {
    let mut mgr = state.sidecar.lock().map_err(|e| format!("Lock error: {e}"))?;
    if !mgr.is_running() {
        return Err("Engine is not running".into());
    }
    tokio::task::block_in_place(|| {
        tokio::runtime::Handle::current().block_on(mgr.stop_llama_server())
    })?;
    Ok(())
}

#[tauri::command]
fn engine_status(state: State<AppState>) -> Result<serde_json::Value, String> {
    let mgr = state.sidecar.lock().map_err(|e| format!("Lock error: {e}"))?;
    Ok(serde_json::json!({
        "running": mgr.is_running(),
        "api_base": mgr.api_base(),
    }))
}

// --- Python environment ---

#[tauri::command]
async fn check_python_env() -> Result<PythonEnvStatus, String> {
    Ok(python_env::check_env().await)
}

#[tauri::command]
async fn setup_python_env() -> Result<String, String> {
    python_env::create_venv().await
}

#[tauri::command]
async fn install_python_package(package: String) -> Result<String, String> {
    python_env::install_package(&package).await
}

// --- Pipelines ---

#[tauri::command]
async fn run_demucs(
    app: tauri::AppHandle,
    input_file: String,
    output_dir: String,
    stems: Vec<String>,
) -> Result<serde_json::Value, String> {
    let input = validate_user_path(&input_file)?;
    let result = pipeline::run_demucs(input.to_str().unwrap_or(""), &output_dir, &stems, |prog| {
        let _ = app.emit("pipeline-progress", &prog);
    })
    .await?;
    serde_json::to_value(result).map_err(|e| e.to_string())
}

#[tauri::command]
async fn run_transcribe(
    app: tauri::AppHandle,
    audio_file: String,
    model_size: String,
) -> Result<serde_json::Value, String> {
    let input = validate_user_path(&audio_file)?;
    let result = pipeline::run_transcribe(input.to_str().unwrap_or(""), &model_size, |prog| {
        let _ = app.emit("pipeline-progress", &prog);
    })
    .await?;
    serde_json::to_value(result).map_err(|e| e.to_string())
}

#[tauri::command]
async fn run_wan_generate(
    app: tauri::AppHandle,
    prompt: String,
    output_path: String,
    steps: u32,
    width: u32,
    height: u32,
    num_frames: u32,
    negative_prompt: String,
) -> Result<serde_json::Value, String> {
    if width == 0 || width > 1920 || height == 0 || height > 1920 {
        return Err("Resolution must be between 1 and 1920".into());
    }
    if steps == 0 || steps > 150 {
        return Err("Steps must be between 1 and 150".into());
    }
    if num_frames < 4 || num_frames > 120 {
        return Err("Frame count must be between 4 and 120".into());
    }
    let result = pipeline::run_wan_generate(
        &prompt,
        &output_path,
        steps,
        width,
        height,
        num_frames,
        &negative_prompt,
        |prog| {
            let _ = app.emit("pipeline-progress", &prog);
        },
    )
    .await?;
    serde_json::to_value(result).map_err(|e| e.to_string())
}


// --- HuggingFace ---

#[tauri::command]
async fn search_hf_models(query: String) -> Result<serde_json::Value, String> {
    let results = huggingface::search_gguf_models(&query).await?;
    serde_json::to_value(results).map_err(|e| e.to_string())
}

#[tauri::command]
async fn download_hf_model(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    url: String,
    filename: String,
) -> Result<String, String> {
    let models_dir = {
        state.models_dir.lock().map_err(|e| format!("Lock error: {e}"))?.clone()
    };

    let app_handle = app.clone();
    let fname_for_event = filename.clone();
    let dest = huggingface::download_gguf(&url, &models_dir, &filename, move |downloaded, total| {
        let _ = app_handle.emit("download-progress", serde_json::json!({
            "filename": fname_for_event,
            "downloaded": downloaded,
            "total": total,
        }));
    })
    .await?;

    Ok(dest.to_string_lossy().to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let models_dir = models::default_models_dir();
    let _ = std::fs::create_dir_all(&models_dir);

    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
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
            check_python_env,
            setup_python_env,
            install_python_package,
            run_demucs,
            run_transcribe,
            run_wan_generate,
            search_hf_models,
            download_hf_model,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
