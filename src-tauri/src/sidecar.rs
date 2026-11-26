use std::path::PathBuf;
use tokio::process::Command;

pub struct SidecarManager {
    llama_process: Option<tokio::process::Child>,
    port: u16,
    host: String,
    api_key: Option<String>,
}

impl SidecarManager {
    pub fn new(port: u16) -> Self {
        Self {
            llama_process: None,
            port,
            host: "127.0.0.1".into(),
            api_key: None,
        }
    }

    pub async fn start_llama_server(
        &mut self,
        model_path: PathBuf,
        gpu_layers: i32,
        host: Option<String>,
        api_key: Option<String>,
    ) -> Result<(), String> {
        if self.llama_process.is_some() {
            self.stop_llama_server().await?;
        }

        let bind_host = host.unwrap_or_else(|| "127.0.0.1".into());
        self.host = bind_host.clone();
        self.api_key = api_key.clone();

        let mut args = vec![
            "--model".into(),
            model_path.to_str().ok_or("Invalid model path")?.to_string(),
            "--host".into(),
            bind_host,
            "--port".into(),
            self.port.to_string(),
            "--n-gpu-layers".into(),
            gpu_layers.to_string(),
        ];

        if let Some(ref key) = self.api_key {
            args.push("--api-key".into());
            args.push(key.clone());
        }

        let child = Command::new("llama-server")
            .args(&args)
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("Failed to start llama-server: {e}"))?;

        self.llama_process = Some(child);
        Ok(())
    }

    pub async fn stop_llama_server(&mut self) -> Result<(), String> {
        if let Some(mut child) = self.llama_process.take() {
            child.kill().await.map_err(|e| format!("Failed to stop: {e}"))?;
        }
        self.host = "127.0.0.1".into();
        self.api_key = None;
        Ok(())
    }

    pub fn is_running(&self) -> bool {
        self.llama_process.is_some()
    }

    pub fn api_base(&self) -> String {
        format!("http://{}:{}/v1", self.host, self.port)
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn api_key(&self) -> Option<&str> {
        self.api_key.as_deref()
    }
}

impl Drop for SidecarManager {
    fn drop(&mut self) {
        if let Some(mut child) = self.llama_process.take() {
            let _ = child.start_kill();
        }
    }
}
