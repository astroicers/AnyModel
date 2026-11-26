mod sidecar;

use serde::Serialize;

#[derive(Serialize)]
pub struct GpuInfo {
    pub name: String,
    pub vendor: String,
    pub vram_mb: u64,
}

#[tauri::command]
fn detect_gpu() -> Result<Vec<GpuInfo>, String> {
    // TODO: Use DXGI to enumerate GPUs on Windows
    Ok(vec![GpuInfo {
        name: "Detection not implemented".into(),
        vendor: "Unknown".into(),
        vram_mb: 0,
    }])
}

#[tauri::command]
fn get_app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .invoke_handler(tauri::generate_handler![detect_gpu, get_app_version])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
