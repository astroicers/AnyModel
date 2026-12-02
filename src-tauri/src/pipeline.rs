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
    let candidates = scripts_dir_candidates(&exe_dir);
    candidates.iter().find(|c| c.exists()).cloned().unwrap_or_else(|| candidates[0].clone())
}

/// Next to the exe only (Tauri copies resources there in dev builds too);
/// never a parent folder, which on a portable install can be a drive root.
fn scripts_dir_candidates(exe_dir: &std::path::Path) -> Vec<PathBuf> {
    #[allow(unused_mut)]
    let mut dirs = vec![exe_dir.join("scripts")];
    #[cfg(debug_assertions)]
    dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scripts"));
    dirs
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
    model: &str,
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
    if !model.is_empty() {
        args.push("--model");
        args.push(model);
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
    let child = python_env::run_python_script(script, args).await?;
    collect_progress(child, on_progress).await
}

const STDERR_TAIL: usize = 4096;

/// Reads JSON progress lines from stdout. stderr is drained concurrently (tqdm
/// bars would otherwise fill the pipe and block the child) and its tail is
/// attached to failures.
async fn collect_progress(
    mut child: tokio::process::Child,
    on_progress: impl Fn(PipelineProgress),
) -> Result<PipelineProgress, String> {
    let stderr_task = child.stderr.take().map(|stderr| {
        tokio::spawn(async move {
            use tokio::io::AsyncReadExt;
            let mut stderr = stderr;
            let mut tail: Vec<u8> = Vec::new();
            let mut buf = [0u8; 8192];
            while let Ok(n) = stderr.read(&mut buf).await {
                if n == 0 {
                    break;
                }
                tail.extend_from_slice(&buf[..n]);
                if tail.len() > STDERR_TAIL * 2 {
                    tail.drain(..tail.len() - STDERR_TAIL);
                }
            }
            let start = tail.len().saturating_sub(STDERR_TAIL);
            String::from_utf8_lossy(&tail[start..]).trim().to_string()
        })
    });
    let stderr_tail = async move {
        match stderr_task {
            Some(t) => t.await.unwrap_or_default(),
            None => String::new(),
        }
    };

    let stdout = child.stdout.take()
        .ok_or("Failed to capture stdout")?;
    let mut reader = BufReader::new(stdout);
    let mut raw = Vec::new();
    let mut last_progress = PipelineProgress {
        status: None,
        progress: Some(0),
        message: None,
        error: None,
        extra: serde_json::Value::Null,
    };

    // Keep reading to EOF even if a line is not valid UTF-8, so the child can
    // never block on a full stdout pipe.
    loop {
        raw.clear();
        match reader.read_until(b'\n', &mut raw).await {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let line = String::from_utf8_lossy(&raw);
        if let Ok(prog) = serde_json::from_str::<PipelineProgress>(line.trim_end()) {
            if let Some(err) = prog.error {
                let _ = child.kill().await;
                return Err(err);
            }
            on_progress(prog.clone());
            last_progress = prog;
        }
    }

    let status = child.wait().await.map_err(|e| format!("Process error: {e}"))?;
    if !status.success() {
        let tail = stderr_tail.await;
        return Err(if tail.is_empty() {
            format!("Script exited with code: {:?}", status.code())
        } else {
            format!("Script exited with code: {:?}\n{tail}", status.code())
        });
    }

    Ok(last_progress)
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::*;

    /// Bundled scripts only from next to the exe (plus the source tree in
    /// dev builds); never a parent folder or the current directory.
    #[test]
    fn scripts_are_only_looked_up_next_to_the_exe() {
        let exe_dir = PathBuf::from(r"X:\AnyModel");
        let found = scripts_dir_candidates(&exe_dir);
        assert_eq!(found[0], exe_dir.join("scripts"));
        assert!(found.iter().all(|p| !p.components().any(|c| c == std::path::Component::ParentDir)), "{found:?}");
        if !cfg!(debug_assertions) {
            assert_eq!(found.len(), 1, "{found:?}");
        }
    }

    fn python() -> std::path::PathBuf {
        [
            std::env::var("ANYMODEL_TEST_PYTHON").unwrap_or_default(),
            r"D:\anymodel-data\python\python.exe".into(),
        ]
        .into_iter()
        .map(std::path::PathBuf::from)
        .find(|p| p.is_file())
        .expect("no python for test; set ANYMODEL_TEST_PYTHON")
    }

    fn spawn(code: &str) -> tokio::process::Child {
        tokio::process::Command::new(python())
            .args(python_env::SCRIPT_FLAGS)
            .args(["-c", code])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap()
    }

    fn rt() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap()
    }

    #[test]
    fn heavy_stderr_does_not_block_progress() {
        let code = "import sys\nfor i in range(40000): sys.stderr.write('progress bar line %d\\n' % i)\nprint('{\"progress\": 100}')";
        let res = rt().block_on(async {
            tokio::time::timeout(std::time::Duration::from_secs(30), collect_progress(spawn(code), |_| {})).await
        });
        let prog = res.expect("pipeline hung on stderr").expect("pipeline failed");
        assert_eq!(prog.progress, Some(100));
    }

    #[test]
    fn non_ascii_progress_survives_windows_code_page() {
        let code = "import json\nprint(json.dumps({'progress': 100, 'message': '中文訊息 é'}, ensure_ascii=False))";
        let prog = rt()
            .block_on(async {
                tokio::time::timeout(std::time::Duration::from_secs(30), collect_progress(spawn(code), |_| {})).await
            })
            .expect("pipeline hung")
            .expect("pipeline failed");
        assert_eq!(prog.progress, Some(100));
        assert_eq!(prog.message.as_deref(), Some("中文訊息 é"));
    }

    #[test]
    fn invalid_utf8_line_does_not_stop_reading() {
        let code = "import sys\nsys.stdout.buffer.write(b'\\xa5\\xbf garbage\\n')\nsys.stdout.buffer.write(b'{\"progress\": 100}\\n')";
        let prog = rt()
            .block_on(async {
                tokio::time::timeout(std::time::Duration::from_secs(30), collect_progress(spawn(code), |_| {})).await
            })
            .expect("pipeline hung")
            .expect("pipeline failed");
        assert_eq!(prog.progress, Some(100));
    }

    #[test]
    fn failure_reports_stderr_tail() {
        let code = "import sys\nsys.stderr.write('x' * 100000)\nraise RuntimeError('model load exploded')";
        let err = rt()
            .block_on(async {
                tokio::time::timeout(std::time::Duration::from_secs(30), collect_progress(spawn(code), |_| {})).await
            })
            .expect("pipeline hung on stderr")
            .unwrap_err();
        assert!(err.contains("model load exploded"), "{err}");
        assert!(err.len() < 6000, "tail not bounded: {}", err.len());
    }
}
