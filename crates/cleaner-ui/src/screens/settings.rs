use cleaner_core::access::Access;
use cleaner_core::settings::{Accent, Appearance, THRESHOLDS};
use cleaner_core::units::format_bytes;
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, StyledImage, div, img,
    linear_color_stop, linear_gradient, px,
};

use super::{Menu, Tone, dropdown, notice_banner, page_title, status_pill};
use crate::app::{CleanerApp, REPOSITORY};
use crate::components::{Button, Icon, IconButton, glass, icon, slider, switch};
use crate::theme::{Mode, Theme, accent_color, font, space, weight};

const FULL_DISK_ACCESS_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles";
const PREVIEW_HEIGHT: f32 = 84.0;
const TILE_WIDTH: f32 = 150.0;
const CONTROLS_WIDTH: f32 = 290.0;

fn card_header(
    k: f32,
    theme: &Theme,
    glyph: Icon,
    title: &'static str,
    detail: &'static str,
) -> impl IntoElement {
    let p = theme.palette;
    let z = move |v: f32| px(v * k);
    div()
        .flex()
        .items_center()
        .gap(z(14.0))
        .child(icon(glyph).size(z(28.0)).text_color(p.text))
        .child(
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(z(font::SECTION))
                        .font_weight(weight::CARD)
                        .child(title),
                )
                .when(!detail.is_empty(), |d| {
                    d.child(
                        div()
                            .text_size(z(font::META))
                            .text_color(p.text_muted)
                            .child(detail),
                    )
                }),
        )
}

fn size_label(bytes: u64) -> String {
    format_bytes(bytes).replace(".0 ", " ")
}

fn setting_row(k: f32, label: &'static str, control: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0 * k))
        .text_size(px(font::BODY * k))
        .child(label)
        .child(control)
}

fn info_row(k: f32, theme: &Theme, glyph: Icon, label: &'static str, value: &'static str) -> Div {
    let p = theme.palette;
    setting_row(
        k,
        label,
        div()
            .flex()
            .items_center()
            .gap(px(8.0 * k))
            .text_color(p.text_muted)
            .child(icon(glyph).size(px(18.0 * k)).text_color(p.text_muted))
            .child(value),
    )
}

fn rows(k: f32, theme: &Theme, items: Vec<Div>) -> Div {
    let divider = theme.palette.divider;
    div()
        .flex()
        .flex_col()
        .children(items.into_iter().enumerate().map(move |(i, row)| {
            row.py(px(11.0 * k))
                .when(i > 0, |d| d.border_t_1().border_color(divider))
        }))
}

fn wallpaper(mode: Mode) -> gpui::Img {
    img(match mode {
        Mode::Light => "art/backdrop-light.svg",
        Mode::Dark => "art/backdrop-dark.svg",
    })
    .absolute()
    .inset_0()
    .size_full()
    .object_fit(ObjectFit::Cover)
}

fn preview(appearance: Appearance, height: f32) -> AnyElement {
    let radius = px(12.0);
    let frame = div()
        .relative()
        .w_full()
        .h(px(height))
        .flex()
        .rounded(radius)
        .overflow_hidden();
    let frame = match appearance {
        Appearance::System => frame
            .child(
                div()
                    .relative()
                    .flex_1()
                    .h_full()
                    .child(wallpaper(Mode::Light).rounded_l(radius)),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .h_full()
                    .child(wallpaper(Mode::Dark).rounded_r(radius)),
            ),
        Appearance::Light => frame.child(wallpaper(Mode::Light).rounded(radius)),
        Appearance::Dark => frame.child(wallpaper(Mode::Dark).rounded(radius)),
    };
    frame
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(img("art/orb-ball.svg").size(px(height * 0.56))),
        )
        .into_any_element()
}

fn inset(theme: &Theme) -> Div {
    div()
        .rounded(px(12.0))
        .bg(theme.palette.control.opacity(0.5))
        .border_1()
        .border_color(theme.palette.surface_border.opacity(0.6))
}

impl CleanerApp {
    pub(crate) fn settings_screen(
        &self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = theme.palette;
        let s = &self.settings;
        let mac = cfg!(target_os = "macos");
        let windows = theme.platform == crate::theme::Platform::Windows;
        let k = self.scale();
        let z = move |v: f32| px(v * k);

        let themes = div()
            .w_full()
            .flex()
            .gap(z(16.0))
            .children(Appearance::ALL.into_iter().map(|a| {
                let picked = a == s.appearance;
                let selector = format!("appearance-{}", a.label());
                div()
                    .id(SharedString::from(selector.clone()))
                    .debug_selector(move || selector)
                    .flex_1()
                    .min_w_0()
                    .max_w(z(TILE_WIDTH))
                    .flex()
                    .flex_col()
                    .gap(z(10.0))
                    .p(z(8.0))
                    .pb(z(10.0))
                    .rounded(z(12.0))
                    .border_2()
                    .border_color(if picked {
                        p.accent
                    } else {
                        p.accent.opacity(0.0)
                    })
                    .when(picked, |d| d.bg(p.control).shadow(theme.elevation()))
                    .cursor_pointer()
                    .hover(move |st| st.bg(p.control_hover))
                    .child(preview(a, PREVIEW_HEIGHT * k))
                    .child(
                        div()
                            .flex()
                            .justify_center()
                            .text_size(z(font::BODY))
                            .font_weight(if picked {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .child(a.label()),
                    )
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.set_appearance(a, window, cx)),
                    )
            }));

        let toggle = |id: &'static str, on: bool| {
            div()
                .id(id)
                .debug_selector(move || id.to_string())
                .cursor_pointer()
                .child(switch(theme, on))
        };
        let controls = inset(theme)
            .w(z(CONTROLS_WIDTH))
            .flex_shrink(1.0)
            .min_w(z(240.0))
            .flex()
            .flex_col()
            .justify_around()
            .px(z(20.0))
            .py(z(14.0))
            .child(setting_row(
                k,
                "Glass Effect",
                toggle("glass", s.glass)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_glass(cx))),
            ))
            .child(setting_row(
                k,
                "Transparency",
                div().when(!s.glass, |d| d.opacity(0.4)).child(slider(
                    theme,
                    "transparency",
                    120.0 * k,
                    s.transparency as f32 / 100.0,
                    cx.listener(|this, value: &f32, _, cx| {
                        if this.settings.glass {
                            this.set_transparency(*value, cx)
                        }
                    }),
                )),
            ))
            .child(setting_row(
                k,
                "Animations",
                toggle("animations", s.animations)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_animations(cx))),
            ));

        let accents = div()
            .w(z(64.0))
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .justify_around()
            .py(z(6.0))
            .children(Accent::ALL.into_iter().map(|a| {
                let picked = a == s.accent;
                let color = accent_color(a, theme.mode);
                let selector = format!("accent-{}", a.key());
                div()
                    .id(SharedString::from(selector.clone()))
                    .debug_selector(move || selector)
                    .size(z(36.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .border_2()
                    .border_color(if picked { color } else { color.opacity(0.0) })
                    .cursor_pointer()
                    .hover(|st| st.opacity(0.85))
                    .child(
                        div()
                            .size(z(28.0))
                            .rounded_full()
                            .bg(linear_gradient(
                                150.0,
                                linear_color_stop(color.blend(gpui::white().opacity(0.45)), 0.0),
                                linear_color_stop(color, 1.0),
                            ))
                            .border_1()
                            .border_color(gpui::white().opacity(0.5))
                            .shadow(theme.elevation()),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.set_accent(a, cx)))
            }));

        let appearance = glass(theme)
            .flex()
            .gap(z(space::SECTION))
            .px(z(space::CARD_X))
            .py(z(space::CARD_Y))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(z(18.0))
                    .child(card_header(
                        k,
                        theme,
                        Icon::Sun,
                        "Appearance",
                        "Choose your theme and style.",
                    ))
                    .child(themes),
            )
            .child(controls)
            .child(div().w(z(1.0)).my(z(6.0)).bg(p.divider))
            .child(accents);

        let threshold = s.large_file_threshold;
        let home = self.locations.as_ref().map(|l| l.home.clone());
        let skipped = s.excluded.iter().enumerate().map(|(i, path)| {
            let gone = path.clone();
            let shown = home
                .as_ref()
                .and_then(|h| path.strip_prefix(h).ok())
                .map(|rest| format!("~/{}", rest.display()))
                .unwrap_or_else(|| path.display().to_string());
            div()
                .flex()
                .items_center()
                .gap(z(10.0))
                .py(z(6.0))
                .when(i > 0, |d| d.border_t_1().border_color(p.divider))
                .child(icon(Icon::Folder).size(z(16.0)).text_color(p.text_muted))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(z(font::DETAIL))
                        .child(shown),
                )
                .child(
                    IconButton::new(("unskip", i), Icon::Close)
                        .plain()
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.remove_excluded(&gone, cx)),
                        ),
                )
        });
        let skip_list = div()
            .flex()
            .flex_col()
            .gap(z(4.0))
            .pt(z(12.0))
            .border_t_1()
            .border_color(p.divider)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(div().text_size(z(font::BODY)).child("Skipped Folders"))
                            .child(
                                div()
                                    .text_size(z(font::META))
                                    .text_color(p.text_muted)
                                    .child(if s.excluded.is_empty() {
                                        "Nothing skipped yet."
                                    } else {
                                        "Never shown for cleaning."
                                    }),
                            ),
                    )
                    .child(
                        Button::new("add-skip", "Add Folder")
                            .compact()
                            .on_click(cx.listener(|this, _, _, cx| this.add_excluded(cx))),
                    ),
            )
            .children(skipped);
        let cleanup = glass(theme)
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(z(6.0))
            .px(z(space::CARD_X))
            .py(z(space::CARD_Y))
            .child(card_header(
                k,
                theme,
                Icon::Settings,
                "Preferences",
                "How Purged starts, scans and cleans.",
            ))
            .child(rows(
                k,
                theme,
                vec![
                    setting_row(
                        k,
                        crate::words::local("Open at Login"),
                        toggle("launch-login", self.login_on)
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_login(cx))),
                    ),
                    setting_row(
                        k,
                        "Large File Size",
                        dropdown(
                            theme,
                            Menu {
                                id: "large-limit",
                                label: size_label(threshold),
                                current: threshold,
                                options: THRESHOLDS
                                    .into_iter()
                                    .map(|n| (n, size_label(n)))
                                    .collect(),
                            },
                            self.menu_open == Some("large-limit"),
                            |this, n, cx| this.set_threshold(n, cx),
                            cx,
                        ),
                    ),
                    setting_row(
                        k,
                        crate::words::local("Ask Before Moving to Trash"),
                        toggle("confirm-delete", s.confirm_delete)
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_confirm(cx))),
                    ),
                ]
                .into_iter()
                .chain(windows.then(|| {
                    setting_row(
                        k,
                        "Skip the Recycle Bin",
                        toggle("skip-bin", s.skip_recycle_bin)
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_skip_bin(cx))),
                    )
                }))
                .collect(),
            ))
            .child(skip_list);

        let status = self.disk_access;
        let granted = status == Access::Granted;
        let pill = match status {
            Access::Granted => status_pill(theme, "Granted", Tone::Good),
            Access::Missing => status_pill(theme, "Off", Tone::Warn),
            _ => status_pill(theme, "Unknown", Tone::Quiet),
        };
        let tint = if granted { p.accent } else { theme.warning() };
        let access = div()
            .flex()
            .flex_col()
            .gap(z(10.0))
            .p(z(16.0))
            .rounded(z(12.0))
            .bg(tint.opacity(0.09))
            .border_1()
            .border_color(tint.opacity(0.35))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(z(12.0))
                    .child(
                        div()
                            .size(z(40.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(z(10.0))
                            .bg(tint.opacity(0.16))
                            .child(icon(Icon::Shield).size(z(22.0)).text_color(tint)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(z(font::LABEL))
                                    .font_weight(weight::CARD)
                                    .child("Full Disk Access"),
                            )
                            .child(
                                div()
                                    .text_size(z(font::META))
                                    .text_color(p.text_muted)
                                    .child(if granted {
                                        "On. Scans see everything."
                                    } else {
                                        "Off. Some folders are skipped."
                                    }),
                            ),
                    )
                    .child(pill),
            )
            .child(
                div()
                    .text_size(z(font::DETAIL))
                    .line_height(z(19.0))
                    .text_color(p.text_muted)
                    .child(
                        "Lets Purged look inside Mail, Messages, Safari and other protected folders, so sizes add up and nothing gets missed. It only reads sizes. Nothing is uploaded.",
                    ),
            )
            .when(!granted, |d| {
                d.child(
                    div()
                        .text_size(z(font::DETAIL))
                        .text_color(p.text)
                        .child(
                            "Open Settings, turn on Purged (click + if it's missing), then come back.",
                        ),
                )
            })
            .when(!granted, |d| {
                d.child(
                div()
                    .flex()
                    .justify_end()
                    .gap(z(10.0))
                    .when(!granted, |d| {
                        d.child(
                            Button::new("check-access", "Check Again")
                                .compact()
                                .on_click(cx.listener(|this, _, _, cx| this.refresh_access(cx))),
                        )
                    })
                    .child(
                        Button::new("full-disk-access", "Open Settings")
                            .compact()
                            .on_click(|_, _, cx| cx.open_url(FULL_DISK_ACCESS_URL)),
                    ),
                )
            });
        let admin = div()
            .flex()
            .flex_col()
            .gap(z(10.0))
            .p(z(16.0))
            .rounded(z(12.0))
            .bg(p.accent.opacity(0.09))
            .border_1()
            .border_color(p.accent.opacity(0.35))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(z(12.0))
                    .child(
                        div()
                            .size(z(40.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(z(10.0))
                            .bg(p.accent.opacity(0.16))
                            .child(icon(Icon::Shield).size(z(22.0)).text_color(p.accent)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(z(font::LABEL))
                                    .font_weight(weight::CARD)
                                    .child("Admin Rights"),
                            )
                            .child(
                                div()
                                    .text_size(z(font::META))
                                    .text_color(p.text_muted)
                                    .child("Only when you run Maintenance."),
                            ),
                    )
                    .child(status_pill(theme, "As needed", Tone::Quiet)),
            )
            .child(
                div()
                    .text_size(z(font::DETAIL))
                    .line_height(z(19.0))
                    .text_color(p.text_muted)
                    .child(
                        "Purged runs with your normal account. Maintenance asks Windows for permission once per run, just for the tasks you picked. Nothing is uploaded.",
                    ),
            );
        let access = if windows {
            admin.into_any_element()
        } else {
            access.into_any_element()
        };
        let permissions = (mac || windows).then(|| {
            glass(theme)
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(z(12.0))
                .px(z(space::CARD_X))
                .py(z(space::CARD_Y))
                .child(card_header(
                    k,
                    theme,
                    Icon::Shield,
                    "Permissions & Privacy",
                    "",
                ))
                .child(access)
                .child(rows(
                    k,
                    theme,
                    vec![
                        info_row(k, theme, Icon::Check, "Internet Use", "Updates only"),
                        info_row(k, theme, Icon::GitHub, "Source Code", "Open source"),
                    ],
                ))
        });

        let version = format!("v{}", env!("CARGO_PKG_VERSION"));
        let footer = div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                Button::new("reset-settings", "Reset to Defaults")
                    .compact()
                    .leading(Icon::Reset)
                    .on_click(cx.listener(|this, _, window, cx| this.reset_settings(window, cx))),
            )
            .child(
                div()
                    .id("project-link")
                    .debug_selector(|| "project-link".into())
                    .flex()
                    .items_center()
                    .gap(z(8.0))
                    .text_size(z(font::META))
                    .text_color(p.text_muted)
                    .when(!REPOSITORY.is_empty(), |d| {
                        d.child(icon(Icon::GitHub).size(z(16.0)).text_color(p.text_muted))
                            .cursor_pointer()
                            .hover(|st| st.opacity(0.8))
                            .on_click(|_, _, cx| cx.open_url(REPOSITORY))
                    })
                    .child(format!(
                        "{version} · open source · your files never leave this computer"
                    )),
            );

        let updates = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(z(18.0))
            .child(self.auto_update_box("auto-update", theme, cx))
            .child(
                Button::new("check-updates", self.updates.button_label())
                    .on_click(cx.listener(|this, _, _, cx| this.show_updates(cx))),
            );

        div()
            .size_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(z(space::SECTION))
            .child(
                page_title(
                    theme,
                    "Settings",
                    "Customize Purged to work the way you like.",
                )
                .child(updates),
            )
            .when_some(self.notice.clone(), |d, message| {
                d.child(notice_banner(theme, message, cx))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(z(space::SECTION))
                    .p(z(16.0))
                    .rounded(z(20.0))
                    .bg(p.panel.opacity(0.55))
                    .border_1()
                    .border_color(p.panel_border.opacity(0.7))
                    .child(appearance)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .gap(z(space::SECTION))
                            .child(cleanup.flex_basis(px(0.0)))
                            .children(permissions.map(|d| d.flex_basis(px(0.0)))),
                    ),
            )
            .child(footer)
    }
}
