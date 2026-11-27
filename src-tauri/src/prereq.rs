//! OS-level components AnyModel cannot ship itself. They are only detected;
//! the user is told what to install.

use serde::Serialize;

const WEBVIEW2_GUID: &str = "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
pub const WEBVIEW2_URL: &str = "https://developer.microsoft.com/microsoft-edge/webview2/";
const VC_REDIST_URL: &str = "https://aka.ms/vs/17/release/vc_redist.x64.exe";
const NVIDIA_DRIVER_URL: &str = "https://www.nvidia.com/Download/index.aspx";
/// Engine is built against CUDA 12.4, whose GA release needs this on Windows.
const MIN_NVIDIA_DRIVER: (u32, u32) = (551, 61);
const VC_RUNTIME_DLLS: [&str; 3] = ["vcruntime140.dll", "vcruntime140_1.dll", "msvcp140.dll"];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PrereqIssue {
    pub id: &'static str,
    pub title: String,
    pub detail: String,
    pub url: &'static str,
}

#[derive(Debug, Default, Clone)]
pub struct Facts {
    pub vc_runtime: bool,
    pub nvidia_gpu: bool,
    pub nvcuda: bool,
    pub nvidia_driver: Option<(u32, u32)>,
}

pub fn evaluate(f: &Facts) -> Vec<PrereqIssue> {
    let mut issues = Vec::new();
    if !f.vc_runtime {
        issues.push(PrereqIssue {
            id: "vc_redist",
            title: "缺少 Microsoft Visual C++ 可轉散發套件（x64）".into(),
            detail: "推理引擎需要它才能執行。請下載安裝後重新開啟 AnyModel。".into(),
            url: VC_REDIST_URL,
        });
    }
    if f.nvidia_gpu {
        let (maj, min) = MIN_NVIDIA_DRIVER;
        if !f.nvcuda {
            issues.push(PrereqIssue {
                id: "nvidia_driver",
                title: "偵測到 NVIDIA 顯示卡，但沒有安裝 NVIDIA 驅動".into(),
                detail: format!("目前只能用 CPU 執行，速度會慢很多。請安裝 {maj}.{min:02} 以上的驅動。"),
                url: NVIDIA_DRIVER_URL,
            });
        } else if let Some(v) = f.nvidia_driver.filter(|v| *v < MIN_NVIDIA_DRIVER) {
            issues.push(PrereqIssue {
                id: "nvidia_driver",
                title: format!("NVIDIA 驅動版本過舊（目前 {}.{:02}）", v.0, v.1),
                detail: format!("GPU 加速可能無法使用。請更新到 {maj}.{min:02} 以上。"),
                url: NVIDIA_DRIVER_URL,
            });
        }
    }
    issues
}

/// Only these fixed download pages can be opened from the UI.
pub fn link_for(id: &str) -> Option<&'static str> {
    match id {
        "vc_redist" => Some(VC_REDIST_URL),
        "nvidia_driver" => Some(NVIDIA_DRIVER_URL),
        "webview2" => Some(WEBVIEW2_URL),
        _ => None,
    }
}

/// Reads the `pv` value out of `reg query <key> /v pv` output.
pub fn parse_reg_pv(output: &str) -> Option<String> {
    output.lines().find_map(|line| {
        let mut parts = line.split_whitespace();
        match (parts.next(), parts.next(), parts.next()) {
            (Some(name), Some("REG_SZ"), Some(v)) if name.eq_ignore_ascii_case("pv") => Some(v.to_string()),
            _ => None,
        }
    })
}

/// Microsoft: installed only when the version is greater than 0.0.0.0.
pub fn webview2_version_valid(v: &str) -> bool {
    let parts: Vec<&str> = v.trim().split('.').collect();
    !parts.is_empty()
        && parts.iter().all(|p| p.parse::<u64>().is_ok())
        && parts.iter().any(|p| p.parse::<u64>().unwrap_or(0) > 0)
}

/// "610.88" (nvidia-smi) -> (610, 88)
pub fn parse_nvidia_version(s: &str) -> Option<(u32, u32)> {
    let (a, b) = s.trim().split_once('.')?;
    Some((a.parse().ok()?, b.get(..2)?.parse().ok()?))
}

/// Windows driver version "32.0.15.6188" -> NVIDIA version (561, 88): the last
/// five digits of the final two fields.
pub fn nvidia_from_windows_driver(s: &str) -> Option<(u32, u32)> {
    let parts: Vec<&str> = s.trim().split('.').collect();
    if parts.len() != 4 || !parts.iter().all(|p| p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty()) {
        return None;
    }
    let tail = format!("{}{:0>4}", parts[2], parts[3]);
    let digits = tail.get(tail.len().checked_sub(5)?..)?;
    Some((digits[..3].parse().ok()?, digits[3..].parse().ok()?))
}

#[cfg(target_os = "windows")]
fn hidden(exe: &str) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    let mut c = std::process::Command::new(crate::python_env::system32(exe));
    c.creation_flags(0x08000000);
    c
}

#[cfg(target_os = "windows")]
pub fn webview2_installed() -> bool {
    let keys = [
        format!(r"HKLM\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{WEBVIEW2_GUID}"),
        format!(r"HKCU\Software\Microsoft\EdgeUpdate\Clients\{WEBVIEW2_GUID}"),
        format!(r"HKLM\SOFTWARE\Microsoft\EdgeUpdate\Clients\{WEBVIEW2_GUID}"),
    ];
    keys.iter().any(|key| {
        hidden("reg.exe")
            .args(["query", key, "/v", "pv"])
            .output()
            .ok()
            .and_then(|o| parse_reg_pv(&String::from_utf8_lossy(&o.stdout)))
            .is_some_and(|v| webview2_version_valid(&v))
    })
}

#[cfg(target_os = "windows")]
pub fn gather() -> Facts {
    let system32 = std::env::var_os("SystemRoot")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "C:\\Windows".into())
        .join("System32");
    let nvidia = crate::gpu::detect_gpus().into_iter().find(|g| g.vendor == "NVIDIA");
    let smi_version = hidden("nvidia-smi.exe")
        .args(["--query-gpu=driver_version", "--format=csv,noheader"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8_lossy(&o.stdout).lines().next().and_then(parse_nvidia_version));
    Facts {
        vc_runtime: VC_RUNTIME_DLLS.iter().all(|d| system32.join(d).exists()),
        nvidia_gpu: nvidia.is_some(),
        nvcuda: system32.join("nvcuda.dll").exists(),
        nvidia_driver: smi_version
            .or_else(|| nvidia.and_then(|g| nvidia_from_windows_driver(&g.driver_version))),
    }
}

#[cfg(not(target_os = "windows"))]
pub fn webview2_installed() -> bool {
    true
}

#[cfg(not(target_os = "windows"))]
pub fn gather() -> Facts {
    Facts { vc_runtime: true, ..Default::default() }
}

/// Native message box, usable before any webview exists.
#[cfg(target_os = "windows")]
pub fn show_blocking_error(title: &str, text: &str) {
    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(hwnd: *mut core::ffi::c_void, text: *const u16, caption: *const u16, utype: u32) -> i32;
    }
    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let (t, c) = (wide(text), wide(title));
    // MB_OK | MB_ICONERROR
    unsafe { MessageBoxW(std::ptr::null_mut(), t.as_ptr(), c.as_ptr(), 0x10) };
}

#[cfg(not(target_os = "windows"))]
pub fn show_blocking_error(title: &str, text: &str) {
    eprintln!("{title}: {text}");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok_facts() -> Facts {
        Facts { vc_runtime: true, nvidia_gpu: true, nvcuda: true, nvidia_driver: Some((610, 88)) }
    }

    fn ids(f: &Facts) -> Vec<&'static str> {
        evaluate(f).iter().map(|i| i.id).collect()
    }

    #[test]
    fn healthy_machine_has_no_issues() {
        assert!(evaluate(&ok_facts()).is_empty());
    }

    #[test]
    fn missing_vc_runtime_is_reported() {
        assert_eq!(ids(&Facts { vc_runtime: false, ..ok_facts() }), ["vc_redist"]);
    }

    #[test]
    fn nvidia_gpu_without_driver_is_reported() {
        let f = Facts { nvcuda: false, nvidia_driver: None, ..ok_facts() };
        let issues = evaluate(&f);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].id, "nvidia_driver");
        assert!(issues[0].detail.contains("551.61"), "{}", issues[0].detail);
    }

    #[test]
    fn old_driver_is_reported_with_its_version() {
        let issues = evaluate(&Facts { nvidia_driver: Some((551, 52)), ..ok_facts() });
        assert_eq!(issues.len(), 1);
        assert!(issues[0].title.contains("551.52"), "{}", issues[0].title);
    }

    #[test]
    fn minimum_driver_is_accepted() {
        assert!(evaluate(&Facts { nvidia_driver: Some((551, 61)), ..ok_facts() }).is_empty());
    }

    #[test]
    fn unknown_driver_version_is_not_flagged() {
        assert!(evaluate(&Facts { nvidia_driver: None, ..ok_facts() }).is_empty());
    }

    #[test]
    fn no_nvidia_gpu_means_no_driver_check() {
        assert!(evaluate(&Facts { nvidia_gpu: false, nvcuda: false, nvidia_driver: None, ..ok_facts() }).is_empty());
    }

    #[test]
    fn only_known_links_open() {
        for issue in evaluate(&Facts::default()).iter().chain(evaluate(&Facts { nvidia_gpu: true, ..Default::default() }).iter()) {
            assert_eq!(link_for(issue.id), Some(issue.url));
        }
        assert_eq!(link_for("https://evil.example"), None);
        assert_eq!(link_for(""), None);
    }

    #[test]
    fn parses_reg_query_output() {
        let out = "\r\nHKEY_LOCAL_MACHINE\\SOFTWARE\\WOW6432Node\\Microsoft\\EdgeUpdate\\Clients\\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}\r\n    pv    REG_SZ    158.0.4370.45\r\n\r\n";
        assert_eq!(parse_reg_pv(out).as_deref(), Some("158.0.4370.45"));
        assert_eq!(parse_reg_pv("ERROR: The system was unable to find the specified registry key or value."), None);
        assert_eq!(parse_reg_pv("    pv    REG_SZ    \r\n"), None);
    }

    #[test]
    fn webview2_version_rules_follow_microsoft() {
        assert!(webview2_version_valid("158.0.4370.45"));
        assert!(!webview2_version_valid("0.0.0.0"));
        assert!(!webview2_version_valid(""));
        assert!(!webview2_version_valid("null"));
    }

    #[test]
    fn parses_nvidia_smi_version() {
        assert_eq!(parse_nvidia_version("610.88"), Some((610, 88)));
        assert_eq!(parse_nvidia_version(" 551.61\r"), Some((551, 61)));
        assert_eq!(parse_nvidia_version("NVIDIA-SMI has failed"), None);
    }

    #[test]
    fn converts_windows_driver_version() {
        assert_eq!(nvidia_from_windows_driver("32.0.15.6188"), Some((561, 88)));
        assert_eq!(nvidia_from_windows_driver("31.0.15.5161"), Some((551, 61)));
        // Observed on this machine: Win32_VideoController 32.0.16.1088, nvidia-smi 610.88.
        assert_eq!(nvidia_from_windows_driver("32.0.16.1088"), Some((610, 88)));
        assert_eq!(nvidia_from_windows_driver("abc"), None);
        assert_eq!(nvidia_from_windows_driver("1.2.3"), None);
    }
}
