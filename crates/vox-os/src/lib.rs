pub mod clipboard;
pub mod fake;
pub mod hotkey;
pub mod shake_mouse;
pub mod single_instance;
pub mod tray;

#[cfg(target_os = "macos")]
pub mod macos;

#[cfg(target_os = "macos")]
pub mod macos_onboarding;

#[cfg(target_os = "windows")]
pub mod windows;

#[cfg(target_os = "windows")]
mod windows_popup;

pub use clipboard::ClipboardGuard;
pub use hotkey::{
    HotkeyEvent, HotkeySlot, HotkeyTrigger, SystemHotkeyManager, format_hotkey_cap, parse_hotkey,
};
pub use shake_mouse::ShakeMouseDetector;
pub use single_instance::{SingleInstanceGuard, SingleInstanceOutcome};
pub use tray::{SystemTrayHost, TrayAction, TrayLabels};

use serde::{Deserialize, Serialize};
use vox_core::{VoxError, VoxErrorKind, VoxResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionState {
    Granted,
    Missing,
    NotApplicable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionTarget {
    Microphone,
    Accessibility,
    InputMonitoring,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlatformPermissions {
    pub microphone: PermissionState,
    pub accessibility: PermissionState,
    pub input_monitoring: PermissionState,
}

pub trait ClipboardBackend: Send + Sync {
    fn read_text(&self) -> VoxResult<Option<String>>;
    fn write_text(&self, text: &str) -> VoxResult<()>;
}

pub trait PasteSimulator: Send + Sync {
    fn trigger_paste(&self) -> VoxResult<()>;
}

pub trait PermissionInspector: Send + Sync {
    fn inspect(&self) -> PlatformPermissions;
}

/// Real OS clipboard backed by `arboard`.
pub struct SystemClipboard;

impl ClipboardBackend for SystemClipboard {
    fn read_text(&self) -> VoxResult<Option<String>> {
        let mut cb = arboard::Clipboard::new()
            .map_err(|e| VoxError::new(VoxErrorKind::PermissionDenied, e.to_string()))?;
        match cb.get_text() {
            Ok(text) => Ok(Some(text)),
            Err(arboard::Error::ContentNotAvailable) => Ok(None),
            Err(e) => Err(VoxError::new(VoxErrorKind::Io, e.to_string())),
        }
    }

    fn write_text(&self, text: &str) -> VoxResult<()> {
        let mut cb = arboard::Clipboard::new()
            .map_err(|e| VoxError::new(VoxErrorKind::PermissionDenied, e.to_string()))?;
        cb.set_text(text.to_string())
            .map_err(|e| VoxError::new(VoxErrorKind::Io, e.to_string()))
    }
}

pub fn default_paste_simulator() -> Box<dyn PasteSimulator> {
    #[cfg(target_os = "macos")]
    {
        Box::new(macos::MacPasteSimulator)
    }
    #[cfg(target_os = "windows")]
    {
        Box::new(windows::WinPasteSimulator)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        Box::new(fake::FakePasteSimulator::new())
    }
}

pub fn default_permission_inspector() -> Box<dyn PermissionInspector> {
    #[cfg(target_os = "macos")]
    {
        Box::new(macos::MacPermissionInspector)
    }
    #[cfg(target_os = "windows")]
    {
        Box::new(windows::WinPermissionInspector)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        Box::new(fake::FakePermissionInspector::all_granted())
    }
}

pub fn open_permission_settings(target: PermissionTarget) -> VoxResult<()> {
    #[cfg(target_os = "macos")]
    {
        macos::open_permission_settings(target)
    }
    #[cfg(target_os = "windows")]
    {
        windows::open_permission_settings(target)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = target;
        Ok(())
    }
}

/// Triggers the native OS permission prompt where supported, falling back to opening Settings.
pub fn request_permission(target: PermissionTarget) -> VoxResult<()> {
    #[cfg(target_os = "macos")]
    {
        macos_onboarding::request_permission(target)
    }
    #[cfg(not(target_os = "macos"))]
    {
        open_permission_settings(target)
    }
}

/// Reveals the running VoxDock app bundle / executable in Finder or File Explorer
/// so users can drag it directly into macOS Privacy & Security permission lists.
pub fn reveal_app_in_finder() -> VoxResult<()> {
    #[cfg(target_os = "macos")]
    {
        macos_onboarding::reveal_app_in_finder()
    }
    #[cfg(target_os = "windows")]
    {
        windows::reveal_app_in_explorer()
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        Ok(())
    }
}

/// Opens the target Privacy Settings pane alongside Finder highlighting `VoxDock.app`.
pub fn open_drag_permission_setup(target: PermissionTarget) -> VoxResult<()> {
    #[cfg(target_os = "macos")]
    {
        macos_onboarding::open_drag_permission_setup(target)
    }
    #[cfg(not(target_os = "macos"))]
    {
        open_permission_settings(target)
    }
}

/// Ensures non-activating overlay popup windows render completely borderless with no
/// outer OS window bezel or shadow halo (macOS `NSPanel` / Windows `WS_EX_TOOLWINDOW`).
pub fn apply_borderless_popup_chrome() {
    #[cfg(target_os = "macos")]
    {
        macos::apply_borderless_popup_chrome();
    }
    #[cfg(target_os = "windows")]
    {
        windows::apply_borderless_popup_chrome();
    }
}

/// Captures the currently active external foreground window before opening or
/// toggling overlay popups so Windows can restore focus reliably for auto-paste.
pub fn capture_foreground_window() {
    #[cfg(target_os = "windows")]
    {
        windows::capture_foreground_window();
    }
}

/// Releases accidental key-window focus from floating popups so target apps keep
/// cursor focus for auto-paste after clicking the floating orb or capsule.
pub fn resign_popup_key_focus() {
    #[cfg(target_os = "macos")]
    {
        macos::resign_popup_key_focus();
    }
    #[cfg(target_os = "windows")]
    {
        windows::resign_popup_key_focus();
    }
}

/// Active native drag session for floating popup windows on platforms where
/// `gpui::Window::start_window_move` is not implemented (Windows).
#[derive(Debug, Clone, Copy)]
pub struct PopupDragSession {
    #[cfg(target_os = "windows")]
    pub(crate) hwnd: usize,
    #[cfg(target_os = "windows")]
    pub(crate) win_x: i32,
    #[cfg(target_os = "windows")]
    pub(crate) win_y: i32,
    #[cfg(target_os = "windows")]
    pub(crate) cursor_x: i32,
    #[cfg(target_os = "windows")]
    pub(crate) cursor_y: i32,
}

/// Captures the floating popup window handle and screen cursor origin on mouse-down.
pub fn begin_popup_drag() -> Option<PopupDragSession> {
    #[cfg(target_os = "windows")]
    {
        windows::begin_popup_drag()
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

/// Moves the captured floating popup window to track the live screen cursor
/// without stealing focus (`SWP_NOACTIVATE`).
pub fn update_popup_drag(session: PopupDragSession) {
    #[cfg(target_os = "windows")]
    {
        windows::update_popup_drag(session);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = session;
    }
}

/// Hides the main desktop window to the menu bar/tray without terminating background services.
pub fn hide_main_window() {
    #[cfg(target_os = "macos")]
    {
        macos::hide_main_window();
    }
    #[cfg(target_os = "windows")]
    {
        windows::hide_main_window();
    }
}

/// Restores and activates the main desktop window from tray/Dock.
pub fn show_main_window() {
    #[cfg(target_os = "macos")]
    {
        macos::show_main_window();
    }
    #[cfg(target_os = "windows")]
    {
        windows::show_main_window();
    }
}

/// Activates an existing running instance by OS PID (used by single-instance launch guard).
pub fn activate_running_process(pid: u32) {
    #[cfg(target_os = "macos")]
    {
        macos::activate_running_process(pid);
    }
    #[cfg(target_os = "windows")]
    {
        windows::activate_running_process(pid);
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = pid;
    }
}
