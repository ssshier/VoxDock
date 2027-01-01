use vox_core::{AudioFormat, PcmBuffer};

/// Downmixes multi-channel audio to mono and resamples linearly to 16 kHz for ASR/VAD.
pub fn to_16k_mono(input: &PcmBuffer) -> PcmBuffer {
    let mono = downmix_to_mono(&input.samples, input.format.channels);
    let resampled = resample_linear(&mono, input.format.sample_rate, 16_000);
    PcmBuffer {
        format: AudioFormat::ASR_16K_MONO,
        samples: resampled,
    }
}

pub fn downmix_to_mono(samples: &[f32], channels: u16) -> Vec<f32> {
    let ch = usize::from(channels.max(1));
    if ch == 1 {
        return samples.to_vec();
    }
    let frames = samples.len() / ch;
    let mut mono = Vec::with_capacity(frames);
    let scale = 1.0 / ch as f32;
    for frame in samples.chunks_exact(ch) {
        let sum: f32 = frame.iter().sum();
        mono.push(sum * scale);
    }
    mono
}

pub fn resample_linear(samples: &[f32], src_rate: u32, dst_rate: u32) -> Vec<f32> {
    if samples.is_empty() || src_rate == 0 || dst_rate == 0 || src_rate == dst_rate {
        return samples.to_vec();
    }
    let ratio = src_rate as f64 / dst_rate as f64;
    let out_len = ((samples.len() as f64) / ratio).round().max(1.0) as usize;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let src_pos = i as f64 * ratio;
        let idx = src_pos.floor() as usize;
        let frac = (src_pos - idx as f64) as f32;
        let a = samples.get(idx).copied().unwrap_or(0.0);
        let b = samples.get(idx + 1).copied().unwrap_or(a);
        out.push(a + (b - a) * frac);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downmixes_stereo_48k_to_mono_16k() {
        let mut stereo_48k = Vec::with_capacity(48_000 * 2);
        for _ in 0..48_000 {
            stereo_48k.push(0.4);
            stereo_48k.push(0.8);
        }
        let buf = PcmBuffer {
            format: AudioFormat {
                sample_rate: 48_000,
                channels: 2,
            },
            samples: stereo_48k,
        };
        let out = to_16k_mono(&buf);
        assert_eq!(out.format, AudioFormat::ASR_16K_MONO);
        assert_eq!(out.samples.len(), 16_000);
        assert!((out.samples[0] - 0.6).abs() < 1e-4);
    }
}
