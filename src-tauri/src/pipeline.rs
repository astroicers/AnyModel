use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tokio::io::{AsyncBufReadExt, BufReader};

use crate::python_env;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PipelineProgress {
    pub status: Option<String>,
    pub progress: Option<u32>,
    pub message: Option<String>,
    pub error: Option<String>,
    #[serde(flatten)]
    pub extra: serde_json::Value,
}

fn scripts_dir() -> PathBuf {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));

    for candidate in &[
        exe_dir.join("scripts"),
        exe_dir.join("../scripts"),
        exe_dir.join("../../scripts"),
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scripts"),
    ] {
        if candidate.exists() {
            return candidate.clone();
        }
    }
    PathBuf::from("scripts")
}

pub async fn run_demucs(
    input_file: &str,
    output_dir: &str,
    stems: &[String],
    on_progress: impl Fn(PipelineProgress),
) -> Result<PipelineProgress, String> {
    let script = scripts_dir().join("demucs_separate.py");
    let mut args: Vec<&str> = vec![input_file, output_dir];
    let stem_refs: Vec<&str> = stems.iter().map(|s| s.as_str()).collect();
    args.extend(stem_refs.iter());

    run_script(script.to_str().unwrap_or(""), &args, on_progress).await
}

pub async fn run_transcribe(
    audio_file: &str,
    model_size: &str,
    on_progress: impl Fn(PipelineProgress),
) -> Result<PipelineProgress, String> {
    let script = scripts_dir().join("transcribe.py");
    let args = vec![audio_file, model_size];

    run_script(script.to_str().unwrap_or(""), &args, on_progress).await
}

pub async fn run_wan_generate(
    prompt: &str,
    output_path: &str,
    steps: u32,
    width: u32,
    height: u32,
    num_frames: u32,
    negative_prompt: &str,
    on_progress: impl Fn(PipelineProgress),
) -> Result<PipelineProgress, String> {
    let script = scripts_dir().join("wan_generate.py");
    let steps_s = steps.to_string();
    let width_s = width.to_string();
    let height_s = height.to_string();
    let frames_s = num_frames.to_string();
    let mut args = vec![
        prompt, output_path,
        "--steps", &steps_s,
        "--width", &width_s,
        "--height", &height_s,
        "--frames", &frames_s,
    ];
    if !negative_prompt.is_empty() {
        args.push("--negative");
        args.push(negative_prompt);
    }

    run_script(script.to_str().unwrap_or(""), &args, on_progress).await
}

pub async fn run_image_generate(
    prompt: &str,
    output_path: &str,
    width: u32,
    height: u32,
    steps: u32,
    seed: i64,
    negative_prompt: &str,
    model: &str,
    count: u32,
    on_progress: impl Fn(PipelineProgress),
) -> Result<PipelineProgress, String> {
    let script = scripts_dir().join("image_generate.py");
    let width_s = width.to_string();
    let height_s = height.to_string();
    let steps_s = steps.to_string();
    let seed_s = seed.to_string();
    let count_s = count.to_string();
    let mut args = vec![
        prompt, output_path,
        "--width", &width_s,
        "--height", &height_s,
        "--steps", &steps_s,
        "--seed", &seed_s,
        "--model", model,
        "--count", &count_s,
    ];
    if !negative_prompt.is_empty() {
        args.push("--negative");
        args.push(negative_prompt);
    }

    run_script(script.to_str().unwrap_or(""), &args, on_progress).await
}

async fn run_script(
    script: &str,
    args: &[&str],
    on_progress: impl Fn(PipelineProgress),
) -> Result<PipelineProgress, String> {
    let mut child = python_env::run_python_script(script, args).await?;

    let stdout = child.stdout.take()
        .ok_or("Failed to capture stdout")?;
    let mut reader = BufReader::new(stdout).lines();
    let mut last_progress = PipelineProgress {
        status: None,
        progress: Some(0),
        message: None,
        error: None,
        extra: serde_json::Value::Null,
    };

    while let Ok(Some(line)) = reader.next_line().await {
        if let Ok(prog) = serde_json::from_str::<PipelineProgress>(&line) {
            if prog.error.is_some() {
                return Err(prog.error.unwrap());
            }
            on_progress(prog.clone());
            last_progress = prog;
        }
    }

    let status = child.wait().await.map_err(|e| format!("Process error: {e}"))?;
    if !status.success() {
        return Err(format!("Script exited with code: {:?}", status.code()));
    }

    Ok(last_progress)
}
