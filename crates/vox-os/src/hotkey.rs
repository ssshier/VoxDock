use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use std::str::FromStr;
use vox_core::{VoxError, VoxErrorKind, VoxResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyTrigger {
    Pressed,
    Released,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeySlot {
    Dictate,
    Translate,
    EditSelection,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HotkeyEvent {
    pub slot: HotkeySlot,
    pub trigger: HotkeyTrigger,
}

/// Formats a shortcut string into a compact platform-native keycap display
/// (e.g. `"Alt+Shift+Space"` → `"⌥⇧Space"` on macOS, `"Alt+Shift+Space"` on Windows).
pub fn format_hotkey_cap(shortcut: &str) -> String {
    let trimmed = shortcut.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    #[cfg(target_os = "macos")]
    {
        trimmed
            .replace("Alt+", "⌥")
            .replace("Shift+", "⇧")
            .replace("Ctrl+", "⌃")
            .replace("Super+", "⌘")
            .replace("Cmd+", "⌘")
    }
    #[cfg(not(target_os = "macos"))]
    {
        trimmed.to_string()
    }
}

/// Parses a human-readable hotkey string such as `"Alt+Space"`, `"Alt+Shift+Space"`, or `"F8"`.
pub fn parse_hotkey(shortcut: &str) -> VoxResult<HotKey> {
    let trimmed = shortcut.trim();
    if trimmed.is_empty() {
        return Err(VoxError::new(
            VoxErrorKind::InvalidInput,
            "hotkey string cannot be empty",
        ));
    }
    HotKey::from_str(trimmed).map_err(|err| {
        VoxError::new(
            VoxErrorKind::InvalidInput,
            format!("invalid hotkey '{trimmed}': {err}"),
        )
    })
}

/// Cross-platform global hotkey manager backed by `global-hotkey`,
/// supporting simultaneous App workflow shortcuts (Dictate / Translate / Edit).
///
/// Must be constructed and dropped on the UI/main thread on macOS and Windows.
pub struct SystemHotkeyManager {
    manager: GlobalHotKeyManager,
    dictate: Option<HotKey>,
    translate: Option<HotKey>,
    edit: Option<HotKey>,
}

impl SystemHotkeyManager {
    pub fn new() -> VoxResult<Self> {
        let manager = GlobalHotKeyManager::new().map_err(|err| {
            VoxError::new(
                VoxErrorKind::PermissionDenied,
                format!("failed to initialize global hotkey manager: {err}"),
            )
        })?;
        Ok(Self {
            manager,
            dictate: None,
            translate: None,
            edit: None,
        })
    }

    pub fn active_id(&self) -> Option<u32> {
        self.dictate.map(|hk| hk.id())
    }

    pub fn rebind(&mut self, shortcut: &str) -> VoxResult<u32> {
        self.rebind_slot(HotkeySlot::Dictate, shortcut)
    }

    pub fn rebind_slot(&mut self, slot: HotkeySlot, shortcut: &str) -> VoxResult<u32> {
        let next = parse_hotkey(shortcut)?;
        let target = match slot {
            HotkeySlot::Dictate => &mut self.dictate,
            HotkeySlot::Translate => &mut self.translate,
            HotkeySlot::EditSelection => &mut self.edit,
        };
        if let Some(prev) = target.take() {
            let _ = self.manager.unregister(prev);
        }
        self.manager.register(next).map_err(|err| {
            VoxError::new(
                VoxErrorKind::PermissionDenied,
                format!("failed to register global hotkey '{shortcut}': {err}"),
            )
        })?;
        let id = next.id();
        *target = Some(next);
        tracing::info!(?slot, shortcut = %shortcut, id, "registered global workflow hotkey");
        Ok(id)
    }

    pub fn rebind_workflows(
        &mut self,
        dictate: &str,
        translate: &str,
        edit: &str,
    ) -> VoxResult<()> {
        self.rebind_slot(HotkeySlot::Dictate, dictate)?;
        if !translate.eq_ignore_ascii_case(dictate)
            && let Err(err) = self.rebind_slot(HotkeySlot::Translate, translate)
        {
            tracing::warn!(shortcut = %translate, "translate hotkey bind skipped: {}", err.message);
        }
        if !edit.eq_ignore_ascii_case(dictate)
            && !edit.eq_ignore_ascii_case(translate)
            && let Err(err) = self.rebind_slot(HotkeySlot::EditSelection, edit)
        {
            tracing::warn!(shortcut = %edit, "edit hotkey bind skipped: {}", err.message);
        }
        Ok(())
    }

    pub fn unregister(&mut self) {
        for slot in [&mut self.dictate, &mut self.translate, &mut self.edit] {
            if let Some(prev) = slot.take() {
                let _ = self.manager.unregister(prev);
            }
        }
    }

    /// Drains all pending global hotkey events across all registered App workflow slots.
    pub fn drain_workflow_events(&self) -> Vec<HotkeyEvent> {
        let mut events = Vec::new();
        let rx = GlobalHotKeyEvent::receiver();
        while let Ok(ev) = rx.try_recv() {
            let slot = if self.dictate.is_some_and(|hk| hk.id() == ev.id()) {
                HotkeySlot::Dictate
            } else if self.translate.is_some_and(|hk| hk.id() == ev.id()) {
                HotkeySlot::Translate
            } else if self.edit.is_some_and(|hk| hk.id() == ev.id()) {
                HotkeySlot::EditSelection
            } else {
                continue;
            };
            let trigger = match ev.state() {
                HotKeyState::Pressed => HotkeyTrigger::Pressed,
                HotKeyState::Released => HotkeyTrigger::Released,
            };
            events.push(HotkeyEvent { slot, trigger });
        }
        events
    }

    /// Legacy convenience drain returning only triggers for the primary dictation hotkey.
    pub fn drain_events(&self) -> Vec<HotkeyTrigger> {
        self.drain_workflow_events()
            .into_iter()
            .filter(|e| e.slot == HotkeySlot::Dictate)
            .map(|e| e.trigger)
            .collect()
    }
}

impl Drop for SystemHotkeyManager {
    fn drop(&mut self) {
        self.unregister();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_desktop_and_app_workflow_hotkeys() {
        let dictate = parse_hotkey("Alt+Space").expect("Alt+Space");
        let translate = parse_hotkey("Alt+Shift+Space").expect("Alt+Shift+Space");
        let edit = parse_hotkey("Alt+E").expect("Alt+E");
        let f8 = parse_hotkey("F8").expect("F8");
        assert_ne!(dictate.id(), translate.id());
        assert_ne!(dictate.id(), edit.id());
        assert_ne!(translate.id(), edit.id());
        assert_ne!(dictate.id(), f8.id());
    }

    #[test]
    fn formats_keycap_cleanly() {
        let cap = format_hotkey_cap("Alt+Shift+Space");
        assert!(!cap.is_empty());
        assert!(cap.contains("Space"));
    }

    #[test]
    fn rejects_empty_or_malformed_hotkeys() {
        let err = parse_hotkey("   ").unwrap_err();
        assert_eq!(err.kind, VoxErrorKind::InvalidInput);

        let err2 = parse_hotkey("NotAKey+Bogus").unwrap_err();
        assert_eq!(err2.kind, VoxErrorKind::InvalidInput);
    }
}
