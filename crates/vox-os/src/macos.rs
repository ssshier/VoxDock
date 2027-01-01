use crate::{
    PasteSimulator, PermissionInspector, PermissionState, PermissionTarget, PlatformPermissions,
};
use std::ffi::c_void;
use std::process::Command;
use std::time::Duration;
use vox_core::{VoxError, VoxErrorKind, VoxResult};

const KVK_ANSI_V: u16 = 0x09;
const CG_EVENT_FLAG_MASK_COMMAND: u64 = 1 << 20;
const CG_HID_EVENT_TAP: u32 = 0;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightListenEventAccess() -> bool;
    fn CGEventCreateKeyboardEvent(
        source: *const c_void,
        virtual_key: u16,
        key_down: bool,
    ) -> *mut c_void;
    fn CGEventSetFlags(event: *mut c_void, flags: u64);
    fn CGEventPost(tap: u32, event: *mut c_void);
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(cf: *const c_void);
}

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {}

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {}

#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const std::ffi::c_char) -> *mut c_void;
    fn sel_registerName(name: *const std::ffi::c_char) -> *mut c_void;
    fn objc_msgSend();
}

const NS_WINDOW_STYLE_MASK_TITLED: u64 = 1 << 0;
const NS_WINDOW_STYLE_MASK_NONACTIVATING_PANEL: u64 = 1 << 7;
const NS_NORMAL_WINDOW_LEVEL: isize = 0;

/// Strips the native macOS `NSWindowStyleMask::Titled` window bezel and drop shadow
/// from non-activating overlay `NSPanel` windows so floating capsules/orbs render with
/// zero outer transparent frame or glass rim. Must be called on the main thread.
pub fn apply_borderless_popup_chrome() {
    type MsgId = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
    type MsgUsize = unsafe extern "C" fn(*mut c_void, *mut c_void) -> usize;
    type MsgIdAt = unsafe extern "C" fn(*mut c_void, *mut c_void, usize) -> *mut c_void;
    type MsgU64 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> u64;
    type MsgSetU64 = unsafe extern "C" fn(*mut c_void, *mut c_void, u64);
    type MsgSetBool = unsafe extern "C" fn(*mut c_void, *mut c_void, i8);
    type MsgSetId = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void);
    type MsgVoid = unsafe extern "C" fn(*mut c_void, *mut c_void);

    // SAFETY: Invokes standard AppKit NSApplication/NSWindow selectors on the main thread
    // using exact typed function pointers matching each selector's Objective-C ABI.
    unsafe {
        let send_id: MsgId = std::mem::transmute(objc_msgSend as *const ());
        let send_usize: MsgUsize = std::mem::transmute(objc_msgSend as *const ());
        let send_id_at: MsgIdAt = std::mem::transmute(objc_msgSend as *const ());
        let send_u64: MsgU64 = std::mem::transmute(objc_msgSend as *const ());
        let send_set_u64: MsgSetU64 = std::mem::transmute(objc_msgSend as *const ());
        let send_set_bool: MsgSetBool = std::mem::transmute(objc_msgSend as *const ());
        let send_set_id: MsgSetId = std::mem::transmute(objc_msgSend as *const ());
        let send_void: MsgVoid = std::mem::transmute(objc_msgSend as *const ());

        let ns_app_cls = objc_getClass(c"NSApplication".as_ptr());
        let ns_color_cls = objc_getClass(c"NSColor".as_ptr());
        let ns_panel_cls = objc_getClass(c"NSPanel".as_ptr());
        if ns_app_cls.is_null() || ns_color_cls.is_null() {
            return;
        }
        let app = send_id(ns_app_cls, sel_registerName(c"sharedApplication".as_ptr()));
        if app.is_null() {
            return;
        }
        let windows = send_id(app, sel_registerName(c"windows".as_ptr()));
        if windows.is_null() {
            return;
        }
        let clear_color = send_id(ns_color_cls, sel_registerName(c"clearColor".as_ptr()));

        type MsgBool = unsafe extern "C" fn(*mut c_void, *mut c_void) -> i8;
        type MsgBoolId = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i8;
        let send_bool: MsgBool = std::mem::transmute(objc_msgSend as *const ());
        let send_bool_id: MsgBoolId = std::mem::transmute(objc_msgSend as *const ());

        let sel_count = sel_registerName(c"count".as_ptr());
        let sel_obj_at = sel_registerName(c"objectAtIndex:".as_ptr());
        let sel_style_mask = sel_registerName(c"styleMask".as_ptr());
        let sel_set_style_mask = sel_registerName(c"setStyleMask:".as_ptr());
        let sel_set_opaque = sel_registerName(c"setOpaque:".as_ptr());
        let sel_set_bg = sel_registerName(c"setBackgroundColor:".as_ptr());
        let sel_set_has_shadow = sel_registerName(c"setHasShadow:".as_ptr());
        let sel_invalidate_shadow = sel_registerName(c"invalidateShadow".as_ptr());
        let sel_set_movable = sel_registerName(c"setMovable:".as_ptr());
        let sel_set_hides_on_deactivate = sel_registerName(c"setHidesOnDeactivate:".as_ptr());
        let sel_is_kind_of_class = sel_registerName(c"isKindOfClass:".as_ptr());
        let sel_set_becomes_key_only = sel_registerName(c"setBecomesKeyOnlyIfNeeded:".as_ptr());
        let sel_set_floating_panel = sel_registerName(c"setFloatingPanel:".as_ptr());
        let sel_set_works_when_modal = sel_registerName(c"setWorksWhenModal:".as_ptr());
        let sel_is_key_window = sel_registerName(c"isKeyWindow".as_ptr());
        let sel_resign_key_window = sel_registerName(c"resignKeyWindow".as_ptr());

        let count = send_usize(windows, sel_count);
        for idx in 0..count {
            let win = send_id_at(windows, sel_obj_at, idx);
            if win.is_null() {
                continue;
            }
            let mask = send_u64(win, sel_style_mask);
            if (mask & NS_WINDOW_STYLE_MASK_NONACTIVATING_PANEL) != 0 {
                if mask != NS_WINDOW_STYLE_MASK_NONACTIVATING_PANEL {
                    send_set_u64(win, sel_set_style_mask, NS_WINDOW_STYLE_MASK_NONACTIVATING_PANEL);
                }
                send_set_bool(win, sel_set_movable, 1);
                send_set_bool(win, sel_set_opaque, 0);
                send_set_bool(win, sel_set_hides_on_deactivate, 0);
                if !ns_panel_cls.is_null()
                    && send_bool_id(win, sel_is_kind_of_class, ns_panel_cls) != 0
                {
                    send_set_bool(win, sel_set_becomes_key_only, 1);
                    send_set_bool(win, sel_set_floating_panel, 1);
                    send_set_bool(win, sel_set_works_when_modal, 1);
                }
                if !clear_color.is_null() {
                    send_set_id(win, sel_set_bg, clear_color);
                }
                send_set_bool(win, sel_set_has_shadow, 0);
                send_void(win, sel_invalidate_shadow);
                if send_bool(win, sel_is_key_window) != 0 {
                    send_void(win, sel_resign_key_window);
                }
            }
        }
    }
}

/// Releases key-window focus from any non-activating floating panel (`NSPanel`) and
/// deactivates VoxDock if a popup click accidentally activated the app, so the target
/// application's text input keeps focus for `Cmd+V` auto-paste. Must run on main thread.
pub fn resign_popup_key_focus() {
    type MsgId = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
    type MsgUsize = unsafe extern "C" fn(*mut c_void, *mut c_void) -> usize;
    type MsgIdAt = unsafe extern "C" fn(*mut c_void, *mut c_void, usize) -> *mut c_void;
    type MsgU64 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> u64;
    type MsgBool = unsafe extern "C" fn(*mut c_void, *mut c_void) -> i8;
    type MsgVoid = unsafe extern "C" fn(*mut c_void, *mut c_void);

    unsafe {
        let send_id: MsgId = std::mem::transmute(objc_msgSend as *const ());
        let send_usize: MsgUsize = std::mem::transmute(objc_msgSend as *const ());
        let send_id_at: MsgIdAt = std::mem::transmute(objc_msgSend as *const ());
        let send_u64: MsgU64 = std::mem::transmute(objc_msgSend as *const ());
        let send_bool: MsgBool = std::mem::transmute(objc_msgSend as *const ());
        let send_void: MsgVoid = std::mem::transmute(objc_msgSend as *const ());

        let ns_app_cls = objc_getClass(c"NSApplication".as_ptr());
        if ns_app_cls.is_null() {
            return;
        }
        let app = send_id(ns_app_cls, sel_registerName(c"sharedApplication".as_ptr()));
        if app.is_null() {
            return;
        }
        let windows = send_id(app, sel_registerName(c"windows".as_ptr()));
        if windows.is_null() {
            return;
        }

        let sel_count = sel_registerName(c"count".as_ptr());
        let sel_obj_at = sel_registerName(c"objectAtIndex:".as_ptr());
        let sel_style_mask = sel_registerName(c"styleMask".as_ptr());
        let sel_is_key_window = sel_registerName(c"isKeyWindow".as_ptr());
        let sel_resign_key_window = sel_registerName(c"resignKeyWindow".as_ptr());

        let mut popup_was_key = false;
        let mut main_is_key = false;
        let count = send_usize(windows, sel_count);
        for idx in 0..count {
            let win = send_id_at(windows, sel_obj_at, idx);
            if win.is_null() {
                continue;
            }
            let mask = send_u64(win, sel_style_mask);
            let is_key = send_bool(win, sel_is_key_window) != 0;
            if (mask & NS_WINDOW_STYLE_MASK_NONACTIVATING_PANEL) != 0 {
                if is_key {
                    popup_was_key = true;
                    send_void(win, sel_resign_key_window);
                }
            } else if is_key && (mask & NS_WINDOW_STYLE_MASK_TITLED) != 0 {
                main_is_key = true;
            }
        }

        if popup_was_key
            && !main_is_key
            && send_bool(app, sel_registerName(c"isActive".as_ptr())) != 0
        {
            send_void(app, sel_registerName(c"deactivate".as_ptr()));
        }
    }
}

/// Hides normal titled main windows (`NSNormalWindowLevel`) via `[NSWindow orderOut:]` so VoxDock
/// stays resident in the macOS menu bar with active global hotkeys without ever touching
/// `NSStatusBarWindow` or floating popups. Must run on main thread.
pub fn hide_main_window() {
    type MsgId = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
    type MsgUsize = unsafe extern "C" fn(*mut c_void, *mut c_void) -> usize;
    type MsgIdAt = unsafe extern "C" fn(*mut c_void, *mut c_void, usize) -> *mut c_void;
    type MsgU64 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> u64;
    type MsgIsize = unsafe extern "C" fn(*mut c_void, *mut c_void) -> isize;
    type MsgSetId = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void);

    unsafe {
        let send_id: MsgId = std::mem::transmute(objc_msgSend as *const ());
        let send_usize: MsgUsize = std::mem::transmute(objc_msgSend as *const ());
        let send_id_at: MsgIdAt = std::mem::transmute(objc_msgSend as *const ());
        let send_u64: MsgU64 = std::mem::transmute(objc_msgSend as *const ());
        let send_isize: MsgIsize = std::mem::transmute(objc_msgSend as *const ());
        let send_set_id: MsgSetId = std::mem::transmute(objc_msgSend as *const ());

        let ns_app_cls = objc_getClass(c"NSApplication".as_ptr());
        if ns_app_cls.is_null() {
            return;
        }
        let app = send_id(ns_app_cls, sel_registerName(c"sharedApplication".as_ptr()));
        let windows = send_id(app, sel_registerName(c"windows".as_ptr()));
        if windows.is_null() {
            return;
        }
        let count = send_usize(windows, sel_registerName(c"count".as_ptr()));
        let sel_obj_at = sel_registerName(c"objectAtIndex:".as_ptr());
        let sel_style_mask = sel_registerName(c"styleMask".as_ptr());
        let sel_level = sel_registerName(c"level".as_ptr());
        let sel_order_out = sel_registerName(c"orderOut:".as_ptr());

        for idx in 0..count {
            let win = send_id_at(windows, sel_obj_at, idx);
            if win.is_null() {
                continue;
            }
            let mask = send_u64(win, sel_style_mask);
            let level = send_isize(win, sel_level);
            let is_main_window = level == NS_NORMAL_WINDOW_LEVEL
                && (mask & NS_WINDOW_STYLE_MASK_TITLED) != 0
                && (mask & NS_WINDOW_STYLE_MASK_NONACTIVATING_PANEL) == 0;
            if is_main_window {
                send_set_id(win, sel_order_out, std::ptr::null_mut());
            }
        }
    }
}

/// Unhides, deminiaturizes (only if miniaturized), and brings the main VoxDock window to front.
/// Ignores `NSStatusBarWindow` and floating overlay panels. Must run on main thread.
pub fn show_main_window() {
    type MsgId = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
    type MsgUsize = unsafe extern "C" fn(*mut c_void, *mut c_void) -> usize;
    type MsgIdAt = unsafe extern "C" fn(*mut c_void, *mut c_void, usize) -> *mut c_void;
    type MsgU64 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> u64;
    type MsgIsize = unsafe extern "C" fn(*mut c_void, *mut c_void) -> isize;
    type MsgBool = unsafe extern "C" fn(*mut c_void, *mut c_void) -> i8;
    type MsgSetId = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void);
    type MsgSetBool = unsafe extern "C" fn(*mut c_void, *mut c_void, i8);

    unsafe {
        let send_id: MsgId = std::mem::transmute(objc_msgSend as *const ());
        let send_usize: MsgUsize = std::mem::transmute(objc_msgSend as *const ());
        let send_id_at: MsgIdAt = std::mem::transmute(objc_msgSend as *const ());
        let send_u64: MsgU64 = std::mem::transmute(objc_msgSend as *const ());
        let send_isize: MsgIsize = std::mem::transmute(objc_msgSend as *const ());
        let send_bool: MsgBool = std::mem::transmute(objc_msgSend as *const ());
        let send_set_id: MsgSetId = std::mem::transmute(objc_msgSend as *const ());
        let send_set_bool: MsgSetBool = std::mem::transmute(objc_msgSend as *const ());

        let ns_app_cls = objc_getClass(c"NSApplication".as_ptr());
        if ns_app_cls.is_null() {
            return;
        }
        let app = send_id(ns_app_cls, sel_registerName(c"sharedApplication".as_ptr()));
        let windows = send_id(app, sel_registerName(c"windows".as_ptr()));
        if windows.is_null() {
            return;
        }
        let count = send_usize(windows, sel_registerName(c"count".as_ptr()));
        let sel_obj_at = sel_registerName(c"objectAtIndex:".as_ptr());
        let sel_style_mask = sel_registerName(c"styleMask".as_ptr());
        let sel_level = sel_registerName(c"level".as_ptr());
        let sel_is_mini = sel_registerName(c"isMiniaturized".as_ptr());
        let sel_deminiaturize = sel_registerName(c"deminiaturize:".as_ptr());
        let sel_make_key = sel_registerName(c"makeKeyAndOrderFront:".as_ptr());

        for idx in 0..count {
            let win = send_id_at(windows, sel_obj_at, idx);
            if win.is_null() {
                continue;
            }
            let mask = send_u64(win, sel_style_mask);
            let level = send_isize(win, sel_level);
            let is_main_window = level == NS_NORMAL_WINDOW_LEVEL
                && (mask & NS_WINDOW_STYLE_MASK_TITLED) != 0
                && (mask & NS_WINDOW_STYLE_MASK_NONACTIVATING_PANEL) == 0;
            if is_main_window {
                if send_bool(win, sel_is_mini) != 0 {
                    send_set_id(win, sel_deminiaturize, std::ptr::null_mut());
                }
                send_set_id(win, sel_make_key, std::ptr::null_mut());
            }
        }
        send_set_bool(app, sel_registerName(c"activateIgnoringOtherApps:".as_ptr()), 1);
    }
}

/// Brings an already-running VoxDock process to the foreground when a duplicate launch is detected.
pub fn activate_running_process(pid: u32) {
    type MsgIdI32 = unsafe extern "C" fn(*mut c_void, *mut c_void, i32) -> *mut c_void;
    type MsgBoolU64 = unsafe extern "C" fn(*mut c_void, *mut c_void, u64) -> i8;

    unsafe {
        let send_id_i32: MsgIdI32 = std::mem::transmute(objc_msgSend as *const ());
        let send_bool_u64: MsgBoolU64 = std::mem::transmute(objc_msgSend as *const ());
        let cls = objc_getClass(c"NSRunningApplication".as_ptr());
        if cls.is_null() {
            return;
        }
        let running = send_id_i32(
            cls,
            sel_registerName(c"runningApplicationWithProcessIdentifier:".as_ptr()),
            pid as i32,
        );
        if !running.is_null() {
            // NSApplicationActivateIgnoringOtherApps = 1 << 1
            let _ = send_bool_u64(running, sel_registerName(c"activateWithOptions:".as_ptr()), 2);
        }
    }
}

pub struct MacPasteSimulator;

impl PasteSimulator for MacPasteSimulator {
    fn trigger_paste(&self) -> VoxResult<()> {
        if !is_accessibility_trusted() {
            return Err(VoxError::new(
                VoxErrorKind::PermissionDenied,
                "macOS Accessibility permission required to paste (System Settings -> Privacy & Security -> Accessibility)",
            ));
        }

        // SAFETY: CoreGraphics C APIs are called with null event source and valid keycode/tap.
        unsafe {
            let down = CGEventCreateKeyboardEvent(std::ptr::null(), KVK_ANSI_V, true);
            let up = CGEventCreateKeyboardEvent(std::ptr::null(), KVK_ANSI_V, false);
            if down.is_null() || up.is_null() {
                if !down.is_null() {
                    CFRelease(down);
                }
                if !up.is_null() {
                    CFRelease(up);
                }
                return Err(VoxError::new(
                    VoxErrorKind::PermissionDenied,
                    "failed to synthesize macOS Cmd+V keyboard event",
                ));
            }
            CGEventSetFlags(down, CG_EVENT_FLAG_MASK_COMMAND);
            CGEventSetFlags(up, CG_EVENT_FLAG_MASK_COMMAND);
            CGEventPost(CG_HID_EVENT_TAP, down);
            std::thread::sleep(Duration::from_millis(8));
            CGEventPost(CG_HID_EVENT_TAP, up);
            CFRelease(down);
            CFRelease(up);
        }

        Ok(())
    }
}

pub struct MacPermissionInspector;

impl PermissionInspector for MacPermissionInspector {
    fn inspect(&self) -> PlatformPermissions {
        let microphone = if is_microphone_authorized() {
            PermissionState::Granted
        } else {
            PermissionState::Missing
        };
        let accessibility = if is_accessibility_trusted() {
            PermissionState::Granted
        } else {
            PermissionState::Missing
        };
        let input_monitoring = if is_input_monitoring_granted() {
            PermissionState::Granted
        } else {
            PermissionState::Missing
        };
        PlatformPermissions {
            microphone,
            accessibility,
            input_monitoring,
        }
    }
}

pub fn open_permission_settings(target: PermissionTarget) -> VoxResult<()> {
    let url = match target {
        PermissionTarget::Microphone => {
            "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone"
        }
        PermissionTarget::Accessibility => {
            "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"
        }
        PermissionTarget::InputMonitoring => {
            "x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent"
        }
    };
    Command::new("open")
        .arg(url)
        .spawn()
        .map_err(|err| VoxError::new(VoxErrorKind::Io, err.to_string()))?;
    Ok(())
}

fn is_microphone_authorized() -> bool {
    // AVAuthorizationStatusAuthorized == 3; AVMediaTypeAudio == @"soun".
    type MsgIdCstr =
        unsafe extern "C" fn(*mut c_void, *mut c_void, *const std::ffi::c_char) -> *mut c_void;
    type MsgIsizeId = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> isize;
    // SAFETY: Queries standard Foundation/AVFoundation read-only class methods.
    unsafe {
        let ns_string_cls = objc_getClass(c"NSString".as_ptr());
        let av_device_cls = objc_getClass(c"AVCaptureDevice".as_ptr());
        if ns_string_cls.is_null() || av_device_cls.is_null() {
            return true;
        }
        let send_str: MsgIdCstr = std::mem::transmute(objc_msgSend as *const ());
        let send_status: MsgIsizeId = std::mem::transmute(objc_msgSend as *const ());
        let media_type = send_str(
            ns_string_cls,
            sel_registerName(c"stringWithUTF8String:".as_ptr()),
            c"soun".as_ptr(),
        );
        if media_type.is_null() {
            return true;
        }
        let status = send_status(
            av_device_cls,
            sel_registerName(c"authorizationStatusForMediaType:".as_ptr()),
            media_type,
        );
        status == 3
    }
}

fn is_accessibility_trusted() -> bool {
    // SAFETY: AXIsProcessTrusted is a pure read-only macOS system query.
    unsafe { AXIsProcessTrusted() }
}

fn is_input_monitoring_granted() -> bool {
    // SAFETY: CGPreflightListenEventAccess queries macOS TCC listen-event status without prompting.
    unsafe { CGPreflightListenEventAccess() }
}
