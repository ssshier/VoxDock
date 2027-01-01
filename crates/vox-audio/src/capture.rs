use crate::resample::to_16k_mono;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use vox_core::{AudioFormat, LevelMeter, PcmBuffer, VoxError, VoxErrorKind, VoxResult};

/// Live microphone capture session backed by `cpal`.
pub struct CaptureSession {
    _stream: cpal::Stream,
    source_format: AudioFormat,
    samples: Arc<Mutex<Vec<f32>>>,
    latest_meter: Arc<Mutex<LevelMeter>>,
}

impl CaptureSession {
    pub fn start_default() -> VoxResult<Self> {
        let host = cpal::default_host();
        let device = host.default_input_device().ok_or_else(|| {
            VoxError::new(
                VoxErrorKind::AudioDeviceUnavailable,
                "no default microphone input device found",
            )
        })?;
        let config = device.default_input_config().map_err(|e| {
            VoxError::new(VoxErrorKind::AudioDeviceUnavailable, e.to_string())
        })?;

        let source_format = AudioFormat {
            sample_rate: config.sample_rate().0,
            channels: config.channels(),
        };
        let samples = Arc::new(Mutex::new(Vec::<f32>::with_capacity(16_000 * 10)));
        let latest_meter = Arc::new(Mutex::new(LevelMeter::default()));

        let buf_clone = Arc::clone(&samples);
        let meter_clone = Arc::clone(&latest_meter);

        let stream = device
            .build_input_stream(
                &config.into(),
                move |data: &[f32], _| {
                    let meter = compute_level_meter(data);
                    if let Ok(mut guard) = meter_clone.lock() {
                        *guard = meter;
                    }
                    if let Ok(mut guard) = buf_clone.lock() {
                        guard.extend_from_slice(data);
                    }
                },
                |_err| {},
                None,
            )
            .map_err(|e| VoxError::new(VoxErrorKind::AudioDeviceUnavailable, e.to_string()))?;

        stream
            .play()
            .map_err(|e| VoxError::new(VoxErrorKind::AudioDeviceUnavailable, e.to_string()))?;

        Ok(Self {
            _stream: stream,
            source_format,
            samples,
            latest_meter,
        })
    }

    pub fn current_meter(&self) -> LevelMeter {
        self.latest_meter
            .lock()
            .map(|m| *m)
            .unwrap_or_default()
    }

    /// Stops capture and returns audio normalized to 16 kHz mono PCM.
    pub fn finish_16k_mono(self) -> PcmBuffer {
        let raw = self
            .samples
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default();
        let input = PcmBuffer {
            format: self.source_format,
            samples: raw,
        };
        to_16k_mono(&input)
    }
}

enum CaptureCommand {
    Finish(mpsc::Sender<PcmBuffer>),
    Cancel,
}

/// `Send + Sync` handle wrapping a `CaptureSession` owned on a dedicated audio thread,
/// avoiding platform `!Send` restrictions on `cpal::Stream`.
pub struct CaptureHandle {
    meter: Arc<Mutex<LevelMeter>>,
    cmd_tx: Option<mpsc::Sender<CaptureCommand>>,
    join: Option<thread::JoinHandle<()>>,
}

impl CaptureHandle {
    pub fn start_default() -> VoxResult<Self> {
        let (init_tx, init_rx) = mpsc::channel::<VoxResult<Arc<Mutex<LevelMeter>>>>();
        let (cmd_tx, cmd_rx) = mpsc::channel::<CaptureCommand>();

        let join = thread::Builder::new()
            .name("vox-audio-capture".to_string())
            .spawn(move || {
                let session = match CaptureSession::start_default() {
                    Ok(s) => {
                        let _ = init_tx.send(Ok(Arc::clone(&s.latest_meter)));
                        s
                    }
                    Err(err) => {
                        let _ = init_tx.send(Err(err));
                        return;
                    }
                };

                match cmd_rx.recv() {
                    Ok(CaptureCommand::Finish(reply)) => {
                        // Drain trailing audio still in OS/Bluetooth capture buffers so
                        // syllables spoken right before stopping are not clipped.
                        thread::sleep(std::time::Duration::from_millis(220));
                        let pcm = session.finish_16k_mono();
                        let _ = reply.send(pcm);
                    }
                    Ok(CaptureCommand::Cancel) | Err(_) => {
                        drop(session);
                    }
                }
            })
            .map_err(|err| {
                VoxError::new(
                    VoxErrorKind::AudioDeviceUnavailable,
                    format!("failed to spawn capture thread: {err}"),
                )
            })?;

        let meter = init_rx.recv().map_err(|_| {
            VoxError::new(
                VoxErrorKind::AudioDeviceUnavailable,
                "audio capture thread exited unexpectedly",
            )
        })??;

        Ok(Self {
            meter,
            cmd_tx: Some(cmd_tx),
            join: Some(join),
        })
    }

    pub fn current_meter(&self) -> LevelMeter {
        self.meter.lock().map(|m| *m).unwrap_or_default()
    }

    pub fn finish_16k_mono(mut self) -> PcmBuffer {
        let (reply_tx, reply_rx) = mpsc::channel();
        if let Some(tx) = self.cmd_tx.take() {
            let _ = tx.send(CaptureCommand::Finish(reply_tx));
        }
        let pcm = reply_rx.recv().unwrap_or(PcmBuffer {
            format: AudioFormat::ASR_16K_MONO,
            samples: Vec::new(),
        });
        if let Some(handle) = self.join.take() {
            let _ = handle.join();
        }
        pcm
    }
}

impl Drop for CaptureHandle {
    fn drop(&mut self) {
        if let Some(tx) = self.cmd_tx.take() {
            let _ = tx.send(CaptureCommand::Cancel);
        }
        if let Some(handle) = self.join.take() {
            let _ = handle.join();
        }
    }
}

pub fn compute_level_meter(samples: &[f32]) -> LevelMeter {
    if samples.is_empty() {
        return LevelMeter::default();
    }
    let mut sum_sq = 0.0f32;
    let mut peak = 0.0f32;
    for &s in samples {
        let abs = s.abs();
        if abs > peak {
            peak = abs;
        }
        sum_sq += s * s;
    }
    let rms = (sum_sq / samples.len() as f32).sqrt();
    LevelMeter {
        rms,
        peak,
        speech_detected: rms > 0.015,
    }
}
