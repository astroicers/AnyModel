use serde::Serialize;
#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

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
    pub cuda_compute: Option<String>,
    pub tensor_cores: Option<TensorCoreInfo>,
}

#[derive(Serialize, Clone, Debug)]
pub struct TensorCoreInfo {
    pub generation: u8,
    pub generation_name: String,
    pub available: bool,
    pub throttled: bool,
    pub throttle_note: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct ModelRecommendation {
    pub category: String,
    pub description: String,
    pub min_vram_mb: u64,
    pub recommended_quant: String,
    pub examples: Vec<String>,
    pub hf_queries: Vec<String>,
    pub origins: Vec<String>,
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
                "Llama-3.1-70B-Instruct-Q4_K_M.gguf".into(),
                "Mistral-Large-Instruct-Q4_K_M.gguf".into(),
                "Inkling-2-Small-Q4_K_M.gguf".into(),
                "Qwen2.5-72B-Instruct-Q4_K_M.gguf".into(),
            ],
            hf_queries: vec![
                "Llama 3.1 70B GGUF".into(),
                "Mistral Large GGUF".into(),
                "Inkling 2 Small GGUF".into(),
                "Qwen2.5 72B GGUF".into(),
            ],
            origins: vec![
                "Meta (美國)".into(),
                "Mistral AI (法國)".into(),
                "Thinking Machines (菲律賓)".into(),
                "Alibaba (中國)".into(),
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
                "Llama-3.1-8B-Instruct-Q5_K_M.gguf".into(),
                "Mistral-7B-Instruct-v0.3-Q5_K_M.gguf".into(),
                "Inkling-2-Mini-Q4_K_M.gguf".into(),
                "Gemma-2-9B-Instruct-Q5_K_M.gguf".into(),
                "Qwen2.5-14B-Instruct-Q5_K_M.gguf".into(),
            ],
            hf_queries: vec![
                "Llama 3.1 8B GGUF".into(),
                "Mistral 7B GGUF".into(),
                "Inkling 2 Mini Q4_K_M GGUF".into(),
                "Gemma 2 9B GGUF".into(),
                "Qwen2.5 14B GGUF".into(),
            ],
            origins: vec![
                "Meta (美國)".into(),
                "Mistral AI (法國)".into(),
                "Thinking Machines (菲律賓)".into(),
                "Google (美國)".into(),
                "Alibaba (中國)".into(),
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
                "Llama-3.2-3B-Instruct-Q8_0.gguf".into(),
                "Phi-3.5-mini-instruct-Q8_0.gguf".into(),
                "Inkling-2-Mini-Q3_K_M.gguf".into(),
                "Gemma-2-2B-Instruct-Q8_0.gguf".into(),
                "Qwen2.5-3B-Instruct-Q8_0.gguf".into(),
            ],
            hf_queries: vec![
                "Llama 3.2 3B GGUF".into(),
                "Phi 3.5 mini GGUF".into(),
                "Inkling 2 Mini Q3_K GGUF".into(),
                "Gemma 2 2B GGUF".into(),
                "Qwen2.5 3B GGUF".into(),
            ],
            origins: vec![
                "Meta (美國)".into(),
                "Microsoft (美國)".into(),
                "Thinking Machines (菲律賓)".into(),
                "Google (美國)".into(),
                "Alibaba (中國)".into(),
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
                "TinyLlama-1.1B-Chat-v1.0-Q4_K_M.gguf".into(),
                "Phi-3-mini-4k-instruct-Q4_K_M.gguf".into(),
                "Qwen2.5-1.5B-Instruct-Q4_K_M.gguf".into(),
            ],
            hf_queries: vec![
                "TinyLlama GGUF".into(),
                "Phi 3 mini GGUF".into(),
                "Qwen2.5 1.5B GGUF".into(),
            ],
            origins: vec![
                "StatNLP (新加坡)".into(),
                "Microsoft (美國)".into(),
                "Alibaba (中國)".into(),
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

    /// nvidia-smi's compute capability belongs to the NVIDIA card only; an
    /// Intel or AMD adapter in the same machine has no Tensor Cores.
    #[test]
    fn only_nvidia_adapters_get_tensor_core_info() {
        assert!(tensor_cores_for("Intel", Some("8.9"), "Intel(R) UHD Graphics 770").is_none());
        assert!(tensor_cores_for("AMD", Some("8.9"), "AMD Radeon(TM) Graphics").is_none());
        let tc = tensor_cores_for("NVIDIA", Some("8.9"), "NVIDIA GeForce RTX 4070").expect("NVIDIA card");
        assert_eq!(tc.generation, 4);
        assert!(tc.available);
        assert!(tensor_cores_for("NVIDIA", None, "NVIDIA GeForce RTX 4070").is_none());
    }

    /// Workstation RTX cards are not GeForce; their names contain "RTX" too.
    #[test]
    fn professional_rtx_cards_are_not_marked_throttled() {
        for name in ["NVIDIA RTX A4000", "NVIDIA RTX 6000 Ada Generation", "Quadro RTX 5000", "NVIDIA RTX PRO 6000 Blackwell Workstation Edition"] {
            let tc = tensor_cores_for("NVIDIA", Some("8.9"), name).unwrap();
            assert!(!tc.throttled, "{name}");
        }
        assert!(tensor_cores_for("NVIDIA", Some("8.9"), "NVIDIA GeForce RTX 4070").unwrap().throttled);
    }

    /// RTX 50 series reports compute capability 12.x.
    #[test]
    fn rtx_50_series_is_blackwell() {
        let tc = tensor_cores_for("NVIDIA", Some("12.0"), "NVIDIA GeForce RTX 5090").unwrap();
        assert_eq!(tc.generation, 5);
        assert!(tc.generation_name.contains("Blackwell"), "{}", tc.generation_name);
    }

    /// The GeForce note explains a product limit; it must not send the user
    /// off to unlock anything (Linux-only, unofficial, not possible in the App).
    #[test]
    fn geforce_note_needs_no_action() {
        let tc = tensor_cores_for("NVIDIA", Some("8.9"), "NVIDIA GeForce RTX 4070").unwrap();
        assert!(tc.throttled);
        assert!(!tc.throttle_note.is_empty());
        for word in ["gpu-unlock", "解鎖", "Linux", "+25"] {
            assert!(!tc.throttle_note.contains(word), "note mentions {word}: {}", tc.throttle_note);
        }
        assert!(tc.throttle_note.contains("不需要"), "{}", tc.throttle_note);
    }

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
    fn drive_letter_of_data_root() {
        use std::path::Path;
        assert_eq!(drive_letter(Path::new(r"D:\anymodel-data")), Some('D'));
        assert_eq!(drive_letter(Path::new(r"e:\AnyModel\data")), Some('E'));
        assert_eq!(drive_letter(Path::new(r"\\?\F:\x")), Some('F'));
        assert_eq!(drive_letter(Path::new(r"\\server\share\data")), None);
        assert_eq!(drive_letter(Path::new("data")), None);
    }

    #[test]
    fn test_gpu_layers_tiny_vram() {
        let layers = calculate_gpu_layers(40_000_000_000, 2000);
        assert!(layers >= 0 && layers < 10, "Expected few layers for tiny VRAM, got {layers}");
    }
}

/// Tensor Core info for one adapter. `nvidia_compute` comes from nvidia-smi.
fn tensor_cores_for(vendor: &str, nvidia_compute: Option<&str>, gpu_name: &str) -> Option<TensorCoreInfo> {
    if vendor != "NVIDIA" {
        return None;
    }
    nvidia_compute.and_then(|cc| classify_tensor_cores(cc, gpu_name))
}

fn classify_tensor_cores(compute: &str, gpu_name: &str) -> Option<TensorCoreInfo> {
    let major_minor: Vec<&str> = compute.split('.').collect();
    if major_minor.len() < 2 {
        return None;
    }
    let major: u8 = major_minor[0].parse().unwrap_or(0);
    let minor: u8 = major_minor[1].parse().unwrap_or(0);

    if major < 7 {
        return Some(TensorCoreInfo {
            generation: 0,
            generation_name: "無".into(),
            available: false,
            throttled: false,
            throttle_note: String::new(),
        });
    }

    let (gen, gen_name) = match (major, minor) {
        (7, 0) => (1, "Volta (第 1 代)"),
        (7, 5) => (2, "Turing (第 2 代)"),
        (8, 0) => (3, "Ampere (第 3 代)"),
        (8, 6) => (3, "Ampere (第 3 代)"),
        (8, 7) => (3, "Ampere (第 3 代)"),
        (8, 9) => (4, "Ada Lovelace (第 4 代)"),
        (9, 0) => (4, "Hopper (第 4 代)"),
        (10, _) | (12, _) => (5, "Blackwell (第 5 代)"),
        _ => (gen_from_major(major), "未知世代"),
    };

    let lower = gpu_name.to_lowercase();
    // Workstation cards also say "RTX" ("NVIDIA RTX A4000", "RTX 6000 Ada
    // Generation", "RTX PRO 6000"), so they are checked first and only names
    // with "GeForce" (or TITAN) count as consumer cards.
    let is_pro = lower.contains("quadro") || lower.contains("tesla")
        || lower.contains("rtx a") || lower.contains("rtx pro") || lower.contains("ada generation")
        || lower.contains("a100") || lower.contains("h100")
        || lower.contains("l40") || lower.contains("a30");
    let is_geforce = !is_pro && (lower.contains("geforce") || lower.contains("titan"));

    let (throttled, note) = if is_geforce {
        (true, "GeForce 系列的 Tensor Core 在 FP16 運算（FP32 累加）的速度是同代專業卡的一半，這是 NVIDIA 的產品規格，不是設定問題，不需要做任何調整。".into())
    } else if is_pro {
        (false, "專業/資料中心級 GPU，Tensor Core 完整效能".into())
    } else {
        (false, String::new())
    };

    Some(TensorCoreInfo {
        generation: gen,
        generation_name: gen_name.into(),
        available: true,
        throttled,
        throttle_note: note,
    })
}

fn gen_from_major(major: u8) -> u8 {
    match major {
        7 => 2,
        8 => 3,
        9 => 4,
        10 | 12 => 5,
        _ => 0,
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

// All Windows detection functions use PowerShell Get-CimInstance
// (wmic is removed from modern Windows 11+)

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
fn detect_gpus_win() -> Vec<GpuInfo> {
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

    let mut gpus = Vec::new();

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

                let tensor_cores = tensor_cores_for(vendor, nvidia_compute.as_deref(), &name);

                gpus.push(GpuInfo {
                    name,
                    vendor: vendor.into(),
                    vram_mb,
                    driver_version,
                    cuda_available,
                    cuda_compute: if cuda_available { nvidia_compute.clone() } else { None },
                    tensor_cores,
                });
            }
        }
    }

    if gpus.is_empty() {
        gpus.push(GpuInfo {
            name: "No GPU detected".into(),
            vendor: "None".into(),
            vram_mb: 0,
            driver_version: "N/A".into(),
            cuda_available: false,
            cuda_compute: None,
            tensor_cores: None,
        });
    }

    gpus
}

#[cfg(target_os = "windows")]
fn detect_ram_win() -> (u64, u64) {
    let mut cmd = std::process::Command::new(crate::python_env::system32("WindowsPowerShell\\v1.0\\powershell.exe"));
    cmd.args([
            "-NoProfile", "-Command",
            "Get-CimInstance Win32_OperatingSystem | ForEach-Object { \"$($_.TotalVisibleMemorySize)|$($_.FreePhysicalMemory)\" }"
        ]);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(0x08000000);
    let output = cmd.output();

    if let Ok(out) = output {
        let text = String::from_utf8_lossy(&out.stdout);
        if let Some(line) = text.lines().next() {
            let parts: Vec<&str> = line.split('|').collect();
            if parts.len() >= 2 {
                let total_kb: u64 = parts[0].trim().parse().unwrap_or(0);
                let free_kb: u64 = parts[1].trim().parse().unwrap_or(0);
                return (total_kb / 1024, free_kb / 1024);
            }
        }
    }
    (0, 0)
}

/// Drive letter of a local path; None for UNC or relative paths. The result is
/// interpolated into a PowerShell filter, so only ASCII letters are returned.
fn drive_letter(path: &std::path::Path) -> Option<char> {
    let s = path.to_string_lossy();
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s);
    let mut chars = s.chars();
    match (chars.next(), chars.next()) {
        (Some(c), Some(':')) if c.is_ascii_alphabetic() => Some(c.to_ascii_uppercase()),
        _ => None,
    }
}

#[cfg(target_os = "windows")]
fn detect_disk_win() -> f64 {
    let Some(drive) = drive_letter(&crate::config::data_root()) else {
        return 0.0;
    };

    let cmd = format!(
        "Get-CimInstance Win32_LogicalDisk -Filter \"DeviceID='{drive}:'\" | ForEach-Object {{ $_.FreeSpace }}"
    );

    let mut ps = std::process::Command::new(crate::python_env::system32("WindowsPowerShell\\v1.0\\powershell.exe"));
    ps.args(["-NoProfile", "-Command", &cmd]);
    #[cfg(target_os = "windows")]
    ps.creation_flags(0x08000000);
    let output = ps.output();

    if let Ok(out) = output {
        let text = String::from_utf8_lossy(&out.stdout);
        if let Some(line) = text.lines().next() {
            let free: u64 = line.trim().parse().unwrap_or(0);
            return free as f64 / (1024.0 * 1024.0 * 1024.0);
        }
    }
    0.0
}

#[cfg(target_os = "windows")]
fn detect_cpu_win() -> (String, u32) {
    let mut cmd = std::process::Command::new(crate::python_env::system32("WindowsPowerShell\\v1.0\\powershell.exe"));
    cmd.args([
            "-NoProfile", "-Command",
            "Get-CimInstance Win32_Processor | ForEach-Object { \"$($_.Name)|$($_.NumberOfCores)\" }"
        ]);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(0x08000000);
    let output = cmd.output();

    if let Ok(out) = output {
        let text = String::from_utf8_lossy(&out.stdout);
        if let Some(line) = text.lines().next() {
            let parts: Vec<&str> = line.split('|').collect();
            if parts.len() >= 2 {
                let name = parts[0].trim().to_string();
                let cores: u32 = parts[1].trim().parse().unwrap_or(0);
                return (name, cores);
            }
        }
    }
    ("Unknown".into(), 0)
}
