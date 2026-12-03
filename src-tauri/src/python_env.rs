use serde::Serialize;
use std::path::{Path, PathBuf};
use tokio::process::Command;

/// Relocatable CPython from python-build-standalone, pinned by tag and hash.
const PBS_URL: &str = "https://github.com/astral-sh/python-build-standalone/releases/download/20260623/cpython-3.14.6%2B20260623-x86_64-pc-windows-msvc-install_only_stripped.tar.gz";
const PBS_SHA256: &str = "ec05b628ad749682d06d225780fbc02e7bbb5ce2146c9bd8e74a3659b14b693a";
const PBS_SIZE: u64 = 22_498_881;

#[derive(Serialize, Clone)]
pub struct PythonEnvStatus {
    pub python_found: bool,
    pub python_path: String,
    pub python_version: String,
    /// True once the portable runtime is set up (kept for the frontend).
    pub venv_exists: bool,
    pub venv_path: String,
    pub installed_packages: Vec<String>,
}

fn python_dir() -> PathBuf {
    crate::config::python_env_dir()
}

pub fn python_exe() -> PathBuf {
    python_dir().join("python.exe")
}

pub fn site_packages() -> PathBuf {
    python_dir().join("Lib").join("site-packages")
}

/// Variables that would let the user's environment redirect the portable
/// runtime (stdlib/site-packages location, startup code, package index).
/// Defence in depth for children that cannot use `-I` (Agent scripts, the
/// PowerShell wrapper); Python and pip invocations also pass `-I`/`--isolated`.
const PYTHON_ENV_REMOVE: &[&str] = &[
    "PYTHONHOME", "PYTHONPATH", "PYTHONSTARTUP", "PYTHONUSERBASE",
    "PYTHONEXECUTABLE", "VIRTUAL_ENV", "PIP_INDEX_URL", "PIP_EXTRA_INDEX_URL",
    "PIP_FIND_LINKS", "PIP_TRUSTED_HOST", "PIP_NO_INDEX", "PIP_REQUIRE_VIRTUALENV",
    "PIP_PYTHON", "PIP_TARGET", "PIP_PREFIX", "PIP_USER", "PIP_REQUIREMENT",
];
// pip compares PIP_CONFIG_FILE to os.devnull, which is lowercase "nul" on Windows.
const PYTHON_ENV_SET: &[(&str, &str)] = &[("PYTHONNOUSERSITE", "1"), ("PIP_CONFIG_FILE", "nul")];

const PYPI_INDEX: &str = "https://pypi.org/simple";

/// Pipeline scripts: isolated, unbuffered, and UTF-8 pipes regardless of the
/// Windows ANSI code page (cp950 on zh-TW), which -I would otherwise keep.
pub const SCRIPT_FLAGS: [&str; 4] = ["-I", "-X", "utf8", "-u"];

/// --isolated drops PIP_* variables and the user config file; the global and
/// site config files are skipped by PIP_CONFIG_FILE=nul from `isolate`, which
/// every pip call also goes through. Cache and index are therefore explicit.
pub fn pip_install_args(spec: &str, cache_dir: &Path) -> Vec<std::ffi::OsString> {
    let mut args: Vec<std::ffi::OsString> = [
        "-I", "-m", "pip", "install", "--isolated", "--no-input", "--disable-pip-version-check",
        "--index-url", PYPI_INDEX, "--cache-dir",
    ]
    .iter()
    .map(Into::into)
    .collect();
    args.push(cache_dir.as_os_str().to_owned());
    args.push(spec.into());
    args
}

fn pip_lock() -> &'static tokio::sync::Mutex<()> {
    static LOCK: std::sync::OnceLock<tokio::sync::Mutex<()>> = std::sync::OnceLock::new();
    LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

pub fn isolate_std(cmd: &mut std::process::Command) -> &mut std::process::Command {
    for k in PYTHON_ENV_REMOVE {
        cmd.env_remove(k);
    }
    for (k, v) in PYTHON_ENV_SET {
        cmd.env(k, v);
    }
    cmd
}

pub fn isolate(cmd: &mut Command) -> &mut Command {
    for k in PYTHON_ENV_REMOVE {
        cmd.env_remove(k);
    }
    for (k, v) in PYTHON_ENV_SET {
        cmd.env(k, v);
    }
    cmd
}

pub fn system32(exe: &str) -> PathBuf {
    std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
        .join("System32")
        .join(exe)
}

fn no_window(cmd: &mut Command) -> &mut Command {
    #[cfg(target_os = "windows")]
    cmd.creation_flags(0x08000000);
    cmd
}

pub async fn check_env() -> PythonEnvStatus {
    let py = python_exe();
    let exists = py.exists();
    let mut version = String::new();
    let mut installed = Vec::new();

    if exists {
        if let Ok(out) = no_window(isolate(Command::new(&py).args(["-I", "--version"]))).output().await {
            let text = String::from_utf8_lossy(&out.stdout);
            version = text.trim().trim_start_matches("Python").trim().to_string();
        }
        if let Ok(out) = no_window(isolate(Command::new(&py).args(["-I", "-m", "pip", "list", "--isolated", "--format=freeze", "--disable-pip-version-check"])))
            .output()
            .await
        {
            if out.status.success() {
                installed = parse_pip_freeze(&String::from_utf8_lossy(&out.stdout));
            }
        }
    }

    PythonEnvStatus {
        python_found: exists,
        python_path: py.to_string_lossy().to_string(),
        python_version: version,
        venv_exists: exists,
        venv_path: python_dir().to_string_lossy().to_string(),
        installed_packages: installed,
    }
}

fn parse_pip_freeze(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| l.split(['=', ' ', '@']).next())
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(|n| n.to_lowercase())
        .collect()
}

/// Serialises runtime installs: concurrent calls would share staging paths.
fn install_lock() -> &'static tokio::sync::Mutex<()> {
    static LOCK: std::sync::OnceLock<tokio::sync::Mutex<()>> = std::sync::OnceLock::new();
    LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

fn unique_suffix() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{}-{nanos}", std::process::id())
}

/// Downloads, verifies and unpacks the pinned runtime into the data root.
pub async fn create_venv() -> Result<String, String> {
    let _guard = install_lock().lock().await;
    let target = python_dir();
    if target.join("python.exe").exists() {
        return Ok(target.to_string_lossy().to_string());
    }
    let tmp = crate::config::cache_dir().join("tmp");
    std::fs::create_dir_all(&tmp).map_err(|e| format!("無法建立暫存目錄: {e}"))?;
    let archive = tmp.join(format!("python-runtime-{}.tar.gz", unique_suffix()));
    let result = async {
        download(PBS_URL, &archive).await?;
        verify_sha256(&archive, PBS_SHA256).await?;
        install_archive_locked(&archive, &target).await
    }
    .await;
    let _ = std::fs::remove_file(&archive);
    result.map(|_| target.to_string_lossy().to_string())
}

async fn download(url: &str, dest: &Path) -> Result<(), String> {
    use futures_util::StreamExt;
    use tokio::io::AsyncWriteExt;

    let client = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(30))
        .timeout(std::time::Duration::from_secs(15 * 60))
        .build()
        .map_err(|e| format!("下載 Python 失敗: {e}"))?;
    let resp = client.get(url).send().await.map_err(|e| format!("下載 Python 失敗: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("下載 Python 失敗: HTTP {}", resp.status()));
    }
    let mut file = tokio::fs::File::create(dest).await.map_err(|e| format!("無法寫入: {e}"))?;
    let mut stream = resp.bytes_stream();
    let mut written: u64 = 0;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| format!("下載中斷: {e}"))?;
        written += chunk.len() as u64;
        if written > PBS_SIZE {
            return Err("下載內容大小不符，已中止".into());
        }
        file.write_all(&chunk).await.map_err(|e| format!("無法寫入: {e}"))?;
    }
    file.flush().await.map_err(|e| format!("無法寫入: {e}"))?;
    Ok(())
}

/// certutil prints the hex digest on its own line; spaces appear on old Windows.
pub fn parse_certutil_sha256(output: &str) -> Option<String> {
    output.lines().map(|l| l.replace(' ', "").to_ascii_lowercase()).find(|l| {
        l.len() == 64 && l.chars().all(|c| c.is_ascii_hexdigit())
    })
}

pub async fn verify_sha256(file: &Path, expected: &str) -> Result<(), String> {
    verify_sha256_of(file, expected, "Python 安裝檔").await
}

/// sha256 via the system certutil; `label` names the file in errors.
pub async fn verify_sha256_of(file: &Path, expected: &str, label: &str) -> Result<(), String> {
    let out = no_window(Command::new(system32("certutil.exe")).arg("-hashfile").arg(file).arg("SHA256"))
        .output()
        .await
        .map_err(|e| format!("無法計算雜湊: {e}"))?;
    match parse_certutil_sha256(&String::from_utf8_lossy(&out.stdout)) {
        Some(actual) if actual == expected.to_ascii_lowercase() => Ok(()),
        Some(actual) => Err(format!("{label}雜湊不符（{actual}），已拒絕安裝")),
        None => Err(format!("無法計算{label}的雜湊")),
    }
}

#[cfg(test)]
pub async fn install_archive(archive: &Path, target: &Path) -> Result<(), String> {
    let _guard = install_lock().lock().await;
    install_archive_locked(archive, target).await
}

/// Extracts into a sibling staging dir and only renames into place once the
/// runtime is complete, so a failed install never leaves a half-built target.
/// Caller must hold `install_lock`.
async fn install_archive_locked(archive: &Path, target: &Path) -> Result<(), String> {
    if target.join("python.exe").is_file() {
        return Ok(());
    }
    let parent = target.parent().ok_or("無效的 Python 目錄")?;
    std::fs::create_dir_all(parent).map_err(|e| format!("無法建立目錄: {e}"))?;
    if target.exists() {
        // Left over without python.exe: move aside instead of failing forever.
        let stale = parent.join(format!("python.stale-{}", unique_suffix()));
        std::fs::rename(target, &stale).map_err(|e| format!("無法移開殘留的 Python 目錄: {e}"))?;
    }
    for entry in std::fs::read_dir(parent).map_err(|e| e.to_string())?.flatten() {
        if entry.file_name().to_string_lossy().starts_with("python.partial") {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
    let staging = parent.join(format!("python.partial-{}", unique_suffix()));
    std::fs::create_dir_all(&staging).map_err(|e| format!("無法建立暫存目錄: {e}"))?;

    let out = no_window(Command::new(system32("tar.exe")).arg("-xf").arg(archive).arg("-C").arg(&staging))
        .output()
        .await
        .map_err(|e| format!("無法解壓縮: {e}"));
    let result = match out {
        Ok(o) if o.status.success() => {
            let runtime = staging.join("python");
            if runtime.join("python.exe").is_file() {
                std::fs::rename(&runtime, target).map_err(|e| format!("無法安裝 Python: {e}"))
            } else {
                Err("安裝檔內容不完整（找不到 python.exe）".into())
            }
        }
        Ok(o) => Err(format!("解壓縮失敗: {}", String::from_utf8_lossy(&o.stderr).trim())),
        Err(e) => Err(e),
    };
    let _ = std::fs::remove_dir_all(&staging);
    result
}

const ALLOWED_PACKAGES: &[&str] = &[
    "demucs", "openai-whisper", "torch", "torchaudio", "torchvision",
    "diffusers", "transformers", "accelerate", "safetensors", "sentencepiece",
    "numpy", "scipy", "soundfile", "ffmpeg-python", "imageio",
    "heretic-llm", "protobuf",
];

// --- GGUF converter helpers (unused after gguf_build removal) ---
// TODO: remove together with gguf_build.rs when converter cleanup lands.
#[allow(dead_code)]
pub const CONVERTER_DEPS: [&str; 2] = ["sentencepiece==0.2.1", "protobuf==4.25.9"];

#[allow(dead_code)]
fn converter_deps_present() -> bool {
    converter_deps_ready(&site_packages())
}

/// sha256 of the exact wheels for the bundled Python (cp314, win_amd64), from
/// PyPI's JSON API. pip refuses anything else.
#[allow(dead_code)]
const CONVERTER_WHEEL_HASHES: [&str; 2] = [
    "881b2e44b14fc19feade3cbed314be37de639fc415375cefaa5bc81a4be137fd", // sentencepiece-0.2.1-cp314-cp314-win_amd64.whl
    "3683c05154252206f7cb2d371626514b3708199d9bcf683b503dabf3a2e38e06", // protobuf-4.25.9-cp310-abi3-win_amd64.whl
];

/// Ready only when exactly the pinned version of each package is installed
/// and every file pip recorded for it is present with its recorded size, so a
/// different version or an interrupted install triggers a reinstall.
#[allow(dead_code)]
fn converter_deps_ready(sp: &Path) -> bool {
    CONVERTER_DEPS.iter().all(|spec| {
        let Some((name, version)) = spec.split_once("==") else { return false };
        let dist = format!("{name}-{version}.dist-info");
        let only_this_version = std::fs::read_dir(sp)
            .map(|entries| {
                entries.flatten().all(|e| {
                    let n = e.file_name().to_string_lossy().to_lowercase();
                    !(n.starts_with(&format!("{name}-")) && n.ends_with(".dist-info")) || n == dist
                })
            })
            .unwrap_or(false);
        only_this_version && record_complete(sp, &sp.join(&dist).join("RECORD"))
    })
}

#[allow(dead_code)]
fn record_complete(sp: &Path, record: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(record) else { return false };
    let mut files = 0;
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        // path,hash,size — paths with commas are quoted; none in these wheels.
        let mut cols = line.rsplitn(3, ',');
        let (size, _hash, path) = (cols.next(), cols.next(), cols.next());
        let Some(path) = path else { return false };
        let Some(size) = size.and_then(|s| s.trim().parse::<u64>().ok()) else {
            continue; // RECORD itself and .pyc files carry no size
        };
        match std::fs::metadata(sp.join(path)) {
            Ok(m) if m.is_file() && m.len() == size => files += 1,
            _ => return false,
        }
    }
    files > 0
}

/// pip arguments for installing CONVERTER_DEPS from the hashed `requirements` file.
#[allow(dead_code)]
fn converter_install_args(requirements: &Path, cache_dir: &Path) -> Vec<std::ffi::OsString> {
    let mut args = pip_install_args("", cache_dir);
    args.pop();
    for flag in ["--require-hashes", "--only-binary=:all:", "--no-deps", "--force-reinstall", "-r"] {
        args.push(flag.into());
    }
    args.push(requirements.as_os_str().to_owned());
    args
}

#[allow(dead_code)]
fn converter_requirements() -> String {
    CONVERTER_DEPS
        .iter()
        .zip(CONVERTER_WHEEL_HASHES)
        .map(|(spec, hash)| format!("{spec} --hash=sha256:{hash}\n"))
        .collect()
}

/// Installs CONVERTER_DEPS if missing. Wheels only, so a missing binary for
/// this Python fails here instead of half-building from source.
#[allow(dead_code)]
pub async fn ensure_converter_deps() -> Result<(), String> {
    if converter_deps_present() {
        return Ok(());
    }
    let py = python_exe();
    if !py.exists() {
        return Err("Python 環境尚未建立，請先在設定頁建立".into());
    }
    let _guard = pip_lock().lock().await;
    if converter_deps_present() {
        return Ok(());
    }
    let cache = crate::config::cache_dir().join("pip");
    std::fs::create_dir_all(&cache).map_err(|e| format!("無法安裝轉檔套件：{e}"))?;
    let requirements = cache.join("converter-requirements.txt");
    std::fs::write(&requirements, converter_requirements()).map_err(|e| format!("無法安裝轉檔套件：{e}"))?;
    let args = converter_install_args(&requirements, &cache);
    let out = no_window(isolate(Command::new(&py).args(args)))
        .current_dir(python_dir())
        .output()
        .await
        .map_err(|e| format!("無法安裝轉檔套件：{e}"))?;
    if !out.status.success() {
        return Err(format!("無法安裝轉檔套件：{}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    if !converter_deps_present() {
        return Err("轉檔套件安裝後檢查不通過，請重試".into());
    }
    Ok(())
}

/// Accepts only `name`, `name[extras]` and `name<op>version` for allowlisted
/// names. Anything else (URLs, `@` direct references, markers, paths) is refused.
pub fn allowed_package_spec(spec: &str) -> bool {
    let is_name = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
    let name_end = spec.find(|c: char| !is_name(c)).unwrap_or(spec.len());
    let (name, mut rest) = spec.split_at(name_end);
    if !ALLOWED_PACKAGES.iter().any(|p| p.eq_ignore_ascii_case(name)) {
        return false;
    }
    if let Some(r) = rest.strip_prefix('[') {
        let Some(close) = r.find(']') else { return false };
        if !r[..close].chars().all(|c| is_name(c) || c == ',') {
            return false;
        }
        rest = &r[close + 1..];
    }
    if rest.is_empty() {
        return true;
    }
    let Some(version) = ["==", ">=", "<=", "~=", "!=", "<", ">"].iter().find_map(|op| rest.strip_prefix(op)) else {
        return false;
    };
    !version.is_empty() && version.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '*' | '+' | '!' | '-' | '_'))
}

pub async fn install_package(package: &str) -> Result<String, String> {
    if !allowed_package_spec(package) {
        return Err(format!(
            "Package '{package}' is not in the allowlist. Allowed: {}",
            ALLOWED_PACKAGES.join(", ")
        ));
    }

    let py = python_exe();
    if !py.exists() {
        return Err("Python 環境尚未建立，請先在設定頁建立".into());
    }

    let _guard = pip_lock().lock().await;
    let cache = crate::config::cache_dir().join("pip");
    let out = no_window(isolate(Command::new(&py).args(pip_install_args(package, &cache))))
        .current_dir(python_dir())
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
    let py = python_exe();
    if !py.exists() {
        return Err("Python 環境尚未建立，請先在設定頁建立".into());
    }

    no_window(isolate(&mut Command::new(&py)))
        .args(SCRIPT_FLAGS)
        .current_dir(python_dir())
        .arg(script)
        .args(args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("Failed to run script: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_certutil_output() {
        let out = "SHA256 hash of D:\\x\\python-runtime.tar.gz:\r\nec05b628ad749682d06d225780fbc02e7bbb5ce2146c9bd8e74a3659b14b693a\r\nCertUtil: -hashfile command completed successfully.\r\n";
        assert_eq!(parse_certutil_sha256(out).as_deref(), Some(PBS_SHA256));
        let spaced = "SHA256 hash of file:\r\nec 05 b6 28 ad 74 96 82 d0 6d 22 57 80 fb c0 2e 7b bb 5c e2 14 6c 9b d8 e7 4a 36 59 b1 4b 69 3a\r\n";
        assert_eq!(parse_certutil_sha256(spaced).as_deref(), Some(PBS_SHA256));
        assert_eq!(parse_certutil_sha256("CertUtil: The system cannot find the file specified."), None);
    }

    #[test]
    fn parses_pip_freeze() {
        let text = "heretic-llm==2.1.0\r\ntorch==2.11.0+cu128\r\npkg @ file:///x\r\n\r\n";
        assert_eq!(parse_pip_freeze(text), ["heretic-llm", "torch", "pkg"]);
    }

    #[test]
    fn pinned_runtime_matches_fact_check() {
        assert!(PBS_URL.contains("/20260623/cpython-3.14.6%2B20260623-x86_64-pc-windows-msvc-install_only_stripped.tar.gz"));
        assert_eq!(PBS_SHA256.len(), 64);
    }

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("anymodel-pytest-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Minimal ustar archive (uncompressed; bsdtar auto-detects the format).
    fn tar_with(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        for (name, data) in entries {
            let mut h = [0u8; 512];
            h[..name.len()].copy_from_slice(name.as_bytes());
            h[100..107].copy_from_slice(b"0000644");
            h[108..115].copy_from_slice(b"0000000");
            h[116..123].copy_from_slice(b"0000000");
            let size = format!("{:011o}", data.len());
            h[124..135].copy_from_slice(size.as_bytes());
            h[136..147].copy_from_slice(b"00000000000");
            h[156] = b'0';
            h[257..263].copy_from_slice(b"ustar\0");
            h[263..265].copy_from_slice(b"00");
            h[148..156].copy_from_slice(b"        ");
            let sum: u32 = h.iter().map(|&b| b as u32).sum();
            h[148..155].copy_from_slice(format!("{sum:06o}\0").as_bytes());
            out.extend_from_slice(&h);
            out.extend_from_slice(data);
            out.resize(out.len().div_ceil(512) * 512, 0);
        }
        out.resize(out.len() + 1024, 0);
        out
    }

    fn no_partials(dir: &Path) -> bool {
        std::fs::read_dir(dir).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().starts_with("python.partial"))
    }

    #[test]
    fn pip_runs_isolated_with_explicit_index_and_cache() {
        let cache = Path::new(r"D:\anymodel data\cache\pip");
        let args: Vec<String> = pip_install_args("torch==2.11.0", cache).iter().map(|a| a.to_string_lossy().into()).collect();
        assert_eq!(&args[..4], ["-I", "-m", "pip", "install"]);
        assert!(args.contains(&"--isolated".to_string()));
        let at = |flag: &str| args.iter().position(|a| a == flag).map(|i| args[i + 1].clone());
        assert_eq!(at("--index-url").as_deref(), Some("https://pypi.org/simple"));
        assert_eq!(at("--cache-dir").as_deref(), Some(r"D:\anymodel data\cache\pip"));
        assert_eq!(args.last().map(String::as_str), Some("torch==2.11.0"));
    }

    fn fake_site_packages(name: &str) -> PathBuf {
        let sp = std::env::temp_dir().join(format!("anymodel-sp-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&sp);
        for (pkg, init, dist, files) in [
            ("sentencepiece", "sentencepiece/__init__.py", "sentencepiece-0.2.1.dist-info", vec![("sentencepiece/__init__.py", "a"), ("sentencepiece/_sentencepiece.pyd", "bin")]),
            ("google/protobuf", "google/protobuf/__init__.py", "protobuf-4.25.9.dist-info", vec![("google/protobuf/__init__.py", "b")]),
        ] {
            let _ = pkg;
            std::fs::create_dir_all(sp.join(init).parent().unwrap()).unwrap();
            std::fs::create_dir_all(sp.join(dist)).unwrap();
            let mut record = String::new();
            for (path, body) in files {
                std::fs::write(sp.join(path), body).unwrap();
                record.push_str(&format!("{path},sha256=x,{}\n", body.len()));
            }
            record.push_str(&format!("{dist}/RECORD,,\n"));
            std::fs::write(sp.join(dist).join("RECORD"), record).unwrap();
        }
        sp
    }

    #[test]
    fn converter_deps_ready_when_pinned_versions_are_complete() {
        let sp = fake_site_packages("ok");
        assert!(converter_deps_ready(&sp));
        let _ = std::fs::remove_dir_all(sp);
    }

    #[test]
    fn converter_deps_not_ready_with_other_version() {
        let sp = fake_site_packages("ver");
        std::fs::rename(sp.join("protobuf-4.25.9.dist-info"), sp.join("protobuf-3.20.0.dist-info")).unwrap();
        assert!(!converter_deps_ready(&sp));
        let _ = std::fs::remove_dir_all(sp);
    }

    #[test]
    fn converter_deps_not_ready_after_interrupted_install() {
        let sp = fake_site_packages("partial");
        std::fs::remove_file(sp.join("sentencepiece/_sentencepiece.pyd")).unwrap();
        assert!(!converter_deps_ready(&sp));
        let sp2 = fake_site_packages("trunc");
        std::fs::write(sp2.join("sentencepiece/_sentencepiece.pyd"), "b").unwrap();
        assert!(!converter_deps_ready(&sp2));
        let _ = std::fs::remove_dir_all(sp);
        let _ = std::fs::remove_dir_all(sp2);
    }

    #[test]
    fn converter_deps_install_only_hash_pinned_wheels() {
        let req = converter_requirements();
        assert!(req.contains("sentencepiece==0.2.1 --hash=sha256:881b2e44b14fc19feade3cbed314be37de639fc415375cefaa5bc81a4be137fd"), "{req}");
        assert!(req.contains("protobuf==4.25.9 --hash=sha256:3683c05154252206f7cb2d371626514b3708199d9bcf683b503dabf3a2e38e06"), "{req}");
        let args = converter_install_args(Path::new("req.txt"), Path::new("cache"));
        for flag in ["--require-hashes", "--only-binary=:all:", "--no-deps", "--force-reinstall"] {
            assert!(args.iter().any(|a| a == flag), "{flag} missing: {args:?}");
        }
        let r = args.iter().position(|a| a == "-r").expect("-r missing");
        assert_eq!(args[r + 1], "req.txt");
        assert!(!args.iter().any(|a| a.to_string_lossy().contains("==")), "specs must come only from the hashed file: {args:?}");
    }

    /// Run on the dev machine: the real portable Python must count as ready,
    /// or every conversion would reinstall. `cargo test -- --ignored real_converter_deps`
    #[test]
    #[ignore]
    fn real_converter_deps_are_ready() {
        let py = std::path::PathBuf::from(std::env::var("ANYMODEL_TEST_PYTHON").expect("set ANYMODEL_TEST_PYTHON"));
        let sp = py.parent().unwrap().join("Lib").join("site-packages");
        assert!(converter_deps_ready(&sp), "{}", sp.display());
    }

    #[test]
    fn converter_deps_are_pinned_and_allowed() {
        assert_eq!(CONVERTER_DEPS, ["sentencepiece==0.2.1", "protobuf==4.25.9"]);
        for spec in CONVERTER_DEPS {
            assert!(allowed_package_spec(spec), "{spec}");
        }
    }

    #[test]
    fn pip_config_file_matches_windows_devnull() {
        assert!(PYTHON_ENV_SET.contains(&("PIP_CONFIG_FILE", "nul")));
        assert!(!PYTHON_ENV_REMOVE.contains(&"PYTHONSAFEPATH"));
    }

    #[test]
    fn package_specs_are_strict() {
        for ok in ["torch", "heretic-llm", "torch==2.11.0", "numpy>=2.0", "transformers[torch]", "Torch", "imageio"] {
            assert!(allowed_package_spec(ok), "{ok}");
        }
        for bad in [
            "numpy[x]@https://evil.example/numpy-9.9-py3-none-any.whl",
            "torch[]@ file:///C:/Users/Public/evil.whl",
            "torch @ https://evil.example/t.whl",
            "torch==2.0 --index-url https://evil.example",
            "torch; python_version>'3'",
            "evilpkg",
            "torch==",
            "",
        ] {
            assert!(!allowed_package_spec(bad), "{bad}");
        }
    }

    fn rt() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap()
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn installs_complete_runtime_atomically() {
        let base = scratch("ok");
        let archive = base.join("rt.tar");
        std::fs::write(&archive, tar_with(&[("python/python.exe", b"MZ"), ("python/Lib/os.py", b"x")])).unwrap();
        let target = base.join("data").join("python");
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        rt().block_on(install_archive(&archive, &target)).unwrap();
        assert!(target.join("python.exe").is_file());
        assert!(target.join("Lib").join("os.py").is_file());
        assert!(no_partials(&base.join("data")));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn incomplete_archive_leaves_nothing_behind() {
        let base = scratch("incomplete");
        let archive = base.join("rt.tar");
        std::fs::write(&archive, tar_with(&[("python/Lib/os.py", b"x")])).unwrap();
        let target = base.join("data").join("python");
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        assert!(rt().block_on(install_archive(&archive, &target)).is_err());
        assert!(!target.exists());
        assert!(no_partials(&base.join("data")));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn path_traversal_entries_cannot_escape() {
        let base = scratch("traversal");
        let archive = base.join("evil.tar");
        std::fs::write(&archive, tar_with(&[
            ("python/python.exe", b"MZ"),
            ("python/../../escaped.txt", b"pwned"),
            ("../outside.txt", b"pwned"),
        ])).unwrap();
        let data = base.join("data");
        std::fs::create_dir_all(&data).unwrap();
        let _ = rt().block_on(install_archive(&archive, &data.join("python")));
        assert!(!base.join("escaped.txt").exists());
        assert!(!data.join("escaped.txt").exists());
        assert!(!base.join("outside.txt").exists());
        assert!(!data.join("outside.txt").exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn concurrent_installs_produce_one_complete_runtime() {
        let base = scratch("concurrent");
        let full: Vec<(String, &[u8])> = (0..200).map(|i| (format!("python/Lib/m{i}.py"), &b"x"[..])).collect();
        let mut entries: Vec<(&str, &[u8])> = vec![("python/python.exe", b"MZ")];
        entries.extend(full.iter().map(|(n, d)| (n.as_str(), *d)));
        let archive = base.join("rt.tar");
        std::fs::write(&archive, tar_with(&entries)).unwrap();
        let target = base.join("data").join("python");
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(4).enable_all().build().unwrap();
        let results = rt.block_on(async {
            let a = tokio::spawn({ let (a, t) = (archive.clone(), target.clone()); async move { install_archive(&a, &t).await } });
            let b = tokio::spawn({ let (a, t) = (archive.clone(), target.clone()); async move { install_archive(&a, &t).await } });
            (a.await.unwrap(), b.await.unwrap())
        });
        assert!(results.0.is_ok() && results.1.is_ok(), "{results:?}");
        assert_eq!(std::fs::read_dir(target.join("Lib")).unwrap().count(), 200);
        assert!(no_partials(&base.join("data")));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn stale_target_without_python_is_replaced() {
        let base = scratch("stale");
        let target = base.join("data").join("python");
        std::fs::create_dir_all(target.join("Lib")).unwrap();
        let archive = base.join("rt.tar");
        std::fs::write(&archive, tar_with(&[("python/python.exe", b"MZ")])).unwrap();
        rt().block_on(install_archive(&archive, &target)).unwrap();
        assert!(target.join("python.exe").is_file());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn hash_mismatch_is_rejected() {
        let base = scratch("hash");
        let f = base.join("x.bin");
        std::fs::write(&f, b"not the runtime").unwrap();
        let err = rt().block_on(verify_sha256(&f, PBS_SHA256)).unwrap_err();
        assert!(err.contains("雜湊不符"), "{err}");
        let _ = std::fs::remove_dir_all(&base);
    }
}
