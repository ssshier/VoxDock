use vox_core::DictationMode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DictationState {
    Idle,
    Listening,
    Transcribing,
    Injecting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DictationEvent {
    HotkeyPressed,
    HotkeyReleased,
    TranscriptionFinished,
    InjectionFinished,
    Cancel,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DictationAction {
    None,
    StartCapture,
    StopCaptureAndTranscribe,
    InjectText,
    ResetToIdle,
}

pub struct DictationStateMachine {
    mode: DictationMode,
    state: DictationState,
}

impl DictationStateMachine {
    pub fn new(mode: DictationMode) -> Self {
        Self {
            mode,
            state: DictationState::Idle,
        }
    }

    pub fn state(&self) -> DictationState {
        self.state
    }

    pub fn set_mode(&mut self, mode: DictationMode) {
        self.mode = mode;
    }

    pub fn transition(&mut self, event: DictationEvent) -> DictationAction {
        match (self.state, event) {
            (DictationState::Idle, DictationEvent::HotkeyPressed) => {
                self.state = DictationState::Listening;
                DictationAction::StartCapture
            }
            (DictationState::Listening, DictationEvent::HotkeyReleased)
                if self.mode == DictationMode::PushToTalk =>
            {
                self.state = DictationState::Transcribing;
                DictationAction::StopCaptureAndTranscribe
            }
            (DictationState::Listening, DictationEvent::HotkeyPressed)
                if self.mode == DictationMode::Toggle =>
            {
                self.state = DictationState::Transcribing;
                DictationAction::StopCaptureAndTranscribe
            }
            (DictationState::Transcribing, DictationEvent::TranscriptionFinished) => {
                self.state = DictationState::Injecting;
                DictationAction::InjectText
            }
            (DictationState::Injecting, DictationEvent::InjectionFinished)
            | (_, DictationEvent::Cancel)
            | (_, DictationEvent::Failed) => {
                self.state = DictationState::Idle;
                DictationAction::ResetToIdle
            }
            // Re-entrancy guard: ignore duplicate press while listening in PTT or while transcribing.
            _ => DictationAction::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_to_talk_full_lifecycle_and_reentrancy_guard() {
        let mut sm = DictationStateMachine::new(DictationMode::PushToTalk);
        assert_eq!(
            sm.transition(DictationEvent::HotkeyPressed),
            DictationAction::StartCapture
        );
        assert_eq!(sm.state(), DictationState::Listening);
        // Duplicate press while holding is ignored.
        assert_eq!(
            sm.transition(DictationEvent::HotkeyPressed),
            DictationAction::None
        );
        assert_eq!(
            sm.transition(DictationEvent::HotkeyReleased),
            DictationAction::StopCaptureAndTranscribe
        );
        assert_eq!(sm.state(), DictationState::Transcribing);
        assert_eq!(
            sm.transition(DictationEvent::TranscriptionFinished),
            DictationAction::InjectText
        );
        assert_eq!(
            sm.transition(DictationEvent::InjectionFinished),
            DictationAction::ResetToIdle
        );
        assert_eq!(sm.state(), DictationState::Idle);
    }

    #[test]
    fn toggle_mode_ignores_release_and_stops_on_second_press() {
        let mut sm = DictationStateMachine::new(DictationMode::Toggle);
        assert_eq!(
            sm.transition(DictationEvent::HotkeyPressed),
            DictationAction::StartCapture
        );
        assert_eq!(
            sm.transition(DictationEvent::HotkeyReleased),
            DictationAction::None
        );
        assert_eq!(
            sm.transition(DictationEvent::HotkeyPressed),
            DictationAction::StopCaptureAndTranscribe
        );
        assert_eq!(
            sm.transition(DictationEvent::Failed),
            DictationAction::ResetToIdle
        );
        assert_eq!(sm.state(), DictationState::Idle);
    }
}
