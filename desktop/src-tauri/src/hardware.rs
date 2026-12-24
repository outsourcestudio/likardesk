use serde::Serialize;
use std::path::Path;
use sysinfo::{Disks, System};

#[derive(Debug, Clone, Serialize)]
pub struct HardwareInfo {
    pub os: String,
    pub arch: String,
    pub total_ram_gb: f64,
    pub cpu_cores: usize,
    pub recommended_mode: String,
    pub recommendation_reason: String,
}

pub fn detect_hardware() -> HardwareInfo {
    let mut sys = System::new();
    sys.refresh_memory();
    let total_ram_gb = (sys.total_memory() as f64) / (1024.0 * 1024.0 * 1024.0);
    let cpu_cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);

    let (recommended_mode, recommendation_reason) = if total_ram_gb >= 30.0 {
        (
            "full".to_string(),
            format!(
                "{:.1} GB RAM ({} cores) — ready for Combined + Chat with MedGemma 2 E4B (7.5 GB) or MedGemma 2 26B (19 GB).",
                total_ram_gb, cpu_cores
            ),
        )
    } else if total_ram_gb >= 14.0 {
        (
            "full".to_string(),
            format!(
                "{:.1} GB RAM ({} cores) — recommended for Combined mode: EmbeddingGemma (1.4 GB) + MedGemma 2 E4B (7.5 GB).",
                total_ram_gb, cpu_cores
            ),
        )
    } else {
        (
            "light".to_string(),
            format!(
                "{:.1} GB RAM ({} cores) — Light mode recommended: EmbeddingGemma Citation Search (1.4 GB, 0% hallucinations).",
                total_ram_gb, cpu_cores
            ),
        )
    };

    HardwareInfo {
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        total_ram_gb: (total_ram_gb * 10.0).round() / 10.0,
        cpu_cores,
        recommended_mode,
        recommendation_reason,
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
