mod engine_installer;
mod gpu;
mod hardware;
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
    host: Option<String>,
    api_key: Option<String>,
) -> Result<String, String> {
    {
        let mut mgr = state.sidecar.lock().map_err(|e| format!("Lock error: {e}"))?;
        *mgr = SidecarManager::new(port);
    }

    let model = PathBuf::from(&model_path);
    let mut mgr = state.sidecar.lock().map_err(|e| format!("Lock error: {e}"))?;
    tokio::task::block_in_place(|| {
        tokio::runtime::Handle::current().block_on(mgr.start_llama_server(model, gpu_layers, host, api_key))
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

// --- Hardware & Engine ---

#[tauri::command]
fn detect_hardware() -> serde_json::Value {
    let hw = hardware::detect_system();
    serde_json::to_value(&hw).unwrap_or_default()
}

#[tauri::command]
fn recommend_models_for_hardware() -> serde_json::Value {
    let hw = hardware::detect_system();
    let recs = hardware::recommend_models(&hw);
    serde_json::to_value(&recs).unwrap_or_default()
}

#[tauri::command]
fn calculate_gpu_layers(model_size: u64) -> i32 {
    let hw = hardware::detect_system();
    let max_vram = hw.gpus.iter().map(|g| g.vram_mb).max().unwrap_or(0);
    hardware::calculate_gpu_layers(model_size, max_vram)
}

#[tauri::command]
fn generate_lan_token() -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let pid = std::process::id();
    let mut hasher = DefaultHasher::new();
    now.hash(&mut hasher);
    pid.hash(&mut hasher);
    format!("am-{:016x}", hasher.finish())
}

#[tauri::command]
fn get_local_ip() -> String {
    #[cfg(target_os = "windows")]
    {
        let output = std::process::Command::new("powershell")
            .args(["-Command", "(Get-NetIPAddress -AddressFamily IPv4 | Where-Object { $_.InterfaceAlias -notlike '*Loopback*' -and $_.PrefixOrigin -eq 'Dhcp' } | Select-Object -First 1).IPAddress"])
            .output();
        if let Ok(out) = output {
            let ip = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !ip.is_empty() && ip.contains('.') {
                return ip;
            }
        }
    }
    "127.0.0.1".into()
}

#[tauri::command]
fn check_engine() -> serde_json::Value {
    let info = engine_installer::check_engine();
    serde_json::to_value(&info).unwrap_or_default()
}

#[tauri::command]
async fn install_engine(app: tauri::AppHandle) -> Result<String, String> {
    let app_handle = app.clone();
    engine_installer::download_and_install(move |prog| {
        let _ = app_handle.emit("engine-install-progress", serde_json::json!({
            "status": prog.status,
            "progress": prog.progress,
            "message": prog.message,
        }));
    })
    .await
}

// --- Image Generation ---

#[tauri::command]
async fn run_image_generate(
    app: tauri::AppHandle,
    prompt: String,
    output_path: String,
    width: u32,
    height: u32,
    steps: u32,
    seed: i64,
    negative_prompt: String,
    model: String,
    count: u32,
) -> Result<serde_json::Value, String> {
    if width == 0 || width > 2048 || height == 0 || height > 2048 {
        return Err("解析度必須在 1-2048 之間".into());
    }
    if steps == 0 || steps > 100 {
        return Err("步數必須在 1-100 之間".into());
    }
    if count == 0 || count > 8 {
        return Err("數量必須在 1-8 之間".into());
    }
    let result = pipeline::run_image_generate(
        &prompt,
        &output_path,
        width,
        height,
        steps,
        seed,
        &negative_prompt,
        &model,
        count,
        |prog| {
            let _ = app.emit("pipeline-progress", &prog);
        },
    )
    .await?;
    serde_json::to_value(result).map_err(|e| e.to_string())
}

// --- Agent ---

#[tauri::command]
fn agent_read_file(path: String) -> Result<String, String> {
    let p = validate_user_path(&path)?;
    std::fs::read_to_string(&p).map_err(|e| format!("讀取失敗: {e}"))
}

#[tauri::command]
fn agent_write_file(path: String, content: String) -> Result<(), String> {
    let p = validate_user_path(&path)?;
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(&p, &content).map_err(|e| format!("寫入失敗: {e}"))
}

#[tauri::command]
fn agent_list_dir(path: String) -> Result<Vec<serde_json::Value>, String> {
    let p = validate_user_path(&path)?;
    let mut entries = Vec::new();
    let dir = std::fs::read_dir(&p).map_err(|e| format!("無法讀取目錄: {e}"))?;
    for entry in dir.flatten() {
        let meta = entry.metadata().ok();
        entries.push(serde_json::json!({
            "name": entry.file_name().to_string_lossy(),
            "is_dir": meta.as_ref().map(|m| m.is_dir()).unwrap_or(false),
            "size": meta.as_ref().map(|m| m.len()).unwrap_or(0),
        }));
    }
    Ok(entries)
}

#[tauri::command]
async fn agent_run_script(
    app: tauri::AppHandle,
    working_dir: String,
    script_content: String,
    language: String,
) -> Result<serde_json::Value, String> {
    let dir = validate_user_path(&working_dir)?;

    let (cmd, ext) = match language.as_str() {
        "python" => ("python", "py"),
        "powershell" => ("powershell", "ps1"),
        _ => return Err("不支援的語言，僅支援 python 和 powershell".into()),
    };

    let temp_script = dir.join(format!("_anymodel_agent_temp.{ext}"));
    std::fs::write(&temp_script, &script_content)
        .map_err(|e| format!("無法寫入腳本: {e}"))?;

    let mut command = tokio::process::Command::new(cmd);
    if language == "powershell" {
        command.args(["-ExecutionPolicy", "Bypass", "-File"]);
    }
    command
        .arg(temp_script.to_str().unwrap_or(""))
        .current_dir(&dir)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);

    let output = command.output().await.map_err(|e| format!("執行失敗: {e}"))?;
    let _ = std::fs::remove_file(&temp_script);

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();

    let _ = app.emit("agent-output", serde_json::json!({
        "stdout": &stdout,
        "stderr": &stderr,
        "exit_code": output.status.code(),
    }));

    Ok(serde_json::json!({
        "success": output.status.success(),
        "stdout": stdout,
        "stderr": stderr,
        "exit_code": output.status.code(),
    }))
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
            detect_hardware,
            recommend_models_for_hardware,
            check_engine,
            install_engine,
            run_image_generate,
            agent_read_file,
            agent_write_file,
            agent_list_dir,
            agent_run_script,
            calculate_gpu_layers,
            generate_lan_token,
            get_local_ip,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
