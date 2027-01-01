use serde::{Deserialize, Serialize};

/// App-inspired voice input workflows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceWorkflowMode {
    /// Natural speech -> filler removal, self-correction, auto-formatting -> inject.
    #[default]
    Dictate,
    /// Speak in one language -> translate directly into target language -> inject.
    Translate,
    /// Voice command over selected/clipboard text -> rewrite / summarize / polish.
    EditSelection,
}

impl VoiceWorkflowMode {
    pub const ALL: [Self; 3] = [Self::Dictate, Self::Translate, Self::EditSelection];
}

/// Output writing tone & formatting style.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolishTone {
    /// Clear, concise, natural prose (App default).
    #[default]
    Clean,
    /// Professional email / business writing.
    Formal,
    /// Relaxed IM / chat tone.
    Casual,
    /// Structured Markdown bullet/numbered points.
    Structured,
    /// Precise technical prompt / IDE instruction.
    CodePrompt,
}

impl PolishTone {
    pub const ALL: [Self; 5] = [
        Self::Clean,
        Self::Formal,
        Self::Casual,
        Self::Structured,
        Self::CodePrompt,
    ];

    pub const fn next(self) -> Self {
        match self {
            Self::Clean => Self::Formal,
            Self::Formal => Self::Casual,
            Self::Casual => Self::Structured,
            Self::Structured => Self::CodePrompt,
            Self::CodePrompt => Self::Clean,
        }
    }
}

/// User-configurable App post-processing options.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolishOptions {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub remove_fillers: bool,
    #[serde(default = "default_true")]
    pub remove_repetitions: bool,
    #[serde(default = "default_true")]
    pub self_correction: bool,
    #[serde(default = "default_true")]
    pub auto_format: bool,
    #[serde(default)]
    pub tone: PolishTone,
    #[serde(default)]
    pub workflow: VoiceWorkflowMode,
    #[serde(default = "default_target_lang")]
    pub translate_target_lang: String,
}

impl Default for PolishOptions {
    fn default() -> Self {
        Self {
            enabled: true,
            remove_fillers: true,
            remove_repetitions: true,
            self_correction: true,
            auto_format: true,
            tone: PolishTone::Clean,
            workflow: VoiceWorkflowMode::Dictate,
            translate_target_lang: default_target_lang(),
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_target_lang() -> String {
    "en".to_string()
}

/// Request sent to `vox-worker` for local small-LLM or rule-based text polishing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolishRequest {
    pub model_id: String,
    pub raw_text: String,
    #[serde(default)]
    pub selected_text: Option<String>,
    #[serde(default)]
    pub options: PolishOptions,
    #[serde(default)]
    pub hotwords: Vec<String>,
    #[serde(default)]
    pub app_context: Option<String>,
}

/// Structured output returned by the local text polisher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolishResult {
    pub raw_text: String,
    pub polished_text: String,
    pub model_id: String,
    #[serde(default)]
    pub applied_edits: Vec<String>,
    #[serde(default)]
    pub elapsed_ms: u64,
}

/// App-style productivity metrics computed from local dictation history.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DictationStats {
    pub total_sessions: usize,
    pub total_words: usize,
    pub avg_wpm: u32,
    pub estimated_saved_mins: u32,
}

impl DictationStats {
    /// Computes WPM and time saved relative to 45 WPM baseline keyboard typing.
    pub fn from_records<'a>(records: impl IntoIterator<Item = (&'a str, u64)>) -> Self {
        let mut total_sessions = 0usize;
        let mut total_units = 0usize;
        let mut total_ms = 0u64;

        for (text, duration_ms) in records {
            total_sessions += 1;
            total_units += count_text_units(text);
            total_ms += duration_ms.max(400);
        }

        if total_sessions == 0 || total_units == 0 {
            return Self::default();
        }

        let speaking_mins = (total_ms as f64) / 60_000.0;
        let avg_wpm = ((total_units as f64) / speaking_mins.max(0.05))
            .round()
            .clamp(30.0, 420.0) as u32;
        let typing_mins = (total_units as f64) / 45.0;
        let saved = (typing_mins - speaking_mins).max(0.0).ceil() as u32;

        Self {
            total_sessions,
            total_words: total_units,
            avg_wpm,
            estimated_saved_mins: saved,
        }
    }
}

/// Counts CJK characters individually and Latin/ASCII words by whitespace.
pub fn count_text_units(text: &str) -> usize {
    let mut cjk = 0usize;
    let mut in_ascii_word = false;
    let mut ascii_words = 0usize;
    for ch in text.chars() {
        if ('\u{4E00}'..='\u{9FFF}').contains(&ch) || ('\u{3400}'..='\u{4DBF}').contains(&ch) {
            cjk += 1;
            in_ascii_word = false;
        } else if ch.is_alphanumeric() {
            if !in_ascii_word {
                ascii_words += 1;
                in_ascii_word = true;
            }
        } else {
            in_ascii_word = false;
        }
    }
    cjk + ascii_words
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_app_wpm_and_saved_minutes() {
        let stats = DictationStats::from_records([
            ("今天下午三点我们开会讨论架构重构方案和本地小模型选型", 6_000),
            ("Please send the quarterly report to Alice before Friday", 4_000),
        ]);
        assert_eq!(stats.total_sessions, 2);
        assert!(stats.total_words >= 30);
        assert!(stats.avg_wpm >= 120);
        assert!(stats.estimated_saved_mins >= 1);
    }
}
