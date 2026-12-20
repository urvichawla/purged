use cleaner_core::junk::{self, JunkGroup, JunkKind};
use cleaner_core::units::{format_ago, format_bytes};
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};

use super::{kind_badge, notice_banner, page_title, status_card, summary_card};
use crate::app::{CleanerApp, Load};
use crate::components::{Button, Icon, checkbox, glass, icon, spinner, tip};
use crate::theme::{Theme, font, space, weight};

const PREVIEW_NAMES: usize = 3;

fn glyph(kind: JunkKind) -> Icon {
    match kind {
        JunkKind::AppCaches => Icon::Layers,
        JunkKind::Logs => Icon::Clock,
        JunkKind::BuildFiles => Icon::Settings,
        JunkKind::DevCaches => Icon::Apps,
        JunkKind::OldProjects => Icon::Folder,
        JunkKind::TempFiles => Icon::Trash,
        JunkKind::BrowserCaches => Icon::Globe,
        JunkKind::SystemCaches => Icon::Monitor,
        JunkKind::CrashReports => Icon::Alert,
        JunkKind::RecycleBin => Icon::Recycle,
    }
}

impl CleanerApp {
    pub(crate) fn smart_cleanup(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme.palette;
        let device = theme.platform.device_noun();
        let body = match &self.junk {
            Load::Idle | Load::Loading { .. } => status_card(
                theme,
                spinner("junk-spinner", 34.0, p.text, cx),
                "Looking for junk…",
                "Checking caches, logs and old projects.",
            )
            .into_any_element(),
            Load::Ready(groups) if groups.is_empty() => status_card(
                theme,
                icon(Icon::Check).size(px(38.0)).text_color(p.success),
                "Nothing to clean",
                format!("Your {device} is already tidy."),
            )
            .into_any_element(),
            Load::Ready(groups) => self.junk_results(theme, groups, cx).into_any_element(),
        };

        div()
            .flex()
            .flex_col()
            .gap(px(space::SECTION))
            .child(page_title(
                theme,
                "Smart Cleanup",
                format!("Clear caches, logs and other files your {device} doesn't need."),
            ))
            .when_some(self.notice.clone(), |d, message| {
                d.child(notice_banner(theme, message, cx))
            })
            .child(body)
    }

    fn junk_results(
        &self,
        theme: &Theme,
        groups: &[JunkGroup],
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let targets = self.junk_targets();
        let selected: u64 = targets.iter().map(|t| t.bytes).sum();
        let total_items: usize = groups.iter().map(|g| g.entries.len()).sum();
        let picked_items: usize = groups.iter().map(|g| self.junk_group_picked(g.kind)).sum();
        let all_on = picked_items == total_items;
        let fate = if crate::app::all_permanent(&targets) {
            "deleted for good"
        } else if crate::app::mixed_fate(&targets) {
            "old projects go to the Recycle Bin, the rest is deleted"
        } else {
            crate::words::local("moved to the Trash")
        };
        let busy = self.is_trashing();
        let label = if busy {
            "Cleaning…".to_string()
        } else {
            format!("Clean {}", format_bytes(selected))
        };

        let summary = summary_card(
            theme,
            format_bytes(selected),
            format!("{picked_items} of {total_items} items selected · {fate}"),
        )
        .child(
            div()
                .flex()
                .gap(px(10.0))
                .child(
                    Button::new(
                        "select-all-junk",
                        if all_on { "Deselect All" } else { "Select All" },
                    )
                    .disabled(busy)
                    .on_click(cx.listener(move |this, _, _, cx| this.set_all_junk(!all_on, cx))),
                )
                .child(
                    Button::new("rescan-junk", "Rescan")
                        .disabled(busy)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.junk = Load::Idle;
                            this.find_junk(cx);
                        })),
                )
                .child(
                    Button::new("clean-junk", label)
                        .primary()
                        .disabled(busy || selected == 0)
                        .on_click(cx.listener(|this, _, _, cx| this.clean_junk(cx))),
                ),
        );

        let rows: Vec<AnyElement> = groups
            .iter()
            .enumerate()
            .map(|(i, group)| self.junk_group_row(theme, i, group, cx))
            .collect();
        let rows = glass(theme)
            .overflow_hidden()
            .flex()
            .flex_col()
            .children(rows);

        div()
            .flex()
            .flex_col()
            .gap(px(18.0))
            .child(summary)
            .child(rows)
    }

    fn junk_group_row(
        &self,
        theme: &Theme,
        i: usize,
        group: &JunkGroup,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = theme.palette;
        let kind = group.kind;
        let picked = self.junk_group_picked(kind);
        let open = self.junk_open.contains(&kind);
        let picked_bytes: u64 = group
            .entries
            .iter()
            .filter(|e| self.junk_entry_picked(kind, &e.path))
            .map(|e| e.bytes)
            .sum();
        let names: Vec<&str> = group
            .entries
            .iter()
            .take(PREVIEW_NAMES)
            .map(|e| e.name.as_str())
            .collect();
        let more = group.entries.len().saturating_sub(PREVIEW_NAMES);
        let preview = if more > 0 {
            format!("{} and {more} more", names.join(", "))
        } else {
            names.join(", ")
        };
        let count = group.entries.len();
        let items = if count == 1 {
            "1 item".to_string()
        } else {
            format!("{count} items")
        };
        let size_note = if picked == count {
            items
        } else {
            format!("{} of {count} picked", picked)
        };

        let header = div()
            .id(("junk-group", i))
            .debug_selector(move || format!("junk-open-{kind:?}"))
            .flex()
            .items_center()
            .gap(px(16.0))
            .px(px(space::CARD_X))
            .py(px(space::ROW_Y + 2.0))
            .cursor_pointer()
            .hover(move |s| s.bg(p.control_hover.opacity(0.6)))
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_junk_open(kind, cx)))
            .child(
                div()
                    .id(("junk-check", i))
                    .debug_selector(move || format!("junk-{kind:?}"))
                    .p(px(4.0))
                    .m(px(-4.0))
                    .child(checkbox(theme, picked > 0))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.toggle_junk(kind, cx)
                    })),
            )
            .child(kind_badge(theme, glyph(kind)))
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
                                    .text_size(px(font::HEADING))
                                    .font_weight(weight::CARD)
                                    .child(kind.label()),
                            )
                            .child(
                                div()
                                    .id(("junk-info", i))
                                    .debug_selector(move || format!("junk-info-{}", i))
                                    .p(px(2.0))
                                    .child(icon(Icon::Info).size(px(15.0)).text_color(p.text_faint))
                                    .hover(move |s| s.text_color(p.text))
                                    .tooltip(tip(kind.explain())),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(font::DETAIL))
                            .text_color(p.text_muted)
                            .child(kind.detail()),
                    )
                    .when(!open, |d| {
                        d.child(
                            div()
                                .text_size(px(font::META))
                                .text_color(p.text_faint)
                                .truncate()
                                .child(preview),
                        )
                    })
                    .when(kind.is_developer() && kind != JunkKind::OldProjects, |d| {
                        d.child(
                            div()
                                .pt(px(2.0))
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .text_size(px(font::META))
                                .text_color(theme.warning())
                                .child(icon(Icon::Alert).size(px(13.0)).text_color(theme.warning()))
                                .child("Developer files. Open the list and keep anything for projects you're working on."),
                        )
                    }),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .items_end()
                    .child(
                        div()
                            .text_size(px(font::LEAD))
                            .font_weight(weight::NUMBER)
                            .text_color(theme.palette.heading)
                            .when(picked == 0, |d| d.text_color(p.text_faint))
                            .child(format_bytes(if picked == count || picked == 0 {
                                group.bytes
                            } else {
                                picked_bytes
                            })),
                    )
                    .child(
                        div()
                            .text_size(px(font::META))
                            .text_color(p.text_muted)
                            .child(size_note),
                    ),
            )
            .child(
                icon(if open {
                    Icon::ChevronDown
                } else {
                    Icon::ChevronRight
                })
                .size(px(16.0))
                .flex_none()
                .text_color(p.text_muted),
            );

        div()
            .debug_selector(move || format!("junk-row-{kind:?}"))
            .flex()
            .flex_col()
            .when(i > 0, |d| d.border_t_1().border_color(p.divider))
            .child(header)
            .when(open, |d| d.child(self.junk_entries(theme, group, cx)))
            .into_any_element()
    }

    fn junk_entries(&self, theme: &Theme, group: &JunkGroup, cx: &mut Context<Self>) -> AnyElement {
        let p = theme.palette;
        let kind = group.kind;
        let mut sections: Vec<(&'static str, Vec<&cleaner_core::junk::JunkEntry>)> = Vec::new();
        for entry in &group.entries {
            let label = if kind.is_developer() {
                junk::source(&entry.path)
            } else {
                ""
            };
            match sections.iter_mut().find(|(l, _)| *l == label) {
                Some((_, list)) => list.push(entry),
                None => sections.push((label, vec![entry])),
            }
        }
        div()
            .flex()
            .flex_col()
            .mx(px(space::CARD_X))
            .mb(px(14.0))
            .p(px(6.0))
            .rounded(px(12.0))
            .bg(p.control)
            .children(sections.into_iter().map(|(label, entries)| {
                let subtotal: u64 = entries.iter().map(|e| e.bytes).sum();
                div()
                    .flex()
                    .flex_col()
                    .when(!label.is_empty(), |d| {
                        d.child(
                            div()
                                .flex()
                                .justify_between()
                                .px(px(10.0))
                                .pt(px(8.0))
                                .pb(px(4.0))
                                .text_size(px(font::META))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.text_muted)
                                .child(label.to_uppercase())
                                .child(format_bytes(subtotal)),
                        )
                    })
                    .children(entries.into_iter().map(|entry| {
                        let path = entry.path.clone();
                        let on = self.junk_entry_picked(kind, &entry.path);
                        let location = entry
                            .path
                            .parent()
                            .map(|d| d.display().to_string())
                            .unwrap_or_default();
                        let location = match entry.touched.and_then(|at| at.elapsed().ok()) {
                            Some(idle) => {
                                format!("Last touched {} · {location}", format_ago(idle))
                            }
                            None => location,
                        };
                        let selector = format!("junk-entry-{}", entry.path.display());
                        div()
                            .id(gpui::SharedString::from(selector.clone()))
                            .debug_selector(move || selector)
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .px(px(10.0))
                            .py(px(7.0))
                            .rounded(px(8.0))
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.control_hover))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.toggle_junk_entry(kind, path.clone(), cx)
                            }))
                            .child(checkbox(theme, on))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_size(px(font::BODY))
                                            .truncate()
                                            .child(entry.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(font::META))
                                            .text_color(p.text_faint)
                                            .truncate()
                                            .child(location),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .text_size(px(font::BODY))
                                    .font_weight(FontWeight::MEDIUM)
                                    .when(!on, |d| d.text_color(p.text_faint))
                                    .child(format_bytes(entry.bytes)),
                            )
                    }))
            }))
            .into_any_element()
    }
}
