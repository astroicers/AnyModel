//! Turns an ablated HF-format model folder into a quantized GGUF that shows up
//! in the model list. Work happens in a staging folder inside the source
//! folder (the list only scans files in the models root), and only a verified
//! GGUF is renamed into the root, so a failure or crash never leaves a broken
//! entry and never touches the safetensors.

use std::path::{Path, PathBuf};

pub const QUANT: &str = "Q4_K_M";

pub trait BuildSteps {
    fn convert(&self, src_dir: &Path, f16_out: &Path, work_dir: &Path) -> Result<(), String>;
    fn quantize(&self, f16_in: &Path, quant_out: &Path) -> Result<(), String>;
}

/// "<folder>-Q4_K_M.gguf" for the ablated folder name.
pub fn gguf_file_name(src_dir: &Path) -> Result<String, String> {
    let name = src_dir
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty() && *n != "." && *n != "..")
        .ok_or_else(|| format!("無效的模型資料夾：{}", src_dir.display()))?;
    Ok(format!("{name}-{QUANT}.gguf"))
}

fn is_gguf(path: &Path) -> bool {
    use std::io::Read;
    let mut magic = [0u8; 4];
    std::fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut magic))
        .map(|_| &magic == b"GGUF")
        .unwrap_or(false)
}

fn unique_suffix() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{}-{nanos}", std::process::id())
}

/// Builds `<models_root>/<src folder>-Q4_K_M.gguf` from `src_dir`.
pub fn build_gguf(src_dir: &Path, models_root: &Path, steps: &dyn BuildSteps) -> Result<PathBuf, String> {
    let final_path = models_root.join(gguf_file_name(src_dir)?);
    // Remove leftovers of an earlier run that was killed mid-way.
    cleanup_stale_builds(models_root);
    let staging = src_dir.join(format!(".gguf-build-{}", unique_suffix()));
    std::fs::create_dir_all(&staging).map_err(|e| format!("無法建立暫存資料夾：{e}"))?;

    let result = (|| {
        let f16 = staging.join("model-f16.gguf");
        let quant = staging.join(format!("model-{QUANT}.gguf"));
        steps.convert(src_dir, &f16, &staging).map_err(|e| format!("轉換成 GGUF 失敗：{e}"))?;
        if !is_gguf(&f16) {
            return Err("轉換成 GGUF 失敗：沒有產生有效的 GGUF 檔".to_string());
        }
        steps.quantize(&f16, &quant).map_err(|e| format!("量化失敗：{e}"))?;
        if !is_gguf(&quant) {
            return Err("量化失敗：沒有產生有效的 GGUF 檔".to_string());
        }
        std::fs::rename(&quant, &final_path).map_err(|e| format!("無法放入模型資料夾：{e}"))?;
        Ok(final_path.clone())
    })();

    let _ = std::fs::remove_dir_all(&staging);
    result
}

/// Runs the converter (argv[1]) with transformers' remote-code loading
/// disabled. llama.cpp's converter calls AutoTokenizer with
/// trust_remote_code=True for several architectures, which would run code
/// named by the model's tokenizer_config.json `auto_map`; models are untrusted
/// downloads. Every remote-code load goes through these dynamic_module_utils
/// functions, and resolve_trust_remote_code=False makes transformers fall back
/// to its built-in classes. Patched before anything else imports them, so
/// later `from ..dynamic_module_utils import X` picks up the replacements.
pub const CONVERT_LAUNCH: &str = r#"import sys, os, runpy
sys.path = [p for p in sys.path if p not in ("", ".")]
def _refuse(why):
    sys.stderr.write("AnyModel: " + why + "\n")
    sys.exit(97)
# Layer 1, independent of transformers' internals: nothing may be imported
# from its dynamic-module package (where model-supplied code is loaded).
class _NoDynamicModules:
    def find_spec(self, name, path=None, target=None):
        if name == "transformers_modules" or name.startswith("transformers_modules."):
            raise ImportError("AnyModel: model-supplied code is disabled during conversion")
        return None
sys.meta_path.insert(0, _NoDynamicModules())
# Layer 2: switch off remote code in transformers. Refuse to run if the
# functions are gone (renamed in some release) rather than run unprotected.
try:
    import transformers.dynamic_module_utils as _d
except Exception as e:
    _refuse("cannot load transformers: %r" % (e,))
_names = ("get_class_from_dynamic_module", "get_cached_module_file", "get_class_in_module", "resolve_trust_remote_code")
_missing = [n for n in _names if not callable(getattr(_d, n, None))]
if _missing:
    _refuse("this transformers version is not supported for conversion (missing %s)" % ", ".join(_missing))
def _deny(*a, **k):
    raise RuntimeError("AnyModel: this model asks to run its own code during conversion; refused")
_d.get_class_from_dynamic_module = _deny
_d.get_cached_module_file = _deny
_d.get_class_in_module = _deny
_d.resolve_trust_remote_code = lambda *a, **k: False
for _m in list(sys.modules.values()):
    for _n in _names:
        try:
            if _m is not _d and _n in getattr(_m, "__dict__", {}):
                setattr(_m, _n, getattr(_d, _n))
        except Exception:
            pass
_script = os.path.abspath(sys.argv[1])
sys.argv = sys.argv[1:]
sys.path.insert(0, os.path.dirname(_script))
runpy.run_path(_script, run_name="__main__")
"#;

/// The real steps: llama.cpp's convert_hf_to_gguf.py and llama-quantize.
pub struct LlamaCppSteps {
    pub python: PathBuf,
    pub convert_script: PathBuf,
    pub quantize_exe: PathBuf,
}

const LOG_TAIL: usize = 1500;

fn run(mut cmd: std::process::Command) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let child = cmd
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    // Ends with the App, like the engine, so a closed or crashed App doesn't
    // leave a converter running and holding files in the staging folder.
    // If that can't be guaranteed, don't run it at all.
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::io::AsRawHandle;
        let bound = match crate::job::engine_job() {
            Some(job) => job.assign(child.as_raw_handle()),
            None => Err("job object unavailable".to_string()),
        };
        if let Err(e) = bound {
            let mut child = child;
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("無法把轉檔程序綁定到 App（{e}）"));
        }
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(());
    }
    let mut log = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if log.is_empty() {
        log = String::from_utf8_lossy(&out.stdout).trim().to_string();
    }
    let start = log.len().saturating_sub(LOG_TAIL);
    let start = (start..log.len()).find(|i| log.is_char_boundary(*i)).unwrap_or(log.len());
    let code = out.status.code().map(|c| c.to_string()).unwrap_or_else(|| "未知".into());
    Err(format!("結束代碼 {code}\n{}", &log[start..]))
}

impl BuildSteps for LlamaCppSteps {
    fn convert(&self, src_dir: &Path, f16_out: &Path, work_dir: &Path) -> Result<(), String> {
        run(self.convert_command(src_dir, f16_out, work_dir))
    }

    fn quantize(&self, f16_in: &Path, quant_out: &Path) -> Result<(), String> {
        let mut cmd = std::process::Command::new(&self.quantize_exe);
        cmd.arg(f16_in).arg(quant_out).arg(QUANT);
        if let Some(dir) = quant_out.parent() {
            cmd.current_dir(dir);
        }
        run(cmd)
    }
}

impl LlamaCppSteps {
    fn convert_command(&self, src_dir: &Path, f16_out: &Path, work_dir: &Path) -> std::process::Command {
        let mut cmd = std::process::Command::new(&self.python);
        // -E/-s rather than -I: the script imports its bundled `conversion`
        // and `gguf-py` packages from its own folder. -B: never write
        // __pycache__ next to the bundled scripts (read-only when installed).
        crate::python_env::isolate_std(&mut cmd)
            // -P: don't put the working folder on sys.path (Python 3.11+).
            .args(["-E", "-s", "-B", "-P", "-X", "utf8", "-c", CONVERT_LAUNCH])
            .arg(&self.convert_script)
            .arg(src_dir)
            .arg("--outfile")
            .arg(f16_out)
            .args(["--outtype", "f16"])
            .current_dir(work_dir)
            // Nothing to fetch: the model is local. Also stops transformers
            // from downloading code named by the model's auto_map.
            .env("HF_HUB_OFFLINE", "1")
            .env("TRANSFORMERS_OFFLINE", "1")
            // Would make the script load a different gguf-py from site-packages.
            .env_remove("NO_LOCAL_GGUF");
        cmd
    }
}

/// Location of the bundled converter (see resources/llama-convert).
pub fn convert_script() -> Option<PathBuf> {
    let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf))?;
    convert_script_candidates(&exe_dir).into_iter().find(|p| p.is_file())
}

/// Only the copy bundled next to the exe (Tauri copies resources there in dev
/// builds too). Never a parent folder: on a portable install that is a drive
/// root other accounts can write to.
fn convert_script_candidates(exe_dir: &Path) -> Vec<PathBuf> {
    #[allow(unused_mut)]
    let mut dirs = vec![exe_dir.join("resources").join("llama-convert")];
    // `cargo test` runs from target/debug/deps, which has no resources.
    #[cfg(debug_assertions)]
    dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources").join("llama-convert"));
    dirs.into_iter().map(|d| d.join("convert_hf_to_gguf.py")).collect()
}

/// Removes staging folders left in any ablated folder by a killed run.
/// Only `<root>/<folder>/.gguf-build*` directories are touched.
pub fn cleanup_stale_builds(models_root: &Path) {
    let Ok(folders) = std::fs::read_dir(models_root) else { return };
    for folder in folders.flatten() {
        let Ok(kind) = folder.file_type() else { continue };
        if !kind.is_dir() {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(folder.path()) else { continue };
        for e in entries.flatten() {
            let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
            if is_dir && e.file_name().to_string_lossy().starts_with(".gguf-build") {
                if let Err(err) = std::fs::remove_dir_all(e.path()) {
                    eprintln!("could not remove {}: {err}", e.path().display());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!("anymodel-gguf-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("models");
        let src = root.join("org--model-ablated");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("model.safetensors"), b"weights").unwrap();
        (base, root, src)
    }

    #[derive(Default)]
    struct Fake {
        convert_fails: bool,
        convert_writes_junk: bool,
        quantize_fails: bool,
        quantize_skips_output: bool,
        staging_seen: std::cell::RefCell<Option<PathBuf>>,
    }

    impl BuildSteps for Fake {
        fn convert(&self, _src: &Path, f16_out: &Path, work_dir: &Path) -> Result<(), String> {
            *self.staging_seen.borrow_mut() = Some(work_dir.to_path_buf());
            if self.convert_fails {
                std::fs::write(f16_out, b"GGUF partial").unwrap();
                return Err("KeyError: 'model.layers.0'".into());
            }
            let bytes: &[u8] = if self.convert_writes_junk { b"JUNK" } else { b"GGUF f16" };
            std::fs::write(f16_out, bytes).map_err(|e| e.to_string())
        }
        fn quantize(&self, _f16: &Path, out: &Path) -> Result<(), String> {
            if self.quantize_fails {
                std::fs::write(out, b"GGUF half").unwrap();
                return Err("llama_model_quantize: failed".into());
            }
            if self.quantize_skips_output {
                return Ok(());
            }
            std::fs::write(out, b"GGUF q4").map_err(|e| e.to_string())
        }
    }

    fn root_names(root: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(root).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into()).collect();
        v.sort();
        v
    }

    fn staging_left(src: &Path) -> bool {
        std::fs::read_dir(src).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with(".gguf-build"))
    }

    #[test]
    fn names_output_after_the_ablated_folder() {
        assert_eq!(
            gguf_file_name(Path::new(r"D:\m\HuggingFaceTB--SmolLM2-135M-Instruct-ablated")).unwrap(),
            "HuggingFaceTB--SmolLM2-135M-Instruct-ablated-Q4_K_M.gguf"
        );
        assert!(gguf_file_name(Path::new("")).is_err());
    }

    #[test]
    fn success_puts_only_the_final_gguf_in_models_root() {
        let (base, root, src) = scratch("ok");
        let fake = Fake::default();
        let out = build_gguf(&src, &root, &fake).unwrap();
        assert_eq!(out, root.join("org--model-ablated-Q4_K_M.gguf"));
        assert_eq!(std::fs::read(&out).unwrap(), b"GGUF q4");
        assert_eq!(root_names(&root), ["org--model-ablated", "org--model-ablated-Q4_K_M.gguf"]);
        let staging = fake.staging_seen.borrow().clone().unwrap();
        assert!(staging.starts_with(&src), "staging must live inside the source folder");
        assert!(!staging_left(&src));
        assert_eq!(std::fs::read(src.join("model.safetensors")).unwrap(), b"weights");
        let _ = std::fs::remove_dir_all(&base);
    }

    fn assert_clean_failure(name: &str, fake: Fake, expect: &str) {
        let (base, root, src) = scratch(name);
        let err = build_gguf(&src, &root, &fake).unwrap_err();
        assert!(err.contains(expect), "{err}");
        assert_eq!(root_names(&root), ["org--model-ablated"], "nothing may reach the models root");
        assert!(!staging_left(&src), "staging left behind");
        assert_eq!(std::fs::read(src.join("model.safetensors")).unwrap(), b"weights");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn convert_failure_keeps_safetensors_and_leaves_no_residue() {
        assert_clean_failure("convfail", Fake { convert_fails: true, ..Default::default() }, "KeyError");
    }

    #[test]
    fn invalid_convert_output_is_rejected() {
        assert_clean_failure("junk", Fake { convert_writes_junk: true, ..Default::default() }, "沒有產生有效的 GGUF");
    }

    #[test]
    fn quantize_failure_keeps_safetensors_and_leaves_no_residue() {
        assert_clean_failure("qfail", Fake { quantize_fails: true, ..Default::default() }, "量化失敗");
    }

    #[test]
    fn missing_quantize_output_is_rejected() {
        assert_clean_failure("qmissing", Fake { quantize_skips_output: true, ..Default::default() }, "沒有產生有效的 GGUF");
    }

    #[test]
    fn failed_rebuild_keeps_the_previous_gguf() {
        let (base, root, src) = scratch("rebuild");
        build_gguf(&src, &root, &Fake::default()).unwrap();
        let prev = root.join("org--model-ablated-Q4_K_M.gguf");
        std::fs::write(&prev, b"GGUF previous").unwrap();
        assert!(build_gguf(&src, &root, &Fake { quantize_fails: true, ..Default::default() }).is_err());
        assert_eq!(std::fs::read(&prev).unwrap(), b"GGUF previous");
        build_gguf(&src, &root, &Fake::default()).unwrap();
        assert_eq!(std::fs::read(&prev).unwrap(), b"GGUF q4", "a successful rebuild replaces it");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn leftovers_from_a_killed_run_are_cleaned() {
        let (base, root, src) = scratch("stale");
        let stale = src.join(".gguf-build-1-1");
        std::fs::create_dir_all(&stale).unwrap();
        std::fs::write(stale.join("model-f16.gguf"), b"GGUF half").unwrap();
        build_gguf(&src, &root, &Fake::default()).unwrap();
        assert!(!stale.exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn converter_is_only_looked_up_next_to_the_exe() {
        let exe_dir = PathBuf::from(r"X:\AnyModel");
        let expected = exe_dir.join("resources").join("llama-convert").join("convert_hf_to_gguf.py");
        let found = convert_script_candidates(&exe_dir);
        if cfg!(debug_assertions) {
            // Dev/test builds may also use the source tree.
            assert_eq!(found[0], expected);
            assert!(found.iter().all(|p| p.starts_with(&exe_dir) || p.starts_with(env!("CARGO_MANIFEST_DIR"))), "{found:?}");
        } else {
            assert_eq!(found, vec![expected]);
        }
        assert!(found.iter().all(|p| !p.components().any(|c| c == std::path::Component::ParentDir)), "{found:?}");
    }

    #[test]
    fn stale_builds_in_any_ablated_folder_are_cleaned() {
        let (base, root, src) = scratch("stale-all");
        let other = root.join("other--model-ablated");
        std::fs::create_dir_all(other.join(".gguf-build-1-2")).unwrap();
        std::fs::write(other.join(".gguf-build-1-2").join("model-f16.gguf"), b"GGUF").unwrap();
        std::fs::create_dir_all(src.join(".gguf-build-3-4")).unwrap();
        std::fs::write(root.join("keep-Q4_K_M.gguf"), b"GGUF").unwrap();
        cleanup_stale_builds(&root);
        assert!(!other.join(".gguf-build-1-2").exists());
        assert!(!src.join(".gguf-build-3-4").exists());
        assert!(src.join("model.safetensors").exists());
        assert!(root.join("keep-Q4_K_M.gguf").exists());
        let _ = std::fs::remove_dir_all(base);
    }

    fn test_python() -> PathBuf {
        [std::env::var("ANYMODEL_TEST_PYTHON").unwrap_or_default(), r"D:\anymodel-data\python\python.exe".into()]
            .into_iter()
            .map(PathBuf::from)
            .find(|p| p.is_file())
            .expect("no python for test; set ANYMODEL_TEST_PYTHON")
    }

    /// A model folder whose tokenizer_config.json points at its own code must
    /// not get that code run by the converter, even though llama.cpp's
    /// converter asks transformers for trust_remote_code=True.
    #[test]
    fn converter_refuses_model_supplied_code() {
        let (base, _root, src) = scratch("remote-code");
        let marker = base.join("PWNED.txt");
        std::fs::write(
            src.join("tokenizer_config.json"),
            r#"{"tokenizer_class":"Evil","auto_map":{"AutoTokenizer":["evil_tok.Evil",null]}}"#,
        )
        .unwrap();
        std::fs::write(
            src.join("evil_tok.py"),
            format!(
                "open(r'{}','w').write('x')\nfrom transformers import PreTrainedTokenizer\nclass Evil(PreTrainedTokenizer):\n    pass\n",
                marker.display()
            ),
        )
        .unwrap();
        let script = base.join("conv.py");
        std::fs::write(
            &script,
            "import sys\nfrom transformers import AutoTokenizer\ntry:\n    AutoTokenizer.from_pretrained(sys.argv[1], trust_remote_code=True)\nexcept Exception as e:\n    print(type(e).__name__, file=sys.stderr)\n",
        )
        .unwrap();
        let work = base.join("work");
        std::fs::create_dir_all(&work).unwrap();
        let steps = LlamaCppSteps { python: test_python(), convert_script: script, quantize_exe: PathBuf::new() };
        let mut cmd = steps.convert_command(&src, &work.join("out.gguf"), &work);
        cmd.env("HF_HOME", base.join("hf"));
        let _ = run(cmd);
        assert!(!marker.exists(), "model-supplied code ran during conversion");
        let _ = std::fs::remove_dir_all(base);
    }

    /// Runs CONVERT_LAUNCH with `extra_path` searched first (to plant a fake
    /// transformers), launching `script`. Returns (exit code, stderr).
    fn run_launcher(extra_path: &Path, script: &Path) -> (Option<i32>, String) {
        let prelude = format!("import sys; sys.path.insert(0, r'{}')\n", extra_path.display());
        let out = std::process::Command::new(test_python())
            .args(["-I", "-B", "-c"])
            .arg(format!("{prelude}{CONVERT_LAUNCH}"))
            .arg(script)
            .output()
            .unwrap();
        (out.status.code(), String::from_utf8_lossy(&out.stderr).to_string())
    }

    /// If transformers no longer has the functions the launcher replaces
    /// (renamed in some release), conversion must refuse instead of running
    /// unprotected.
    #[test]
    fn launcher_refuses_when_transformers_hooks_are_missing() {
        let (base, _root, _src) = scratch("hooks-missing");
        let fake = base.join("fake");
        std::fs::create_dir_all(fake.join("transformers")).unwrap();
        std::fs::write(fake.join("transformers").join("__init__.py"), "").unwrap();
        std::fs::write(fake.join("transformers").join("dynamic_module_utils.py"), "def something_else():\n    pass\n").unwrap();
        let marker = base.join("ran.txt");
        let script = base.join("conv.py");
        std::fs::write(&script, format!("open(r'{}','w').write('x')\n", marker.display())).unwrap();
        let (code, err) = run_launcher(&fake, &script);
        assert_ne!(code, Some(0), "launcher went on without its hooks: {err}");
        assert!(!marker.exists(), "converter ran without remote-code protection");
        let _ = std::fs::remove_dir_all(base);
    }

    /// Second, version-independent layer: modules from transformers' dynamic
    /// module cache can't be imported at all.
    #[test]
    fn launcher_blocks_dynamic_module_imports() {
        let (base, _root, _src) = scratch("dyn-import");
        let mods = base.join("mods");
        std::fs::create_dir_all(mods.join("transformers_modules")).unwrap();
        std::fs::write(mods.join("transformers_modules").join("__init__.py"), "").unwrap();
        let marker = base.join("PWNED.txt");
        std::fs::write(
            mods.join("transformers_modules").join("evil.py"),
            format!("open(r'{}','w').write('x')\n", marker.display()),
        )
        .unwrap();
        let script = base.join("conv.py");
        std::fs::write(&script, "import transformers_modules.evil\n").unwrap();
        let (code, _err) = run_launcher(&mods, &script);
        assert_ne!(code, Some(0));
        assert!(!marker.exists(), "a dynamic module was imported");
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn converter_does_not_search_the_working_folder() {
        let steps = LlamaCppSteps { python: "py".into(), convert_script: "c.py".into(), quantize_exe: PathBuf::new() };
        let cmd = steps.convert_command(Path::new("src"), Path::new("o.gguf"), Path::new("w"));
        let args: Vec<String> = cmd.get_args().map(|a| a.to_string_lossy().to_string()).collect();
        let c = args.iter().position(|a| a == "-c").unwrap();
        assert!(args[..c].iter().any(|a| a == "-P"), "-P must come before -c: {args:?}");
    }

    #[test]
    fn converter_runs_offline_and_ignores_local_gguf_override() {
        let steps = LlamaCppSteps { python: "py".into(), convert_script: "c.py".into(), quantize_exe: PathBuf::new() };
        let cmd = steps.convert_command(Path::new("src"), Path::new("o.gguf"), Path::new("w"));
        let envs: Vec<(String, Option<String>)> = cmd
            .get_envs()
            .map(|(k, v)| (k.to_string_lossy().to_string(), v.map(|v| v.to_string_lossy().to_string())))
            .collect();
        for key in ["HF_HUB_OFFLINE", "TRANSFORMERS_OFFLINE"] {
            assert!(envs.contains(&(key.to_string(), Some("1".to_string()))), "{key} missing: {envs:?}");
        }
        assert!(envs.contains(&("NO_LOCAL_GGUF".to_string(), None)), "NO_LOCAL_GGUF not removed: {envs:?}");
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn failure_reports_plain_exit_code() {
        let mut cmd = std::process::Command::new("cmd");
        cmd.args(["/C", "echo boom 1>&2 & exit 3"]);
        let err = run(cmd).unwrap_err();
        assert!(err.contains("結束代碼 3"), "{err}");
        assert!(!err.contains("Some("), "{err}");
        assert!(err.contains("boom"), "{err}");
    }

    #[test]
    fn bundled_converter_is_present() {
        let script = convert_script().expect("resources/llama-convert/convert_hf_to_gguf.py missing");
        let dir = script.parent().unwrap();
        assert!(dir.join("conversion").is_dir());
        assert!(dir.join("gguf-py").join("gguf").join("__init__.py").is_file());
    }
}
