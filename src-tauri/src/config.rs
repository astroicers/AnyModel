use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static DATA_ROOT: OnceLock<PathBuf> = OnceLock::new();

const CONFIG_FILENAME: &str = "anymodel-config.json";

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct AppConfig {
    pub data_root: String,
}

/// Per-user location for settings when the exe folder is read-only.
fn fallback_config_dir() -> Option<PathBuf> {
    dirs_next::data_local_dir().map(|d| d.join("AnyModel"))
}

fn config_file_candidates() -> Vec<PathBuf> {
    std::iter::once(exe_dir())
        .chain(fallback_config_dir())
        .map(|d| d.join(CONFIG_FILENAME))
        .collect()
}

fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .map(|p| {
            let s = p.to_string_lossy();
            PathBuf::from(s.strip_prefix(r"\\?\").unwrap_or(&s).to_string())
        })
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Data locations used before the app became portable; kept only so existing
/// installs keep finding their models.
fn legacy_data_roots(exe_dir: &Path, home: Option<&Path>) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(drive) = exe_dir.to_string_lossy().chars().next() {
        if drive.is_ascii_alphabetic() && !drive.eq_ignore_ascii_case(&'C') {
            roots.push(PathBuf::from(format!("{drive}:\\anymodel-data")));
        }
    }
    if let Some(home) = home {
        roots.push(home.join("AnyModel"));
    }
    roots
}

pub fn resolve_data_root(
    exe_dir: &Path,
    configured: Option<&str>,
    home: Option<&Path>,
    exists: impl Fn(&Path) -> bool,
) -> PathBuf {
    if let Some(root) = configured.filter(|s| !s.trim().is_empty()) {
        return PathBuf::from(root);
    }
    let portable = exe_dir.join("data");
    if exists(&portable) {
        return portable;
    }
    legacy_data_roots(exe_dir, home)
        .into_iter()
        .find(|p| exists(p))
        .unwrap_or(portable)
}

fn default_data_root() -> PathBuf {
    resolve_data_root(&exe_dir(), None, dirs_next::home_dir().as_deref(), |p| p.exists())
}

fn load_config() -> Option<AppConfig> {
    config_file_candidates().into_iter().find_map(|path| {
        let text = std::fs::read_to_string(path).ok()?;
        serde_json::from_str(&text).ok()
    })
}

fn save_config(config: &AppConfig) -> Result<(), String> {
    let dir = choose_writable_root(exe_dir(), fallback_config_dir(), is_writable_dir);
    let json = serde_json::to_string_pretty(config).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("無法寫入設定: {e}"))?;
    std::fs::write(dir.join(CONFIG_FILENAME), json).map_err(|e| format!("無法寫入設定: {e}"))
}

/// Uses `preferred` when it can be written to (e.g. an unzipped portable
/// folder); otherwise the per-user fallback (e.g. installed under Program Files).
pub fn choose_writable_root(preferred: PathBuf, fallback: Option<PathBuf>, writable: impl Fn(&Path) -> bool) -> PathBuf {
    if writable(&preferred) {
        return preferred;
    }
    match fallback {
        Some(f) => {
            eprintln!("data root {} is not writable; using {}", preferred.display(), f.display());
            f
        }
        None => preferred,
    }
}

fn is_writable_dir(dir: &Path) -> bool {
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(format!(".write-test-{}", std::process::id()));
    let ok = std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(&probe);
    ok
}

/// A saved data root that no longer exists (folder moved, drive gone) is
/// ignored, so a moved portable folder finds its own `data` again instead of
/// recreating an empty directory at the old absolute path.
pub fn usable_configured_root<'a>(configured: Option<&'a str>, exists: impl Fn(&Path) -> bool) -> Option<&'a str> {
    configured.filter(|p| {
        let ok = exists(Path::new(p));
        if !ok {
            eprintln!("saved data root {p} does not exist; ignoring it");
        }
        ok
    })
}

pub fn init_data_root() -> PathBuf {
    let cfg = load_config();
    let resolved = resolve_data_root(
        &exe_dir(),
        usable_configured_root(cfg.as_ref().map(|c| c.data_root.as_str()), |p| p.exists()),
        dirs_next::home_dir().as_deref(),
        |p| p.exists(),
    );
    let fallback = dirs_next::data_local_dir().map(|d| d.join("AnyModel").join("data"));
    let root = choose_writable_root(resolved, fallback, is_writable_dir);
    if let Err(e) = std::fs::create_dir_all(&root) {
        eprintln!("cannot create data root {}: {e}", root.display());
    }
    DATA_ROOT.get_or_init(|| root).clone()
}

pub fn data_root() -> PathBuf {
    DATA_ROOT.get().cloned().unwrap_or_else(default_data_root)
}

pub fn models_dir() -> PathBuf {
    data_root().join("models")
}

pub fn engines_dir() -> PathBuf {
    data_root().join("engines")
}

pub fn python_env_dir() -> PathBuf {
    data_root().join("python")
}

pub fn cache_dir() -> PathBuf {
    data_root().join("cache")
}

pub fn webview_dir() -> PathBuf {
    data_root().join("webview")
}

/// Environment that keeps every child process's caches and temp files inside
/// the data root instead of the user profile.
pub fn portable_env(root: &Path) -> Vec<(&'static str, PathBuf)> {
    let cache = root.join("cache");
    let tmp = cache.join("tmp");
    vec![
        ("HF_HOME", cache.clone()),
        ("TORCH_HOME", cache.join("torch")),
        ("XDG_CACHE_HOME", cache.clone()),
        ("PIP_CACHE_DIR", cache.join("pip")),
        ("TEMP", tmp.clone()),
        ("TMP", tmp),
    ]
}

/// Must run before any thread is spawned (set_var is not thread-safe).
pub fn apply_portable_env() {
    for (key, dir) in portable_env(&data_root()) {
        let _ = std::fs::create_dir_all(&dir);
        std::env::set_var(key, dir);
    }
}

/// One-time copy of WebView2 storage (chat history lives in localStorage) from
/// the per-user location into the data root. The old copy is left in place.
pub fn migrate_webview_data(old_dir: &Path, new_dir: &Path) -> std::io::Result<bool> {
    let src = old_dir.join("EBWebView");
    let dst = new_dir.join("EBWebView");
    if dst.exists() || !src.is_dir() {
        return Ok(false);
    }
    let partial = new_dir.join("EBWebView.partial");
    if partial.exists() {
        std::fs::remove_dir_all(&partial)?;
    }
    copy_dir(&src, &partial)?;
    std::fs::rename(&partial, &dst)?;
    Ok(true)
}

fn copy_dir(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let target = dst.join(entry.file_name());
        let ft = entry.file_type()?;
        // Links (incl. junctions) are not copied: following them could pull
        // in data from outside the profile, and copying them as files fails.
        if ft.is_symlink() {
            eprintln!("webview migration: skipping link {}", entry.path().display());
            continue;
        }
        if ft.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

pub fn set_data_root(new_root: &str) -> Result<String, String> {
    let path = PathBuf::from(new_root);
    std::fs::create_dir_all(&path).map_err(|e| format!("無法建立目錄: {e}"))?;
    save_config(&AppConfig {
        data_root: new_root.to_string(),
    })?;
    Ok(path.to_string_lossy().to_string())
}

#[derive(Serialize)]
pub struct DataPaths {
    pub data_root: String,
    pub models_dir: String,
    pub engines_dir: String,
    pub python_env_dir: String,
}

pub fn get_all_paths() -> DataPaths {
    DataPaths {
        data_root: data_root().to_string_lossy().to_string(),
        models_dir: models_dir().to_string_lossy().to_string(),
        engines_dir: engines_dir().to_string_lossy().to_string(),
        python_env_dir: python_env_dir().to_string_lossy().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn exists_in(set: &[&str]) -> impl Fn(&Path) -> bool {
        let set: HashSet<PathBuf> = set.iter().map(PathBuf::from).collect();
        move |p: &Path| set.contains(p)
    }

    const EXE_D: &str = r"D:\Apps\AnyModel";
    const EXE_C: &str = r"C:\Apps\AnyModel";
    const HOME: &str = r"C:\Users\u";

    #[test]
    fn configured_root_wins() {
        let r = resolve_data_root(Path::new(EXE_D), Some(r"E:\x"), Some(Path::new(HOME)),
            exists_in(&[r"D:\Apps\AnyModel\data", r"D:\anymodel-data"]));
        assert_eq!(r, PathBuf::from(r"E:\x"));
    }

    #[test]
    fn blank_config_is_ignored() {
        let r = resolve_data_root(Path::new(EXE_D), Some("  "), None, exists_in(&[]));
        assert_eq!(r, PathBuf::from(r"D:\Apps\AnyModel\data"));
    }

    #[test]
    fn fresh_install_uses_folder_next_to_exe_on_any_drive() {
        for exe in [EXE_D, EXE_C] {
            let r = resolve_data_root(Path::new(exe), None, Some(Path::new(HOME)), exists_in(&[]));
            assert_eq!(r, Path::new(exe).join("data"));
        }
    }

    #[test]
    fn existing_portable_folder_beats_legacy() {
        let r = resolve_data_root(Path::new(EXE_D), None, Some(Path::new(HOME)),
            exists_in(&[r"D:\Apps\AnyModel\data", r"D:\anymodel-data"]));
        assert_eq!(r, PathBuf::from(r"D:\Apps\AnyModel\data"));
    }

    #[test]
    fn legacy_drive_root_kept_when_no_portable_folder() {
        let r = resolve_data_root(Path::new(EXE_D), None, Some(Path::new(HOME)),
            exists_in(&[r"D:\anymodel-data"]));
        assert_eq!(r, PathBuf::from(r"D:\anymodel-data"));
    }

    #[test]
    fn legacy_home_kept_when_no_portable_folder() {
        let r = resolve_data_root(Path::new(EXE_C), None, Some(Path::new(HOME)),
            exists_in(&[r"C:\Users\u\AnyModel"]));
        assert_eq!(r, PathBuf::from(r"C:\Users\u\AnyModel"));
    }

    #[test]
    fn exe_on_c_never_uses_c_drive_root() {
        let r = resolve_data_root(Path::new(EXE_C), None, None, exists_in(&[r"C:\anymodel-data"]));
        assert_eq!(r, PathBuf::from(r"C:\Apps\AnyModel\data"));
    }

    #[test]
    fn portable_env_points_everything_inside_root() {
        let root = Path::new(r"E:\AnyModel\data");
        let env = portable_env(root);
        let keys: Vec<_> = env.iter().map(|(k, _)| *k).collect();
        for k in ["HF_HOME", "TORCH_HOME", "XDG_CACHE_HOME", "PIP_CACHE_DIR", "TEMP", "TMP"] {
            assert!(keys.contains(&k), "missing {k}");
        }
        for (k, v) in &env {
            assert!(v.starts_with(root.join("cache")), "{k} = {v:?}");
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("anymodel-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn migrates_webview_storage_once() {
        let base = scratch("wv-migrate");
        let old = base.join("old");
        let new = base.join("new");
        let ls = old.join("EBWebView").join("Default").join("Local Storage");
        std::fs::create_dir_all(&ls).unwrap();
        std::fs::write(ls.join("000004.log"), b"anymodel:conversations").unwrap();

        assert!(migrate_webview_data(&old, &new).unwrap());
        let copied = new.join("EBWebView").join("Default").join("Local Storage").join("000004.log");
        assert_eq!(std::fs::read(&copied).unwrap(), b"anymodel:conversations");
        assert!(ls.join("000004.log").exists(), "old copy must stay");
        assert!(!new.join("EBWebView.partial").exists());

        std::fs::write(&copied, b"newer").unwrap();
        assert!(!migrate_webview_data(&old, &new).unwrap());
        assert_eq!(std::fs::read(&copied).unwrap(), b"newer", "must not overwrite");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn moved_folder_ignores_stale_saved_root() {
        let exists = exists_in(&[r"E:\Moved\AnyModel\data"]);
        let saved = usable_configured_root(Some(r"D:\Old\AnyModel\data"), &exists);
        assert_eq!(saved, None);
        let r = resolve_data_root(Path::new(r"E:\Moved\AnyModel"), saved, None, &exists);
        assert_eq!(r, PathBuf::from(r"E:\Moved\AnyModel\data"));
        assert_eq!(usable_configured_root(Some(r"E:\Moved\AnyModel\data"), &exists), Some(r"E:\Moved\AnyModel\data"));
    }

    #[test]
    fn unwritable_root_falls_back_per_user() {
        let pf = PathBuf::from(r"C:\Program Files\AnyModel\data");
        let fb = PathBuf::from(r"C:\Users\u\AppData\Local\AnyModel\data");
        assert_eq!(choose_writable_root(pf.clone(), Some(fb.clone()), |_| false), fb);
        assert_eq!(choose_writable_root(pf.clone(), Some(fb), |_| true), pf);
        assert_eq!(choose_writable_root(pf.clone(), None, |_| false), pf);
    }

    #[test]
    fn writable_probe_detects_real_dirs() {
        let base = scratch("writable");
        assert!(is_writable_dir(&base.join("new")));
        assert!(std::fs::read_dir(base.join("new")).unwrap().next().is_none(), "probe file must be removed");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn migration_skips_junctions() {
        let base = scratch("wv-junction");
        let outside = base.join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("secret.txt"), b"s").unwrap();
        let old = base.join("old");
        let ls = old.join("EBWebView").join("Default");
        std::fs::create_dir_all(&ls).unwrap();
        std::fs::write(ls.join("Preferences"), b"{}").unwrap();
        let link = ls.join("linked");
        let st = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(&outside)
            .output()
            .unwrap();
        assert!(st.status.success(), "mklink failed: {}", String::from_utf8_lossy(&st.stdout));

        let new = base.join("new");
        assert!(migrate_webview_data(&old, &new).unwrap());
        let copied = new.join("EBWebView").join("Default");
        assert!(copied.join("Preferences").is_file());
        assert!(!copied.join("linked").exists());
        let _ = std::fs::remove_dir(&link);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn migration_noop_without_old_data() {
        let base = scratch("wv-none");
        assert!(!migrate_webview_data(&base.join("old"), &base.join("new")).unwrap());
        assert!(!base.join("new").join("EBWebView").exists());
        let _ = std::fs::remove_dir_all(&base);
    }
}
