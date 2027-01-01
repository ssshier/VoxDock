use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};
use vox_core::{DictationMode, VoxError, VoxErrorKind, VoxResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    ShowWorkbench,
    ToggleDictation,
    SwitchMode(DictationMode),
    Quit,
}

#[derive(Debug, Clone)]
pub struct TrayLabels {
    pub tooltip: String,
    pub show_workbench: String,
    pub toggle_dictation: String,
    pub mode_ptt: String,
    pub mode_toggle: String,
    pub quit: String,
}

/// Cross-platform system tray icon & menu backed by `tray-icon`.
pub struct SystemTrayHost {
    tray: TrayIcon,
    id_show: MenuId,
    id_dictate: MenuId,
    id_mode_ptt: MenuId,
    id_mode_toggle: MenuId,
    id_quit: MenuId,
}

impl SystemTrayHost {
    pub fn new(labels: &TrayLabels) -> VoxResult<Self> {
        let show_item = MenuItem::new(&labels.show_workbench, true, None);
        let dictate_item = MenuItem::new(&labels.toggle_dictation, true, None);
        let ptt_item = MenuItem::new(&labels.mode_ptt, true, None);
        let toggle_item = MenuItem::new(&labels.mode_toggle, true, None);
        let quit_item = MenuItem::new(&labels.quit, true, None);

        let id_show = show_item.id().clone();
        let id_dictate = dictate_item.id().clone();
        let id_mode_ptt = ptt_item.id().clone();
        let id_mode_toggle = toggle_item.id().clone();
        let id_quit = quit_item.id().clone();

        let menu = Menu::new();
        menu.append(&show_item)
            .and_then(|_| menu.append(&dictate_item))
            .and_then(|_| menu.append(&PredefinedMenuItem::separator()))
            .and_then(|_| menu.append(&ptt_item))
            .and_then(|_| menu.append(&toggle_item))
            .and_then(|_| menu.append(&PredefinedMenuItem::separator()))
            .and_then(|_| menu.append(&quit_item))
            .map_err(|err| VoxError::new(VoxErrorKind::Io, format!("tray menu error: {err}")))?;

        let (rgba, width, height) = build_waveform_icon_rgba(44);
        let icon = Icon::from_rgba(rgba, width, height)
            .map_err(|err| VoxError::new(VoxErrorKind::Io, format!("tray icon error: {err}")))?;

        let builder = TrayIconBuilder::new()
            .with_tooltip(&labels.tooltip)
            .with_menu(Box::new(menu));

        #[cfg(target_os = "macos")]
        let builder = builder.with_icon_templated(icon);
        #[cfg(not(target_os = "macos"))]
        let builder = builder.with_icon(icon);

        let tray = builder
            .build()
            .map_err(|err| VoxError::new(VoxErrorKind::Io, format!("tray build error: {err}")))?;

        Ok(Self {
            tray,
            id_show,
            id_dictate,
            id_mode_ptt,
            id_mode_toggle,
            id_quit,
        })
    }

    pub fn set_tooltip(&self, tooltip: &str) {
        let _ = self.tray.set_tooltip(Some(tooltip));
    }

    pub fn drain_actions(&self) -> Vec<TrayAction> {
        let mut actions = Vec::new();
        let rx = MenuEvent::receiver();
        while let Ok(ev) = rx.try_recv() {
            if ev.id == self.id_show {
                actions.push(TrayAction::ShowWorkbench);
            } else if ev.id == self.id_dictate {
                actions.push(TrayAction::ToggleDictation);
            } else if ev.id == self.id_mode_ptt {
                actions.push(TrayAction::SwitchMode(DictationMode::PushToTalk));
            } else if ev.id == self.id_mode_toggle {
                actions.push(TrayAction::SwitchMode(DictationMode::Toggle));
            } else if ev.id == self.id_quit {
                actions.push(TrayAction::Quit);
            }
        }
        actions
    }
}

/// Checks if `(px, py)` lies within radius `r` of the line segment `(x0, y0) -> (x1, y1)`.
fn inside_capsule(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> bool {
    let vx = x1 - x0;
    let vy = y1 - y0;
    let len_sq = vx * vx + vy * vy;
    let t = if len_sq > 0.0 {
        (((px - x0) * vx + (py - y0) * vy) / len_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let dx = px - (x0 + t * vx);
    let dy = py - (y0 + t * vy);
    dx * dx + dy * dy <= r * r
}

/// Checks if a point `(ux, uy)` in the `200..824 × 192..816` (`624 × 624`) brand coordinate
/// space falls inside the VoxDock dual-capsule V silhouette matching `voxdock-icon.svg`.
fn inside_voxdock_mark(ux: f32, uy: f32) -> bool {
    inside_capsule(ux, uy, 332.0, 356.0, 512.0, 652.0, 76.0)
        || inside_capsule(ux, uy, 692.0, 356.0, 512.0, 652.0, 76.0)
}

/// Renders a crisp anti-aliased monochrome dual-capsule V glyph matching
/// `assets/icons/voxdock-tray.svg` for the system tray (template-ready on macOS).
pub fn build_waveform_icon_rgba(size: u32) -> (Vec<u8>, u32, u32) {
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    let scale = 624.0 / size as f32;
    const SUB: u32 = 4;
    const SUB_F: f32 = SUB as f32;
    const SAMPLES: f32 = (SUB * SUB) as f32;

    for y in 0..size {
        for x in 0..size {
            let mut hits = 0u32;
            for sy in 0..SUB {
                let uy = 192.0 + (y as f32 + (sy as f32 + 0.5) / SUB_F) * scale;
                for sx in 0..SUB {
                    let ux = 200.0 + (x as f32 + (sx as f32 + 0.5) / SUB_F) * scale;
                    if inside_voxdock_mark(ux, uy) {
                        hits += 1;
                    }
                }
            }
            if hits > 0 {
                let alpha = ((hits as f32 / SAMPLES) * 255.0).round() as u8;
                let idx = ((y * size + x) * 4) as usize;
                #[cfg(target_os = "macos")]
                let rgb = (0u8, 0u8, 0u8);
                #[cfg(not(target_os = "macos"))]
                let rgb = (59u8, 130u8, 246u8);
                rgba[idx] = rgb.0;
                rgba[idx + 1] = rgb.1;
                rgba[idx + 2] = rgb.2;
                rgba[idx + 3] = alpha;
            }
        }
    }

    (rgba, size, size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_rgba_tray_waveform_icon() {
        let (rgba, w, h) = build_waveform_icon_rgba(22);
        assert_eq!(w, 22);
        assert_eq!(h, 22);
        assert_eq!(rgba.len(), 22 * 22 * 4);
        assert!(rgba.as_chunks::<4>().0.iter().any(|px| px[3] == 255));
    }
}
