#![cfg_attr(windows, windows_subsystem = "windows")]

use cleaner_ui::{Assets, CleanerApp, setup, window_options};
use gpui::{App, AppContext, TaskExt};

fn main() {
    if let Some(code) = cleaner_core::maintenance::run_from_args(std::env::args()) {
        std::process::exit(code);
    }
    gpui_platform::application()
        .with_assets(Assets)
        .run(|cx: &mut App| {
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            setup(cx);
            cx.open_window(window_options(cx), |window, cx| {
                cx.new(|cx| CleanerApp::new(window, cx))
            })
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}
