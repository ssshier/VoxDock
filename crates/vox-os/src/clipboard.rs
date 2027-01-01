use crate::{ClipboardBackend, PasteSimulator};
use std::time::Duration;
use vox_core::VoxResult;

/// Non-polluting clipboard injector:
/// backs up original clipboard text -> writes transcription -> triggers paste -> restores backup.
pub struct ClipboardGuard<'a> {
    clipboard: &'a dyn ClipboardBackend,
    paster: &'a dyn PasteSimulator,
    restore_delay: Duration,
}

impl<'a> ClipboardGuard<'a> {
    pub fn new(
        clipboard: &'a dyn ClipboardBackend,
        paster: &'a dyn PasteSimulator,
        restore_delay_ms: u64,
    ) -> Self {
        Self {
            clipboard,
            paster,
            restore_delay: Duration::from_millis(restore_delay_ms),
        }
    }

    pub fn inject_text(&self, text: &str) -> VoxResult<()> {
        if text.trim().is_empty() {
            return Ok(());
        }
        let snapshot = self.clipboard.read_text().ok().flatten();
        self.clipboard.write_text(text)?;
        let paste_res = self.paster.trigger_paste();

        if !self.restore_delay.is_zero() {
            std::thread::sleep(self.restore_delay);
        }

        if let Some(prev) = snapshot {
            let _ = self.clipboard.write_text(&prev);
        }

        paste_res
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{FakeClipboard, FakePasteSimulator};

    #[test]
    fn injects_text_and_restores_original_clipboard() {
        let cb = FakeClipboard::with_initial("original-clipboard");
        let paster = FakePasteSimulator::new();
        let guard = ClipboardGuard::new(&cb, &paster, 0);

        guard.inject_text("你好 VoxDock").unwrap();
        assert_eq!(paster.paste_count(), 1);
        assert_eq!(cb.read_text().unwrap().as_deref(), Some("original-clipboard"));
        assert_eq!(cb.history(), vec!["你好 VoxDock", "original-clipboard"]);
    }

    #[test]
    fn restores_clipboard_even_when_paste_fails() {
        let cb = FakeClipboard::with_initial("keep-me");
        let paster = FakePasteSimulator::failing();
        let guard = ClipboardGuard::new(&cb, &paster, 0);

        assert!(guard.inject_text("failed paste").is_err());
        assert_eq!(cb.read_text().unwrap().as_deref(), Some("keep-me"));
    }

    #[test]
    fn ignores_empty_text_without_touching_clipboard() {
        let cb = FakeClipboard::with_initial("untouched");
        let paster = FakePasteSimulator::new();
        let guard = ClipboardGuard::new(&cb, &paster, 0);

        guard.inject_text("   ").unwrap();
        assert_eq!(paster.paste_count(), 0);
        assert!(cb.history().is_empty());
    }
}
