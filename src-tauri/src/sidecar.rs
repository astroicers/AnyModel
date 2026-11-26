use std::path::PathBuf;
use tokio::process::Command;

pub struct SidecarManager {
    llama_process: Option<tokio::process::Child>,
    port: u16,
}

impl SidecarManager {
    pub fn new(port: u16) -> Self {
        Self {
            llama_process: None,
            port,
        }
    }

    pub async fn start_llama_server(
        &mut self,
        model_path: PathBuf,
        gpu_layers: i32,
    ) -> Result<(), String> {
        if self.llama_process.is_some() {
            self.stop_llama_server().await?;
        }

        let child = Command::new("llama-server")
            .args([
                "--model",
                model_path.to_str().ok_or("Invalid model path")?,
                "--host",
                "127.0.0.1",
                "--port",
                &self.port.to_string(),
                "--n-gpu-layers",
                &gpu_layers.to_string(),
            ])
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
        Ok(())
    }

    pub fn is_running(&self) -> bool {
        self.llama_process.is_some()
    }

    pub fn api_base(&self) -> String {
        format!("http://127.0.0.1:{}/v1", self.port)
    }
}

impl Drop for SidecarManager {
    fn drop(&mut self) {
        if let Some(mut child) = self.llama_process.take() {
            let _ = child.start_kill();
        }
    }
}
