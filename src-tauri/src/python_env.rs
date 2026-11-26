use serde::Serialize;
use std::path::PathBuf;
use tokio::process::Command;

#[derive(Serialize, Clone)]
pub struct PythonEnvStatus {
    pub python_found: bool,
    pub python_path: String,
    pub python_version: String,
    pub venv_exists: bool,
    pub venv_path: String,
    pub installed_packages: Vec<String>,
}

fn venv_dir() -> PathBuf {
    dirs_next::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("locmodel-oss")
        .join("python-env")
}

fn venv_python() -> PathBuf {
    venv_dir().join("Scripts").join("python.exe")
}

fn venv_pip() -> PathBuf {
    venv_dir().join("Scripts").join("pip.exe")
}

pub async fn detect_python() -> (bool, String, String) {
    for cmd in &["python", "python3", "py"] {
        if let Ok(out) = Command::new(cmd)
            .args(["--version"])
            .output()
            .await
        {
            if out.status.success() {
                let ver = String::from_utf8_lossy(&out.stdout).trim().to_string();
                return (true, cmd.to_string(), ver);
            }
        }
    }
    (false, String::new(), String::new())
}

pub async fn check_env() -> PythonEnvStatus {
    let (python_found, python_path, python_version) = detect_python().await;
    let venv = venv_dir();
    let venv_exists = venv_python().exists();
    let mut installed = Vec::new();

    if venv_exists {
        if let Ok(out) = Command::new(venv_pip().to_str().unwrap_or("pip"))
            .args(["list", "--format=columns"])
            .output()
            .await
        {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                for line in text.lines().skip(2) {
                    if let Some(name) = line.split_whitespace().next() {
                        installed.push(name.to_string());
                    }
                }
            }
        }
    }

    PythonEnvStatus {
        python_found,
        python_path,
        python_version,
        venv_exists,
        venv_path: venv.to_string_lossy().to_string(),
        installed_packages: installed,
    }
}

pub async fn create_venv() -> Result<String, String> {
    let (found, py, _) = detect_python().await;
    if !found {
        return Err("Python not found. Install Python 3.10+ from python.org".into());
    }

    let venv = venv_dir();
    let _ = std::fs::create_dir_all(&venv);

    let out = Command::new(&py)
        .args(["-m", "venv", venv.to_str().unwrap_or(".")])
        .output()
        .await
        .map_err(|e| format!("Failed to create venv: {e}"))?;

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("venv creation failed: {err}"));
    }

    Ok(venv.to_string_lossy().to_string())
}

const ALLOWED_PACKAGES: &[&str] = &[
    "demucs", "openai-whisper", "torch", "torchaudio", "torchvision",
    "diffusers", "transformers", "accelerate", "safetensors", "sentencepiece",
    "numpy", "scipy", "soundfile", "ffmpeg-python",
];

pub async fn install_package(package: &str) -> Result<String, String> {
    let base = package.split(&['=', '>', '<', '!', '[', ';'][..]).next().unwrap_or(package).trim();
    if !ALLOWED_PACKAGES.iter().any(|&p| p.eq_ignore_ascii_case(base)) {
        return Err(format!(
            "Package '{package}' is not in the allowlist. Allowed: {}",
            ALLOWED_PACKAGES.join(", ")
        ));
    }

    let pip = venv_pip();
    if !pip.exists() {
        return Err("Virtual environment not found. Create it first.".into());
    }

    let out = Command::new(pip.to_str().unwrap_or("pip"))
        .args(["install", "--no-input", package])
        .output()
        .await
        .map_err(|e| format!("pip install failed: {e}"))?;

    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();

    if !out.status.success() {
        return Err(format!("Install failed: {stderr}"));
    }

    Ok(stdout)
}

pub async fn run_python_script(
    script: &str,
    args: &[&str],
) -> Result<tokio::process::Child, String> {
    let py = venv_python();
    if !py.exists() {
        return Err("Python venv not found. Set up environment first.".into());
    }

    Command::new(py.to_str().unwrap_or("python"))
        .arg("-u")
        .arg(script)
        .args(args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("Failed to run script: {e}"))
}
