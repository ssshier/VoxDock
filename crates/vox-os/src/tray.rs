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

/// Checks if a point `(ux, uy)` in the `176..848` (`672 × 672`) brand coordinate space
/// falls inside the VoxDock 6-bar rounded waveform + sparkle silhouette.
fn inside_voxdock_mark(ux: f32, uy: f32) -> bool {
    const CAPSULES: &[(f32, f32, f32, f32)] = &[
        (241.0, 457.0, 567.0, 33.0), // Bar 1
        (349.0, 381.0, 643.0, 33.0), // Bar 2
        (457.0, 281.0, 743.0, 33.0), // Bar 3 (tallest)
        (565.0, 469.0, 612.0, 33.0), // Bar 4 lower stem
        (673.0, 361.0, 663.0, 33.0), // Bar 5
        (781.0, 457.0, 567.0, 33.0), // Bar 6
    ];
    for &(cx, y0, y1, r) in CAPSULES {
        let clamped_y = uy.clamp(y0, y1);
        let dx = ux - cx;
        let dy = uy - clamped_y;
        if dx * dx + dy * dy <= r * r {
            return true;
        }
    }
    // 4-point sparkle atop bar 4 centered at (565, 366) + subtle connecting neck
    let sx = (ux - 565.0).abs() / 56.0;
    let sy = (uy - 366.0).abs() / 66.0;
    if sx.sqrt() + sy.sqrt() <= 1.0 {
        return true;
    }
    if (ux - 565.0).abs() <= 13.0 && (410.0..=470.0).contains(&uy) {
        return true;
    }
    // Accent dot at (606, 313)
    let dx = ux - 606.0;
    let dy = uy - 313.0;
    dx * dx + dy * dy <= 16.0 * 16.0
}

/// Renders a crisp anti-aliased monochrome 6-bar VoxDock waveform + sparkle glyph
/// matching `assets/icons/voxdock-mark.svg` for the system tray (template-ready on macOS).
pub fn build_waveform_icon_rgba(size: u32) -> (Vec<u8>, u32, u32) {
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    let scale = 672.0 / size as f32;
    const SUB: u32 = 4;
    const SUB_F: f32 = SUB as f32;
    const SAMPLES: f32 = (SUB * SUB) as f32;

    for y in 0..size {
        for x in 0..size {
            let mut hits = 0u32;
            for sy in 0..SUB {
                let uy = 176.0 + (y as f32 + (sy as f32 + 0.5) / SUB_F) * scale;
                for sx in 0..SUB {
                    let ux = 176.0 + (x as f32 + (sx as f32 + 0.5) / SUB_F) * scale;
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
