use crate::{
    PasteSimulator, PermissionInspector, PermissionState, PermissionTarget, PlatformPermissions,
};
use std::mem::size_of;
use std::os::windows::process::CommandExt;
use std::process::Command;
use vox_core::{VoxError, VoxErrorKind, VoxResult};

pub use crate::windows_popup::{
    activate_running_process, apply_borderless_popup_chrome, begin_popup_drag,
    capture_foreground_window, hide_main_window, resign_popup_key_focus, show_main_window,
    update_popup_drag,
};

const INPUT_KEYBOARD: u32 = 1;
const KEYEVENTF_KEYUP: u32 = 0x0002;
const MAPVK_VK_TO_VSC: u32 = 0;
const VK_LCONTROL: u16 = 0xA2;
const VK_V: u16 = 0x56;
const VK_LSHIFT: u16 = 0xA0;
const VK_RSHIFT: u16 = 0xA1;
const VK_LMENU: u16 = 0xA4;
const VK_RMENU: u16 = 0xA5;
const VK_LWIN: u16 = 0x5B;
const VK_RWIN: u16 = 0x5C;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[repr(C)]
#[derive(Clone, Copy)]
struct MouseInput {
    dx: i32,
    dy: i32,
    mouse_data: u32,
    dw_flags: u32,
    time: u32,
    dw_extra_info: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct KeybdInput {
    w_vk: u16,
    w_scan: u16,
    dw_flags: u32,
    time: u32,
    dw_extra_info: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
union InputUnion {
    mi: MouseInput,
    ki: KeybdInput,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Input {
    r#type: u32,
    u: InputUnion,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn SendInput(c_inputs: u32, p_inputs: *const Input, cb_size: i32) -> u32;
    fn GetAsyncKeyState(v_key: i32) -> i16;
    fn MapVirtualKeyW(u_code: u32, u_map_type: u32) -> u32;
}

fn key_input(vk: u16, flags: u32) -> Input {
    // SAFETY: `MapVirtualKeyW` is a pure Win32 lookup for the hardware scan code.
    let scan = unsafe { MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_VSC) as u16 };
    Input {
        r#type: INPUT_KEYBOARD,
        u: InputUnion {
            ki: KeybdInput {
                w_vk: vk,
                w_scan: scan,
                dw_flags: flags,
                time: 0,
                dw_extra_info: 0,
            },
        },
    }
}

fn is_key_down(vk: u16) -> bool {
    // SAFETY: `GetAsyncKeyState` queries the live physical/logical key state.
    (unsafe { GetAsyncKeyState(i32::from(vk)) } as u16 & 0x8000) != 0
}

pub struct WinPasteSimulator;

impl PasteSimulator for WinPasteSimulator {
    fn trigger_paste(&self) -> VoxResult<()> {
        let restored = crate::windows_popup::restore_external_foreground();
        let settle_ms = if restored { 45 } else { 15 };
        std::thread::sleep(std::time::Duration::from_millis(settle_ms));

        let mut inputs = Vec::with_capacity(10);
        for modifier in [
            VK_LMENU, VK_RMENU, VK_LSHIFT, VK_RSHIFT, VK_LWIN, VK_RWIN,
        ] {
            if is_key_down(modifier) {
                inputs.push(key_input(modifier, KEYEVENTF_KEYUP));
            }
        }
        inputs.push(key_input(VK_LCONTROL, 0));
        inputs.push(key_input(VK_V, 0));
        inputs.push(key_input(VK_V, KEYEVENTF_KEYUP));
        inputs.push(key_input(VK_LCONTROL, KEYEVENTF_KEYUP));

        // SAFETY: `inputs` is a valid contiguous slice of Win32 INPUT structs.
        let sent = unsafe {
            SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                size_of::<Input>() as i32,
            )
        };
        if sent != inputs.len() as u32 {
            return Err(VoxError::new(
                VoxErrorKind::PermissionDenied,
                "Windows SendInput Ctrl+V failed (elevated window may block UIPI input injection)",
            ));
        }
        Ok(())
    }
}

pub struct WinPermissionInspector;

impl PermissionInspector for WinPermissionInspector {
    fn inspect(&self) -> PlatformPermissions {
        PlatformPermissions {
            microphone: PermissionState::Granted,
            accessibility: PermissionState::NotApplicable,
            input_monitoring: PermissionState::NotApplicable,
        }
    }
}

pub fn open_permission_settings(target: PermissionTarget) -> VoxResult<()> {
    if matches!(target, PermissionTarget::Microphone) {
        Command::new("cmd")
            .args(["/C", "start", "", "ms-settings:privacy-microphone"])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|err| VoxError::new(VoxErrorKind::Io, err.to_string()))?;
    }
    Ok(())
}

pub fn reveal_app_in_explorer() -> VoxResult<()> {
    if let Ok(exe) = std::env::current_exe() {
        Command::new("explorer")
            .arg(format!("/select,{}", exe.display()))
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|err| VoxError::new(VoxErrorKind::Io, err.to_string()))?;
    }
    Ok(())
}
