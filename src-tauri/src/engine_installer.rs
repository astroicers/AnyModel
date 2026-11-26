use serde::Serialize;
use std::path::PathBuf;
use tokio::io::AsyncWriteExt;

const LLAMA_CPP_RELEASE: &str = "b5270";

#[derive(Serialize, Clone, Debug)]
pub struct EngineInfo {
    pub installed: bool,
    pub path: String,
    pub version: String,
    pub variant: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct InstallProgress {
    pub status: String,
    pub progress: u32,
    pub message: String,
}

fn engine_dir() -> PathBuf {
    dirs_next::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("anymodel")
        .join("engine")
}

fn llama_server_path() -> PathBuf {
    engine_dir().join("llama-server.exe")
}

pub fn check_engine() -> EngineInfo {
    let server = llama_server_path();
    if server.exists() {
        EngineInfo {
            installed: true,
            path: server.to_string_lossy().to_string(),
            version: LLAMA_CPP_RELEASE.into(),
            variant: detect_best_variant(),
        }
    } else if which_in_path("llama-server").is_some() {
        let path = which_in_path("llama-server").unwrap();
        EngineInfo {
            installed: true,
            path,
            version: "system".into(),
            variant: "system PATH".into(),
        }
    } else {
        EngineInfo {
            installed: false,
            path: String::new(),
            version: String::new(),
            variant: detect_best_variant(),
        }
    }
}

fn detect_best_variant() -> String {
    let gpus = crate::hardware::detect_system().gpus;
    let nvidia = gpus.iter().any(|g| g.cuda_available);
    let _amd = gpus.iter().any(|g| g.vendor == "AMD");

    if nvidia {
        "cuda".into()
    } else {
        "cpu".into()
    }
}

fn which_in_path(name: &str) -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        let out = std::process::Command::new("where")
            .arg(name)
            .output()
            .ok()?;
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            text.lines().next().map(|l| l.trim().to_string())
        } else {
            None
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let out = std::process::Command::new("which")
            .arg(name)
            .output()
            .ok()?;
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            text.lines().next().map(|l| l.trim().to_string())
        } else {
            None
        }
    }
}

pub fn get_download_url() -> (String, String) {
    let variant = detect_best_variant();
    let filename = match variant.as_str() {
        "cuda" => format!("llama-{LLAMA_CPP_RELEASE}-bin-win-cuda-cu12.4-x64.zip"),
        _ => format!("llama-{LLAMA_CPP_RELEASE}-bin-win-avx2-x64.zip"),
    };
    let url = format!(
        "https://github.com/ggml-org/llama.cpp/releases/download/{LLAMA_CPP_RELEASE}/{filename}"
    );
    (url, filename)
}

pub async fn download_and_install<F>(on_progress: F) -> Result<String, String>
where
    F: Fn(InstallProgress) + Send + 'static,
{
    let (url, filename) = get_download_url();
    let engine_dir = engine_dir();
    let _ = std::fs::create_dir_all(&engine_dir);
    let zip_path = engine_dir.join(&filename);

    on_progress(InstallProgress {
        status: "downloading".into(),
        progress: 0,
        message: format!("正在下載 {filename}..."),
    });

    let client = reqwest::Client::new();
    let resp = client
        .get(&url)
        .header("User-Agent", "AnyModel/0.1")
        .send()
        .await
        .map_err(|e| format!("下載失敗: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("下載失敗: HTTP {}", resp.status()));
    }

    let total = resp.content_length().unwrap_or(0);
    let mut stream = resp.bytes_stream();
    let mut file = tokio::fs::File::create(&zip_path)
        .await
        .map_err(|e| format!("無法建立檔案: {e}"))?;

    let mut downloaded: u64 = 0;
    use futures_util::StreamExt;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| format!("下載中斷: {e}"))?;
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("寫入失敗: {e}"))?;
        downloaded += chunk.len() as u64;
        if total > 0 {
            let pct = (downloaded as f64 / total as f64 * 100.0) as u32;
            on_progress(InstallProgress {
                status: "downloading".into(),
                progress: pct.min(99),
                message: format!(
                    "下載中... {:.0} / {:.0} MB",
                    downloaded as f64 / 1_048_576.0,
                    total as f64 / 1_048_576.0
                ),
            });
        }
    }
    file.flush().await.map_err(|e| format!("flush 失敗: {e}"))?;
    drop(file);

    on_progress(InstallProgress {
        status: "extracting".into(),
        progress: 95,
        message: "正在解壓縮...".into(),
    });

    extract_zip(&zip_path, &engine_dir)?;

    let _ = std::fs::remove_file(&zip_path);

    on_progress(InstallProgress {
        status: "done".into(),
        progress: 100,
        message: "安裝完成".into(),
    });

    let server_path = llama_server_path();
    if server_path.exists() {
        Ok(server_path.to_string_lossy().to_string())
    } else {
        let found = find_llama_server_recursive(&engine_dir);
        match found {
            Some(p) => {
                let _ = std::fs::rename(&p, &server_path);
                Ok(server_path.to_string_lossy().to_string())
            }
            None => Err("解壓完成但找不到 llama-server.exe".into()),
        }
    }
}

fn extract_zip(zip_path: &PathBuf, dest: &PathBuf) -> Result<(), String> {
    let file = std::fs::File::open(zip_path).map_err(|e| format!("無法開啟 zip: {e}"))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("zip 格式錯誤: {e}"))?;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| format!("zip entry error: {e}"))?;
        let name = entry.name().to_string();

        if name.ends_with('/') {
            let dir = dest.join(&name);
            let _ = std::fs::create_dir_all(&dir);
        } else {
            let out_path = dest.join(&name);
            if let Some(parent) = out_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let mut out_file =
                std::fs::File::create(&out_path).map_err(|e| format!("建立檔案失敗: {e}"))?;
            std::io::copy(&mut entry, &mut out_file)
                .map_err(|e| format!("解壓失敗: {e}"))?;
        }
    }
    Ok(())
}

fn find_llama_server_recursive(dir: &PathBuf) -> Option<PathBuf> {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file()
                && path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map_or(false, |n| n == "llama-server.exe" || n == "llama-server")
            {
                return Some(path);
            }
            if path.is_dir() {
                if let Some(found) = find_llama_server_recursive(&path) {
                    return Some(found);
                }
            }
        }
    }
    None
}
