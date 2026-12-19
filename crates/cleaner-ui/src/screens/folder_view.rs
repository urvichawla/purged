use std::path::{Path, PathBuf};

use cleaner_core::browse::{Folder, FolderEntry};
use cleaner_core::duplicates::FileType;
use cleaner_core::units::{format_bytes, format_count};
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, StatefulInteractiveElement, Styled, div, px, relative,
};

use super::chip;
use crate::app::{CleanerApp, Load};
use crate::components::{Button, Icon, IconButton, glass, icon, spinner};
use crate::theme::{Theme, font, weight};

const SHOWN_ROWS: usize = 80;
const TRAIL_SHOWN: usize = 4;
const BAR_WIDTH: f32 = 150.0;

fn entry_icon(entry: &FolderEntry) -> Icon {
    if entry.is_dir {
        return Icon::Folder;
    }
    match entry.kind {
        FileType::Image => Icon::Image,
        FileType::Video => Icon::Video,
        _ => Icon::File,
    }
}

impl CleanerApp {
    pub(crate) fn folder_view(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let Some(browser) = self.browser.as_ref() else {
            return div().into_any_element();
        };
        let p = theme.palette;
        let current = browser.current().map(Path::to_path_buf);
        let folder = match &browser.folder {
            Load::Ready(folder) => Some(folder),
            _ => None,
        };
        let hidden_bytes = folder.map_or(0, Folder::hidden_bytes);
        let show_hidden = browser.hidden;

        let trail = browser.trail.clone();
        let skip = trail.len().saturating_sub(TRAIL_SHOWN);
        let last = trail.len().saturating_sub(1);
        let crumbs = div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(4.0))
            .when(skip > 0, |d| {
                d.child(
                    div()
                        .text_size(px(font::SECTION))
                        .text_color(p.text_faint)
                        .child("…"),
                )
            })
            .children(trail.into_iter().enumerate().skip(skip).map(|(i, path)| {
                let here = i == last;
                let name = self.place_name(&path);
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .min_w_0()
                    .when(i > skip || skip > 0, |d| {
                        d.child(
                            icon(Icon::ChevronRight)
                                .size(px(13.0))
                                .text_color(p.text_faint),
                        )
                    })
                    .child(
                        div()
                            .id(("crumb", i))
                            .debug_selector(move || format!("crumb-{}", i))
                            .min_w_0()
                            .truncate()
                            .text_size(px(font::SECTION))
                            .font_weight(if here {
                                weight::CARD
                            } else {
                                gpui::FontWeight::NORMAL
                            })
                            .text_color(if here { p.heading } else { p.text_muted })
                            .when(!here, |d| {
                                d.cursor_pointer()
                                    .hover(move |s| s.text_color(p.text))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.browse(path.clone(), cx)
                                    }))
                            })
                            .child(name),
                    )
            }));

        let reveal_label = crate::words::local("Show in Finder");
        let header = div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(
                IconButton::new("browse-back", Icon::ChevronLeft)
                    .on_click(cx.listener(|this, _, _, cx| this.browse_back(cx))),
            )
            .child(crumbs)
            .when(hidden_bytes > 0, |d| {
                d.child(
                    chip(theme, "Show hidden", show_hidden)
                        .id("toggle-hidden")
                        .debug_selector(|| "toggle-hidden".into())
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_hidden(cx))),
                )
            })
            .when_some(current.clone(), |d, path| {
                d.child(
                    Button::new("browse-reveal", reveal_label)
                        .compact()
                        .on_click(move |_, _, cx| cx.reveal_path(&path)),
                )
            })
            .child(
                IconButton::new("browse-close", Icon::Close)
                    .plain()
                    .on_click(cx.listener(|this, _, _, cx| this.close_browser(cx))),
            );

        let body: AnyElement = match folder {
            None => div()
                .h(px(160.0))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(12.0))
                .child(spinner("folder-spinner", 28.0, p.text, cx))
                .child(
                    div()
                        .text_size(px(font::DETAIL))
                        .text_color(p.text_muted)
                        .child("Measuring what's inside…"),
                )
                .into_any_element(),
            Some(folder) => self.folder_rows(theme, folder, show_hidden, cx),
        };

        let summary = folder.map(|f| {
            let count = f.shown(show_hidden).count();
            let mut line = format!(
                "{} · {} {}",
                format_bytes(f.shown(show_hidden).map(|e| e.bytes).sum()),
                format_count(count as u64),
                if count == 1 { "item" } else { "items" }
            );
            if !show_hidden && hidden_bytes > 0 {
                line.push_str(&format!(" · {} hidden", format_bytes(hidden_bytes)));
            }
            line
        });

        glass(theme)
            .flex()
            .flex_col()
            .px(px(20.0))
            .pt(px(16.0))
            .pb(px(12.0))
            .gap(px(10.0))
            .child(header)
            .when_some(summary, |d, line| {
                d.child(
                    div()
                        .pl(px(46.0))
                        .text_size(px(font::DETAIL))
                        .text_color(p.text_muted)
                        .child(line),
                )
            })
            .child(body)
            .into_any_element()
    }

    fn folder_rows(
        &self,
        theme: &Theme,
        folder: &Folder,
        show_hidden: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = theme.palette;
        let m = theme.metrics;
        let entries: Vec<&FolderEntry> = folder.shown(show_hidden).collect();
        if entries.is_empty() {
            return div()
                .h(px(90.0))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(font::DETAIL))
                .text_color(p.text_muted)
                .child("This folder is empty.")
                .into_any_element();
        }
        let biggest = entries.iter().map(|e| e.bytes).max().unwrap_or(1).max(1);
        let rest = entries.len().saturating_sub(SHOWN_ROWS);
        let rest_bytes: u64 = entries.iter().skip(SHOWN_ROWS).map(|e| e.bytes).sum();

        div()
            .flex()
            .flex_col()
            .children(
                entries
                    .into_iter()
                    .take(SHOWN_ROWS)
                    .enumerate()
                    .map(|(i, entry)| {
                        let path: PathBuf = entry.path.clone();
                        let menu_path = path.clone();
                        let bytes = entry.bytes;
                        let is_dir = entry.is_dir;
                        let tag = if entry.protected {
                            Some("System")
                        } else if entry.hidden {
                            Some("Hidden")
                        } else {
                            None
                        };
                        let share = entry.bytes as f32 / biggest as f32;
                        div()
                            .id(("folder-row", i))
                            .debug_selector(move || format!("folder-row-{}", i))
                            .h(px(44.0))
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .px(px(6.0))
                            .rounded(m.radius_control)
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.control))
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                    this.open_item_menu(
                                        menu_path.clone(),
                                        bytes,
                                        is_dir,
                                        event.position,
                                        cx,
                                    )
                                }),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if is_dir {
                                    this.browse(path.clone(), cx);
                                } else {
                                    cx.reveal_path(&path);
                                }
                            }))
                            .child(
                                div()
                                    .size(px(30.0))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(8.0))
                                    .bg(p.control)
                                    .child(
                                        icon(entry_icon(entry)).size(px(16.0)).text_color(
                                            if is_dir { p.accent } else { p.text_muted },
                                        ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .min_w_0()
                                            .truncate()
                                            .text_size(px(font::LABEL))
                                            .text_color(if entry.hidden {
                                                p.text_muted
                                            } else {
                                                p.text
                                            })
                                            .child(entry.name.clone()),
                                    )
                                    .when_some(tag, |d, tag| {
                                        d.child(
                                            div()
                                                .flex_none()
                                                .px(px(6.0))
                                                .py(px(1.0))
                                                .rounded(px(5.0))
                                                .bg(p.control)
                                                .text_size(px(font::CAPTION))
                                                .text_color(p.text_muted)
                                                .child(tag),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .w(px(BAR_WIDTH))
                                    .h(px(6.0))
                                    .flex_none()
                                    .rounded_full()
                                    .bg(p.control)
                                    .child(
                                        div()
                                            .h_full()
                                            .w(relative(share.max(0.02)))
                                            .rounded_full()
                                            .bg(p.accent.opacity(0.85)),
                                    ),
                            )
                            .child(
                                div()
                                    .w(px(84.0))
                                    .flex_none()
                                    .flex()
                                    .justify_end()
                                    .text_size(px(font::LABEL))
                                    .font_weight(weight::CARD)
                                    .child(format_bytes(entry.bytes)),
                            )
                            .child(
                                icon(if is_dir {
                                    Icon::ChevronRight
                                } else {
                                    Icon::Reveal
                                })
                                .size(px(15.0))
                                .text_color(p.text_faint),
                            )
                    }),
            )
            .when(rest > 0, |d| {
                d.child(
                    div()
                        .pt(px(8.0))
                        .pl(px(48.0))
                        .text_size(px(font::DETAIL))
                        .text_color(p.text_muted)
                        .child(format!(
                            "{} more {} · {}",
                            format_count(rest as u64),
                            if rest == 1 { "item" } else { "items" },
                            format_bytes(rest_bytes)
                        )),
                )
            })
            .into_any_element()
    }
}
