use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct GpuDevice {
    pub name: String,
    pub vendor: String,
    pub vram_mb: u64,
    pub driver_version: String,
    pub cuda_available: bool,
}

#[cfg(target_os = "windows")]
pub fn detect_gpus() -> Vec<GpuDevice> {
    // On Windows, use DXGI to enumerate adapters
    // This is a stub — real implementation uses windows-rs DXGI
    let output = std::process::Command::new("wmic")
        .args(["path", "win32_VideoController", "get", "Name,AdapterRAM,DriverVersion", "/format:csv"])
        .output();

    match output {
        Ok(out) => {
            let text = String::from_utf8_lossy(&out.stdout);
            parse_wmic_gpu_output(&text)
        }
        Err(_) => vec![GpuDevice {
            name: "Unknown GPU".into(),
            vendor: "Unknown".into(),
            vram_mb: 0,
            driver_version: "Unknown".into(),
            cuda_available: false,
        }],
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
    }]
}

#[cfg(target_os = "windows")]
fn parse_wmic_gpu_output(text: &str) -> Vec<GpuDevice> {
    let mut gpus = Vec::new();

    for line in text.lines().skip(2) {
        let fields: Vec<&str> = line.split(',').collect();
        if fields.len() >= 4 {
            let adapter_ram: u64 = fields[1].trim().parse().unwrap_or(0);
            let driver_version = fields[2].trim().to_string();
            let name = fields[3].trim().to_string();

            if name.is_empty() {
                continue;
            }

            let vendor = if name.to_lowercase().contains("nvidia") {
                "NVIDIA"
            } else if name.to_lowercase().contains("amd") || name.to_lowercase().contains("radeon") {
                "AMD"
            } else if name.to_lowercase().contains("intel") {
                "Intel"
            } else {
                "Unknown"
            };

            let cuda_available = vendor == "NVIDIA";

            gpus.push(GpuDevice {
                name,
                vendor: vendor.into(),
                vram_mb: adapter_ram / (1024 * 1024),
                driver_version,
                cuda_available,
            });
        }
    }

    if gpus.is_empty() {
        gpus.push(GpuDevice {
            name: "No GPU detected".into(),
            vendor: "None".into(),
            vram_mb: 0,
            driver_version: "N/A".into(),
            cuda_available: false,
        });
    }

    gpus
}
