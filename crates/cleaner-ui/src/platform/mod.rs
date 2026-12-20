#[cfg(not(target_os = "windows"))]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

use gpui::{
    App, Bounds, Context, KeyBinding, Size, WindowBounds, WindowOptions, actions, px, size,
};

use crate::app::CleanerApp;
use crate::theme::Platform;

actions!(purged, [About, CheckForUpdates, OpenSettings]);

const SETTINGS_KEYS: &str = if cfg!(target_os = "macos") {
    "cmd-,"
} else {
    "ctrl-,"
};
const DEFAULT_SIZE: Size<f32> = Size {
    width: 1240.0,
    height: 765.0,
};
const MIN_SIZE: Size<f32> = Size {
    width: 1080.0,
    height: 700.0,
};

fn with_app(cx: &mut App, act: fn(&mut CleanerApp, &mut Context<CleanerApp>)) {
    let window = cx
        .active_window()
        .or_else(|| cx.windows().first().copied())
        .and_then(|w| w.downcast::<CleanerApp>());
    if let Some(window) = window {
        cx.defer(move |cx| {
            let _ = window.update(cx, |app, window, cx| {
                window.activate_window();
                act(app, cx);
            });
        });
    }
}

pub fn setup(cx: &mut App) {
    cx.on_action(|_: &About, cx| with_app(cx, CleanerApp::show_about));
    cx.on_action(|_: &CheckForUpdates, cx| with_app(cx, CleanerApp::show_updates));
    cx.on_action(|_: &OpenSettings, cx| with_app(cx, CleanerApp::open_settings));
    cx.bind_keys([KeyBinding::new(SETTINGS_KEYS, OpenSettings, None)]);
    native::setup(cx);
}

pub fn window_options(cx: &App) -> WindowOptions {
    let (width, height) = std::env::var("CLEANER_WINDOW")
        .ok()
        .and_then(|v| {
            let (w, h) = v.split_once('x')?;
            Some((w.parse().ok()?, h.parse().ok()?))
        })
        .unwrap_or((DEFAULT_SIZE.width, DEFAULT_SIZE.height));
    let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(MIN_SIZE.width), px(MIN_SIZE.height))),
        window_background: Platform::current().backdrop(),
        titlebar: Some(native::titlebar()),
        app_id: Some(cleaner_core::APP_ID.into()),
        ..Default::default()
    }
}

#[cfg(not(target_os = "windows"))]
use macos as native;
#[cfg(target_os = "windows")]
use windows as native;
