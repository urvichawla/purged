use gpui::{TitlebarOptions, point, px};

pub fn titlebar() -> TitlebarOptions {
    TitlebarOptions {
        title: Some(cleaner_core::APP_NAME.into()),
        appears_transparent: true,
        traffic_light_position: Some(point(px(24.0), px(24.0))),
    }
}
