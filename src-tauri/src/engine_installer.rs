use serde::Serialize;
use std::path::PathBuf;
use tokio::io::AsyncWriteExt;

use crate::config;

const LLAMA_CPP_RELEASE: &str = "b12777";

#[derive(Serialize, Clone, Debug)]
pub struct EngineInfo {
    pub installed: bool,
    pub path: String,
    pub version: String,
    pub variant: String,
    /// CUDA engine installed but its runtime DLLs are missing, so it would run on the CPU.
    pub cuda_runtime_missing: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct InstallProgress {
    pub status: String,
    pub progress: u32,
    pub message: String,
}

/// One release file we download.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Asset {
    pub name: &'static str,
    pub sha256: &'static str,
    pub size: u64,
    /// The engine itself (as opposed to the CUDA runtime that goes next to it).
    pub is_engine: bool,
}

/// DLLs ggml-cuda.dll needs; shipped separately as the "cudart" archive.
pub const CUDA_RUNTIME_DLLS: [&str; 3] = ["cudart64_12.dll", "cublas64_12.dll", "cublasLt64_12.dll"];

// From the GitHub release b12777 (asset digests, 2026-11-27; .asp-fact-check.md).
const ENGINE_CUDA: Asset = Asset {
    name: "llama-b12777-bin-win-cuda-12.4-x64.zip",
    sha256: "eaff1d6f64f978c5adf07ed5c0a9a14dbab75639122f8c93eeb7327cee38fe99",
    size: 358_021_412,
    is_engine: true,
};
const CUDA_RUNTIME: Asset = Asset {
    name: "cudart-llama-bin-win-cuda-12.4-x64.zip",
    sha256: "8c79a9b226de4b3cacfd1f83d24f962d0773be79f1e7b75c6af4ded7e32ae1d6",
    size: 391_443_627,
    is_engine: false,
};
const ENGINE_CPU: Asset = Asset {
    name: "llama-b12777-bin-win-cpu-x64.zip",
    sha256: "e00a9d36b67edec629ed2649e6cf34f3ebcc46aeafc65377e2b85ddb60a8e75d",
    size: 25_287_909,
    is_engine: true,
};

fn engine_assets(variant: &str) -> Vec<Asset> {
    match variant {
        "cuda" => vec![ENGINE_CUDA, CUDA_RUNTIME],
        _ => vec![ENGINE_CPU],
    }
}

fn asset_url(asset: &Asset) -> String {
    format!("https://github.com/ggml-org/llama.cpp/releases/download/{LLAMA_CPP_RELEASE}/{}", asset.name)
}

/// CUDA runtime DLLs missing next to a CUDA engine (empty for a CPU engine).
pub fn missing_cuda_runtime(dir: &std::path::Path) -> Vec<&'static str> {
    if !dir.join("ggml-cuda.dll").is_file() {
        return Vec::new();
    }
    CUDA_RUNTIME_DLLS.into_iter().filter(|n| !dir.join(n).is_file()).collect()
}

/// Checks size and sha256 of a downloaded file; deletes it if they don't match.
async fn verify_download(path: &std::path::Path, asset: &Asset) -> Result<(), String> {
    let result = match std::fs::metadata(path) {
        Ok(m) if m.len() == asset.size => {
            crate::python_env::verify_sha256_of(path, asset.sha256, &format!("{} ", asset.name)).await
        }
        Ok(m) => Err(format!("{} 大小不符（{} bytes，應為 {}），已拒絕安裝", asset.name, m.len(), asset.size)),
        Err(e) => Err(format!("找不到下載的 {}：{e}", asset.name)),
    };
    if result.is_err() {
        let _ = std::fs::remove_file(path);
    }
    result
}

fn engine_dir() -> PathBuf {
    config::engines_dir()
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
            cuda_runtime_missing: !missing_cuda_runtime(&engine_dir()).is_empty(),
        }
    } else if which_in_path("llama-server").is_some() {
        let path = which_in_path("llama-server").unwrap();
        EngineInfo {
            installed: true,
            path,
            version: "system".into(),
            variant: "system PATH".into(),
            cuda_runtime_missing: false,
        }
    } else {
        EngineInfo {
            installed: false,
            path: String::new(),
            version: String::new(),
            variant: detect_best_variant(),
            cuda_runtime_missing: false,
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
        let mut cmd = std::process::Command::new("where");
        cmd.arg(name);
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let out = cmd.output().ok()?;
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

pub fn get_engine_path() -> Result<PathBuf, String> {
    let local = llama_server_path();
    if local.exists() {
        return Ok(local);
    }
    if let Some(system_path) = which_in_path("llama-server") {
        return Ok(PathBuf::from(system_path));
    }
    Err("找不到 llama-server。請在「設定」頁面下載推理引擎。".into())
}

/// Installs the engine, or only the CUDA runtime when the engine is already
/// there without it. Every archive is checked against its pinned size and
/// sha256 before it is unpacked.
pub async fn download_and_install<F>(on_progress: F) -> Result<String, String>
where
    F: Fn(InstallProgress) + Send + 'static,
{
    let engine_dir = engine_dir();
    std::fs::create_dir_all(&engine_dir).map_err(|e| format!("無法建立引擎資料夾: {e}"))?;
    let installed = llama_server_path().exists();
    let variant = if installed && engine_dir.join("ggml-cuda.dll").is_file() {
        "cuda".to_string()
    } else {
        detect_best_variant()
    };
    let todo: Vec<Asset> = engine_assets(&variant)
        .into_iter()
        .filter(|a| if a.is_engine { !installed } else { !missing_cuda_runtime(&engine_dir).is_empty() || !installed })
        .collect();

    for asset in &todo {
        let zip_path = engine_dir.join(format!(".download-{}", asset.name));
        download_file(&asset_url(asset), &zip_path, asset, &on_progress).await?;
        on_progress(InstallProgress {
            status: "verifying".into(),
            progress: 95,
            message: format!("正在驗證 {}...", asset.name),
        });
        verify_download(&zip_path, asset).await?;
        on_progress(InstallProgress {
            status: "extracting".into(),
            progress: 97,
            message: format!("正在解壓縮 {}...", asset.name),
        });
        let extracted = extract_zip(&zip_path, &engine_dir);
        let _ = std::fs::remove_file(&zip_path);
        extracted?;
        if asset.is_engine && !llama_server_path().exists() {
            if let Some(found) = find_llama_server_recursive(&engine_dir) {
                flatten_sibling_files(&found, &engine_dir);
            }
        }
    }

    let server_path = llama_server_path();
    if !server_path.exists() {
        return Err("解壓完成但找不到 llama-server.exe".into());
    }
    let missing = missing_cuda_runtime(&engine_dir);
    if !missing.is_empty() {
        return Err(format!("CUDA runtime 不完整，缺少：{}", missing.join("、")));
    }
    on_progress(InstallProgress { status: "done".into(), progress: 100, message: "安裝完成".into() });
    Ok(server_path.to_string_lossy().to_string())
}

async fn download_file<F>(url: &str, dest: &std::path::Path, asset: &Asset, on_progress: &F) -> Result<(), String>
where
    F: Fn(InstallProgress),
{
    on_progress(InstallProgress {
        status: "downloading".into(),
        progress: 0,
        message: format!("正在下載 {}...", asset.name),
    });
    let client = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| format!("下載失敗: {e}"))?;
    let resp = client
        .get(url)
        .header("User-Agent", "AnyModel/0.1")
        .send()
        .await
        .map_err(|e| format!("下載失敗: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("下載失敗: HTTP {}", resp.status()));
    }
    let total = asset.size;
    let mut stream = resp.bytes_stream();
    let mut file = tokio::fs::File::create(dest).await.map_err(|e| format!("無法建立檔案: {e}"))?;
    let mut downloaded: u64 = 0;
    use futures_util::StreamExt;
    while let Some(chunk) = stream.next().await {
        let chunk = match chunk {
            Ok(c) => c,
            Err(e) => {
                drop(file);
                let _ = std::fs::remove_file(dest);
                return Err(format!("下載中斷: {e}"));
            }
        };
        downloaded += chunk.len() as u64;
        if downloaded > total {
            drop(file);
            let _ = std::fs::remove_file(dest);
            return Err(format!("{} 比預期大，已停止下載", asset.name));
        }
        file.write_all(&chunk).await.map_err(|e| format!("寫入失敗: {e}"))?;
        let pct = (downloaded as f64 / total as f64 * 94.0) as u32;
        on_progress(InstallProgress {
            status: "downloading".into(),
            progress: pct.min(94),
            message: format!(
                "下載 {}... {:.0} / {:.0} MB",
                asset.name,
                downloaded as f64 / 1_048_576.0,
                total as f64 / 1_048_576.0
            ),
        });
    }
    file.flush().await.map_err(|e| format!("flush 失敗: {e}"))?;
    Ok(())
}

fn extract_zip(zip_path: &PathBuf, dest: &PathBuf) -> Result<(), String> {
    let file = std::fs::File::open(zip_path).map_err(|e| format!("無法開啟 zip: {e}"))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("zip 格式錯誤: {e}"))?;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| format!("zip entry error: {e}"))?;
        // enclosed_name() rejects absolute paths and anything with "..", so
        // an entry can't land outside `dest`.
        let Some(rel) = entry.enclosed_name() else {
            return Err(format!("zip 內含不安全的路徑：{}", entry.name()));
        };

        if entry.is_dir() {
            let dir = dest.join(&rel);
            let _ = std::fs::create_dir_all(&dir);
        } else {
            let out_path = dest.join(&rel);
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

fn flatten_sibling_files(found_exe: &PathBuf, dest: &PathBuf) {
    let src_dir = match found_exe.parent() {
        Some(d) if d != dest => d,
        _ => return,
    };
    if let Ok(entries) = std::fs::read_dir(src_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                if let Some(name) = path.file_name() {
                    let target = dest.join(name);
                    let _ = std::fs::rename(&path, &target);
                }
            }
        }
    }
    let _ = std::fs::remove_dir_all(src_dir);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("anymodel-engine-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Without the runtime DLLs ggml-cuda.dll can't load and llama.cpp
    /// silently falls back to the CPU.
    #[test]
    fn cuda_install_includes_the_runtime() {
        let names: Vec<&str> = engine_assets("cuda").iter().map(|a| a.name).collect();
        assert_eq!(names, ["llama-b12777-bin-win-cuda-12.4-x64.zip", "cudart-llama-bin-win-cuda-12.4-x64.zip"]);
        let a = engine_assets("cuda");
        assert_eq!(a[0].sha256, "eaff1d6f64f978c5adf07ed5c0a9a14dbab75639122f8c93eeb7327cee38fe99");
        assert_eq!(a[0].size, 358_021_412);
        assert!(a[0].is_engine);
        assert_eq!(a[1].sha256, "8c79a9b226de4b3cacfd1f83d24f962d0773be79f1e7b75c6af4ded7e32ae1d6");
        assert_eq!(a[1].size, 391_443_627);
        assert!(!a[1].is_engine);
    }

    /// b12777 has no "avx2" build; the CPU build is "cpu".
    #[test]
    fn cpu_install_uses_the_published_cpu_build() {
        let a = engine_assets("cpu");
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].name, "llama-b12777-bin-win-cpu-x64.zip");
        assert_eq!(a[0].sha256, "e00a9d36b67edec629ed2649e6cf34f3ebcc46aeafc65377e2b85ddb60a8e75d");
        assert_eq!(a[0].size, 25_287_909);
    }

    #[test]
    fn every_download_is_pinned() {
        for variant in ["cuda", "cpu"] {
            for a in engine_assets(variant) {
                assert_eq!(a.sha256.len(), 64, "{}", a.name);
                assert!(a.sha256.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()), "{}", a.name);
                assert!(a.size > 0, "{}", a.name);
                assert!(asset_url(&a).starts_with("https://github.com/ggml-org/llama.cpp/releases/download/b12777/"));
            }
        }
    }

    #[test]
    fn missing_runtime_is_detected() {
        let d = scratch("runtime");
        assert!(missing_cuda_runtime(&d).is_empty(), "no CUDA engine, nothing missing");
        std::fs::write(d.join("ggml-cuda.dll"), b"x").unwrap();
        assert_eq!(missing_cuda_runtime(&d), CUDA_RUNTIME_DLLS.to_vec());
        std::fs::write(d.join("cudart64_12.dll"), b"x").unwrap();
        assert_eq!(missing_cuda_runtime(&d), ["cublas64_12.dll", "cublasLt64_12.dll"]);
        for n in CUDA_RUNTIME_DLLS {
            std::fs::write(d.join(n), b"x").unwrap();
        }
        assert!(missing_cuda_runtime(&d).is_empty());
        let _ = std::fs::remove_dir_all(d);
    }

    #[cfg(target_os = "windows")]
    #[tokio::test]
    async fn downloads_are_checked_before_use() {
        let d = scratch("verify");
        let file = d.join("x.zip");
        // sha256("hello")
        let good = Asset { name: "x.zip", sha256: "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824", size: 5, is_engine: true };
        std::fs::write(&file, b"hello").unwrap();
        verify_download(&file, &good).await.unwrap();
        assert!(file.exists());

        let wrong_hash = Asset { sha256: "0000000000000000000000000000000000000000000000000000000000000000", ..good };
        assert!(verify_download(&file, &wrong_hash).await.is_err());
        assert!(!file.exists(), "a file that failed verification must be deleted");

        std::fs::write(&file, b"hello!").unwrap();
        assert!(verify_download(&file, &good).await.is_err(), "size mismatch accepted");
        assert!(!file.exists());
        let _ = std::fs::remove_dir_all(d);
    }

    /// Entry names like "../x" must not write outside the engine folder.
    #[test]
    fn zip_entries_cannot_escape_the_engine_folder() {
        use std::io::Write;
        let d = scratch("zipslip");
        let zip_path = d.join("evil.zip");
        {
            let mut w = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
            let opts = zip::write::SimpleFileOptions::default();
            w.start_file("ok.dll", opts).unwrap();
            w.write_all(b"ok").unwrap();
            w.start_file("../escaped.txt", opts).unwrap();
            w.write_all(b"bad").unwrap();
            w.start_file("sub/../../escaped2.txt", opts).unwrap();
            w.write_all(b"bad").unwrap();
            w.finish().unwrap();
        }
        let dest = d.join("engines");
        std::fs::create_dir_all(&dest).unwrap();
        let _ = extract_zip(&zip_path, &dest);
        assert!(!d.join("escaped.txt").exists(), "wrote outside the engine folder");
        assert!(!d.join("escaped2.txt").exists(), "wrote outside the engine folder");
        let _ = std::fs::remove_dir_all(d);
    }
}
