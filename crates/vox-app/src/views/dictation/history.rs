use crate::app_shell::WorkbenchShell;
use crate::components::{HistoryStreamConfig, render_history_stream};
use crate::state::WorkbenchState;
use crate::theme::VoxPalette;
use gpui_kit::{Context, IntoElement};
use vox_i18n::I18n;

/// Content-first dictation history stream for the right activity column.
pub fn render_history_card(
    state: &WorkbenchState,
    i18n: &I18n,
    palette: VoxPalette,
    cx: &mut Context<WorkbenchShell>,
) -> impl IntoElement {
    render_history_stream(
        HistoryStreamConfig {
            title: i18n.t("dictation-history-title"),
            id_prefix: "hist",
            limit: 8,
            allow_delete: true,
        },
        state,
        i18n,
        palette,
        cx,
    )
}
