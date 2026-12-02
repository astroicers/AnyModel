mod config;
mod engine_installer;
mod gguf_build;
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
        let mut cmd = std::process::Command::new(crate::python_env::system32("WindowsPowerShell\\v1.0\\powershell.exe"));
        cmd.args(["-Command", "(Get-NetIPAddress -AddressFamily IPv4 | Where-Object { $_.InterfaceAlias -notlike '*Loopback*' -and $_.PrefixOrigin -eq 'Dhcp' } | Select-Object -First 1).IPAddress"]);
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let output = cmd.output();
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

// --- Model Ablation (heretic) ---

/// heretic-llm has no `__main__`, so it is started through its console entry point.
const HERETIC_LAUNCH: &str = "import sys; from heretic.main import main; sys.argv[0] = 'heretic'; sys.exit(main())";

fn heretic_args(model: &str, output_dir: &str, n_trials: u32) -> Vec<String> {
    // -I: ignore PYTHON* variables, user site-packages, the registry PythonPath
    // and the working directory on sys.path.
    let mut args: Vec<String> = vec!["-I".into(), "-c".into(), HERETIC_LAUNCH.into()];
    for (k, v) in [
        ("--model", model.to_string()),
        ("--save-directory", output_dir.to_string()),
        ("--n-trials", n_trials.to_string()),
        ("--n-additional-trials", "1".into()),
        ("--model-action", "save".into()),
        ("--export-strategy", "MERGE".into()),
        ("--checkpoint-action", "restart".into()),
        ("--trial-index", "0".into()),
    ] {
        args.push(k.into());
        args.push(v);
    }
    args
}

/// Quotes one argument so CommandLineToArgvW / the MSVC CRT parse it back verbatim.
fn win_quote(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '\n', '"']) {
        return arg.to_string();
    }
    let mut out = String::from("\"");
    let mut backslashes = 0;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.push_str(&"\\".repeat(backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.push_str(&"\\".repeat(backslashes));
                out.push(c);
                backslashes = 0;
            }
        }
    }
    out.push_str(&"\\".repeat(backslashes * 2));
    out.push('"');
    out
}

fn build_heretic_command(
    python: &std::path::Path,
    model: &str,
    output_dir: &str,
    n_trials: u32,
    hf_home: &std::path::Path,
    work_dir: &std::path::Path,
) -> std::process::Command {
    build_launch_command(python, &heretic_args(model, output_dir, n_trials), hf_home, work_dir)
}

/// Starts `program args` in its own console window (see below) and waits.
fn build_launch_command(
    program: &std::path::Path,
    args: &[String],
    hf_home: &std::path::Path,
    work_dir: &std::path::Path,
) -> std::process::Command {
    // heretic's prompt_toolkit needs real Win32 console handles. From a GUI
    // process, std::process::Command passes invalid inherited std handles that
    // override CREATE_NEW_CONSOLE, so launch it through Start-Process
    // (ShellExecuteW), which gives it its own console window. Start-Process does
    // not quote array elements, so the command line is passed pre-quoted.
    // Values travel in environment variables so no user data is ever parsed as
    // PowerShell source (PowerShell also treats U+2018..U+201B as quotes).
    #[cfg(target_os = "windows")]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        let line = args.iter().map(|a| win_quote(a)).collect::<Vec<_>>().join(" ");
        let mut cmd = std::process::Command::new(python_env::system32("WindowsPowerShell\\v1.0\\powershell.exe"));
        cmd.args(["-NoProfile", "-NonInteractive", "-Command", PS_LAUNCH])
            .env("AM_PY", program)
            .env("AM_ARGS", line)
            .env("AM_WD", work_dir);
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW for PowerShell itself
        cmd
    };
    #[cfg(not(target_os = "windows"))]
    let mut cmd = {
        let mut cmd = std::process::Command::new(program);
        cmd.args(args);
        cmd
    };

    // heretic writes checkpoints/ into its working directory.
    cmd.current_dir(work_dir);
    // Start-Process passes PowerShell's environment through to heretic.
    python_env::isolate_std(&mut cmd);
    cmd.env("HF_HOME", hf_home);
    cmd.env_remove("TERM");
    cmd
}

// ProcessStartInfo with UseShellExecute gives the same new console as
// Start-Process (ShellExecuteEx) but takes paths literally; Start-Process
// treats them as wildcard patterns.
const PS_LAUNCH: &str = "$si = New-Object System.Diagnostics.ProcessStartInfo; $si.FileName = $env:AM_PY; $si.Arguments = $env:AM_ARGS; $si.WorkingDirectory = $env:AM_WD; $si.UseShellExecute = $true; $p = [System.Diagnostics.Process]::Start($si); if ($null -eq $p) { exit 1 }; $p.WaitForExit(); exit $p.ExitCode";

/// Only one ablation at a time: runs share cache\heretic\checkpoints.
static ABLATION_BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

struct AblationGuard;

impl AblationGuard {
    fn acquire() -> Option<Self> {
        use std::sync::atomic::Ordering;
        ABLATION_BUSY
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| AblationGuard)
    }
}

impl Drop for AblationGuard {
    fn drop(&mut self) {
        ABLATION_BUSY.store(false, std::sync::atomic::Ordering::Release);
    }
}

/// HF model id (org/name) or an existing local HF-format directory.
fn validate_ablation_source(model: &str) -> Result<(), String> {
    if model.trim().is_empty() || model.starts_with('-') || model.chars().any(char::is_control) {
        return Err("模型 ID 格式不正確".into());
    }
    if model.to_ascii_lowercase().ends_with(".gguf") {
        return Err("heretic 不支援 GGUF 格式。請提供原始 HuggingFace 模型 ID（如 openlm-research/open_llama_3b_v2）".into());
    }
    if !model.contains('/') && !std::path::Path::new(model).is_dir() {
        return Err("模型路徑無效：請提供 HuggingFace 模型 ID 或本地 HF 格式目錄".into());
    }
    Ok(())
}

#[cfg(test)]
mod ablation_output_tests {
    use super::{ablation_output_dir, ablation_weights_present, listed_model_path, quantize_exe_path};
    use std::path::Path;

    /// The output folder is always a direct child of the models folder,
    /// whatever the user typed as the source.
    #[test]
    fn output_folder_stays_in_the_models_folder() {
        let root = Path::new(r"D:\anymodel-data\models");
        let cases = [
            ("HuggingFaceTB/SmolLM2-135M-Instruct", "HuggingFaceTB--SmolLM2-135M-Instruct-ablated"),
            (r"D:\hf\Qwen2.5-0.5B", "Qwen2.5-0.5B-ablated"),
            (r"..\..\Users\Public\m", "m-ablated"),
            ("org/na me:x*?", "org--na_me_x__-ablated"),
        ];
        for (source, folder) in cases {
            let out = ablation_output_dir(root, source).unwrap();
            assert_eq!(out, root.join(folder), "{source}");
            assert_eq!(out.parent(), Some(root), "{source}");
        }
        for bad in ["", "/", "..", r"C:\"] {
            assert!(ablation_output_dir(root, bad).is_err(), "{bad:?} accepted");
        }
    }

    /// An added model is listed by the link inside the models folder, so its
    /// id and path match what a later scan reports.
    #[test]
    fn added_model_is_listed_by_its_link_in_the_models_folder() {
        let base = std::env::temp_dir().join(format!("anymodel-add-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let models = base.join("models");
        std::fs::create_dir_all(&models).unwrap();
        let original = base.join("x.gguf");
        std::fs::write(&original, b"GGUF").unwrap();
        // Same file already in the models folder.
        let inside = models.join("y.gguf");
        std::fs::write(&inside, b"GGUF").unwrap();
        assert_eq!(listed_model_path(&inside, &inside), inside);
        // A different file with the same name in the models folder: keep the original.
        let other = models.join("x.gguf");
        std::fs::write(&other, b"GGUF-other").unwrap();
        assert_eq!(listed_model_path(&original, &other), original);
        std::fs::remove_file(&other).unwrap();
        // A link to the original (what add_model creates).
        #[cfg(target_os = "windows")]
        let linked = std::os::windows::fs::symlink_file(&original, &other).is_ok();
        #[cfg(not(target_os = "windows"))]
        let linked = std::os::unix::fs::symlink(&original, &other).is_ok();
        if linked {
            assert_eq!(listed_model_path(&original, &other), other);
        } else {
            eprintln!("symlinks not permitted here; link case skipped");
        }
        let _ = std::fs::remove_dir_all(base);
    }

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("anymodel-ablout-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn single_file_output_is_complete() {
        let d = dir("single");
        std::fs::write(d.join("model.safetensors"), b"w").unwrap();
        assert!(ablation_weights_present(&d));
        let _ = std::fs::remove_dir_all(d);
    }

    /// heretic saves with max_shard_size=5GB, so most real models come out sharded.
    #[test]
    fn sharded_output_is_complete() {
        let d = dir("sharded");
        std::fs::write(d.join("model-00001-of-00002.safetensors"), b"w").unwrap();
        std::fs::write(d.join("model-00002-of-00002.safetensors"), b"w").unwrap();
        std::fs::write(
            d.join("model.safetensors.index.json"),
            r#"{"weight_map":{"a":"model-00001-of-00002.safetensors","b":"model-00002-of-00002.safetensors"}}"#,
        )
        .unwrap();
        assert!(ablation_weights_present(&d));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn index_with_missing_shard_is_incomplete() {
        let d = dir("missing");
        std::fs::write(d.join("model-00001-of-00002.safetensors"), b"w").unwrap();
        std::fs::write(
            d.join("model.safetensors.index.json"),
            r#"{"weight_map":{"a":"model-00001-of-00002.safetensors","b":"model-00002-of-00002.safetensors"}}"#,
        )
        .unwrap();
        assert!(!ablation_weights_present(&d));
        assert!(!ablation_weights_present(&dir("empty")));
        let _ = std::fs::remove_dir_all(d);
    }

    /// The quantizer must be the one we installed, never one found on PATH.
    #[test]
    fn quantizer_comes_from_the_engines_folder() {
        let p = quantize_exe_path().unwrap();
        assert_eq!(p, crate::config::engines_dir().join("llama-quantize.exe"));
    }
}

#[cfg(test)]
mod heretic_command_tests {
    use super::build_heretic_command;
    use std::ffi::OsStr;
    use std::path::Path;

    fn env_of<'a>(cmd: &'a std::process::Command, key: &str) -> Option<Option<&'a OsStr>> {
        cmd.get_envs().find(|(k, _)| *k == OsStr::new(key)).map(|(_, v)| v)
    }

    fn cmd_with(out: &str, cache: &Path, work: &Path) -> std::process::Command {
        build_heretic_command(Path::new("heretic.exe"), "a/b", out, 1, cache, work)
    }

    fn ps_script(cmd: &std::process::Command) -> String {
        cmd.get_args().last().unwrap().to_string_lossy().to_string()
    }

    #[test]
    fn sets_hf_home_to_given_cache_dir() {
        let cache = Path::new(r"D:\anymodel-data\cache");
        let cmd = build_heretic_command(
            Path::new(r"D:\anymodel-data\python-env\Scripts\heretic.exe"),
            "HuggingFaceTB/SmolLM2-135M-Instruct",
            r"D:\anymodel-data\models\x-ablated",
            1,
            cache,
            &cache.join("heretic"),
        );
        assert_eq!(env_of(&cmd, "HF_HOME"), Some(Some(cache.as_os_str())));
    }

    #[test]
    fn hf_home_follows_custom_data_root() {
        let cache = Path::new(r"E:\my data\cache");
        let cmd = cmd_with("out", cache, &cache.join("heretic"));
        assert_eq!(env_of(&cmd, "HF_HOME"), Some(Some(cache.as_os_str())));
    }

    #[test]
    fn removes_term() {
        let cmd = cmd_with("out", Path::new("c"), Path::new("w"));
        assert_eq!(env_of(&cmd, "TERM"), Some(None));
    }

    #[test]
    fn runs_in_given_work_dir() {
        let work = Path::new(r"D:\anymodel-data\cache\heretic");
        let cmd = cmd_with("out", Path::new("c"), work);
        assert_eq!(cmd.get_current_dir(), Some(work));
        #[cfg(target_os = "windows")]
        assert_eq!(env_of(&cmd, "AM_WD"), Some(Some(work.as_os_str())));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn quotes_single_quotes_for_powershell() {
        let cmd = cmd_with("D:\\it's \u{2019}here", Path::new("c"), Path::new("D:\\o'k\u{2018}"));
        let args = env_of(&cmd, "AM_ARGS").flatten().unwrap().to_string_lossy().to_string();
        assert!(args.contains("\"D:\\it's \u{2019}here\""), "{args}");
        assert_eq!(env_of(&cmd, "AM_WD"), Some(Some(OsStr::new("D:\\o'k\u{2018}"))));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn powershell_source_never_contains_user_data() {
        let cmd = cmd_with("D:\\x\u{2019};Write-Output pwned;#", Path::new("c"), Path::new("w\u{2019}"));
        assert_eq!(ps_script(&cmd), super::PS_LAUNCH);
    }

    #[test]
    fn python_environment_is_isolated() {
        let mut cmd = cmd_with("out", Path::new("c"), Path::new("w"));
        cmd.env("PYTHONPATH", "x");
        super::python_env::isolate_std(&mut cmd);
        for k in ["PYTHONPATH", "PYTHONHOME", "PYTHONSTARTUP", "PIP_INDEX_URL", "PIP_EXTRA_INDEX_URL"] {
            assert_eq!(env_of(&cmd, k), Some(None), "{k} must be removed");
        }
        assert_eq!(env_of(&cmd, "PYTHONNOUSERSITE"), Some(Some(OsStr::new("1"))));
        assert_eq!(env_of(&cmd, "PIP_CONFIG_FILE"), Some(Some(OsStr::new("nul"))));
    }

    #[test]
    fn rejects_unsafe_ablation_sources() {
        use super::validate_ablation_source as v;
        assert!(v("HuggingFaceTB/SmolLM2-135M-Instruct").is_ok());
        assert!(v("--help").is_err());
        assert!(v("-x/y").is_err());
        assert!(v("org/model.gguf").is_err());
        assert!(v("org/MODEL.GGUF").is_err());
        assert!(v("nothing-here").is_err());
        assert!(v("org/a\nb").is_err());
        assert!(v("  ").is_err());
    }

    #[test]
    fn win_quote_round_trips_msvc_rules() {
        use super::win_quote;
        assert_eq!(win_quote("plain"), "plain");
        assert_eq!(win_quote(r"C:\a b"), r#""C:\a b""#);
        assert_eq!(win_quote(r"C:\a b\"), r#""C:\a b\\""#);
        assert_eq!(win_quote(r#"say "hi""#), r#""say \"hi\"""#);
        assert_eq!(win_quote(r#"a\"b"#), r#""a\\\"b""#);
        assert_eq!(win_quote(""), r#""""#);
    }

    #[test]
    fn heretic_runs_isolated() {
        let args = super::heretic_args("org/m", "out", 1);
        assert_eq!(&args[..3], ["-I", "-c", super::HERETIC_LAUNCH]);
    }

    #[test]
    fn only_one_ablation_at_a_time() {
        let first = super::AblationGuard::acquire().expect("first acquire");
        assert!(super::AblationGuard::acquire().is_none());
        drop(first);
        assert!(super::AblationGuard::acquire().is_some());
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn launches_python_from_bracketed_path() {
        let real = [
            std::env::var("ANYMODEL_TEST_PYTHON").unwrap_or_default(),
            r"D:\anymodel-data\python\python.exe".into(),
        ]
        .into_iter()
        .map(std::path::PathBuf::from)
        .find(|p| p.is_file())
        .expect("no python for test; set ANYMODEL_TEST_PYTHON");
        let base = std::env::temp_dir().join(format!("anymodel bracket test {}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let link = base.join("py [1]");
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(real.parent().unwrap())
            .output()
            .unwrap();
        assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stdout));
        let work = base.join("w [1]");
        std::fs::create_dir_all(&work).unwrap();
        let argv_out = base.join("argv.json");
        let args: Vec<String> = vec![
            "-I".into(),
            "-c".into(),
            "import sys, json, os; open(os.environ['ARGV_OUT'], 'w', encoding='utf-8').write(json.dumps([sys.executable] + sys.argv[1:]))".into(),
            "--model".into(),
            "a/b [x]".into(),
        ];
        let python = link.join("python.exe");
        let mut cmd = super::build_launch_command(&python, &args, &base.join("cache"), &work);
        cmd.env("ARGV_OUT", &argv_out);
        let status = cmd.status().unwrap();
        let result = std::fs::read_to_string(&argv_out);
        let _ = std::fs::remove_dir(&link);
        let _ = std::fs::remove_dir_all(&base);
        assert!(status.success(), "exit {status:?}");
        let got: Vec<String> = serde_json::from_str(&result.unwrap()).unwrap();
        assert_eq!(got, vec![python.to_string_lossy().to_string(), "--model".into(), "a/b [x]".into()]);
    }

    /// Runs the real PowerShell -> Start-Process -> python chain with the same
    /// argument shape as heretic (but a launch line that dumps argv) and checks
    /// the arguments arrive verbatim through wildcard/quote-hostile paths.
    #[cfg(target_os = "windows")]
    #[test]
    fn arguments_reach_heretic_verbatim() {
        let python = [
            std::env::var("ANYMODEL_TEST_PYTHON").unwrap_or_default(),
            r"D:\anymodel-data\python\python.exe".into(),
            r"D:\anymodel-data\python-env\Scripts\python.exe".into(),
        ]
        .into_iter()
        .map(std::path::PathBuf::from)
        .find(|p| p.is_file())
        .expect("no python for test; set ANYMODEL_TEST_PYTHON");

        let base = std::env::temp_dir().join(format!("anymodel argv test {}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let argv_out = base.join("argv.json");
        let marker = base.join("injected.txt");
        let work = base.join("work \u{2019} [1] dir");
        std::fs::create_dir_all(&work).unwrap();
        // A sibling the [1] pattern would match if it were treated as a wildcard.
        std::fs::create_dir_all(base.join("work \u{2019} 1 dir")).unwrap();
        // sitecustomize runs at startup whenever PYTHONPATH is honoured.
        let decoy = base.join("decoy");
        let decoy_hit = base.join("decoy-loaded.txt");
        std::fs::create_dir_all(&decoy).unwrap();
        std::fs::write(
            decoy.join("sitecustomize.py"),
            format!("open(r'{}', 'w').write('x')\n", decoy_hit.display()),
        )
        .unwrap();

        let injection = format!(
            "org/model\u{2019};New-Item -ItemType File -Path '{}';#",
            marker.display()
        );
        let out_dir = base.join("it's an \u{2018}out\u{2019} \"dir\"\\").to_string_lossy().to_string();

        let mut args = super::heretic_args(&injection, &out_dir, 3);
        args[2] = "import sys, json, os; open(os.environ['ARGV_OUT'], 'w', encoding='utf-8').write(json.dumps([os.getcwd()] + sys.argv[1:]))".into();

        // Inherited from the parent like a user-level PYTHONPATH would be.
        std::env::set_var("PYTHONPATH", &decoy);
        let mut cmd = super::build_launch_command(&python, &args, &base.join("cache"), &work);
        cmd.env("ARGV_OUT", &argv_out);
        let status = cmd.status().unwrap();
        std::env::remove_var("PYTHONPATH");

        assert!(!marker.exists(), "PowerShell injection executed");
        assert!(status.success(), "exit {status:?}");
        assert!(!decoy_hit.exists(), "PYTHONPATH leaked into the heretic process");
        let got: Vec<String> = serde_json::from_str(&std::fs::read_to_string(&argv_out).unwrap()).unwrap();
        let mut want = vec![work.to_string_lossy().to_string()];
        want.extend(args.into_iter().skip(3));
        assert_eq!(got, want);
        let _ = std::fs::remove_dir_all(&base);
    }
}

#[tauri::command]
async fn ablate_model(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    model_path: String,
    rank: Option<u32>,
) -> Result<serde_json::Value, String> {
    let _busy = AblationGuard::acquire().ok_or("已有去審查正在執行，請等它完成")?;
    let python = python_env::python_exe();
    if !python.exists() {
        return Err("Python 環境尚未建立，請先在設定頁建立".into());
    }

    validate_ablation_source(&model_path)?;
    // The output always goes into the models folder the list scans; the
    // frontend only names the source.
    let models_dir = state.models_dir.lock().map_err(|e| format!("Lock error: {e}"))?.clone();
    let output_path = ablation_output_dir(&models_dir, &model_path)?.to_string_lossy().to_string();

    let _ = app.emit("ablation-progress", serde_json::json!({
        "status": "checking",
        "message": "檢查 heretic-llm 是否已安裝..."
    }));

    if !python_env::site_packages().join("heretic").join("main.py").exists() {
        let _ = app.emit("ablation-progress", serde_json::json!({
            "status": "installing",
            "message": "正在安裝 heretic-llm..."
        }));
        python_env::install_package("heretic-llm").await?;
    }

    let _ = app.emit("ablation-progress", serde_json::json!({
        "status": "ablating",
        "message": "正在執行模型去審查（Ablation），這可能需要數分鐘..."
    }));

    let n_trials = rank.unwrap_or(1).max(1);
    let save_dir = std::path::PathBuf::from(&output_path);
    std::fs::create_dir_all(&save_dir).map_err(|e| format!("無法建立輸出資料夾 {}：{e}", save_dir.display()))?;

    let cache_dir = config::cache_dir();
    let work_dir = cache_dir.join("heretic");
    std::fs::create_dir_all(&work_dir).map_err(|e| format!("無法建立 heretic 工作目錄: {e}"))?;
    let mut cmd = build_heretic_command(
        &python,
        &model_path,
        &output_path,
        n_trials,
        &cache_dir,
        &work_dir,
    );
    let status = tokio::task::spawn_blocking(move || cmd.status())
        .await
        .map_err(|e| format!("spawn error: {e}"))?
        .map_err(|e| format!("heretic 執行失敗: {e}"))?;

    if !status.success() {
        return Err("Ablation 失敗，請查看 heretic 主控台視窗的錯誤訊息".into());
    }

    if !ablation_weights_present(Path::new(&output_path)) {
        return Err("Ablation 完成但未產生模型檔案".into());
    }

    // The ablation itself succeeded; a conversion failure is reported but
    // leaves the safetensors in place.
    let (gguf_path, convert_error) = match convert_ablated_to_gguf(&app, &output_path).await {
        Ok(p) => (Some(p.to_string_lossy().to_string()), None),
        Err(e) => (None, Some(e)),
    };

    let _ = app.emit("ablation-progress", serde_json::json!({
        "status": "done",
        "message": "模型去審查完成"
    }));

    Ok(serde_json::json!({
        "output_dir": output_path,
        "gguf_path": gguf_path,
        "convert_error": convert_error,
    }))
}

/// Where heretic writes the ablated model for `source` (an HF id like
/// "org/name" or a local HF-format folder).
fn ablation_output_dir(models_dir: &Path, source: &str) -> Result<PathBuf, String> {
    let source = source.trim();
    let is_local = source.contains('\\')
        || source.as_bytes().get(1) == Some(&b':') && source.as_bytes()[0].is_ascii_alphabetic();
    // A local folder contributes only its own name; an HF id keeps "org--name".
    let name = if is_local {
        let last = source.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or("");
        if last.contains(':') {
            return Err("模型路徑無效：請選擇模型資料夾，而不是磁碟根目錄".into());
        }
        last.to_string()
    } else {
        source.replace('/', "--")
    };
    let name: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') { c } else { '_' })
        .collect();
    if !name.chars().any(|c| c.is_ascii_alphanumeric()) {
        return Err("模型 ID 格式不正確".into());
    }
    Ok(models_dir.join(format!("{name}-ablated")))
}

/// heretic's output counts as complete when its weights are there: either one
/// model.safetensors, or (heretic shards at 5 GB) an index whose every shard
/// exists next to it.
fn ablation_weights_present(dir: &Path) -> bool {
    if dir.join("model.safetensors").is_file() {
        return true;
    }
    let Ok(text) = std::fs::read_to_string(dir.join("model.safetensors.index.json")) else {
        return false;
    };
    let Ok(index) = serde_json::from_str::<serde_json::Value>(&text) else {
        return false;
    };
    let Some(map) = index.get("weight_map").and_then(|m| m.as_object()) else {
        return false;
    };
    let shards: std::collections::BTreeSet<&str> = map.values().filter_map(|v| v.as_str()).collect();
    !shards.is_empty()
        && shards.iter().all(|f| {
            // Shard names must be plain file names in this folder.
            let p = Path::new(f);
            p.file_name().map(|n| n == p.as_os_str()).unwrap_or(false) && dir.join(f).is_file()
        })
}

/// Only the quantizer installed with our engine; never one found on PATH.
fn quantize_exe_path() -> Result<PathBuf, String> {
    Ok(config::engines_dir().join("llama-quantize.exe"))
}

async fn convert_ablated_to_gguf(app: &tauri::AppHandle, output_path: &str) -> Result<PathBuf, String> {
    let src = PathBuf::from(output_path);
    let models_root = src.parent().ok_or("無效的輸出資料夾")?.to_path_buf();
    let convert_script = gguf_build::convert_script().ok_or("找不到內附的 GGUF 轉檔程式")?;
    let quantize_exe = quantize_exe_path()?;
    if !quantize_exe.is_file() {
        return Err("找不到 llama-quantize，請先在設定頁安裝推理引擎".into());
    }

    let _ = app.emit("ablation-progress", serde_json::json!({
        "status": "converting",
        "message": "正在準備 GGUF 轉檔套件..."
    }));
    python_env::ensure_converter_deps().await?;

    let _ = app.emit("ablation-progress", serde_json::json!({
        "status": "converting",
        "message": format!("正在轉成 GGUF 並量化為 {}...", gguf_build::QUANT)
    }));
    let steps = gguf_build::LlamaCppSteps { python: python_env::python_exe(), convert_script, quantize_exe };
    tokio::task::spawn_blocking(move || gguf_build::build_gguf(&src, &models_root, &steps))
        .await
        .map_err(|e| format!("轉檔中斷：{e}"))?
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
    {
        // Staging folders left by a conversion that was cut off.
        let dir = models_dir.clone();
        std::thread::spawn(move || gguf_build::cleanup_stale_builds(&dir));
    }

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
            generate_lan_token,
            get_local_ip,
            get_data_paths,
            set_data_root,
            ablate_model,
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
