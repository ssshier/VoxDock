use crate::dictation::{DictationAction, DictationEvent, DictationState, DictationStateMachine};
use crate::{EngineEvent, VoxEngine};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::task::JoinHandle;
use vox_audio::capture::CaptureHandle;
use vox_core::{LevelMeter, PcmBuffer, VoxResult};
use vox_os::{ClipboardBackend, PasteSimulator};

/// Abstraction over live microphone capture so unit/E2E tests can inject synthetic audio.
pub trait AudioRecorder: Send {
    fn current_meter(&self) -> LevelMeter;
    fn finish_16k_mono(self: Box<Self>) -> PcmBuffer;
}

pub trait AudioRecorderFactory: Send + Sync {
    fn start_recording(&self) -> VoxResult<Box<dyn AudioRecorder>>;
}

struct CpalRecorder {
    handle: CaptureHandle,
}

impl AudioRecorder for CpalRecorder {
    fn current_meter(&self) -> LevelMeter {
        self.handle.current_meter()
    }

    fn finish_16k_mono(self: Box<Self>) -> PcmBuffer {
        self.handle.finish_16k_mono()
    }
}

pub struct CpalRecorderFactory;

impl AudioRecorderFactory for CpalRecorderFactory {
    fn start_recording(&self) -> VoxResult<Box<dyn AudioRecorder>> {
        let handle = CaptureHandle::start_default()?;
        Ok(Box::new(CpalRecorder { handle }))
    }
}

struct ActiveCapture {
    recorder: Arc<Mutex<Option<Box<dyn AudioRecorder>>>>,
    meter_task: JoinHandle<()>,
}

/// Real-time dictation orchestrator binding global hotkey events, live audio capture,
/// 25 Hz waveform telemetry, worker ASR inference, and clipboard snapshot injection.
pub struct LiveDictationController {
    engine: Arc<VoxEngine>,
    recorder_factory: Arc<dyn AudioRecorderFactory>,
    clipboard: Arc<dyn ClipboardBackend>,
    paster: Arc<dyn PasteSimulator>,
    state_machine: Mutex<DictationStateMachine>,
    active_capture: Mutex<Option<ActiveCapture>>,
}

impl LiveDictationController {
    pub fn new(
        engine: Arc<VoxEngine>,
        recorder_factory: Arc<dyn AudioRecorderFactory>,
        clipboard: Arc<dyn ClipboardBackend>,
        paster: Arc<dyn PasteSimulator>,
    ) -> Self {
        let mode = engine.settings().dictation_mode;
        Self {
            engine,
            recorder_factory,
            clipboard,
            paster,
            state_machine: Mutex::new(DictationStateMachine::new(mode)),
            active_capture: Mutex::new(None),
        }
    }

    pub fn sync_mode(&self) {
        let mode = self.engine.settings().dictation_mode;
        if let Ok(mut sm) = self.state_machine.lock() {
            sm.set_mode(mode);
        }
    }

    pub fn current_state(&self) -> DictationState {
        self.state_machine
            .lock()
            .map(|sm| sm.state())
            .unwrap_or(DictationState::Idle)
    }

    pub fn handle_event(self: &Arc<Self>, event: DictationEvent) {
        self.sync_mode();
        let (action, next_state) = {
            let Ok(mut sm) = self.state_machine.lock() else {
                return;
            };
            let action = sm.transition(event);
            (action, sm.state())
        };

        match action {
            DictationAction::None => {}
            DictationAction::StartCapture => {
                self.start_capture();
            }
            DictationAction::StopCaptureAndTranscribe => {
                self.engine
                    .emit(EngineEvent::DictationStateChanged(next_state));
                self.finish_capture_and_transcribe();
            }
            DictationAction::ResetToIdle => {
                self.abort_capture();
                self.engine
                    .emit(EngineEvent::DictationStateChanged(DictationState::Idle));
            }
            DictationAction::InjectText => {}
        }
    }

    fn start_capture(self: &Arc<Self>) {
        let recorder = match self.recorder_factory.start_recording() {
            Ok(rec) => rec,
            Err(err) => {
                self.reset_with_error(err.message);
                return;
            }
        };

        let shared_rec: Arc<Mutex<Option<Box<dyn AudioRecorder>>>> =
            Arc::new(Mutex::new(Some(recorder)));
        let poll_rec = Arc::clone(&shared_rec);
        let engine = Arc::clone(&self.engine);
        let started = Instant::now();

        let meter_task = tokio::spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_millis(40));
            loop {
                ticker.tick().await;
                let meter = {
                    let Ok(guard) = poll_rec.lock() else {
                        break;
                    };
                    let Some(rec) = guard.as_ref() else {
                        break;
                    };
                    rec.current_meter()
                };
                engine.emit(EngineEvent::AudioLevel {
                    meter,
                    elapsed_ms: started.elapsed().as_millis() as u64,
                });
            }
        });

        if let Ok(mut guard) = self.active_capture.lock() {
            *guard = Some(ActiveCapture {
                recorder: shared_rec,
                meter_task,
            });
        }
        self.engine
            .emit(EngineEvent::DictationStateChanged(DictationState::Listening));
    }

    fn finish_capture_and_transcribe(self: &Arc<Self>) {
        let captured = self.take_active_capture();
        let controller = Arc::clone(self);

        tokio::spawn(async move {
            let pcm = match captured {
                Some(cap) => {
                    cap.meter_task.abort();
                    let rec_opt = cap.recorder.lock().ok().and_then(|mut g| g.take());
                    match rec_opt {
                        Some(rec) => tokio::task::spawn_blocking(move || rec.finish_16k_mono())
                            .await
                            .unwrap_or_else(|_| PcmBuffer {
                                format: vox_core::AudioFormat::ASR_16K_MONO,
                                samples: Vec::new(),
                            }),
                        None => PcmBuffer {
                            format: vox_core::AudioFormat::ASR_16K_MONO,
                            samples: Vec::new(),
                        },
                    }
                }
                None => PcmBuffer {
                    format: vox_core::AudioFormat::ASR_16K_MONO,
                    samples: Vec::new(),
                },
            };

            if let Err(err) = controller.engine.ensure_active_asr_loaded().await {
                controller.reset_with_error(err.message);
                return;
            }

            let settings = controller.engine.settings();
            let model_id = settings.active_asr_model.clone();
            let result = controller
                .engine
                .process_dictation_audio_with_options(
                    &model_id,
                    pcm,
                    controller.clipboard.as_ref(),
                    controller.paster.as_ref(),
                    settings.auto_paste_enabled,
                    settings.paste_restore_delay_ms,
                )
                .await;

            match result {
                Ok(asr) => {
                    if !asr.text.trim().is_empty() {
                        controller.transition_state(DictationEvent::TranscriptionFinished);
                        controller.engine.emit(EngineEvent::DictationStateChanged(
                            DictationState::Injecting,
                        ));
                        controller.transition_state(DictationEvent::InjectionFinished);
                    } else {
                        controller.transition_state(DictationEvent::Cancel);
                    }
                    controller
                        .engine
                        .emit(EngineEvent::DictationStateChanged(DictationState::Idle));
                }
                Err(err) => {
                    controller.reset_with_error(err.message);
                }
            }
        });
    }

    fn abort_capture(&self) {
        if let Some(cap) = self.take_active_capture() {
            cap.meter_task.abort();
            if let Ok(mut g) = cap.recorder.lock() {
                let _ = g.take();
            }
        }
    }

    fn take_active_capture(&self) -> Option<ActiveCapture> {
        self.active_capture.lock().ok().and_then(|mut g| g.take())
    }

    fn transition_state(&self, ev: DictationEvent) {
        if let Ok(mut sm) = self.state_machine.lock() {
            sm.transition(ev);
        }
    }

    fn reset_with_error(&self, message: String) {
        self.abort_capture();
        self.transition_state(DictationEvent::Failed);
        self.engine.emit(EngineEvent::DictationError { message });
        self.engine
            .emit(EngineEvent::DictationStateChanged(DictationState::Idle));
    }
}
