#[cfg(not(target_os = "windows"))]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

use gpui::{App, Bounds, Size, WindowBounds, WindowOptions, px, size};

use crate::theme::Platform;

const DEFAULT_SIZE: Size<f32> = Size {
    width: 1240.0,
    height: 765.0,
};
const MIN_SIZE: Size<f32> = Size {
    width: 1080.0,
    height: 700.0,
};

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
