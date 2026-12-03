mod config;
mod engine_installer;
mod gpu;
mod hardware;
mod huggingface;
mod job;
mod models;
mod pipeline;
mod prereq;
mod python_env;
mod sidecar;

use gpu::GpuDevice;
use models::{ModelEntry, ModelManifest};
use python_env::PythonEnvStatus;
use sidecar::SidecarManager;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{Emitter, State};

fn strip_verbatim(p: &Path) -> std::borrow::Cow<'_, Path> {
    let s = p.to_string_lossy();
    if s.starts_with(r"\\?\") {
        std::borrow::Cow::Owned(PathBuf::from(&s[4..]))
    } else {
        std::borrow::Cow::Borrowed(p)
    }
}

fn check_allowed(canonical: &Path) -> Result<(), String> {
    let canonical = strip_verbatim(canonical);
    if let Some(home) = dirs_next::home_dir() {
        let home = strip_verbatim(&home);
        if canonical.starts_with(home.as_ref()) {
            return Ok(());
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
            return Ok(());
        }
    }
    Err("Path is outside allowed directories".into())
}

fn validate_user_path(path: &str) -> Result<PathBuf, String> {
    let p = PathBuf::from(path);
    let canonical = p.canonicalize().map_err(|_| format!("Path not found: {path}"))?;
    let canonical = strip_verbatim(&canonical).into_owned();
    check_allowed(&canonical)?;
    Ok(canonical)
}

fn validate_new_file_path(path: &str) -> Result<PathBuf, String> {
    let p = PathBuf::from(path);
    let parent = p.parent().ok_or_else(|| format!("Invalid path: {path}"))?;
    let filename = p.file_name().ok_or_else(|| format!("Invalid filename: {path}"))?;
    let canonical_parent = parent
        .canonicalize()
        .map_err(|_| format!("Parent directory not found: {}", parent.display()))?;
    let canonical_parent = strip_verbatim(&canonical_parent).into_owned();
    let canonical = canonical_parent.join(filename);
    check_allowed(&canonical)?;
    Ok(canonical)
}

struct AppState {
    sidecar: Mutex<SidecarManager>,
    models_dir: Mutex<PathBuf>,
    download_cancel: Mutex<Option<Arc<AtomicBool>>>,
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
    let validated = validate_user_path(&path)?;
    *state.models_dir.lock().map_err(|e| format!("Lock error: {e}"))? = validated;
    Ok(())
}

/// The path the list will show for an added model.
/// That is the link inside the models folder when it points at this file, so
/// the id and path match a later scan; otherwise the original file.
fn listed_model_path(model_path: &Path, dest: &Path) -> PathBuf {
    let same = |a: &Path, b: &Path| match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    if same(model_path, dest) {
        dest.to_path_buf()
    } else {
        model_path.to_path_buf()
    }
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

    let listed = listed_model_path(&model_path, &dest);
    Ok(ModelEntry {
        id: models::path_id(&listed),
        name,
        filename,
        size,
        format: ext,
        path: listed.to_string_lossy().to_string(),
        sha256: None,
        hf_repo_id: None,
    })
}

#[tauri::command]
fn delete_model(state: State<AppState>, path: String) -> Result<(), String> {
    let model_path = PathBuf::from(&path);
    if !model_path.exists() {
        return Err("檔案不存在".into());
    }
    let models_dir = state.models_dir.lock().map_err(|e| format!("Lock error: {e}"))?;
    let canonical = model_path.canonicalize()
        .map_err(|_| "無法解析檔案路徑".to_string())?;
    let dir_canonical = models_dir.canonicalize()
        .map_err(|_| "無法解析模型目錄路徑".to_string())?;
    if !canonical.starts_with(&dir_canonical) {
        return Err("只能刪除模型目錄內的檔案".into());
    }
    models::delete_sidecar(&canonical);
    std::fs::remove_file(&canonical).map_err(|e| format!("刪除失敗: {e}"))
}

#[tauri::command]
async fn start_engine(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    model_path: String,
    gpu_layers: i32,
    port: u16,
    host: Option<String>,
    api_key: Option<String>,
    context_length: Option<u32>,
    threads: Option<u32>,
) -> Result<String, String> {
    {
        let mut mgr = state.sidecar.lock().map_err(|e| format!("Lock error: {e}"))?;
        *mgr = SidecarManager::new(port);
        mgr.spawn_llama_server(PathBuf::from(&model_path), gpu_layers, host, api_key, context_length, threads)?;
    }
    let app_handle = app.clone();
    sidecar::wait_until_ready_with_progress(
        &state.sidecar,
        std::time::Duration::from_secs(600),
        move |progress| {
            let _ = app_handle.emit("engine-loading-progress", serde_json::json!({
                "progress": progress,
            }));
        },
    ).await?;
    let base = state.sidecar.lock().map_err(|e| format!("Lock error: {e}"))?.api_base();
    Ok(base)
}

#[tauri::command]
async fn stop_engine(state: State<'_, AppState>) -> Result<(), String> {
    let mut mgr = state.sidecar.lock().map_err(|e| format!("Lock error: {e}"))?;
    mgr.stop();
    Ok(())
}

// async: tokio's Child::try_wait needs the runtime, which sync commands lack.
#[tauri::command]
async fn engine_status(state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    let mut mgr = state.sidecar.lock().map_err(|e| format!("Lock error: {e}"))?;
    Ok(serde_json::json!({
        "running": mgr.is_running(),
        "api_base": mgr.api_base(),
        "last_error": mgr.last_error(),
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
    model: String,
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
        &model,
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

    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut dc = state.download_cancel.lock().map_err(|e| format!("Lock error: {e}"))?;
        *dc = Some(Arc::clone(&cancel));
    }

    let app_handle = app.clone();
    let fname_for_event = filename.clone();
    let result = huggingface::download_gguf(&url, &models_dir, &filename, Arc::clone(&cancel), move |downloaded, total| {
        let _ = app_handle.emit("download-progress", serde_json::json!({
            "filename": fname_for_event,
            "downloaded": downloaded,
            "total": total,
        }));
    })
    .await;

    {
        let mut dc = state.download_cancel.lock().map_err(|e| format!("Lock error: {e}"))?;
        *dc = None;
    }

    let dest = result?;
    Ok(dest.to_string_lossy().to_string())
}

#[tauri::command]
fn cancel_download(state: State<AppState>) -> Result<(), String> {
    let dc = state.download_cancel.lock().map_err(|e| format!("Lock error: {e}"))?;
    if let Some(cancel) = dc.as_ref() {
        cancel.store(true, Ordering::Relaxed);
    }
    Ok(())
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

// --- Config / Paths ---

#[tauri::command]
fn get_data_paths() -> serde_json::Value {
    serde_json::to_value(&config::get_all_paths()).unwrap_or_default()
}

#[tauri::command]
fn set_data_root(path: String) -> Result<String, String> {
    config::set_data_root(&path)
}

#[tauri::command]
async fn check_prerequisites() -> Result<Vec<prereq::PrereqIssue>, String> {
    tokio::task::spawn_blocking(|| prereq::evaluate(&prereq::gather()))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn open_prereq_link(app: tauri::AppHandle, id: String) -> Result<(), String> {
    use tauri_plugin_shell::ShellExt;
    let url = prereq::link_for(&id).ok_or("unknown link")?;
    #[allow(deprecated)]
    app.shell().open(url, None).map_err(|e| e.to_string())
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
fn read_image_base64(path: String) -> Result<String, String> {
    let p = validate_user_path(&path)?;
    let bytes = std::fs::read(&p).map_err(|e| format!("讀取失敗: {e}"))?;
    use base64::Engine;
    Ok(base64::engine::general_purpose::STANDARD.encode(&bytes))
}

#[tauri::command]
fn agent_write_file(path: String, content: String) -> Result<(), String> {
    let raw = PathBuf::from(&path);
    if let Some(parent) = raw.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("無法建立目錄: {e}"))?;
    }
    let p = validate_new_file_path(&path)?;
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
        "python" => {
            let py = python_env::python_exe();
            if !py.exists() {
                return Err("Python 環境尚未建立，請先在設定頁建立".into());
            }
            (py, "py")
        }
        "powershell" => (python_env::system32("WindowsPowerShell\\v1.0\\powershell.exe"), "ps1"),
        _ => return Err("不支援的語言，僅支援 python 和 powershell".into()),
    };

    let temp_script = dir.join(format!("_anymodel_agent_temp.{ext}"));
    std::fs::write(&temp_script, &script_content)
        .map_err(|e| format!("無法寫入腳本: {e}"))?;

    let mut command = tokio::process::Command::new(cmd);
    #[cfg(target_os = "windows")]
    command.creation_flags(0x08000000);
    if language == "powershell" {
        command.args(["-ExecutionPolicy", "Bypass", "-File"]);
    } else {
        // -E/-s rather than -I: the script's own folder must stay importable.
        python_env::isolate(&mut command).args(["-E", "-s"]);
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
    config::init_data_root();
    config::apply_portable_env();

    if !prereq::webview2_installed() {
        prereq::show_blocking_error(
            "AnyModel 無法啟動",
            &format!(
                "這台電腦缺少 Microsoft Edge WebView2 Runtime，AnyModel 需要它來顯示介面。\n\n\
                 請到以下網址下載「Evergreen Bootstrapper」安裝後，再重新開啟 AnyModel：\n{}",
                prereq::WEBVIEW2_URL
            ),
        );
        return;
    }

    let models_dir = models::default_models_dir();
    let _ = std::fs::create_dir_all(&models_dir);
    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_sql::Builder::new()
            .add_migrations("sqlite:anymodel.db", vec![
                tauri_plugin_sql::Migration {
                    version: 1,
                    description: "create conversations and messages tables",
                    kind: tauri_plugin_sql::MigrationKind::Up,
                    sql: r#"
                        CREATE TABLE IF NOT EXISTS conversations (
                            id TEXT PRIMARY KEY,
                            title TEXT NOT NULL DEFAULT '新對話',
                            created_at INTEGER NOT NULL,
                            updated_at INTEGER NOT NULL
                        );
                        CREATE TABLE IF NOT EXISTS messages (
                            id INTEGER PRIMARY KEY AUTOINCREMENT,
                            conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
                            role TEXT NOT NULL,
                            content TEXT NOT NULL DEFAULT '',
                            thinking TEXT,
                            token_count INTEGER,
                            tokens_per_sec REAL,
                            duration REAL,
                            created_at INTEGER NOT NULL,
                            seq INTEGER NOT NULL
                        );
                        CREATE INDEX IF NOT EXISTS idx_messages_conv ON messages(conversation_id, seq);
                    "#,
                },
            ])
            .build())
        .setup(|app| {
            let mut webview_dir = config::webview_dir();
            if let Some(old) = dirs_next::data_local_dir() {
                let old = old.join(&app.config().identifier);
                if let Err(e) = config::migrate_webview_data(&old, &webview_dir) {
                    // Keep using the old storage this run so chat history stays
                    // visible; the copy is retried on next start.
                    eprintln!("webview data migration failed: {e}");
                    webview_dir = old;
                }
            }
            let main = app
                .config()
                .app
                .windows
                .iter()
                .find(|w| w.label == "main")
                .cloned()
                .ok_or("main window config missing")?;
            tauri::WebviewWindowBuilder::from_config(app.handle(), &main)?
                .data_directory(webview_dir)
                .build()?;
            Ok(())
        })
        .manage(AppState {
            sidecar: Mutex::new(SidecarManager::new(7860)),
            models_dir: Mutex::new(models_dir),
            download_cancel: Mutex::new(None),
        })
        .invoke_handler(tauri::generate_handler![
            detect_gpu,
            get_app_version,
            scan_models,
            set_models_dir,
            add_model,
            delete_model,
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
            cancel_download,
            detect_hardware,
            recommend_models_for_hardware,
            check_engine,
            install_engine,
            run_image_generate,
            read_image_base64,
            agent_read_file,
            agent_write_file,
            agent_list_dir,
            agent_run_script,
            calculate_gpu_layers,
            get_data_paths,
            set_data_root,
            check_prerequisites,
            open_prereq_link,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            // The process exits without dropping managed state, so kill_on_drop
            // never fires; stop llama-server explicitly or it is orphaned.
            if let tauri::RunEvent::Exit = event {
                use tauri::Manager;
                if let Ok(mut mgr) = app.state::<AppState>().sidecar.lock() {
                    mgr.stop();
                }
            }
        });
}
