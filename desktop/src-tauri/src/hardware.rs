use crate::ui_text::UiText;
use serde::Serialize;
use std::path::Path;
use sysinfo::{Disks, System};

#[derive(Debug, Clone, Serialize)]
pub struct HardwareInfo {
    pub os: String,
    pub arch: String,
    pub total_ram_gb: f64,
    pub cpu_cores: usize,
    pub advice: UiText,
}

pub fn detect_hardware() -> HardwareInfo {
    let mut sys = System::new();
    sys.refresh_memory();
    let total_ram_gb = (sys.total_memory() as f64) / (1024.0 * 1024.0 * 1024.0);
    let cpu_cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);

    let advice = if total_ram_gb >= 30.0 {
        "hw_advice_large"
    } else if total_ram_gb >= 14.0 {
        "hw_advice_full"
    } else {
        "hw_advice_light"
    };

    HardwareInfo {
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        total_ram_gb: (total_ram_gb * 10.0).round() / 10.0,
        cpu_cores,
        advice: UiText::new(advice),
    }
}

/// Returns available disk space (GB) on the volume hosting `target_path`.
pub fn disk_free_gb(target_path: &Path) -> f64 {
    let disks = Disks::new_with_refreshed_list();
    let probe = if target_path.exists() {
        target_path.canonicalize().unwrap_or_else(|_| target_path.to_path_buf())
    } else {
        target_path
            .parent()
            .and_then(|p| p.canonicalize().ok())
            .unwrap_or_else(|| target_path.to_path_buf())
    };

    let mut best_len = 0usize;
    let mut best_avail: Option<u64> = None;

    for disk in disks.list() {
        let mp = disk.mount_point();
        if probe.starts_with(mp) {
            let len = mp.as_os_str().len();
            if len >= best_len {
                best_len = len;
                best_avail = Some(disk.available_space());
            }
        }
    }

    let bytes = best_avail
        .or_else(|| disks.list().first().map(|d| d.available_space()))
        .unwrap_or(0);
    let gb = (bytes as f64) / (1024.0 * 1024.0 * 1024.0);
    (gb * 10.0).round() / 10.0
}
