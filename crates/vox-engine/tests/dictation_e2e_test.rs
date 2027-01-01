use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tempfile::tempdir;
use vox_core::{
    AppSettings, AudioFormat, ComputeBackend, DictationMode, LevelMeter, ModelKind, PcmBuffer,
    VoxResult, WorkerResponse,
};
use vox_engine::dictation::{
    AudioRecorder, AudioRecorderFactory, DictationEvent, DictationState, LiveDictationController,
};
use vox_engine::{EngineEvent, VoxEngine, VoxEngineConfig};
use vox_os::ClipboardBackend;
use vox_os::fake::{FakeClipboard, FakePasteSimulator};
use vox_store::VoxStore;

fn worker_binary_path() -> PathBuf {
    let target_dir = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .and_then(|p| p.parent())
                .expect("workspace root")
                .join("target")
        });
    let name = if cfg!(windows) {
        "vox-worker.exe"
    } else {
        "vox-worker"
    };
    target_dir.join("debug").join(name)
}

struct SyntheticRecorder {
    samples: Vec<f32>,
}

impl AudioRecorder for SyntheticRecorder {
    fn current_meter(&self) -> LevelMeter {
        LevelMeter {
            rms: 0.28,
            peak: 0.62,
            speech_detected: true,
        }
    }

    fn finish_16k_mono(self: Box<Self>) -> PcmBuffer {
        PcmBuffer {
            format: AudioFormat::ASR_16K_MONO,
            samples: self.samples,
        }
    }
}

struct SyntheticRecorderFactory;

impl AudioRecorderFactory for SyntheticRecorderFactory {
    fn start_recording(&self) -> VoxResult<Box<dyn AudioRecorder>> {
        let mut samples = vec![0.0; 3_200];
        samples.extend(vec![0.35; 8_000]);
        samples.extend(vec![0.0; 3_200]);
        Ok(Box::new(SyntheticRecorder { samples }))
    }
}

#[tokio::test]
async fn real_worker_subprocess_dictation_and_crash_recovery() {
    let worker_bin = worker_binary_path();
    assert!(
        worker_bin.exists(),
        "expected vox-worker binary at {}",
        worker_bin.display()
    );

    let data_dir = tempdir().unwrap();
    let store = VoxStore::open_in_memory().unwrap();
    let engine = VoxEngine::new(
        VoxEngineConfig {
            worker_binary: worker_bin,
            data_dir: data_dir.path().to_path_buf(),
            settings: AppSettings::default(),
        },
        store,
    );

    // 1. Lazy start & Ping
    let pong = engine.ping_worker().await.unwrap();
    assert!(matches!(pong, WorkerResponse::Pong { .. }));

    // 2. Load deterministic mock-asr model inside isolated worker
    let loaded = engine
        .load_model("mock-asr", ModelKind::Asr, ComputeBackend::Cpu, None)
        .await
        .unwrap();
    assert!(matches!(loaded, WorkerResponse::ModelLoaded { .. }));

    // 3. Full dictation pipeline: VAD trim -> Worker ASR -> Clipboard snapshot/restore -> SQLite
    let mut samples = vec![0.0; 4_800];
    samples.extend(vec![0.3; 8_000]);
    samples.extend(vec![0.0; 4_800]);
    let audio = PcmBuffer {
        format: AudioFormat::ASR_16K_MONO,
        samples,
    };

    let cb = FakeClipboard::with_initial("user-copied-snippet");
    let paster = FakePasteSimulator::new();

    let result = engine
        .process_dictation_audio("mock-asr", audio, &cb, &paster)
        .await
        .unwrap();
    assert!(result.text.contains("mock-asr"));
    assert_eq!(paster.paste_count(), 1);
    assert_eq!(
        cb.read_text().unwrap().as_deref(),
        Some("user-copied-snippet")
    );
    assert_eq!(engine.list_history(10).unwrap().len(), 1);

    // 4. Simulate worker crash/kill and verify clean auto-restart on next request
    engine.kill_worker_for_test().await;
    let recovered = engine.ping_worker().await.unwrap();
    assert!(matches!(recovered, WorkerResponse::Pong { .. }));

    engine.shutdown().await;
}

#[tokio::test]
async fn live_dictation_controller_emits_waveform_and_completes_hotkey_cycle() {
    let worker_bin = worker_binary_path();
    let data_dir = tempdir().unwrap();
    let store = VoxStore::open_in_memory().unwrap();
    let settings = AppSettings {
        active_asr_model: "mock-asr".into(),
        dictation_mode: DictationMode::PushToTalk,
        paste_restore_delay_ms: 0,
        ..AppSettings::default()
    };

    let engine = Arc::new(VoxEngine::new(
        VoxEngineConfig {
            worker_binary: worker_bin,
            data_dir: data_dir.path().to_path_buf(),
            settings,
        },
        store,
    ));
    let mut rx = engine.subscribe();

    let cb = Arc::new(FakeClipboard::with_initial("keep-original"));
    let paster = Arc::new(FakePasteSimulator::new());
    let controller = Arc::new(LiveDictationController::new(
        Arc::clone(&engine),
        Arc::new(SyntheticRecorderFactory),
        cb.clone(),
        paster.clone(),
    ));

    // Press hotkey -> starts capture & emits AudioLevel ticks
    controller.handle_event(DictationEvent::HotkeyPressed);
    tokio::time::sleep(Duration::from_millis(95)).await;
    assert_eq!(controller.current_state(), DictationState::Listening);

    // Release hotkey -> stops capture, runs worker ASR, pastes & restores clipboard, persists SQLite
    controller.handle_event(DictationEvent::HotkeyReleased);

    let mut saw_listening = false;
    let mut saw_level = false;
    let mut saw_transcribing = false;
    let mut saw_completed = false;

    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while tokio::time::Instant::now() < deadline && !saw_completed {
        if let Ok(Ok(ev)) = tokio::time::timeout(Duration::from_millis(200), rx.recv()).await {
            match ev {
                EngineEvent::DictationStateChanged(DictationState::Listening) => {
                    saw_listening = true;
                }
                EngineEvent::AudioLevel { meter, .. } => {
                    if meter.speech_detected {
                        saw_level = true;
                    }
                }
                EngineEvent::DictationStateChanged(DictationState::Transcribing) => {
                    saw_transcribing = true;
                }
                EngineEvent::DictationCompleted { text, injected, .. } => {
                    assert!(text.contains("mock-asr"));
                    assert!(injected);
                    saw_completed = true;
                }
                EngineEvent::DictationError { message } => {
                    panic!("unexpected dictation error: {message}");
                }
                _ => {}
            }
        }
    }

    assert!(saw_listening, "expected Listening state event");
    assert!(saw_level, "expected live AudioLevel telemetry event");
    assert!(saw_transcribing, "expected Transcribing state event");
    assert!(saw_completed, "expected DictationCompleted event");
    assert_eq!(paster.paste_count(), 1);
    assert_eq!(cb.read_text().unwrap().as_deref(), Some("keep-original"));
    assert_eq!(engine.list_history(10).unwrap().len(), 1);

    engine.shutdown().await;
}

#[tokio::test]
#[ignore = "requires local TinyASR weights via VOXDOCK_TEST_TINYASR_DIR and 16k WAV via VOXDOCK_TEST_WAV"]
async fn real_tinyasr_subprocess_recognizes_real_speech_wav() {
    let weights_dir =
        std::env::var("VOXDOCK_TEST_TINYASR_DIR").expect("set VOXDOCK_TEST_TINYASR_DIR");
    let wav_path = std::env::var("VOXDOCK_TEST_WAV").expect("set VOXDOCK_TEST_WAV");

    let raw = std::fs::read(&wav_path).expect("read wav");
    assert!(raw.len() > 44, "wav too short");
    // Locate PCM `data` chunk in standard 16-bit mono 16 kHz WAV.
    let data_pos = raw
        .windows(4)
        .position(|w| w == b"data")
        .expect("wav data chunk");
    let pcm_bytes = &raw[data_pos + 8..];
    let samples: Vec<f32> = pcm_bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0)
        .collect();

    let data_dir = tempdir().unwrap();
    let store = VoxStore::open(&data_dir.path().join("voxdock.db")).unwrap();
    let settings = AppSettings {
        active_asr_model: "tinyasr-zh".into(),
        asr_weights_dir: Some(weights_dir.clone()),
        paste_restore_delay_ms: 0,
        ..AppSettings::default()
    };

    let engine = VoxEngine::new(
        VoxEngineConfig {
            worker_binary: worker_binary_path(),
            data_dir: data_dir.path().to_path_buf(),
            settings,
        },
        store,
    );

    engine
        .ensure_active_asr_loaded()
        .await
        .expect("load TinyASR");

    let cb = FakeClipboard::with_initial("untouched-clipboard");
    let paster = FakePasteSimulator::new();
    let audio = PcmBuffer {
        format: AudioFormat::ASR_16K_MONO,
        samples,
    };

    let res = engine
        .process_dictation_audio("tinyasr-zh", audio, &cb, &paster)
        .await
        .expect("transcribe real speech");
    println!(
        "REAL TINYASR RESULT: text={:?} lang={:?} elapsed={}ms",
        res.text, res.detected_language, res.elapsed_ms
    );
    assert!(!res.text.trim().is_empty(), "expected non-empty recognition");
    assert_eq!(paster.paste_count(), 1);
    assert_eq!(
        cb.read_text().unwrap().as_deref(),
        Some("untouched-clipboard")
    );
    assert_eq!(engine.list_history(10).unwrap().len(), 1);

    engine.shutdown().await;
}
