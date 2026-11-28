use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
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
    on_progress: F,
) -> Result<PathBuf, String>
where
    F: Fn(u64, u64) + Send + 'static,
{
    let client = reqwest::Client::new();
    let resp = client
        .get(url)
        .header("User-Agent", "AnyModel/0.1")
        .send()
        .await
        .map_err(|e| format!("Download request failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Download failed with status: {}", resp.status()));
    }

    let total = resp.content_length().unwrap_or(0);
    let safe_name = Path::new(filename)
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("invalid filename")?;
    let dest = dest_dir.join(safe_name);

    let _ = std::fs::create_dir_all(dest_dir);
    let mut file = tokio::fs::File::create(&dest)
        .await
        .map_err(|e| format!("Cannot create file: {e}"))?;

    let mut stream = resp.bytes_stream();
    let mut downloaded: u64 = 0;

    use futures_util::StreamExt;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| format!("Download interrupted: {e}"))?;
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("Write error: {e}"))?;
        downloaded += chunk.len() as u64;
        on_progress(downloaded, total);
    }

    file.flush()
        .await
        .map_err(|e| format!("Flush error: {e}"))?;

    if let Some(repo_id) = extract_hf_repo_id(url) {
        let meta_path = dest.with_extension("gguf.meta.json");
        let meta = serde_json::json!({ "hf_repo_id": repo_id });
        let _ = std::fs::write(&meta_path, serde_json::to_string_pretty(&meta).unwrap_or_default());
    }

    Ok(dest)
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
