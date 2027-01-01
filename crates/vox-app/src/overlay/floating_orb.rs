use crate::theme::VoxPalette;
use gpui_kit::{
    Bounds, Context, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    Render, Window, WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, div, img,
    point, prelude::*, px, rgb, rgba, size,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;
use vox_engine::dictation::DictationState;

pub const ORB_SIZE: f32 = 64.0;
const ORB_CORE_SIZE: f32 = 46.0;
const ORB_DRAG_THRESHOLD_SQ: f32 = 36.0;
const ORB_BARS: usize = 5;

#[derive(Debug, Clone)]
pub struct OrbSnapshot {
    pub state: DictationState,
    pub levels: Vec<f32>,
}

/// Minimalist non-activating floating voice orb.
/// Click toggles dictation without stealing focus; drag anywhere to reposition.
pub struct FloatingOrbWindow {
    snapshot: OrbSnapshot,
    trigger_flag: Arc<AtomicBool>,
    drag_origin: Option<Point<Pixels>>,
    popup_drag: Option<vox_os::PopupDragSession>,
    did_drag: bool,
    smoothed_bars: [f32; ORB_BARS],
    smoothed_energy: f32,
    anim_phase: f32,
    last_tick: Instant,
}

impl FloatingOrbWindow {
    pub fn new(snapshot: OrbSnapshot, trigger_flag: Arc<AtomicBool>) -> Self {
        Self {
            snapshot,
            trigger_flag,
            drag_origin: None,
            popup_drag: None,
            did_drag: false,
            smoothed_bars: [0.22; ORB_BARS],
            smoothed_energy: 0.0,
            anim_phase: 0.0,
            last_tick: Instant::now(),
        }
    }

    pub fn update_snapshot(&mut self, snapshot: OrbSnapshot) {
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
        self.anim_phase = (self.anim_phase + dt * 5.2) % std::f32::consts::TAU;

        let targets = sample_target_bars(&self.snapshot.levels, self.anim_phase);
        let mut energy_sum = 0.0;
        for i in 0..ORB_BARS {
            let target = if self.snapshot.state == DictationState::Listening {
                targets[i]
            } else {
                0.2
            };
            let rate = if target > self.smoothed_bars[i] {
                0.42
            } else {
                0.18
            };
            self.smoothed_bars[i] += (target - self.smoothed_bars[i]) * rate;
            energy_sum += self.smoothed_bars[i];
        }
        let target_energy = if self.snapshot.state == DictationState::Listening {
            (energy_sum / ORB_BARS as f32).clamp(0.15, 1.0)
        } else {
            0.0
        };
        self.smoothed_energy += (target_energy - self.smoothed_energy) * 0.22;
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
        self.drag_origin = Some(event.position);
        self.popup_drag = vox_os::begin_popup_drag();
        self.did_drag = false;
        vox_os::resign_popup_key_focus();
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
        if event.pressed_button != Some(MouseButton::Left) {
            self.drag_origin = None;
            self.popup_drag = None;
            return;
        }
        if self.did_drag {
            if let Some(session) = self.popup_drag {
                vox_os::update_popup_drag(session);
            }
            return;
        }
        if let Some(origin) = self.drag_origin {
            let dx = f32::from(event.position.x - origin.x);
            let dy = f32::from(event.position.y - origin.y);
            if dx * dx + dy * dy >= ORB_DRAG_THRESHOLD_SQ {
                self.drag_origin = None;
                self.did_drag = true;
                if let Some(session) = self.popup_drag {
                    vox_os::update_popup_drag(session);
                } else {
                    window.start_window_move();
                }
            }
        }
    }

    fn on_mouse_up(
        &mut self,
        _event: &MouseUpEvent,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
        self.popup_drag = None;
        let should_trigger = self.drag_origin.take().is_some() && !self.did_drag;
        self.did_drag = false;
        vox_os::resign_popup_key_focus();
        if should_trigger {
            self.trigger_flag.store(true, Ordering::Release);
        }
    }
}

fn sample_target_bars(levels: &[f32], phase: f32) -> [f32; ORB_BARS] {
    const WEIGHTS: [f32; ORB_BARS] = [0.58, 0.86, 1.0, 0.86, 0.58];
    let mut out = [0.22; ORB_BARS];
    let len = levels.len();
    for i in 0..ORB_BARS {
        let ripple = 0.06 * (phase + i as f32 * 0.9).sin();
        let raw = if len > 0 {
            let idx = (i * len) / ORB_BARS;
            levels[idx].clamp(0.14, 1.0)
        } else {
            0.25
        };
        out[i] = ((raw + ripple) * WEIGHTS[i]).clamp(0.16, 1.0);
    }
    out
}

fn render_orb_center(
    state: DictationState,
    bars: &[f32; ORB_BARS],
    phase: f32,
) -> impl IntoElement {
    let white: gpui_kit::Hsla = rgb(0xFFFFFF).into();
    match state {
        DictationState::Listening => {
            let mut row = div().flex().items_center().justify_center().gap(px(2.5));
            for &level in bars {
                let h = 4.5 + level * 14.5;
                row = row.child(
                    div()
                        .w(px(2.5))
                        .h(px(h))
                        .rounded_full()
                        .bg(white.opacity(0.88 + 0.12 * level)),
                );
            }
            row.into_any_element()
        }
        DictationState::Transcribing | DictationState::Injecting => {
            let mut row = div()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(4.0))
                .h(px(16.0));
            for i in 0..3 {
                let wave = 0.5 + 0.5 * (phase - i as f32 * 0.95).sin();
                let dot_size = 4.0 + wave * 2.5;
                row = row.child(
                    div()
                        .w(px(dot_size))
                        .h(px(dot_size))
                        .rounded_full()
                        .bg(white.opacity(0.45 + 0.55 * wave)),
                );
            }
            row.into_any_element()
        }
        DictationState::Idle => div()
            .flex()
            .items_center()
            .justify_center()
            .child(img("voxdock/mark-color.png").size(px(26.0)))
            .into_any_element(),
    }
}

impl Render for FloatingOrbWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = VoxPalette::dark();
        let pulse = 0.5 + 0.5 * self.anim_phase.sin();

        let (halo_size, halo_bg, core_bg, core_border) = match self.snapshot.state {
            DictationState::Listening => {
                let expand = self.smoothed_energy * 12.0 + pulse * 3.0;
                (
                    ORB_CORE_SIZE + 4.0 + expand,
                    palette.recording.opacity(0.18 + 0.16 * self.smoothed_energy),
                    palette.recording,
                    rgba(0xFFFFFF44),
                )
            }
            DictationState::Transcribing | DictationState::Injecting => (
                ORB_CORE_SIZE + 6.0 + pulse * 8.0,
                palette.accent.opacity(0.16 + 0.14 * pulse),
                palette.accent_fill,
                rgba(0xFFFFFF44),
            ),
            DictationState::Idle => (
                ORB_CORE_SIZE,
                rgba(0x00000000).into(),
                rgba(0xFFFFFFF7).into(),
                rgba(0x0F172A1A),
            ),
        };

        div()
            .id("vox-floating-orb")
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .child(
                div()
                    .w(px(halo_size))
                    .h(px(halo_size))
                    .rounded_full()
                    .bg(halo_bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .w(px(ORB_CORE_SIZE))
                            .h(px(ORB_CORE_SIZE))
                            .rounded_full()
                            .bg(core_bg)
                            .border_1()
                            .border_color(core_border)
                            .hover(|s| s.border_color(palette.accent))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(render_orb_center(
                                self.snapshot.state,
                                &self.smoothed_bars,
                                self.anim_phase,
                            )),
                    ),
            )
    }
}

/// Builds `WindowOptions` for the non-activating floating orb anchored on the right edge.
pub fn floating_orb_window_options(
    display_bounds: Option<Bounds<gpui_kit::Pixels>>,
) -> WindowOptions {
    let bounds = if let Some(screen) = display_bounds {
        let x = screen.origin.x + screen.size.width - px(ORB_SIZE + 24.0);
        let y = screen.origin.y + (screen.size.height - px(ORB_SIZE)) / 2.0;
        Bounds::new(point(x, y), size(px(ORB_SIZE), px(ORB_SIZE)))
    } else {
        Bounds::new(
            point(px(920.0), px(380.0)),
            size(px(ORB_SIZE), px(ORB_SIZE)),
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
