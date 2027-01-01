pub mod floating_orb;

use crate::components::{render_processing_wave, render_waveform};
use crate::theme::{VoxPalette, typo};
use gpui_kit::{
    Bounds, Context, FontWeight, Render, Window, WindowBackgroundAppearance, WindowBounds,
    WindowKind, WindowOptions, div, point, prelude::*, px, rgb, rgba, size,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Instant;
use vox_engine::dictation::DictationState;

pub const OVERLAY_WIDTH: f32 = 204.0;
pub const OVERLAY_HEIGHT: f32 = 38.0;
const CAPSULE_BARS: usize = 11;

pub const OVERLAY_CMD_NONE: u8 = 0;
pub const OVERLAY_CMD_STOP: u8 = 1;
pub const OVERLAY_CMD_CANCEL: u8 = 2;

#[derive(Debug, Clone)]
pub struct OverlaySnapshot {
    pub state: DictationState,
    pub is_completed_flash: bool,
    pub levels: Vec<f32>,
}

/// Minimalist, zero-text floating voice capsule (`WindowKind::PopUp`).
/// Listening: `[×] • ||||||||| [✓]`, Processing: `[×] ~~~`, Done: `[✓]`.
pub struct OverlayCapsuleWindow {
    snapshot: OverlaySnapshot,
    command: Arc<AtomicU8>,
    smoothed_levels: Vec<f32>,
    anim_phase: f32,
    last_tick: Instant,
}

impl OverlayCapsuleWindow {
    pub fn new(snapshot: OverlaySnapshot, command: Arc<AtomicU8>) -> Self {
        Self {
            snapshot,
            command,
            smoothed_levels: vec![0.16; CAPSULE_BARS],
            anim_phase: 0.0,
            last_tick: Instant::now(),
        }
    }

    pub fn update_snapshot(&mut self, snapshot: OverlaySnapshot) {
        self.snapshot = snapshot;
        self.tick_animation();
    }

    pub fn tick_animation(&mut self) {
        let now = Instant::now();
        let dt = now
            .duration_since(self.last_tick)
            .as_secs_f32()
            .clamp(0.001, 0.1);
        self.last_tick = now;
        self.anim_phase = (self.anim_phase + dt * 5.8) % std::f32::consts::TAU;

        let src_len = self.snapshot.levels.len();
        for (i, slot) in self.smoothed_levels.iter_mut().enumerate() {
            let ripple = 0.05 * (self.anim_phase + i as f32 * 0.65).sin();
            let target = if self.snapshot.state == DictationState::Listening && src_len > 0 {
                let idx = (i * src_len) / CAPSULE_BARS;
                (self.snapshot.levels[idx].clamp(0.12, 1.0) + ripple).clamp(0.12, 1.0)
            } else {
                0.15
            };
            let rate = if target > *slot { 0.44 } else { 0.18 };
            *slot += (target - *slot) * rate;
        }
    }
}

impl Render for OverlayCapsuleWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = VoxPalette::dark();
        let overlay_bg = rgba(0x14151AF2);
        let overlay_border = rgba(0xFFFFFF22);
        let pill_bg = rgba(0xFFFFFF14);
        let pill_hover = rgba(0xFFFFFF26);
        let muted = rgb(0xA1A1AA);
        let pulse = 0.5 + 0.5 * self.anim_phase.sin();

        let cmd_cancel = Arc::clone(&self.command);
        let cmd_stop = Arc::clone(&self.command);

        if self.snapshot.is_completed_flash && self.snapshot.state == DictationState::Idle {
            return div()
                .id("floating-overlay-capsule")
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .h(px(34.0))
                        .px(px(14.0))
                        .rounded_full()
                        .bg(overlay_bg)
                        .border_1()
                        .border_color(palette.success.opacity(0.55))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            div()
                                .w(px(20.0))
                                .h(px(20.0))
                                .rounded_full()
                                .bg(palette.success.opacity(0.20))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(typo::CAPTION))
                                .font_weight(FontWeight::BOLD)
                                .text_color(palette.success)
                                .child("✓"),
                        ),
                );
        }

        let is_listening = self.snapshot.state == DictationState::Listening;

        let mut bar = div()
            .h(px(36.0))
            .px(px(7.0))
            .rounded_full()
            .overflow_hidden()
            .flex()
            .items_center()
            .gap(px(10.0))
            .bg(overlay_bg)
            .border_1()
            .border_color(overlay_border)
            .child(
                div()
                    .id("overlay-btn-cancel")
                    .flex_shrink_0()
                    .w(px(24.0))
                    .h(px(24.0))
                    .rounded_full()
                    .bg(pill_bg)
                    .hover(|s| s.bg(pill_hover))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .text_size(px(typo::CAPTION))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(muted)
                    .on_click(cx.listener(move |_, _, _, _| {
                        vox_os::resign_popup_key_focus();
                        cmd_cancel.store(OVERLAY_CMD_CANCEL, Ordering::Release);
                    }))
                    .child("×"),
            );

        if is_listening {
            let dot_halo = div()
                .flex_shrink_0()
                .w(px(12.0))
                .h(px(12.0))
                .rounded_full()
                .bg(palette.recording.opacity(0.16 + 0.22 * pulse))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(6.0))
                        .h(px(6.0))
                        .rounded_full()
                        .bg(palette.recording),
                );

            bar = bar
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(dot_halo)
                        .child(render_waveform(&self.smoothed_levels, palette.recording)),
                )
                .child(
                    div()
                        .id("overlay-btn-stop")
                        .flex_shrink_0()
                        .w(px(24.0))
                        .h(px(24.0))
                        .rounded_full()
                        .bg(palette.recording)
                        .hover(|s| s.bg(palette.recording.opacity(0.85)))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .text_size(px(typo::CAPTION))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.on_accent)
                        .on_click(cx.listener(move |_, _, _, _| {
                            vox_os::resign_popup_key_focus();
                            cmd_stop.store(OVERLAY_CMD_STOP, Ordering::Release);
                        }))
                        .child("✓"),
                );
        } else {
            bar = bar
                .child(render_processing_wave(self.anim_phase, palette.accent))
                .child(div().w(px(4.0)));
        }

        div()
            .id("floating-overlay-capsule")
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(bar)
    }
}

/// Builds `WindowOptions` for a zero-focus-stealing, always-on-top transparent capsule
/// anchored near bottom-center of the primary display.
pub fn overlay_window_options(display_bounds: Option<Bounds<gpui_kit::Pixels>>) -> WindowOptions {
    let bounds = if let Some(screen) = display_bounds {
        let x = screen.origin.x + (screen.size.width - px(OVERLAY_WIDTH)) / 2.0;
        let y = screen.origin.y + screen.size.height - px(OVERLAY_HEIGHT + 72.0);
        Bounds::new(point(x, y), size(px(OVERLAY_WIDTH), px(OVERLAY_HEIGHT)))
    } else {
        Bounds::new(
            point(px(540.0), px(760.0)),
            size(px(OVERLAY_WIDTH), px(OVERLAY_HEIGHT)),
        )
    };

    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus: false,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: true,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        ..WindowOptions::default()
    }
}
