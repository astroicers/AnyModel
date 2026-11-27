use serde::Serialize;
#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[derive(Debug, Clone, Serialize)]
pub struct GpuDevice {
    pub name: String,
    pub vendor: String,
    pub vram_mb: u64,
    pub driver_version: String,
    pub cuda_available: bool,
    pub cuda_compute: Option<String>,
}

#[cfg(target_os = "windows")]
pub fn detect_gpus() -> Vec<GpuDevice> {
    let mut gpus = Vec::new();

    let nvidia_vram = get_nvidia_vram();
    let nvidia_compute = get_nvidia_compute_cap();

    let mut cmd = std::process::Command::new(crate::python_env::system32("WindowsPowerShell\\v1.0\\powershell.exe"));
    cmd.args([
            "-NoProfile", "-Command",
            "Get-CimInstance Win32_VideoController | Select-Object Name,AdapterRAM,DriverVersion | ForEach-Object { \"$($_.Name)|$($_.AdapterRAM)|$($_.DriverVersion)\" }"
        ]);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(0x08000000);
    let output = cmd.output();

    if let Ok(out) = output {
        let text = String::from_utf8_lossy(&out.stdout);
        for line in text.lines() {
            let parts: Vec<&str> = line.split('|').collect();
            if parts.len() >= 3 {
                let name = parts[0].trim().to_string();
                let adapter_ram: u64 = parts[1].trim().parse().unwrap_or(0);
                let driver_version = parts[2].trim().to_string();

                if name.is_empty() || name.contains("Virtual") || name.contains("Meta") {
                    continue;
                }

                let lower = name.to_lowercase();
                let vendor = if lower.contains("nvidia") {
                    "NVIDIA"
                } else if lower.contains("amd") || lower.contains("radeon") {
                    "AMD"
                } else if lower.contains("intel") {
                    "Intel"
                } else {
                    "Unknown"
                };

                let cuda_available = vendor == "NVIDIA";

                let vram_mb = if vendor == "NVIDIA" && nvidia_vram > 0 {
                    nvidia_vram
                } else {
                    adapter_ram / (1024 * 1024)
                };

                gpus.push(GpuDevice {
                    name,
                    vendor: vendor.into(),
                    vram_mb,
                    driver_version,
                    cuda_available,
                    cuda_compute: if cuda_available { nvidia_compute.clone() } else { None },
                });
            }
        }
    }

    if gpus.is_empty() {
        gpus.push(GpuDevice {
            name: "No GPU detected".into(),
            vendor: "None".into(),
            vram_mb: 0,
            driver_version: "N/A".into(),
            cuda_available: false,
            cuda_compute: None,
        });
    }

    gpus
}

#[cfg(target_os = "windows")]
fn get_nvidia_vram() -> u64 {
    let mut cmd = std::process::Command::new(crate::python_env::system32("nvidia-smi.exe"));
    cmd.args(["--query-gpu=memory.total", "--format=csv,noheader,nounits"]);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(0x08000000);
    let output = cmd.output();
    match output {
        Ok(out) => {
            let text = String::from_utf8_lossy(&out.stdout);
            text.lines().next()
                .and_then(|l| l.trim().parse::<u64>().ok())
                .unwrap_or(0)
        }
        Err(_) => 0,
    }
}

#[cfg(target_os = "windows")]
fn get_nvidia_compute_cap() -> Option<String> {
    let mut cmd = std::process::Command::new(crate::python_env::system32("nvidia-smi.exe"));
    cmd.args(["--query-gpu=compute_cap", "--format=csv,noheader"]);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(0x08000000);
    let output = cmd.output().ok()?;
    if output.status.success() {
        let text = String::from_utf8_lossy(&output.stdout);
        let cap = text.lines().next()?.trim().to_string();
        if cap.contains('.') { Some(cap) } else { None }
    } else {
        None
    }
}

#[cfg(not(target_os = "windows"))]
pub fn detect_gpus() -> Vec<GpuDevice> {
    vec![GpuDevice {
        name: "Linux GPU (use lspci)".into(),
        vendor: "Unknown".into(),
        vram_mb: 0,
        driver_version: "N/A".into(),
        cuda_available: false,
        cuda_compute: None,
    }]
}
