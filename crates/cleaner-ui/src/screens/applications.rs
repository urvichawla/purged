use std::time::SystemTime;

use cleaner_core::apps::{AppKind, InstalledApp};
use cleaner_core::units::{format_ago, format_bytes, format_date};
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, img, px,
};

use super::{Menu, chip, dropdown, notice_banner, page_title, status_card};
use crate::app::{AppSort, CleanerApp, Load};
use crate::components::{
    Button, Icon, IconButton, checkbox, glass, icon, letter_badge, spinner, tip,
};
use crate::theme::{Theme, font, space, weight};

const ROW_ICON: f32 = 32.0;
const DETAIL_ICON: f32 = 72.0;
const SIZE_COLUMN: f32 = 84.0;
const DETAIL_MIN: f32 = 300.0;
const SEARCH_WIDTH: f32 = 230.0;

fn installed_label(app: &InstalledApp) -> String {
    app.installed
        .map(|at| format!("Installed {}", format_date(at)))
        .unwrap_or_else(|| "Install date unknown".to_string())
}

fn idle_label(app: &InstalledApp) -> Option<String> {
    let idle = format_ago(app.unused_for(SystemTime::now())?);
    let idle = idle.trim_end_matches(" ago");
    Some(if app.last_used?.seen_opening {
        format!("Not opened in {idle}")
    } else {
        format!("No activity in {idle}")
    })
}

fn app_icon(app: &InstalledApp, size: f32) -> AnyElement {
    match &app.icon {
        Some(path) => img(path.clone())
            .size(px(size))
            .flex_none()
            .into_any_element(),
        None => letter_badge(&app.name, size).into_any_element(),
    }
}

impl CleanerApp {
    pub(crate) fn applications(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme.palette;
        let body = match &self.apps {
            Load::Idle | Load::Loading { .. } => status_card(
                theme,
                spinner("apps-spinner", 34.0, p.text, cx),
                "Looking at your apps…",
                "Measuring each app and the files it left around.",
            )
            .into_any_element(),
            Load::Ready(found) if found.is_empty() => status_card(
                theme,
                icon(Icon::Apps).size(px(38.0)).text_color(p.text_faint),
                "No apps to remove",
                "Apps that come with your computer aren't listed.",
            )
            .into_any_element(),
            Load::Ready(_) => self.app_browser(theme, cx).into_any_element(),
        };

        let query = self.app_query.clone();
        let search = div()
            .id("app-search")
            .debug_selector(|| "app-search".into())
            .track_focus(&self.search_focus)
            .w(px(SEARCH_WIDTH))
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
                        d.text_color(p.text_faint).child("Search applications…")
                    })
                    .when(!query.is_empty(), |d| d.child(query.clone())),
            )
            .on_click(cx.listener(|this, _, window, cx| {
                window.focus(&this.search_focus, cx);
            }))
            .on_key_down(cx.listener(|this, event, _, cx| this.type_search(event, cx)));

        let sort = dropdown(
            theme,
            Menu {
                id: "app-sort",
                label: format!("Sort by: {}", self.app_sort.label()),
                current: self.app_sort,
                options: [AppSort::Size, AppSort::Name, AppSort::LastOpened]
                    .into_iter()
                    .map(|s| (s, s.label().to_string()))
                    .collect(),
            },
            self.menu_open == Some("app-sort"),
            |this, sort, cx| this.set_app_sort(sort, cx),
            cx,
        );

        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(space::SECTION))
            .child(
                page_title(
                    theme,
                    "Applications",
                    "Remove an app along with the files it leaves behind.",
                )
                .child(div().flex().gap(px(10.0)).child(search).child(sort)),
            )
            .when_some(self.notice.clone(), |d, message| {
                d.child(notice_banner(theme, message, cx))
            })
            .when_some(self.app_removing.as_ref(), |d, removing| {
                d.child(
                    glass(theme)
                        .flex()
                        .items_center()
                        .gap(px(14.0))
                        .px(px(20.0))
                        .py(px(12.0))
                        .child(spinner("uninstall-spinner", 20.0, p.text, cx))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .text_size(px(font::BODY))
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(format!("Removing {}…", removing.name)),
                                )
                                .child(
                                    div()
                                        .text_size(px(font::DETAIL))
                                        .text_color(p.text_muted)
                                        .child("Finish in its uninstaller window. Purged carries on when it's gone."),
                                ),
                        )
                        .child(
                            Button::new("stop-waiting", "Stop Waiting")
                                .compact()
                                .on_click(cx.listener(|this, _, _, cx| this.stop_waiting(cx))),
                        ),
                )
            })
            .child(div().flex_1().min_h_0().flex().flex_col().child(body))
    }

    fn app_browser(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme.palette;
        let k = self.scale();
        let any_tickable = self
            .apps
            .ready()
            .is_some_and(|found| found.iter().any(|a| a.kind == AppKind::Bundle));
        let busy = self.is_trashing();
        let shown = self.visible_apps();
        let current = self.shown_app().map(|a| a.path.clone());
        let ticked: Vec<&InstalledApp> = self
            .apps
            .ready()
            .into_iter()
            .flatten()
            .filter(|a| self.app_ticked.contains(&a.path))
            .collect();
        let ticked_bytes: u64 = ticked.iter().map(|a| a.total_bytes()).sum();
        let all_bytes: u64 = shown.iter().map(|a| a.total_bytes()).sum();

        let summary = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(20.0 * k))
            .py(px(18.0 * k))
            .rounded(px(12.0 * k))
            .bg(p.control.opacity(0.55))
            .border_1()
            .border_color(p.surface_border.opacity(0.7))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(font::DETAIL * k))
                            .text_color(p.text_muted)
                            .child(match ticked.len() {
                                0 => "Total Reclaimable Space".to_string(),
                                1 => "1 app selected".to_string(),
                                n => format!("{n} apps selected"),
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(font::STAT * k))
                            .font_weight(weight::NUMBER)
                            .text_color(theme.palette.heading)
                            .child(format_bytes(if ticked.is_empty() {
                                all_bytes
                            } else {
                                ticked_bytes
                            })),
                    ),
            )
            .child(
                IconButton::new("apps-refresh", Icon::Refresh).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.apps = Load::Idle;
                        this.find_apps(cx);
                    },
                )),
            )
            .when(any_tickable, |d| {
                d.child(
                    Button::new("uninstall-ticked", "Uninstall Selected")
                        .primary()
                        .disabled(busy || ticked.is_empty())
                        .on_click(cx.listener(|this, _, _, cx| this.uninstall_ticked(cx))),
                )
            });

        let unused = self.unused_apps();
        let filter = div()
            .flex()
            .gap(px(6.0))
            .child(
                chip(theme, "All apps", !self.app_unused)
                    .id("apps-all")
                    .debug_selector(|| "apps-all".into())
                    .on_click(cx.listener(|this, _, _, cx| this.show_unused(false, cx))),
            )
            .child(
                chip(
                    theme,
                    format!("Not opened in 6 months · {unused}"),
                    self.app_unused,
                )
                .id("apps-unused")
                .debug_selector(|| "apps-unused".into())
                .on_click(cx.listener(|this, _, _, cx| this.show_unused(true, cx))),
            );

        let column = |label: &'static str, value: String, strong: bool| {
            div()
                .w(px(SIZE_COLUMN * k))
                .flex_none()
                .flex()
                .flex_col()
                .items_end()
                .child(
                    div()
                        .text_size(px(font::CAPTION))
                        .text_color(p.text_faint)
                        .child(label),
                )
                .child(
                    div()
                        .text_size(px(font::BODY * k))
                        .font_weight(if strong {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .child(value),
                )
        };
        let rows = div()
            .id("app-rows")
            .debug_selector(|| "app-rows".into())
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .children(shown.iter().enumerate().map(|(i, app)| {
                let path = app.path.clone();
                let tick_path = app.path.clone();
                let selected = current.as_ref() == Some(&app.path);
                let can_tick = app.kind == AppKind::Bundle;
                let checked = self.app_ticked.contains(&app.path);
                let selector = format!("app-{}", app.name);
                let idle = idle_label(app);
                let meta = idle.clone().unwrap_or_else(|| installed_label(app));
                let left = app.leftover_bytes();
                div()
                    .id(("app-row", i))
                    .debug_selector(move || selector)
                    .flex()
                    .items_center()
                    .gap(px(14.0))
                    .px(px(14.0 * k))
                    .py(px(8.0 * k))
                    .rounded(px(10.0 * k))
                    .when(selected, |d| d.bg(p.selection))
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.control_hover.opacity(0.6)))
                    .when(can_tick, |d| {
                        d.child(
                            div()
                                .id(("app-tick", i))
                                .debug_selector(move || format!("tick-{i}"))
                                .child(checkbox(theme, checked))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.tick_app(tick_path.clone(), cx);
                                })),
                        )
                    })
                    .when(!can_tick && any_tickable, |d| {
                        d.child(div().size(px(22.0)).flex_none())
                    })
                    .child(app_icon(app, ROW_ICON * k))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(font::LABEL * k))
                                    .font_weight(FontWeight::MEDIUM)
                                    .truncate()
                                    .child(app.name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(font::META))
                                    .text_color(if idle.is_some() {
                                        theme.warning()
                                    } else {
                                        p.text_muted
                                    })
                                    .truncate()
                                    .child(meta),
                            ),
                    )
                    .child(column("App", format_bytes(app.bytes), false))
                    .child(column(
                        "Leftovers",
                        if left == 0 {
                            "None".to_string()
                        } else {
                            format_bytes(left)
                        },
                        left > 0,
                    ))
                    .on_click(cx.listener(move |this, _, _, cx| this.select_app(path.clone(), cx)))
            }));
        let rows = if shown.is_empty() {
            status_card(
                theme,
                icon(Icon::Search).size(px(34.0)).text_color(p.text_faint),
                if self.app_unused && self.app_query.trim().is_empty() {
                    "Nothing left here"
                } else {
                    "No matches"
                },
                if self.app_unused && self.app_query.trim().is_empty() {
                    "No other app looks unused."
                } else {
                    "Try another name."
                },
            )
            .flex_1()
            .into_any_element()
        } else {
            rows.into_any_element()
        };

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .gap(px(space::SECTION))
            .child(
                glass(theme)
                    .flex_grow(1.3)
                    .flex_basis(px(0.0))
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(8.0 * k))
                    .p(px(14.0 * k))
                    .child(summary)
                    .when(unused > 0 || self.app_unused, |d| d.child(filter))
                    .child(rows),
            )
            .children(self.shown_app().map(|app| self.app_details(theme, app, cx)))
    }

    fn app_details(&self, theme: &Theme, app: &InstalledApp, cx: &mut Context<Self>) -> AnyElement {
        let p = theme.palette;
        let k = self.scale();
        let reveal = app.path.clone();
        let native = app.kind != AppKind::Bundle;
        let removing = self.app_removing.is_some();
        let can_reveal = self.demo || app.path.exists();
        let home = if self.demo && native {
            Some(cleaner_core::demo::home())
        } else {
            self.locations.as_ref().map(|l| l.home.clone())
        };
        let boxed = || {
            div()
                .flex()
                .flex_col()
                .px(px(16.0 * k))
                .py(px(12.0 * k))
                .rounded(px(12.0))
                .bg(p.control)
                .border_1()
                .border_color(p.surface_border.opacity(0.7))
        };
        let line = |id: usize, label: &'static str, help: &'static str, bytes: u64| {
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .py(px(4.0 * k))
                .text_size(px(font::BODY))
                .child(label)
                .when(!help.is_empty(), |d| {
                    d.child(
                        div()
                            .id(("leftover-help", id))
                            .debug_selector(move || format!("leftover-help-{}", id))
                            .child(icon(Icon::Info).size(px(13.0)).text_color(p.text_faint))
                            .tooltip(tip(help)),
                    )
                })
                .child(div().flex_1())
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .child(format_bytes(bytes)),
                )
        };
        let installed = installed_label(app);
        let mut breakdown = boxed().child(line(0, "App", "The app itself.", app.bytes));
        for (i, (kind, bytes)) in app.leftovers_by_kind().into_iter().enumerate() {
            breakdown = breakdown.child(line(i + 1, kind.label(), kind.explain(), bytes));
        }
        let folders = app.leftovers.iter().enumerate().map(|(i, left)| {
            let full = left.path.display().to_string();
            let shown = match home.as_ref().and_then(|h| left.path.strip_prefix(h).ok()) {
                Some(rest) if native => rest.display().to_string().replace('/', "\\"),
                Some(rest) => format!("~/{}", rest.display()),
                None => full.clone(),
            };
            let shown = shown.replace("/demo/Library", "~/Library");
            div()
                .id(("leftover", i))
                .debug_selector(move || format!("leftover-{}", i))
                .flex()
                .items_center()
                .gap(px(10.0))
                .py(px(6.0))
                .when(i > 0, |d| d.border_t_1().border_color(p.divider))
                .tooltip(tip(full))
                .child(icon(Icon::Folder).size(px(15.0)).text_color(p.text_muted))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().text_size(px(font::DETAIL)).truncate().child(shown))
                        .child(
                            div()
                                .text_size(px(font::META))
                                .text_color(p.text_muted)
                                .child(left.kind().label()),
                        ),
                )
                .child(
                    div()
                        .text_size(px(font::DETAIL))
                        .font_weight(FontWeight::MEDIUM)
                        .child(format_bytes(left.bytes)),
                )
        });
        let leftovers =
            boxed()
                .flex_shrink(1.0)
                .min_h(px(90.0))
                .child(
                    div()
                        .pb(px(6.0))
                        .text_size(px(font::DETAIL))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(if native {
                            match app.leftovers.len() {
                                0 => "Runs the app's own uninstaller.".to_string(),
                                1 => "Runs its uninstaller, then offers to clear this folder"
                                    .to_string(),
                                n => format!(
                                    "Runs its uninstaller, then offers to clear these {n} folders"
                                ),
                            }
                        } else {
                            match app.leftovers.len() {
                                0 => "No leftover files found.".to_string(),
                                1 => crate::words::local("This folder goes to the Trash too")
                                    .to_string(),
                                n => crate::words::local_string(format!(
                                    "These {n} folders go to the Trash too"
                                )),
                            }
                        }),
                )
                .when(!app.leftovers.is_empty(), |d| {
                    d.child(
                        div()
                            .id("leftover-list")
                            .debug_selector(|| "leftover-list".into())
                            .flex_shrink(1.0)
                            .min_h_0()
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .children(folders),
                    )
                });

        glass(theme)
            .flex_basis(px(0.0))
            .flex_grow(1.0)
            .min_w(px(DETAIL_MIN))
            .max_w(px(460.0))
            .flex()
            .flex_col()
            .p(px(20.0 * k))
            .gap(px(12.0 * k))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(14.0))
                    .child(app_icon(app, DETAIL_ICON * k))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(font::LEAD))
                                    .font_weight(weight::SECTION)
                                    .truncate()
                                    .child(app.name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(font::STAT))
                                    .font_weight(weight::NUMBER)
                                    .text_color(theme.palette.heading)
                                    .child(format_bytes(app.total_bytes())),
                            )
                            .child(
                                div()
                                    .text_size(px(font::META))
                                    .text_color(p.text_muted)
                                    .truncate()
                                    .child(installed),
                            )
                            .children(idle_label(app).map(|idle| {
                                div()
                                    .text_size(px(font::META))
                                    .text_color(theme.warning())
                                    .truncate()
                                    .child(idle)
                            })),
                    ),
            )
            .when(can_reveal, |d| {
                d.child(
                    Button::new("reveal-app", crate::words::local("Show in Finder"))
                        .compact()
                        .full()
                        .leading(Icon::Reveal)
                        .on_click(move |_, _, cx| cx.reveal_path(&reveal)),
                )
            })
            .when_some(app.note, |d, note| {
                d.child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(8.0))
                        .text_size(px(font::DETAIL))
                        .text_color(theme.warning())
                        .child(icon(Icon::Alert).size(px(14.0)).mt(px(2.0)))
                        .child(div().flex_1().child(note)),
                )
            })
            .child(breakdown)
            .child(leftovers)
            .child(div().flex_1())
            .child(
                Button::new(
                    "uninstall-app",
                    if removing {
                        "Waiting for Uninstaller…"
                    } else if native {
                        "Uninstall"
                    } else {
                        "Uninstall & Remove Files"
                    },
                )
                .primary()
                .large()
                .disabled(self.is_trashing() || removing)
                .on_click(cx.listener(|this, _, _, cx| this.uninstall_shown(cx))),
            )
            .into_any_element()
    }
}
