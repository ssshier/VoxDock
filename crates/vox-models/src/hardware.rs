use serde::{Deserialize, Serialize};
use vox_core::{ComputeBackend, ModelKind, ModelSpec};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HardwareProfile {
    pub preferred_backend: ComputeBackend,
    pub available_vram_mb: u64,
    pub cpu_cores: usize,
}

impl HardwareProfile {
    pub fn detect() -> Self {
        let cpu_cores = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);

        #[cfg(target_os = "macos")]
        let (preferred_backend, available_vram_mb) = (ComputeBackend::Metal, 12_288);

        #[cfg(target_os = "windows")]
        let (preferred_backend, available_vram_mb) = Self::detect_windows_compute();

        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        let (preferred_backend, available_vram_mb) = (ComputeBackend::Cpu, 4_096);

        Self {
            preferred_backend,
            available_vram_mb,
            cpu_cores,
        }
    }

    #[cfg(target_os = "windows")]
    fn detect_windows_compute() -> (ComputeBackend, u64) {
        if Self::has_windows_cuda_runtime() {
            (ComputeBackend::Cuda, 8_192)
        } else {
            (ComputeBackend::Cpu, 4_096)
        }
    }

    #[cfg(target_os = "windows")]
    fn has_windows_cuda_runtime() -> bool {
        if std::env::var_os("CUDA_PATH").is_some() {
            return true;
        }
        let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
        std::path::Path::new(&system_root)
            .join("System32")
            .join("nvcuda.dll")
            .is_file()
    }

    /// Picks the highest-capability model of `kind` that fits within `available_vram_mb`.
    pub fn recommend_model<'a>(
        &self,
        models: &'a [ModelSpec],
        kind: ModelKind,
    ) -> Option<&'a ModelSpec> {
        models
            .iter()
            .filter(|m| m.kind == kind && m.min_vram_mb <= self.available_vram_mb)
            .max_by_key(|m| m.min_vram_mb)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::ModelManifest;

    #[test]
    fn recommends_asr_and_custom_polish_llm_based_on_vram() {
        let manifest = ModelManifest::bundled().unwrap();

        let high = HardwareProfile {
            preferred_backend: ComputeBackend::Metal,
            available_vram_mb: 8_192,
            cpu_cores: 10,
        };
        assert_eq!(
            high.recommend_model(&manifest.models, ModelKind::Asr)
                .map(|m| m.id.as_str()),
            Some("qwen3-asr-1.7b")
        );
        assert_eq!(
            high.recommend_model(&manifest.models, ModelKind::Llm)
                .map(|m| m.id.as_str()),
            Some("voxdock-polish-qwen3-1.7b")
        );

        let low = HardwareProfile {
            preferred_backend: ComputeBackend::Cpu,
            available_vram_mb: 1_024,
            cpu_cores: 4,
        };
        assert!(
            low.recommend_model(&manifest.models, ModelKind::Asr)
                .is_some_and(|m| m.engine_family == "tinyasr")
        );
        assert_eq!(
            low.recommend_model(&manifest.models, ModelKind::Llm)
                .map(|m| m.id.as_str()),
            Some("voxdock-polish-qwen3-0.6b")
        );
    }
}
