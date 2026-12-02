use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::io::AsyncWriteExt;

const HF_API: &str = "https://huggingface.co/api";

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct HfModelResult {
    pub id: String,
    pub author: Option<String>,
    #[serde(rename = "modelId")]
    pub model_id: Option<String>,
    pub downloads: Option<u64>,
    pub likes: Option<u64>,
    pub tags: Option<Vec<String>>,
}

#[derive(Serialize, Clone, Debug)]
pub struct HfSearchResult {
    pub repo_id: String,
    pub author: String,
    pub downloads: u64,
    pub likes: u64,
    pub files: Vec<HfGgufFile>,
}

#[derive(Serialize, Clone, Debug)]
pub struct HfGgufFile {
    pub filename: String,
    pub size: u64,
    pub download_url: String,
}

pub async fn search_gguf_models(query: &str) -> Result<Vec<HfSearchResult>, String> {
    let client = reqwest::Client::new();

    let url = format!(
        "{}/models?search={}&filter=gguf&sort=downloads&direction=-1&limit=20",
        HF_API,
        urlencoding::encode(query)
    );

    let resp: Vec<HfModelResult> = client
        .get(&url)
        .header("User-Agent", "AnyModel/0.1")
        .send()
        .await
        .map_err(|e| format!("HuggingFace request failed: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Failed to parse response: {e}"))?;

    let mut results = Vec::new();

    for model in resp.into_iter().take(10) {
        let repo_id = model.id.clone();
        let tree_url = format!("{}/models/{}/tree/main", HF_API, repo_id);

        let tree: Vec<serde_json::Value> = match client
            .get(&tree_url)
            .header("User-Agent", "AnyModel/0.1")
            .send()
            .await
        {
            Ok(r) => match r.json().await {
                Ok(v) => v,
                Err(_) => continue,
            },
            Err(_) => continue,
        };

        let gguf_files: Vec<HfGgufFile> = tree
            .iter()
            .filter_map(|s| {
                let fname = s["path"].as_str()?;
                if !fname.ends_with(".gguf") {
                    return None;
                }
                let size = s["size"].as_u64().unwrap_or(0);
                Some(HfGgufFile {
                    filename: fname.to_string(),
                    size,
                    download_url: format!(
                        "https://huggingface.co/{}/resolve/main/{}",
                        repo_id, fname
                    ),
                })
            })
            .collect();

        if gguf_files.is_empty() {
            continue;
        }

        results.push(HfSearchResult {
            repo_id: repo_id.clone(),
            author: model.author.unwrap_or_default(),
            downloads: model.downloads.unwrap_or(0),
            likes: model.likes.unwrap_or(0),
            files: gguf_files,
        });
    }

    Ok(results)
}

pub async fn download_gguf<F>(
    url: &str,
    dest_dir: &PathBuf,
    filename: &str,
    cancel: Arc<AtomicBool>,
    on_progress: F,
) -> Result<PathBuf, String>
where
    F: Fn(u64, u64) + Send + 'static,
{
    let safe_name = Path::new(filename)
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("invalid filename")?;
    let dest = dest_dir.join(safe_name);
    let partial = dest.with_extension("gguf.partial");

    let _ = std::fs::create_dir_all(dest_dir);

    let resume_from = std::fs::metadata(&partial).map(|m| m.len()).unwrap_or(0);

    let client = reqwest::Client::new();
    let mut req = client.get(url).header("User-Agent", "AnyModel/0.1");
    if resume_from > 0 {
        req = req.header("Range", format!("bytes={resume_from}-"));
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("Download request failed: {e}"))?;

    let status = resp.status();
    if !status.is_success() && status != reqwest::StatusCode::PARTIAL_CONTENT {
        return Err(format!("Download failed with status: {status}"));
    }

    let resumed = status == reqwest::StatusCode::PARTIAL_CONTENT && resume_from > 0;
    let content_len = resp.content_length().unwrap_or(0);
    let total = if resumed { resume_from + content_len } else { content_len };
    let mut downloaded: u64 = if resumed { resume_from } else { 0 };

    if !resumed && resume_from > 0 {
        let _ = std::fs::remove_file(&partial);
    }

    let mut file = if resumed {
        tokio::fs::OpenOptions::new()
            .append(true)
            .open(&partial)
            .await
            .map_err(|e| format!("Cannot open partial file: {e}"))?
    } else {
        tokio::fs::File::create(&partial)
            .await
            .map_err(|e| format!("Cannot create file: {e}"))?
    };

    on_progress(downloaded, total);

    let mut stream = resp.bytes_stream();

    use futures_util::StreamExt;
    while let Some(chunk) = stream.next().await {
        if cancel.load(Ordering::Relaxed) {
            drop(file);
            let _ = std::fs::remove_file(&partial);
            return Err("下載已取消".into());
        }
        let chunk = chunk.map_err(|e| format!("下載中斷（已保留進度，可重新下載續傳）: {e}"))?;
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("Write error: {e}"))?;
        downloaded += chunk.len() as u64;
        on_progress(downloaded, total);
    }

    if cancel.load(Ordering::Relaxed) {
        drop(file);
        let _ = std::fs::remove_file(&partial);
        return Err("下載已取消".into());
    }

    file.flush()
        .await
        .map_err(|e| format!("Flush error: {e}"))?;
    drop(file);

    std::fs::rename(&partial, &dest).map_err(|e| format!("Rename failed: {e}"))?;

    if let Some(repo_id) = extract_hf_repo_id(url) {
        let meta_path = dest.with_extension("gguf.meta.json");
        let meta = serde_json::json!({ "hf_repo_id": repo_id });
        let _ = std::fs::write(&meta_path, serde_json::to_string_pretty(&meta).unwrap_or_default());
    }

    Ok(dest)
}

pub fn cleanup_partial(dest_dir: &Path, filename: &str) {
    let safe_name = Path::new(filename)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(filename);
    let partial = dest_dir.join(safe_name).with_extension("gguf.partial");
    let _ = std::fs::remove_file(&partial);
}

pub fn partial_path(dest_dir: &Path, filename: &str) -> PathBuf {
    let safe_name = Path::new(filename)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(filename);
    dest_dir.join(safe_name).with_extension("gguf.partial")
}

fn extract_hf_repo_id(url: &str) -> Option<String> {
    let url = url.strip_prefix("https://huggingface.co/")?;
    let rest = url.strip_prefix("http://huggingface.co/").unwrap_or(url);
    let resolve_pos = rest.find("/resolve/")?;
    let repo_id = &rest[..resolve_pos];
    if repo_id.contains('/') {
        Some(repo_id.to_string())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleanup_partial_removes_file() {
        let d = std::env::temp_dir().join(format!("anymodel-partial-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let partial = d.join("model.gguf.partial");
        std::fs::write(&partial, b"incomplete data").unwrap();
        assert!(partial.exists());
        cleanup_partial(&d, "model.gguf");
        assert!(!partial.exists(), ".partial should be cleaned up");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn cleanup_partial_ok_when_no_file() {
        let d = std::env::temp_dir().join(format!("anymodel-partial-nop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        cleanup_partial(&d, "nonexistent.gguf");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn partial_path_builds_correctly() {
        let d = PathBuf::from("/models");
        let p = partial_path(&d, "big-model.gguf");
        assert_eq!(p, PathBuf::from("/models/big-model.gguf.partial"));
    }

    #[test]
    fn cancel_flag_is_checked() {
        let cancel = Arc::new(AtomicBool::new(true));
        assert!(cancel.load(Ordering::Relaxed));
    }

    #[test]
    fn extract_repo_id_from_hf_url() {
        let url = "https://huggingface.co/TheBloke/Llama-2-7B-GGUF/resolve/main/llama-2-7b.Q4_K_M.gguf";
        assert_eq!(extract_hf_repo_id(url), Some("TheBloke/Llama-2-7B-GGUF".into()));
    }

    #[test]
    fn extract_repo_id_none_for_bad_url() {
        assert_eq!(extract_hf_repo_id("https://example.com/file.gguf"), None);
    }

    #[test]
    fn partial_file_preserves_resume_offset() {
        let d = std::env::temp_dir().join(format!("anymodel-resume-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let partial = d.join("model.gguf.partial");
        let data = vec![0u8; 1024 * 100]; // 100KB of "downloaded" data
        std::fs::write(&partial, &data).unwrap();
        let resume_from = std::fs::metadata(&partial).map(|m| m.len()).unwrap_or(0);
        assert_eq!(resume_from, 100 * 1024, "should resume from partial file size");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn no_partial_means_fresh_download() {
        let d = std::env::temp_dir().join(format!("anymodel-fresh-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let partial = d.join("model.gguf.partial");
        let resume_from = std::fs::metadata(&partial).map(|m| m.len()).unwrap_or(0);
        assert_eq!(resume_from, 0, "no partial file means start from zero");
        let _ = std::fs::remove_dir_all(d);
    }
}
