use gpui_kit::{Hsla, div, prelude::*, px};

/// Smooth vertical pill waveform with symmetric bell-curve weighting for live voice input.
pub fn render_waveform(levels: &[f32], bar_color: Hsla) -> impl IntoElement {
    let count = levels.len().max(1);
    let mid = (count as f32 - 1.0) * 0.5;
    let mut row = div()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(3.0))
        .h(px(20.0));

    for (i, &lvl) in levels.iter().enumerate() {
        let dist = if mid > 0.0 {
            ((i as f32 - mid).abs() / mid).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let envelope = 1.0 - 0.35 * dist * dist;
        let clamped = (lvl.clamp(0.10, 1.0) * envelope).clamp(0.12, 1.0);
        let h = 4.0 + clamped * 14.0;
        let alpha = (0.65 + 0.35 * clamped).clamp(0.55, 1.0);
        row = row.child(
            div()
                .w(px(2.5))
                .h(px(h))
                .rounded_full()
                .bg(bar_color.opacity(alpha)),
        );
    }
    row
}

/// Fluid harmonic sine-wave equalizer shown during transcription / AI polish (zero text).
pub fn render_processing_wave(phase: f32, bar_color: Hsla) -> impl IntoElement {
    const BARS: usize = 7;
    let mid = (BARS as f32 - 1.0) * 0.5;
    let mut row = div()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(3.5))
        .h(px(20.0));

    for i in 0..BARS {
        let dist = ((i as f32 - mid).abs() / mid).clamp(0.0, 1.0);
        let envelope = 1.0 - 0.30 * dist * dist;
        let wave = 0.5 + 0.5 * (phase - i as f32 * 0.62).sin();
        let h = 4.5 + wave * 12.5 * envelope;
        let alpha = 0.45 + 0.55 * wave;
        row = row.child(
            div()
                .w(px(3.0))
                .h(px(h))
                .rounded_full()
                .bg(bar_color.opacity(alpha)),
        );
    }
    row
}
