use cleaner_core::startup::StartupItem;
use gpui::prelude::FluentBuilder;
use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};

use super::{
    Menu, chip, dropdown, kind_badge, notice_banner, page_title, status_card, summary_card,
};
use crate::app::{CleanerApp, Load, StartupSort};
use crate::components::{Button, Icon, IconButton, glass, icon, spinner, switch, tip};
use crate::theme::{Theme, font, space};

impl CleanerApp {
    pub(crate) fn startup_screen(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme.palette;
        let body = match &self.startup {
            Load::Idle | Load::Loading { .. } => status_card(
                theme,
                spinner("startup-spinner", 34.0, p.text, cx),
                "Checking what starts with your computer…",
                "This only takes a moment.",
            )
            .into_any_element(),
            Load::Ready(items) if items.is_empty() => status_card(
                theme,
                icon(Icon::Check).size(px(38.0)).text_color(p.success),
                "Nothing extra starts up",
                "No background helpers were found.",
            )
            .into_any_element(),
            Load::Ready(items) => self.startup_list(theme, items, cx).into_any_element(),
        };

        let query = self.startup_query.clone();
        let search = div()
            .id("startup-search")
            .debug_selector(|| "startup-search".into())
            .track_focus(&self.startup_focus)
            .w(px(220.0))
            .h(px(40.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(14.0))
            .rounded(px(10.0))
            .bg(p.control)
            .border_1()
            .border_color(p.surface_border)
            .focus(move |s| s.border_color(p.accent))
            .cursor_text()
            .child(icon(Icon::Search).size(px(16.0)).text_color(p.text_muted))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(font::DETAIL))
                    .when(query.is_empty(), |d| {
                        d.text_color(p.text_faint).child("Search helpers…")
                    })
                    .when(!query.is_empty(), |d| d.child(query.clone())),
            )
            .on_click(cx.listener(|this, _, window, cx| {
                window.focus(&this.startup_focus, cx);
            }))
            .on_key_down(cx.listener(|this, event, _, cx| this.type_startup_search(event, cx)));
        let sort = dropdown(
            theme,
            Menu {
                id: "startup-sort",
                label: format!("Sort by: {}", self.startup_sort.label()),
                current: self.startup_sort,
                options: StartupSort::ALL
                    .into_iter()
                    .map(|s| (s, s.label().to_string()))
                    .collect(),
            },
            self.menu_open == Some("startup-sort"),
            |this, sort, cx| this.set_startup_sort(sort, cx),
            cx,
        );

        div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(space::SECTION))
            .child(
                page_title(
                    theme,
                    "Startup Apps",
                    "Helpers that start on their own and run in the background.",
                )
                .child(div().flex().gap(px(10.0)).child(search).child(sort)),
            )
            .when_some(self.notice.clone(), |d, message| {
                d.child(notice_banner(theme, message, cx))
            })
            .child(body)
    }

    fn startup_list(
        &self,
        theme: &Theme,
        items: &[StartupItem],
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = theme.palette;
        let busy = self.is_trashing();
        let yours = items.iter().filter(|i| i.removable).count();
        let switchable = items.iter().any(StartupItem::can_turn_off);
        let off = items.iter().filter(|i| i.turned_off).count();
        let (settings_label, settings_url) = if cfg!(target_os = "windows") {
            ("Startup Settings", "ms-settings:startupapps")
        } else {
            (
                "Login Items",
                "x-apple.systempreferences:com.apple.LoginItems-Settings.extension",
            )
        };

        let summary = summary_card(
            theme,
            format!("{} helpers", items.len()),
            if switchable {
                format!(
                    "{} on · {off} turned off · switch any back on whenever you like",
                    items.len() - off
                )
            } else {
                crate::words::local_string(format!(
                    "{yours} you can remove · removed ones go to the Trash"
                ))
            },
        )
        .child(
            div()
                .flex()
                .flex_none()
                .gap(px(12.0))
                .child(
                    Button::new("startup-refresh", "Refresh")
                        .disabled(busy)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.startup = Load::Idle;
                            this.find_startup(cx);
                        })),
                )
                .child(
                    Button::new("login-items", settings_label)
                        .on_click(move |_, _, cx| cx.open_url(settings_url)),
                ),
        );

        let count = |f: Option<bool>| {
            items
                .iter()
                .filter(|i| f.is_none_or(|login| i.kind.is_login() == login))
                .count()
        };
        let filters = [
            (None, "All"),
            (Some(true), crate::words::local("Login Items")),
            (Some(false), "Background Items"),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (f, label))| {
            chip(
                theme,
                format!("{label} {}", count(f)),
                self.startup_filter == f,
            )
            .id(("startup-filter", i))
            .debug_selector(move || format!("startup-filter-{i}"))
            .on_click(cx.listener(move |this, _, _, cx| this.set_startup_filter(f, cx)))
        })
        .collect::<Vec<_>>();

        let shown = self.visible_startup(items);
        let empty = shown.is_empty();
        let rows = glass(theme).overflow_hidden().flex().flex_col().children(
            shown.into_iter().enumerate().map(|(row, (i, item))| {
                let path = item.path.clone();
                let reveal = item.reveal_target();
                let owner = item
                    .owner()
                    .map(|o| format!("Part of {o} · {}", item.detail))
                    .unwrap_or_else(|| item.detail.clone());
                let toggle_path = item.path.clone();
                let waiting = self.startup_busy.contains(&item.path);
                let control =
                    if item.can_turn_off() {
                        div()
                            .id(("toggle-startup", i))
                            .debug_selector(move || format!("toggle-startup-{i}"))
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .cursor_pointer()
                            .when(waiting, |d| d.opacity(0.5))
                            .child(
                                div()
                                    .text_size(px(font::DETAIL))
                                    .text_color(p.text_muted)
                                    .child(if item.turned_off { "Off" } else { "On" }),
                            )
                            .child(switch(theme, !item.turned_off))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.toggle_startup(toggle_path.clone(), cx)
                            }))
                            .into_any_element()
                    } else if item.removable {
                        Button::new(("remove-startup", i), "Remove")
                            .compact()
                            .disabled(busy)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.remove_startup(path.clone(), cx)
                            }))
                            .into_any_element()
                    } else {
                        div()
                    .id(("startup-shared", i))
                    .debug_selector(move || format!("startup-shared-{}", i))
                    .text_size(px(font::DETAIL))
                    .text_color(p.text_faint)
                    .tooltip(tip(
                        "Installed for every account on this computer. Turn it off in Login Items.",
                    ))
                    .child("For all users")
                    .into_any_element()
                    };
                let (status, status_help) = if item.turned_off {
                    ("Turned off", crate::words::local("macOS won't start it."))
                } else {
                    (
                        crate::words::local(item.kind.label()),
                        crate::words::local(item.kind.explain()),
                    )
                };
                div()
                    .flex()
                    .items_center()
                    .gap(px(16.0))
                    .px(px(space::CARD_X))
                    .py(px(space::ROW_Y))
                    .when(row > 0, |d| d.border_t_1().border_color(p.divider))
                    .child(kind_badge(
                        theme,
                        if item.kind.is_login() {
                            Icon::Play
                        } else {
                            Icon::Settings
                        },
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .text_size(px(font::LABEL))
                                            .font_weight(FontWeight::MEDIUM)
                                            .truncate()
                                            .child(item.name.clone()),
                                    )
                                    .when_some(item.caution(), |d, warning| {
                                        d.child(
                                            div()
                                                .id(("startup-caution", i))
                                                .debug_selector(move || {
                                                    format!("startup-caution-{}", i)
                                                })
                                                .child(
                                                    icon(Icon::Alert)
                                                        .size(px(15.0))
                                                        .text_color(theme.warning()),
                                                )
                                                .tooltip(tip(warning)),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(px(font::DETAIL))
                                    .text_color(p.text_muted)
                                    .truncate()
                                    .child(owner),
                            ),
                    )
                    .child(
                        div()
                            .id(("startup-kind", i))
                            .debug_selector(move || format!("startup-kind-{}", i))
                            .flex_none()
                            .w(px(160.0))
                            .flex()
                            .flex_col()
                            .tooltip(tip(status_help))
                            .child(
                                div()
                                    .text_size(px(font::DETAIL))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(status),
                            )
                            .child(
                                div()
                                    .text_size(px(font::META))
                                    .text_color(p.text_muted)
                                    .child(if item.kind.is_login() {
                                        crate::words::local("Login item")
                                    } else {
                                        "Background item"
                                    }),
                            ),
                    )
                    .child(
                        IconButton::new(("reveal-startup", i), Icon::Reveal)
                            .plain()
                            .on_click(move |_, _, cx| cx.reveal_path(&reveal)),
                    )
                    .child(
                        div()
                            .flex_none()
                            .w(px(100.0))
                            .flex()
                            .justify_end()
                            .child(control),
                    )
            }),
        );
        let rows = if empty {
            status_card(
                theme,
                icon(Icon::Search).size(px(34.0)).text_color(p.text_faint),
                "No matches",
                "Try another name or filter.",
            )
            .into_any_element()
        } else {
            rows.into_any_element()
        };

        div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(summary)
            .child(div().flex().items_center().gap(px(4.0)).children(filters))
            .child(rows)
    }
}
