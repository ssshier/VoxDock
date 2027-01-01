use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioFormat {
    pub sample_rate: u32,
    pub channels: u16,
}

impl AudioFormat {
    pub const ASR_16K_MONO: Self = Self {
        sample_rate: 16_000,
        channels: 1,
    };

    pub const TTS_24K_MONO: Self = Self {
        sample_rate: 24_000,
        channels: 1,
    };
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PcmBuffer {
    pub format: AudioFormat,
    /// Interleaved f32 PCM samples in [-1.0, 1.0].
    pub samples: Vec<f32>,
}

impl PcmBuffer {
    pub fn duration_ms(&self) -> u64 {
        if self.format.sample_rate == 0 || self.format.channels == 0 {
            return 0;
        }
        let frames = self.samples.len() as u64 / u64::from(self.format.channels);
        frames.saturating_mul(1_000) / u64::from(self.format.sample_rate)
    }

    pub fn rms(&self) -> f32 {
        if self.samples.is_empty() {
            return 0.0;
        }
        let sum_sq: f32 = self.samples.iter().map(|s| s * s).sum();
        (sum_sq / self.samples.len() as f32).sqrt()
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct LevelMeter {
    pub rms: f32,
    pub peak: f32,
    pub speech_detected: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AudioExportFormat {
    Wav,
    Mp3,
    Flac,
}
