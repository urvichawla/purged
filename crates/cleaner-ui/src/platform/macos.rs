use cleaner_core::APP_NAME;
use gpui::{
    App, KeyBinding, Menu, MenuItem, SystemMenuType, TitlebarOptions, Window, actions, point, px,
};

use super::{About, CheckForUpdates, OpenSettings};

actions!(
    purged,
    [Quit, Hide, HideOthers, ShowAll, Minimize, CloseWindow]
);

fn with_window(cx: &mut App, act: fn(&mut Window)) {
    if let Some(window) = cx.active_window() {
        cx.defer(move |cx| {
            let _ = window.update(cx, |_, window, _| act(window));
        });
    }
}

pub fn setup(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &Minimize, cx| with_window(cx, |w| w.minimize_window()));
    cx.on_action(|_: &CloseWindow, cx| with_window(cx, |w| w.remove_window()));
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
        KeyBinding::new("cmd-m", Minimize, None),
        KeyBinding::new("cmd-w", CloseWindow, None),
    ]);
    cx.set_menus([
        Menu::new(APP_NAME).items([
            MenuItem::action(format!("About {APP_NAME}"), About),
            MenuItem::action("Check for Updates…", CheckForUpdates),
            MenuItem::separator(),
            MenuItem::action("Settings…", OpenSettings),
            MenuItem::separator(),
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action(format!("Hide {APP_NAME}"), Hide),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
            MenuItem::action(format!("Quit {APP_NAME}"), Quit),
        ]),
        Menu::new("Window").items([
            MenuItem::action("Minimize", Minimize),
            MenuItem::action("Close", CloseWindow),
        ]),
    ]);
}

pub fn titlebar() -> TitlebarOptions {
    TitlebarOptions {
        title: Some(APP_NAME.into()),
        appears_transparent: true,
        traffic_light_position: Some(point(px(24.0), px(24.0))),
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{Empty, TestAppContext};

    use super::*;

    #[gpui::test]
    fn shortcuts_quit_and_close(cx: &mut TestAppContext) {
        let quits = Rc::new(Cell::new(0));
        cx.update(setup);
        let (_, window) = cx.add_window_view(|_, _| Empty);
        let seen = quits.clone();
        window.update(|window, cx| {
            window.activate_window();
            cx.on_action(move |_: &Quit, _| seen.set(seen.get() + 1));
        });
        window.simulate_keystrokes("cmd-q");
        assert_eq!(quits.get(), 1);
        window.simulate_keystrokes("cmd-w");
        assert!(cx.update(|cx| cx.windows().is_empty()));
    }
}
