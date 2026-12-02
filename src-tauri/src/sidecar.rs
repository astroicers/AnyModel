use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::process::Command;

const STDERR_TAIL: usize = 8192;

pub struct SidecarManager {
    llama_process: Option<tokio::process::Child>,
    port: u16,
    host: String,
    api_key: Option<String>,
    stderr_tail: Arc<Mutex<String>>,
    drain: Option<tokio::task::JoinHandle<()>>,
    /// Set when the engine exited on its own (not via `stop`).
    exited: Option<ExitStatus>,
}

impl SidecarManager {
    pub fn new(port: u16) -> Self {
        Self {
            llama_process: None,
            port,
            host: "127.0.0.1".into(),
            api_key: None,
            stderr_tail: Arc::new(Mutex::new(String::new())),
            drain: None,
            exited: None,
        }
    }

    /// Starts llama-server without waiting for it; see `wait_until_ready`.
    pub fn spawn_llama_server(
        &mut self,
        model_path: PathBuf,
        gpu_layers: i32,
        host: Option<String>,
        api_key: Option<String>,
        context_length: Option<u32>,
        threads: Option<u32>,
    ) -> Result<(), String> {
        let bind_host = host.unwrap_or_else(|| "127.0.0.1".into());
        let args = build_llama_args(
            &model_path, &bind_host, self.port, gpu_layers,
            api_key.as_deref(), context_length, threads,
        );
        let engine_path = crate::engine_installer::get_engine_path()?;
        self.spawn_process(&engine_path, &args)?;
        self.host = bind_host;
        self.api_key = api_key;
        Ok(())
    }

}

fn build_llama_args(
    model_path: &Path,
    host: &str,
    port: u16,
    gpu_layers: i32,
    api_key: Option<&str>,
    context_length: Option<u32>,
    threads: Option<u32>,
) -> Vec<String> {
    let mut args = vec![
        "--model".into(),
        model_path.to_string_lossy().to_string(),
        "--host".into(),
        host.into(),
        "--port".into(),
        port.to_string(),
        "--n-gpu-layers".into(),
        gpu_layers.to_string(),
    ];
    if let Some(key) = api_key {
        args.push("--api-key".into());
        args.push(key.into());
    }
    if let Some(ctx) = context_length {
        args.push("--ctx-size".into());
        args.push(ctx.to_string());
    }
    if let Some(t) = threads {
        if t > 0 {
            args.push("--threads".into());
            args.push(t.to_string());
        }
    }
    args
}

impl SidecarManager {
    pub fn spawn_process(&mut self, program: &Path, args: &[String]) -> Result<(), String> {
        self.stop();
        let mut cmd = Command::new(program);
        cmd.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        #[cfg(target_os = "windows")]
        cmd.creation_flags(0x08000000);
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("無法啟動 llama-server ({}): {e}", program.display()))?;

        // Tie the engine's lifetime to the App, including crashes and kills
        // from Task Manager, where no Rust cleanup code runs.
        #[cfg(target_os = "windows")]
        match (crate::job::engine_job(), child.raw_handle()) {
            (Some(job), Some(handle)) => {
                if let Err(e) = job.assign(handle) {
                    eprintln!("could not bind llama-server to the App: {e}");
                }
            }
            _ => eprintln!("could not bind llama-server to the App: job object unavailable"),
        }

        let tail = Arc::new(Mutex::new(String::new()));
        if let Some(mut stderr) = child.stderr.take() {
            let sink = tail.clone();
            self.drain = Some(tokio::spawn(async move {
                use tokio::io::AsyncReadExt;
                let mut buf = [0u8; 8192];
                while let Ok(n) = stderr.read(&mut buf).await {
                    if n == 0 {
                        break;
                    }
                    let mut t = sink.lock().unwrap_or_else(|e| e.into_inner());
                    t.push_str(&String::from_utf8_lossy(&buf[..n]));
                    if t.len() > STDERR_TAIL * 2 {
                        let cut = t.len() - STDERR_TAIL;
                        let cut = (cut..t.len()).find(|i| t.is_char_boundary(*i)).unwrap_or(t.len());
                        t.drain(..cut);
                    }
                }
            }));
        }
        self.stderr_tail = tail;
        self.llama_process = Some(child);
        Ok(())
    }

    /// Records an unexpected exit. Returns the drain task so callers that can
    /// await may let it collect the final log lines first.
    fn poll_exit(&mut self) -> Option<Option<tokio::task::JoinHandle<()>>> {
        let child = self.llama_process.as_mut()?;
        match child.try_wait() {
            Ok(Some(status)) => {
                self.llama_process = None;
                self.exited = Some(status);
                Some(self.drain.take())
            }
            _ => None,
        }
    }

    pub fn is_running(&mut self) -> bool {
        self.poll_exit();
        self.llama_process.is_some()
    }

    /// Why the engine stopped on its own, built from its log.
    pub fn last_error(&self) -> Option<String> {
        let status = self.exited?;
        let tail = self.stderr_tail.lock().unwrap_or_else(|e| e.into_inner()).clone();
        Some(describe_exit(status.code(), &tail))
    }

    pub fn stop(&mut self) {
        if let Some(mut child) = self.llama_process.take() {
            let _ = child.start_kill();
        }
        if let Some(d) = self.drain.take() {
            d.abort();
        }
        self.exited = None;
        self.host = "127.0.0.1".into();
        self.api_key = None;
    }

    pub fn health_url(&self) -> String {
        format!("http://127.0.0.1:{}/health", self.port)
    }

    pub fn api_base(&self) -> String {
        format!("http://{}:{}/v1", self.host, self.port)
    }
}

impl Drop for SidecarManager {
    fn drop(&mut self) {
        if let Some(mut child) = self.llama_process.take() {
            let _ = child.start_kill();
        }
    }
}

/// Picks the error lines llama.cpp printed (falling back to the last lines).
pub fn describe_exit(code: Option<i32>, log: &str) -> String {
    let clean = strip_ansi(log);
    let lines: Vec<&str> = clean.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let mut picked: Vec<&str> = Vec::new();
    for l in lines.iter().copied().filter(|l| is_error_line(l)) {
        let msg = strip_log_prefix(l);
        if !picked.contains(&msg) {
            picked.push(msg);
        }
    }
    if picked.len() > 4 {
        picked = picked[..4].to_vec();
    }
    let code = code.map(|c| c.to_string()).unwrap_or_else(|| "未知".into());
    if picked.is_empty() {
        // Trailing info lines (timings, slot stats) only mislead; say so plainly.
        format!("引擎已停止（結束代碼 {code}），沒有留下錯誤訊息。可能是被其他程式結束，或系統記憶體不足。")
    } else {
        format!("引擎已停止（結束代碼 {code}）：\n{}", picked.join("\n"))
    }
}

fn is_error_line(line: &str) -> bool {
    let l = line.to_ascii_lowercase();
    line.contains(" E ")
        || ["error", "fail", "assert", "abort", "out of memory", "exception"].iter().any(|k| l.contains(k))
}

fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if chars.next() == Some('[') {
                for c2 in chars.by_ref() {
                    if c2.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// "0.00.438.205 E llama_model_load: ..." -> "llama_model_load: ..."
fn strip_log_prefix(line: &str) -> &str {
    let mut parts = line.splitn(3, ' ');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(ts), Some(level), Some(rest))
            if ts.chars().all(|c| c.is_ascii_digit() || c == '.') && ts.contains('.') && level.len() == 1 =>
        {
            rest.trim_start()
        }
        _ => line,
    }
}

/// Waits until /health answers 200, the engine exits, or `timeout` passes.
/// The lock is only held for short checks so the UI stays responsive.
pub async fn wait_until_ready(mgr: &Mutex<SidecarManager>, timeout: Duration) -> Result<(), String> {
    wait_until_ready_with_progress(mgr, timeout, |_| {}).await
}

/// Like `wait_until_ready`, but calls `on_progress(0.0..=1.0)` while loading.
pub async fn wait_until_ready_with_progress<F>(
    mgr: &Mutex<SidecarManager>,
    timeout: Duration,
    on_progress: F,
) -> Result<(), String>
where
    F: Fn(f32) + Send,
{
    let lock = || mgr.lock().map_err(|e| format!("Lock error: {e}"));
    let url = lock()?.health_url();
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(2))
        .build()
        .map_err(|e| e.to_string())?;
    let deadline = Instant::now() + timeout;
    on_progress(0.0);
    loop {
        let exited = lock()?.poll_exit();
        if let Some(drain) = exited {
            if let Some(d) = drain {
                let _ = tokio::time::timeout(Duration::from_secs(2), d).await;
            }
            return Err(lock()?.last_error().unwrap_or_else(|| "引擎已停止".into()));
        }
        if let Ok(resp) = client.get(&url).send().await {
            if resp.status().is_success() {
                on_progress(1.0);
                return Ok(());
            }
            if let Ok(body) = resp.json::<serde_json::Value>().await {
                if let Some(p) = body.get("progress").and_then(|v| v.as_f64()) {
                    on_progress(p as f32);
                }
            }
        }
        if Instant::now() >= deadline {
            lock()?.stop();
            return Err(format!("引擎在 {} 秒內沒有就緒，已停止", timeout.as_secs()));
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INKLING_LOG: &str = "0.00.034.986 I srv  llama_server: initializing ...\n0.00.051.952 I srv    load_model: loading model 'D:\\m.gguf'\n0.00.470.338 E llama_model_load: error loading model: check_tensor_dims: tensor 'blk.24.attn_q.weight' not found\n0.00.470.347 E llama_model_load_from_file_impl: failed to load model\n0.00.901.489 I srv    operator(): cleaning up before exit...\n";

    #[test]
    fn exit_message_quotes_llama_errors() {
        let msg = describe_exit(Some(1), INKLING_LOG);
        assert!(msg.contains("結束代碼 1"), "{msg}");
        assert!(msg.contains("tensor 'blk.24.attn_q.weight' not found"), "{msg}");
        assert!(!msg.contains("initializing"), "{msg}");
        assert!(!msg.contains("loading model 'D:"), "non-error lines leaked: {msg}");
        assert!(!msg.contains("cleaning up"), "non-error lines leaked: {msg}");
        assert!(!msg.contains("0.00."), "timestamps should be stripped: {msg}");
        let repeated = format!("{INKLING_LOG}0.00.815.043 E llama_model_load: error loading model: check_tensor_dims: tensor 'blk.24.attn_q.weight' not found\n");
        let msg = describe_exit(Some(1), &repeated);
        assert_eq!(msg.matches("blk.24.attn_q.weight").count(), 1, "duplicates not removed: {msg}");
    }

    #[test]
    fn args_include_ctx_and_threads_when_set() {
        let args = build_llama_args(
            Path::new("model.gguf"), "127.0.0.1", 7860, -1, None,
            Some(8192), Some(4),
        );
        assert!(args.contains(&"--ctx-size".to_string()), "missing --ctx-size: {args:?}");
        assert!(args.contains(&"8192".to_string()), "missing 8192: {args:?}");
        assert!(args.contains(&"--threads".to_string()), "missing --threads: {args:?}");
        assert!(args.contains(&"4".to_string()), "missing 4: {args:?}");
    }

    #[test]
    fn args_omit_ctx_and_threads_when_none() {
        let args = build_llama_args(
            Path::new("model.gguf"), "127.0.0.1", 7860, 32, Some("secret"), None, None,
        );
        assert!(!args.iter().any(|a| a == "--ctx-size"), "should not have --ctx-size: {args:?}");
        assert!(!args.iter().any(|a| a == "--threads"), "should not have --threads: {args:?}");
        assert!(args.contains(&"--api-key".to_string()));
        assert!(args.contains(&"secret".to_string()));
        assert!(args.contains(&"32".to_string()));
    }

    #[test]
    fn args_threads_zero_means_omit() {
        let args = build_llama_args(
            Path::new("model.gguf"), "127.0.0.1", 7860, -1, None,
            Some(8192), Some(0),
        );
        assert!(args.contains(&"--ctx-size".to_string()));
        assert!(!args.iter().any(|a| a == "--threads"), "threads=0 should omit --threads: {args:?}");
    }

    #[test]
    fn exit_without_error_lines_gives_plain_reason() {
        let killed = "0.01.208.311 I slot print_timing: id  0 | task 0 | total time = 2214.49 ms\n0.01.208.400 I slot release: id  0 | task 0 | stop processing\n";
        let msg = describe_exit(Some(-1), killed);
        assert!(msg.contains("結束代碼 -1") && msg.contains("沒有留下錯誤訊息"), "{msg}");
        assert!(!msg.contains("print_timing"), "info lines leaked: {msg}");
        assert!(describe_exit(None, "").contains("沒有留下錯誤訊息"));
        let assert_crash = describe_exit(Some(3), "0.1.2.3 I loading\n0.1.2.4 I GGML_ASSERT(n > 0) failed\n");
        assert!(assert_crash.contains("GGML_ASSERT"), "{assert_crash}");
    }

    fn python() -> PathBuf {
        [
            std::env::var("ANYMODEL_TEST_PYTHON").unwrap_or_default(),
            r"D:\anymodel-data\python\python.exe".into(),
        ]
        .into_iter()
        .map(PathBuf::from)
        .find(|p| p.is_file())
        .expect("no python for test; set ANYMODEL_TEST_PYTHON")
    }

    fn free_port() -> u16 {
        std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
    }

    fn rt() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap()
    }

    /// Kills the engine before the runtime shuts down, even when an assertion
    /// panics; otherwise the runtime waits on the stderr reader forever.
    struct StopOnDrop<'a>(&'a Mutex<SidecarManager>);
    impl Drop for StopOnDrop<'_> {
        fn drop(&mut self) {
            self.0.lock().unwrap_or_else(|e| e.into_inner()).stop();
        }
    }

    fn fake(port: u16, code: &str) -> (Mutex<SidecarManager>, Vec<String>) {
        (Mutex::new(SidecarManager::new(port)), vec!["-I".into(), "-c".into(), code.into(), port.to_string()])
    }

    #[test]
    fn engine_that_fails_to_load_is_reported_with_its_error() {
        let port = free_port();
        let code = "import sys,time\nsys.stderr.write(\"E llama_model_load: error loading model: check_tensor_dims: tensor 'blk.24.attn_q.weight' not found\\n\")\ntime.sleep(0.3)\nsys.exit(1)";
        let (mgr, args) = fake(port, code);
        rt().block_on(async {
            let _stop = StopOnDrop(&mgr);
            mgr.lock().unwrap().spawn_process(&python(), &args).unwrap();
            let err = wait_until_ready(&mgr, Duration::from_secs(30)).await.unwrap_err();
            assert!(err.contains("blk.24.attn_q.weight"), "{err}");
            assert!(!mgr.lock().unwrap().is_running());
        });
    }

    const SERVER: &str = "import sys,time,threading\nfrom http.server import BaseHTTPRequestHandler, HTTPServer\nclass H(BaseHTTPRequestHandler):\n    def do_GET(self):\n        self.send_response(200 if time.time() > READY else 503); self.end_headers(); self.wfile.write(b'{}')\n    def log_message(self, *a): pass\nREADY = time.time() + 1.5\nsrv = HTTPServer(('127.0.0.1', int(sys.argv[1])), H)\nDIE = float(sys.argv[2]) if len(sys.argv) > 2 else 0\nif DIE:\n    def die():\n        time.sleep(DIE); sys.stderr.write('E ggml_cuda: out of memory\\n'); sys.stderr.flush(); import os; os._exit(7)\n    threading.Thread(target=die, daemon=True).start()\nsrv.serve_forever()";

    #[test]
    fn waits_for_health_then_reports_running() {
        let port = free_port();
        let (mgr, args) = fake(port, SERVER);
        rt().block_on(async {
            let started = Instant::now();
            let _stop = StopOnDrop(&mgr);
            mgr.lock().unwrap().spawn_process(&python(), &args).unwrap();
            wait_until_ready(&mgr, Duration::from_secs(30)).await.unwrap();
            assert!(started.elapsed() >= Duration::from_millis(1400), "returned before /health was ready");
            assert!(mgr.lock().unwrap().is_running());
            assert!(mgr.lock().unwrap().last_error().is_none());
            mgr.lock().unwrap().stop();
            assert!(!mgr.lock().unwrap().is_running());
            assert!(mgr.lock().unwrap().last_error().is_none(), "a user stop is not an error");
        });
    }

    #[test]
    fn crash_after_ready_is_detected_with_reason() {
        let port = free_port();
        let (mgr, mut args) = fake(port, SERVER);
        args.push("3".into());
        rt().block_on(async {
            let _stop = StopOnDrop(&mgr);
            mgr.lock().unwrap().spawn_process(&python(), &args).unwrap();
            wait_until_ready(&mgr, Duration::from_secs(30)).await.unwrap();
            assert!(mgr.lock().unwrap().is_running());
            let deadline = Instant::now() + Duration::from_secs(10);
            while mgr.lock().unwrap().is_running() && Instant::now() < deadline {
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
            assert!(!mgr.lock().unwrap().is_running(), "crash not detected");
            tokio::time::sleep(Duration::from_millis(500)).await;
            let err = mgr.lock().unwrap().last_error().unwrap();
            assert!(err.contains("結束代碼 7") && err.contains("out of memory"), "{err}");
        });
    }

    #[test]
    fn readiness_wait_does_not_hold_the_lock() {
        let port = free_port();
        let (mgr, args) = fake(port, SERVER);
        let mgr = Arc::new(mgr);
        let rt = rt();
        rt.block_on(async {
            let _stop = StopOnDrop(&mgr);
            mgr.lock().unwrap().spawn_process(&python(), &args).unwrap();
            let waiter = { let m = mgr.clone(); tokio::spawn(async move { wait_until_ready(&m, Duration::from_secs(30)).await }) };
            tokio::time::sleep(Duration::from_millis(300)).await;
            let t = Instant::now();
            let running = mgr.lock().unwrap().is_running();
            assert!(running);
            assert!(t.elapsed() < Duration::from_millis(200), "status check blocked during startup");
            waiter.await.unwrap().unwrap();
        });
        mgr.lock().unwrap().stop();
    }
}
