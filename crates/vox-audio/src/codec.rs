use std::fs;
use std::path::Path;
use vox_core::{AudioFormat, PcmBuffer, VoxError, VoxErrorKind, VoxResult};

/// Encodes mono/interleaved f32 PCM samples (`[-1.0, 1.0]`) into a 16-bit PCM RIFF/WAVE file.
pub fn encode_wav_pcm16(buffer: &PcmBuffer) -> VoxResult<Vec<u8>> {
    let channels = buffer.format.channels.max(1);
    let sample_rate = buffer.format.sample_rate.max(8_000);
    let bits_per_sample: u16 = 16;
    let byte_rate = sample_rate * u32::from(channels) * u32::from(bits_per_sample / 8);
    let block_align = channels * (bits_per_sample / 8);
    let data_bytes = (buffer.samples.len() * 2) as u32;
    let riff_chunk_size = 36u32.saturating_add(data_bytes);

    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_chunk_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM integer
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&bits_per_sample.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());

    for &sample in &buffer.samples {
        let clamped = sample.clamp(-1.0, 1.0);
        let scaled = (clamped * f32::from(i16::MAX)).round() as i16;
        out.extend_from_slice(&scaled.to_le_bytes());
    }
    Ok(out)
}

/// Writes a `PcmBuffer` to a `.wav` file on disk (creating parent directories if needed).
pub fn write_wav_file(path: &Path, buffer: &PcmBuffer) -> VoxResult<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let bytes = encode_wav_pcm16(buffer)?;
    fs::write(path, bytes)?;
    Ok(())
}

/// Decodes a 16-bit PCM or 32-bit IEEE float RIFF/WAVE byte slice into mono `f32` `PcmBuffer`.
pub fn decode_wav_mono(bytes: &[u8]) -> VoxResult<PcmBuffer> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(VoxError::new(
            VoxErrorKind::InvalidInput,
            "invalid WAV header (expected RIFF/WAVE)",
        ));
    }

    let mut pos = 12usize;
    let mut audio_format: Option<u16> = None;
    let mut channels: Option<u16> = None;
    let mut sample_rate: Option<u32> = None;
    let mut bits_per_sample: Option<u16> = None;
    let mut data_slice: Option<&[u8]> = None;

    while pos + 8 <= bytes.len() {
        let chunk_id = &bytes[pos..pos + 4];
        let chunk_size = u32::from_le_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        let data_start = pos + 8;
        let data_end = data_start.saturating_add(chunk_size).min(bytes.len());

        if chunk_id == b"fmt " && data_end - data_start >= 16 {
            audio_format = Some(u16::from_le_bytes([bytes[data_start], bytes[data_start + 1]]));
            channels = Some(u16::from_le_bytes([
                bytes[data_start + 2],
                bytes[data_start + 3],
            ]));
            sample_rate = Some(u32::from_le_bytes([
                bytes[data_start + 4],
                bytes[data_start + 5],
                bytes[data_start + 6],
                bytes[data_start + 7],
            ]));
            bits_per_sample = Some(u16::from_le_bytes([
                bytes[data_start + 14],
                bytes[data_start + 15],
            ]));
        } else if chunk_id == b"data" {
            data_slice = Some(&bytes[data_start..data_end]);
        }

        // RIFF chunks are word-aligned (padded to even byte boundary).
        let advance = chunk_size + (chunk_size % 2);
        pos = data_start.saturating_add(advance);
    }

    let fmt = audio_format.ok_or_else(|| {
        VoxError::new(VoxErrorKind::InvalidInput, "WAV missing fmt chunk")
    })?;
    let ch = channels.unwrap_or(1).max(1) as usize;
    let sr = sample_rate.unwrap_or(16_000);
    let bps = bits_per_sample.unwrap_or(16);
    let raw = data_slice.ok_or_else(|| {
        VoxError::new(VoxErrorKind::InvalidInput, "WAV missing data chunk")
    })?;

    let interleaved: Vec<f32> = match (fmt, bps) {
        (1, 16) => raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| f32::from(i16::from_le_bytes(*c)) / 32768.0)
            .collect(),
        (3, 32) => raw
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| f32::from_le_bytes(*c).clamp(-1.0, 1.0))
            .collect(),
        _ => {
            return Err(VoxError::new(
                VoxErrorKind::InvalidInput,
                format!("unsupported WAV format={fmt} bits_per_sample={bps}"),
            ));
        }
    };

    let mono = if ch == 1 {
        interleaved
    } else {
        interleaved
            .chunks(ch)
            .map(|frame| frame.iter().copied().sum::<f32>() / frame.len() as f32)
            .collect()
    };

    Ok(PcmBuffer {
        format: AudioFormat {
            sample_rate: sr,
            channels: 1,
        },
        samples: mono,
    })
}

/// Reads and decodes a local `.wav` file into mono `f32` PCM.
pub fn read_wav_file(path: &Path) -> VoxResult<PcmBuffer> {
    let bytes = fs::read(path)?;
    decode_wav_mono(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_pcm16_round_trips_mono_samples() {
        let buf = PcmBuffer {
            format: AudioFormat::TTS_24K_MONO,
            samples: vec![0.0, 0.5, -0.5, 0.25, -0.25],
        };
        let encoded = encode_wav_pcm16(&buf).unwrap();
        let decoded = decode_wav_mono(&encoded).unwrap();
        assert_eq!(decoded.format, AudioFormat::TTS_24K_MONO);
        assert_eq!(decoded.samples.len(), buf.samples.len());
        for (a, b) in buf.samples.iter().zip(decoded.samples.iter()) {
            assert!((a - b).abs() < 0.001, "expected {a}, got {b}");
        }
    }

    #[test]
    fn wav_decoder_downmixes_stereo_and_rejects_bad_header() {
        let stereo = PcmBuffer {
            format: AudioFormat {
                sample_rate: 16_000,
                channels: 2,
            },
            samples: vec![0.5, -0.5, 0.4, 0.4],
        };
        let encoded = encode_wav_pcm16(&stereo).unwrap();
        let mono = decode_wav_mono(&encoded).unwrap();
        assert_eq!(mono.format.channels, 1);
        assert_eq!(mono.samples.len(), 2);
        assert!(mono.samples[0].abs() < 0.001);
        assert!((mono.samples[1] - 0.4).abs() < 0.001);

        let err = decode_wav_mono(b"not-a-wav").unwrap_err();
        assert_eq!(err.kind, VoxErrorKind::InvalidInput);
    }
}
