use super::*;

#[test]
fn reducer_tracks_listening_waveform_and_completion() {
    let mut state = WorkbenchState::new();
    assert!(!state.is_overlay_active());

    state.apply_engine_event(EngineEvent::DictationStateChanged(
        DictationState::Listening,
    ));
    assert!(state.is_overlay_active());

    state.apply_engine_event(EngineEvent::AudioLevel {
        meter: LevelMeter {
            rms: 0.2,
            peak: 0.5,
            speech_detected: true,
        },
        elapsed_ms: 420,
    });
    assert_eq!(state.recording_elapsed_ms, 420);
    assert_eq!(state.waveform_bars.len(), WAVEFORM_BARS);
    assert!(*state.waveform_bars.last().unwrap() > 0.5);

    let needs_history_reload = state.apply_engine_event(EngineEvent::DictationCompleted {
        text: "你好世界".into(),
        elapsed_ms: 180,
        model_id: "tinyasr-zh".into(),
        injected: true,
    });
    assert!(needs_history_reload);
    assert_eq!(state.latest_text.as_deref(), Some("你好世界"));

    // Polish result is retained for its matching dictation, then cleared if a later
    // dictation completes without polish (even with identical text).
    state.apply_engine_event(EngineEvent::PolishCompleted {
        result: PolishResult {
            raw_text: "嗯你好世界".into(),
            polished_text: "你好世界。".into(),
            model_id: "voxdock-polish-qwen3-1.7b".into(),
            applied_edits: vec!["local_llm_polish".into()],
            elapsed_ms: 120,
        },
    });
    state.apply_engine_event(EngineEvent::DictationCompleted {
        text: "你好世界。".into(),
        elapsed_ms: 300,
        model_id: "qwen3-asr-0.6b".into(),
        injected: true,
    });
    assert!(state.last_polish.is_some());

    state.apply_engine_event(EngineEvent::DictationCompleted {
        text: "你好世界。".into(),
        elapsed_ms: 210,
        model_id: "qwen3-asr-0.6b".into(),
        injected: true,
    });
    assert!(state.last_polish.is_none());
}

#[test]
fn reducer_tracks_concurrent_model_downloads_independently() {
    let mut state = WorkbenchState::new();
    state.apply_engine_event(EngineEvent::ModelDownloadProgress(DownloadProgress {
        model_id: "qwen3-asr-0.6b".into(),
        file_name: "Qwen3-ASR-0.6B-Q8_0.gguf".into(),
        downloaded_bytes: 50,
        total_bytes: Some(100),
        ratio: 0.5,
    }));
    state.apply_engine_event(EngineEvent::ModelDownloadProgress(DownloadProgress {
        model_id: "voxdock-polish-qwen3-0.6b".into(),
        file_name: "voxdock-polish-qwen3-0.6b-Q6_K.gguf".into(),
        downloaded_bytes: 25,
        total_bytes: Some(100),
        ratio: 0.25,
    }));
    assert!(state.is_downloading("qwen3-asr-0.6b"));
    assert!(state.is_downloading("voxdock-polish-qwen3-0.6b"));
    assert_eq!(state.download_progress("qwen3-asr-0.6b").unwrap().ratio, 0.5);
    assert_eq!(
        state
            .download_progress("voxdock-polish-qwen3-0.6b")
            .unwrap()
            .ratio,
        0.25
    );

    // Finishing one model must keep the other concurrent download intact and must NOT
    // silently switch the active default ASR/LLM model.
    state.settings.active_asr_model = "qwen3-asr-1.7b".into();
    state.settings.active_llm_model = "voxdock-polish-qwen3-1.7b".into();
    state.settings.polish.enabled = false;
    state.apply_engine_event(EngineEvent::ModelDownloadFinished {
        model_id: "qwen3-asr-0.6b".into(),
        target_dir: Some(PathBuf::from("/tmp/qwen3-asr-0.6b")),
        error: None,
    });
    assert!(!state.is_downloading("qwen3-asr-0.6b"));
    assert!(state.is_downloading("voxdock-polish-qwen3-0.6b"));
    assert_eq!(state.settings.active_asr_model, "qwen3-asr-1.7b");
    assert_eq!(
        state
            .download_progress("voxdock-polish-qwen3-0.6b")
            .unwrap()
            .ratio,
        0.25
    );

    state.apply_engine_event(EngineEvent::ModelDownloadFinished {
        model_id: "voxdock-polish-qwen3-0.6b".into(),
        target_dir: Some(PathBuf::from("/tmp/voxdock-polish-qwen3-0.6b")),
        error: None,
    });
    assert!(!state.is_downloading("voxdock-polish-qwen3-0.6b"));
    assert_eq!(state.settings.active_llm_model, "voxdock-polish-qwen3-1.7b");
    assert!(!state.settings.polish.enabled);

    state.apply_engine_event(EngineEvent::ModelDownloadFinished {
        model_id: "tinyasr-zh".into(),
        target_dir: None,
        error: Some("network reset".into()),
    });
    assert_eq!(state.last_error.as_deref(), Some("network reset"));
}
