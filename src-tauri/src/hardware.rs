use serde::Serialize;

#[derive(Serialize, Clone, Debug)]
pub struct SystemHardware {
    pub gpus: Vec<GpuInfo>,
    pub ram_total_mb: u64,
    pub ram_available_mb: u64,
    pub disk_free_gb: f64,
    pub cpu_name: String,
    pub cpu_cores: u32,
}

#[derive(Serialize, Clone, Debug)]
pub struct GpuInfo {
    pub name: String,
    pub vendor: String,
    pub vram_mb: u64,
    pub driver_version: String,
    pub cuda_available: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct ModelRecommendation {
    pub category: String,
    pub description: String,
    pub min_vram_mb: u64,
    pub recommended_quant: String,
    pub examples: Vec<String>,
    pub hf_queries: Vec<String>,
}

#[cfg(target_os = "windows")]
pub fn detect_system() -> SystemHardware {
    let gpus = detect_gpus_win();
    let (ram_total, ram_avail) = detect_ram_win();
    let disk_free = detect_disk_win();
    let (cpu_name, cpu_cores) = detect_cpu_win();

    SystemHardware {
        gpus,
        ram_total_mb: ram_total,
        ram_available_mb: ram_avail,
        disk_free_gb: disk_free,
        cpu_name,
        cpu_cores,
    }
}

#[cfg(not(target_os = "windows"))]
pub fn detect_system() -> SystemHardware {
    SystemHardware {
        gpus: vec![],
        ram_total_mb: 0,
        ram_available_mb: 0,
        disk_free_gb: 0.0,
        cpu_name: "Unknown".into(),
        cpu_cores: 0,
    }
}

pub fn recommend_models(hw: &SystemHardware) -> Vec<ModelRecommendation> {
    let max_vram = hw.gpus.iter().map(|g| g.vram_mb).max().unwrap_or(0);
    let mut recs = Vec::new();

    if max_vram >= 24000 {
        recs.push(ModelRecommendation {
            category: "大型模型".into(),
            description: "70B 參數，專業級推理能力".into(),
            min_vram_mb: 24000,
            recommended_quant: "Q4_K_M".into(),
            examples: vec![
                "Qwen2.5-72B-Instruct-Q4_K_M.gguf".into(),
                "Llama-3.1-70B-Instruct-Q4_K_M.gguf".into(),
            ],
            hf_queries: vec![
                "Qwen2.5 72B GGUF".into(),
                "Llama 3.1 70B GGUF".into(),
            ],
        });
    }

    if max_vram >= 8000 {
        recs.push(ModelRecommendation {
            category: "中型模型".into(),
            description: "7B-14B 參數，日常使用的最佳選擇".into(),
            min_vram_mb: 6000,
            recommended_quant: "Q5_K_M".into(),
            examples: vec![
                "Qwen2.5-14B-Instruct-Q5_K_M.gguf".into(),
                "Llama-3.1-8B-Instruct-Q5_K_M.gguf".into(),
                "Mistral-7B-Instruct-v0.3-Q5_K_M.gguf".into(),
            ],
            hf_queries: vec![
                "Qwen2.5 14B GGUF".into(),
                "Llama 3.1 8B GGUF".into(),
                "Mistral 7B GGUF".into(),
            ],
        });
    }

    if max_vram >= 4000 {
        recs.push(ModelRecommendation {
            category: "小型模型".into(),
            description: "1B-3B 參數，輕量快速".into(),
            min_vram_mb: 2000,
            recommended_quant: "Q8_0".into(),
            examples: vec![
                "Qwen2.5-3B-Instruct-Q8_0.gguf".into(),
                "Llama-3.2-3B-Instruct-Q8_0.gguf".into(),
                "Phi-3.5-mini-instruct-Q8_0.gguf".into(),
            ],
            hf_queries: vec![
                "Qwen2.5 3B GGUF".into(),
                "Llama 3.2 3B GGUF".into(),
                "Phi 3.5 mini GGUF".into(),
            ],
        });
    }

    if max_vram < 4000 {
        recs.push(ModelRecommendation {
            category: "CPU 模型".into(),
            description: "純 CPU 推理，速度較慢但不需要獨顯".into(),
            min_vram_mb: 0,
            recommended_quant: "Q4_K_M".into(),
            examples: vec![
                "Qwen2.5-1.5B-Instruct-Q4_K_M.gguf".into(),
                "TinyLlama-1.1B-Chat-v1.0-Q4_K_M.gguf".into(),
            ],
            hf_queries: vec![
                "Qwen2.5 1.5B GGUF".into(),
                "TinyLlama GGUF".into(),
            ],
        });
    }

    recs
}

fn estimate_total_layers(model_size_mb: u64) -> u32 {
    match model_size_mb {
        0..=500 => 22,
        501..=1500 => 24,
        1501..=3000 => 28,
        3001..=5000 => 32,
        5001..=9000 => 32,
        9001..=15000 => 40,
        15001..=25000 => 48,
        25001..=50000 => 64,
        _ => 80,
    }
}

pub fn calculate_gpu_layers(model_size_bytes: u64, vram_mb: u64) -> i32 {
    if vram_mb == 0 {
        return 0;
    }

    let model_size_mb = model_size_bytes / (1024 * 1024);
    if model_size_mb == 0 {
        return -1;
    }

    let vram_headroom: u64 = 512;
    let usable_vram = vram_mb.saturating_sub(vram_headroom);

    if usable_vram >= model_size_mb {
        return -1;
    }

    let total_layers = estimate_total_layers(model_size_mb);
    let fraction = usable_vram as f64 / model_size_mb as f64;
    let gpu_layers = (total_layers as f64 * fraction).floor() as i32;
    gpu_layers.max(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_gpu_layers_no_vram() {
        assert_eq!(calculate_gpu_layers(4_000_000_000, 0), 0);
    }

    #[test]
    fn test_gpu_layers_full_fit() {
        assert_eq!(calculate_gpu_layers(4_000_000_000, 8000), -1);
    }

    #[test]
    fn test_gpu_layers_partial_fit() {
        let layers = calculate_gpu_layers(8_000_000_000, 4000);
        assert!(layers > 0 && layers < 32, "Expected partial layers, got {layers}");
    }

    #[test]
    fn test_gpu_layers_zero_model() {
        assert_eq!(calculate_gpu_layers(0, 8000), -1);
    }

    #[test]
    fn test_gpu_layers_tiny_vram() {
        let layers = calculate_gpu_layers(40_000_000_000, 2000);
        assert!(layers >= 0 && layers < 10, "Expected few layers for tiny VRAM, got {layers}");
    }
}

#[cfg(target_os = "windows")]
fn detect_gpus_win() -> Vec<GpuInfo> {
    let output = std::process::Command::new("wmic")
        .args(["path", "win32_VideoController", "get", "Name,AdapterRAM,DriverVersion", "/format:csv"])
        .output();

    match output {
        Ok(out) => {
            let text = String::from_utf8_lossy(&out.stdout);
            let mut gpus = Vec::new();
            for line in text.lines().skip(2) {
                let fields: Vec<&str> = line.split(',').collect();
                if fields.len() >= 4 {
                    let adapter_ram: u64 = fields[1].trim().parse().unwrap_or(0);
                    let driver_version = fields[2].trim().to_string();
                    let name = fields[3].trim().to_string();
                    if name.is_empty() { continue; }

                    let vendor = if name.to_lowercase().contains("nvidia") { "NVIDIA" }
                        else if name.to_lowercase().contains("amd") || name.to_lowercase().contains("radeon") { "AMD" }
                        else if name.to_lowercase().contains("intel") { "Intel" }
                        else { "Unknown" };

                    gpus.push(GpuInfo {
                        name,
                        vendor: vendor.into(),
                        vram_mb: adapter_ram / (1024 * 1024),
                        driver_version,
                        cuda_available: vendor == "NVIDIA",
                    });
                }
            }
            if gpus.is_empty() {
                gpus.push(GpuInfo {
                    name: "No GPU detected".into(),
                    vendor: "None".into(),
                    vram_mb: 0,
                    driver_version: "N/A".into(),
                    cuda_available: false,
                });
            }
            gpus
        }
        Err(_) => vec![GpuInfo {
            name: "Detection failed".into(),
            vendor: "Unknown".into(),
            vram_mb: 0,
            driver_version: "N/A".into(),
            cuda_available: false,
        }],
    }
}

#[cfg(target_os = "windows")]
fn detect_ram_win() -> (u64, u64) {
    let output = std::process::Command::new("wmic")
        .args(["OS", "get", "TotalVisibleMemorySize,FreePhysicalMemory", "/format:csv"])
        .output();

    match output {
        Ok(out) => {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines().skip(2) {
                let fields: Vec<&str> = line.split(',').collect();
                if fields.len() >= 3 {
                    let free_kb: u64 = fields[1].trim().parse().unwrap_or(0);
                    let total_kb: u64 = fields[2].trim().parse().unwrap_or(0);
                    return (total_kb / 1024, free_kb / 1024);
                }
            }
            (0, 0)
        }
        Err(_) => (0, 0),
    }
}

#[cfg(target_os = "windows")]
fn detect_disk_win() -> f64 {
    let home = dirs_next::home_dir().unwrap_or_default();
    let drive = home.to_str().unwrap_or("C:").chars().next().unwrap_or('C');
    let output = std::process::Command::new("wmic")
        .args(["logicaldisk", "where", &format!("DeviceID='{drive}:'"), "get", "FreeSpace", "/format:csv"])
        .output();

    match output {
        Ok(out) => {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines().skip(2) {
                let fields: Vec<&str> = line.split(',').collect();
                if fields.len() >= 2 {
                    let free: u64 = fields[1].trim().parse().unwrap_or(0);
                    return free as f64 / (1024.0 * 1024.0 * 1024.0);
                }
            }
            0.0
        }
        Err(_) => 0.0,
    }
}

#[cfg(target_os = "windows")]
fn detect_cpu_win() -> (String, u32) {
    let output = std::process::Command::new("wmic")
        .args(["cpu", "get", "Name,NumberOfCores", "/format:csv"])
        .output();

    match output {
        Ok(out) => {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines().skip(2) {
                let fields: Vec<&str> = line.split(',').collect();
                if fields.len() >= 3 {
                    let name = fields[1].trim().to_string();
                    let cores: u32 = fields[2].trim().parse().unwrap_or(0);
                    return (name, cores);
                }
            }
            ("Unknown".into(), 0)
        }
        Err(_) => ("Unknown".into(), 0),
    }
}
