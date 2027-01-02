pub mod actions;
pub mod actions_compute;
pub mod actions_onboarding;
pub mod actions_v013;
pub mod actions_v014;
pub mod app_chrome;
pub mod app_shell;
pub mod components;
pub mod overlay;
pub mod overlay_host;
pub mod runtime;
pub mod state;
pub mod theme;
pub mod views;

use app_shell::WorkbenchShell;
use gpui_kit::{
    AppContext, AssetSource, Bounds, KeyBinding, Menu, MenuItem, Result, SharedString, TaskExt,
    TitlebarOptions, WindowBounds, WindowOptions, px, size,
};
use std::borrow::Cow;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use vox_os::{SingleInstanceGuard, SingleInstanceOutcome};

gpui_kit::actions!(voxdock, [Quit, HideWindow, ShowWindow]);

const VOXDOCK_MARK_SVG: &[u8] = include_bytes!("../../../assets/icons/voxdock-mark.svg");
const VOXDOCK_MARK_COLOR_PNG: &[u8] = include_bytes!("../../../assets/icons/voxdock-mark-color.png");

/// Composite asset source providing our bespoke VoxDock brand mark SVG & full-color PNG
/// alongside the full bundled Lucide icon catalog (`gpui_kit::assets::AllAssets`).
#[derive(Clone, Copy, Debug, Default)]
struct VoxDockAssets;

impl AssetSource for VoxDockAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path == "voxdock/mark.svg" {
            return Ok(Some(Cow::Borrowed(VOXDOCK_MARK_SVG)));
        }
        if path == "voxdock/mark-color.png" {
            return Ok(Some(Cow::Borrowed(VOXDOCK_MARK_COLOR_PNG)));
        }
        gpui_kit::assets::AllAssets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        gpui_kit::assets::AllAssets.list(path)
    }
}

fn acquire_single_instance() -> Option<SingleInstanceGuard> {
    let allow_multi = std::env::var("VOXDOCK_ALLOW_MULTI_INSTANCE")
        .map(|v| v.trim() == "1" || v.trim().eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let custom_data_dir = std::env::var("VOXDOCK_DATA_DIR")
        .ok()
        .is_some_and(|v| !v.trim().is_empty());
    if allow_multi || custom_data_dir {
        return None;
    }

    let lock_path = vox_engine::paths::default_data_dir().join(".voxdock.lock");
    match SingleInstanceGuard::try_acquire(&lock_path) {
        Ok(SingleInstanceOutcome::Acquired(guard)) => Some(guard),
        Ok(SingleInstanceOutcome::AlreadyRunning { existing_pid }) => {
            tracing::info!(
                pid = ?existing_pid,
                "VoxDock is already running; activating existing instance"
            );
            if let Some(pid) = existing_pid {
                vox_os::activate_running_process(pid);
            }
            std::process::exit(0);
        }
        Err(err) => {
            tracing::warn!("single-instance lock check failed: {err}");
            None
        }
    }
}

pub fn run_desktop_app() {
    let _instance_guard = acquire_single_instance();
    let is_quitting = Arc::new(AtomicBool::new(false));
    let quitting_for_run = Arc::clone(&is_quitting);

    let app = gpui_kit::application().with_assets(VoxDockAssets);
    app.on_reopen(|cx| {
        cx.activate(true);
        cx.foreground_executor()
            .spawn(async {
                vox_os::show_main_window();
            })
            .detach();
    });

    app.run(move |cx| {
        gpui_kit::init(cx);
        let quitting_for_action = Arc::clone(&quitting_for_run);
        #[cfg(target_os = "macos")]
        cx.bind_keys([
            KeyBinding::new("cmd-q", Quit, None),
            KeyBinding::new("cmd-w", HideWindow, None),
            KeyBinding::new("cmd-h", HideWindow, None),
        ]);
        #[cfg(not(target_os = "macos"))]
        cx.bind_keys([
            KeyBinding::new("ctrl-q", Quit, None),
            KeyBinding::new("ctrl-w", HideWindow, None),
        ]);
        cx.on_action(move |_: &Quit, cx| {
            quitting_for_action.store(true, Ordering::Release);
            cx.quit();
        });
        cx.on_action(|_: &HideWindow, cx| {
            cx.foreground_executor()
                .spawn(async {
                    vox_os::hide_main_window();
                })
                .detach();
        });
        cx.on_action(|_: &ShowWindow, cx| {
            cx.activate(true);
            cx.foreground_executor()
                .spawn(async {
                    vox_os::show_main_window();
                })
                .detach();
        });
        cx.set_menus(vec![Menu::new("VoxDock").items([
            MenuItem::action("Show VoxDock", ShowWindow),
            MenuItem::action("Hide to Menu Bar", HideWindow),
            MenuItem::separator(),
            MenuItem::action("Quit VoxDock", Quit),
        ])]);

        let bounds = Bounds::centered(None, size(px(1220.0), px(780.0)), cx);
        #[cfg(target_os = "macos")]
        let titlebar = Some(TitlebarOptions {
            title: Some("VoxDock".into()),
            appears_transparent: true,
            traffic_light_position: Some(gpui_kit::point(px(14.0), px(15.0))),
        });
        #[cfg(not(target_os = "macos"))]
        let titlebar = Some(TitlebarOptions {
            title: Some("VoxDock".into()),
            appears_transparent: true,
            traffic_light_position: None,
        });
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar,
            ..WindowOptions::default()
        };
        let quitting_for_close = Arc::clone(&quitting_for_run);
        let quitting_for_shell = Arc::clone(&quitting_for_run);
        gpui_kit::open_window(opts, cx, move |window, cx| {
            window.on_window_should_close(cx, move |_window, cx| {
                if quitting_for_close.load(Ordering::Acquire) {
                    return true;
                }
                cx.foreground_executor()
                    .spawn(async {
                        vox_os::hide_main_window();
                    })
                    .detach();
                false
            });
            let shell = cx.new(|cx| WorkbenchShell::new_with_quit_flag(quitting_for_shell, cx));
            let focus_handle = shell.read(cx).focus_handle.clone();
            window.focus(&focus_handle, cx);
            shell
        })
        .detach_and_log_err(cx);
    });
}
