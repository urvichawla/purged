use gpui::TitlebarOptions;

pub fn titlebar() -> TitlebarOptions {
    TitlebarOptions {
        title: Some(cleaner_core::APP_NAME.into()),
        appears_transparent: true,
        traffic_light_position: None,
    }
}

pub fn setup(_: &mut gpui::App) {}
