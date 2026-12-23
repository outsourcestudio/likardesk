use serde::Serialize;
use sysinfo::System;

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

    let (recommended_mode, recommendation_reason) = if total_ram_gb >= 14.0 {
        (
            "full".to_string(),
            format!(
                "Виявлено {:.1} ГБ RAM ({} ядер) — ПК підходить для обох моделей: швидкий пошук (1.4 ГБ) + ІІ-синтез MedGemma 2 (7.5 ГБ).",
                total_ram_gb, cpu_cores
            ),
        )
    } else {
        (
            "light".to_string(),
            format!(
                "Виявлено {:.1} ГБ RAM ({} ядер) — рекомендовано легкий режим: миттєвий пошук цитат EmbeddingGemma (1.4 ГБ, 0% галюцинацій).",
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
