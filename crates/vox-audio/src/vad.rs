use vox_core::PcmBuffer;

#[derive(Debug, Clone, Copy)]
pub struct VadConfig {
    pub frame_ms: usize,
    pub rms_threshold: f32,
    pub pad_frames: usize,
}

impl Default for VadConfig {
    fn default() -> Self {
        Self {
            frame_ms: 30,
            rms_threshold: 0.008,
            pad_frames: 8,
        }
    }
}

/// Trims leading and trailing silence from 16 kHz mono audio while keeping padding frames.
pub fn trim_silence(input: &PcmBuffer, cfg: VadConfig) -> PcmBuffer {
    if input.samples.is_empty() || input.format.sample_rate == 0 {
        return input.clone();
    }
    let frame_len = ((input.format.sample_rate as usize) * cfg.frame_ms / 1_000).max(1);
    let total_frames = input.samples.len().div_ceil(frame_len);

    let mut first_active: Option<usize> = None;
    let mut last_active: Option<usize> = None;

    for idx in 0..total_frames {
        let start = idx * frame_len;
        let end = (start + frame_len).min(input.samples.len());
        let slice = &input.samples[start..end];
        let rms = frame_rms(slice);
        if rms >= cfg.rms_threshold {
            if first_active.is_none() {
                first_active = Some(idx);
            }
            last_active = Some(idx);
        }
    }

    let (Some(first), Some(last)) = (first_active, last_active) else {
        return PcmBuffer {
            format: input.format,
            samples: Vec::new(),
        };
    };

    let start_frame = first.saturating_sub(cfg.pad_frames);
    let end_frame = (last + 1 + cfg.pad_frames).min(total_frames);
    let start_sample = start_frame * frame_len;
    let end_sample = (end_frame * frame_len).min(input.samples.len());

    PcmBuffer {
        format: input.format,
        samples: input.samples[start_sample..end_sample].to_vec(),
    }
}

fn frame_rms(slice: &[f32]) -> f32 {
    if slice.is_empty() {
        return 0.0;
    }
    let sum_sq: f32 = slice.iter().map(|s| s * s).sum();
    (sum_sq / slice.len() as f32).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::AudioFormat;

    #[test]
    fn trims_leading_and_trailing_silence_preserving_speech() {
        let mut samples = vec![0.0; 16_000]; // 1s silence
        samples.extend(vec![0.25; 8_000]); // 0.5s speech
        samples.extend(vec![0.0; 16_000]); // 1s silence

        let input = PcmBuffer {
            format: AudioFormat::ASR_16K_MONO,
            samples,
        };
        let trimmed = trim_silence(&input, VadConfig::default());
        assert!(trimmed.samples.len() >= 8_000);
        assert!(trimmed.samples.len() < 16_000);
    }

    #[test]
    fn returns_empty_buffer_for_pure_silence() {
        let input = PcmBuffer {
            format: AudioFormat::ASR_16K_MONO,
            samples: vec![0.0; 16_000],
        };
        let trimmed = trim_silence(&input, VadConfig::default());
        assert!(trimmed.samples.is_empty());
    }
}
