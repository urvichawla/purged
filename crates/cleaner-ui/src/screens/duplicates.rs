use std::time::SystemTime;

use cleaner_core::CategoryKind;
use cleaner_core::duplicates::{DuplicateGroup, FileType};
use cleaner_core::units::{format_ago, format_bytes, format_count};
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, FontWeight, ImageSource, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, StatefulInteractiveElement, Styled, StyledImage, div, img, linear_color_stop,
    linear_gradient, px,
};

use super::large_files::{file_name, short_folder};
use super::storage_map::{swatch, tile_art};
use super::{
    Menu, Tone, chip, dropdown, kind_badge, notice_banner, page_title, status_card, status_pill,
    summary_card,
};
use crate::app::{CleanerApp, DupeSort, Load};
use crate::components::{Button, Icon, IconButton, checkbox, glass, icon, spinner, tip};
use crate::theme::{Theme, font, space, weight};

const SHOWN_GROUPS: usize = 60;
const THUMB: f32 = 52.0;

impl CleanerApp {
    pub(crate) fn duplicates(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme.palette;
        let body = match &self.dupes {
            Load::Idle => status_card(
                theme,
                icon(Icon::Copy).size(px(38.0)).text_color(p.text_faint),
                "Find duplicate files",
                "Checks Desktop, Documents, Downloads, Pictures, Movies and Music.",
            )
            .child(
                Button::new("find-dupes", "Find Duplicates")
                    .on_click(cx.listener(|this, _, _, cx| this.find_duplicates(cx))),
            )
            .into_any_element(),
            Load::Loading { .. } => {
                let checked = self.dupe_progress.as_ref().map_or(0, |p| p.files());
                status_card(
                    theme,
                    spinner("dupe-spinner", 34.0, p.text, cx),
                    "Comparing files…",
                    format!("{} files checked", format_count(checked)),
                )
                .child(
                    Button::new("stop-dupes", "Stop")
                        .on_click(cx.listener(|this, _, _, cx| this.stop_duplicates(cx))),
                )
                .into_any_element()
            }
            Load::Ready(groups) if groups.is_empty() => status_card(
                theme,
                icon(Icon::Check).size(px(38.0)).text_color(p.success),
                "No duplicates",
                "Every file here is one of a kind.",
            )
            .child(
                Button::new("rescan-dupes-empty", "Check Again").on_click(cx.listener(
                    |this, _, _, cx| {
                        this.dupes = Load::Idle;
                        this.find_duplicates(cx);
                    },
                )),
            )
            .into_any_element(),
            Load::Ready(groups) => self.dupe_results(theme, groups, cx).into_any_element(),
        };

        div()
            .flex()
            .flex_col()
            .gap(px(space::SECTION))
            .child(page_title(
                theme,
                "Duplicates",
                "Exact copies of the same file. We keep the oldest copy unless you pick another.",
            ))
            .when_some(self.notice.clone(), |d, message| {
                d.child(notice_banner(theme, message, cx))
            })
            .child(body)
    }

    fn dupe_results(
        &self,
        theme: &Theme,
        groups: &[DuplicateGroup],
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = theme.palette;
        let picked_count = self.dupe_picked.len();
        let picked_bytes: u64 = groups
            .iter()
            .map(|g| {
                g.bytes
                    * g.copies
                        .iter()
                        .filter(|c| self.dupe_picked.contains(&c.path))
                        .count() as u64
            })
            .sum();
        let busy = self.is_trashing();
        let detail = crate::words::local_string(format!(
            "{} copies selected · moved to the Trash",
            format_count(picked_count as u64)
        ));

        let summary = summary_card(theme, format_bytes(picked_bytes), detail).child(
            div()
                .flex()
                .gap(px(12.0))
                .child(
                    Button::new("rescan-dupes", "Check Again")
                        .disabled(busy)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.dupes = Load::Idle;
                            this.find_duplicates(cx);
                        })),
                )
                .child(
                    Button::new(
                        "trash-dupes",
                        if busy {
                            "Moving…"
                        } else {
                            crate::words::local("Move to Trash")
                        },
                    )
                    .primary()
                    .disabled(busy || picked_count == 0)
                    .on_click(cx.listener(|this, _, _, cx| this.trash_dupes(cx))),
                ),
        );

        let count = |f: Option<FileType>| {
            groups
                .iter()
                .filter(|g| f.is_none_or(|f| g.file_type() == f))
                .count()
        };
        let filters = std::iter::once(None)
            .chain(FileType::ALL.into_iter().map(Some))
            .filter(|f| f.is_none() || count(*f) > 0)
            .enumerate()
            .map(|(i, f)| {
                let label = format!("{} {}", f.map_or("All", |f| f.label()), count(f));
                chip(theme, label, self.dupe_filter == f)
                    .id(("dupe-filter", i))
                    .debug_selector(move || format!("dupe-filter-{i}"))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_dupe_filter(f, cx)))
            })
            .collect::<Vec<_>>();
        let sort = dropdown(
            theme,
            Menu {
                id: "dupe-sort",
                label: format!("Sort by: {}", self.dupe_sort.label()),
                current: self.dupe_sort,
                options: DupeSort::ALL
                    .into_iter()
                    .map(|s| (s, s.label().to_string()))
                    .collect(),
            },
            self.menu_open == Some("dupe-sort"),
            |this, sort, cx| this.set_dupe_sort(sort, cx),
            cx,
        );
        let toolbar = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(div().flex().items_center().gap(px(4.0)).children(filters))
            .child(sort);

        let shown = self.shown_dupes(groups);
        let total = shown.len();
        let cards: Vec<AnyElement> = shown
            .into_iter()
            .take(SHOWN_GROUPS)
            .map(|(g, group)| self.dupe_card(theme, g, group, cx))
            .collect();

        let more = total.saturating_sub(SHOWN_GROUPS);
        div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(summary)
            .child(toolbar)
            .children(cards)
            .when(more > 0, |d| {
                d.child(
                    div()
                        .text_size(px(font::DETAIL))
                        .text_color(p.text_muted)
                        .child(format!(
                            "Showing the first {SHOWN_GROUPS} groups. {more} more are selected too."
                        )),
                )
            })
    }

    fn dupe_thumb(&self, theme: &Theme, group: &DuplicateGroup) -> AnyElement {
        let p = theme.palette;
        let kind = group.file_type();
        let frame = div()
            .size(px(THUMB))
            .flex_none()
            .rounded(px(10.0))
            .overflow_hidden()
            .border_1()
            .border_color(p.surface_border);
        if self.demo && matches!(kind, FileType::Image | FileType::Video) {
            let category = if kind == FileType::Image {
                CategoryKind::Photos
            } else {
                CategoryKind::Movies
            };
            let (from, to) = swatch(category);
            return frame
                .flex()
                .items_center()
                .justify_center()
                .bg(linear_gradient(
                    160.0,
                    linear_color_stop(from, 0.0),
                    linear_color_stop(to, 1.0),
                ))
                .child(img(tile_art(category)).size(px(THUMB * 0.5)))
                .into_any_element();
        }
        let picture = group
            .copies
            .first()
            .and_then(|c| self.dupe_thumbs.get(&c.path))
            .map(|thumb| ImageSource::from(thumb.clone()));
        match picture {
            Some(source) => frame
                .relative()
                .child(img(source).size_full().object_fit(ObjectFit::Cover))
                .when(kind == FileType::Video, |d| {
                    d.child(
                        div()
                            .absolute()
                            .bottom(px(4.0))
                            .right(px(4.0))
                            .size(px(18.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(gpui::black().opacity(0.55))
                            .child(icon(Icon::Play).size(px(10.0)).text_color(gpui::white())),
                    )
                })
                .into_any_element(),
            None => kind_badge(theme, type_icon(kind)).into_any_element(),
        }
    }

    fn dupe_card(
        &self,
        theme: &Theme,
        g: usize,
        group: &DuplicateGroup,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = theme.palette;
        let home = self.locations.as_ref().map(|l| l.home.as_path());
        let title = file_name(&group.copies[0].path);
        let oldest = group.oldest().map(|p| p.to_path_buf());
        let header = div()
            .flex()
            .items_center()
            .gap(px(16.0))
            .px(px(space::CARD_X))
            .pt(px(16.0))
            .pb(px(12.0))
            .child(self.dupe_thumb(theme, group))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(font::SECTION))
                            .font_weight(weight::CARD)
                            .truncate()
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(font::DETAIL))
                            .text_color(p.text_muted)
                            .child(format!(
                                "{} copies · {} each · {}",
                                group.copies.len(),
                                format_bytes(group.bytes),
                                group.file_type().label().trim_end_matches('s')
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_end()
                    .child(
                        div()
                            .text_size(px(font::LEAD))
                            .font_weight(weight::NUMBER)
                            .text_color(theme.palette.heading)
                            .child(format_bytes(group.wasted())),
                    )
                    .child(
                        div()
                            .text_size(px(font::CAPTION))
                            .text_color(p.text_muted)
                            .child("can be freed"),
                    ),
            );

        let rows = group.copies.iter().enumerate().map(|(c, copy)| {
            let id = g * 1_000 + c;
            let path = copy.path.clone();
            let reveal = copy.path.clone();
            let look = copy.path.clone();
            let keep = copy.path.clone();
            let kept = c == 0;
            let checked = !kept && self.dupe_picked.contains(&copy.path);
            let age = copy
                .modified
                .and_then(|m| SystemTime::now().duration_since(m).ok())
                .map(format_ago)
                .unwrap_or_default();
            let folder = short_folder(&copy.path, home);
            let full = copy.path.display().to_string();
            let selector = format!("dupe-{}", copy.path.display());
            let is_oldest = oldest.as_deref() == Some(copy.path.as_path());
            div()
                .debug_selector(move || selector)
                .id(("dupe-copy", id))
                .flex()
                .items_center()
                .gap(px(14.0))
                .px(px(space::CARD_X))
                .py(px(10.0))
                .border_t_1()
                .border_color(p.divider)
                .map(|d| {
                    if kept {
                        d.bg(p.accent.opacity(0.07))
                    } else {
                        d.cursor_pointer()
                            .hover(move |s| s.bg(p.control_hover.opacity(0.6)))
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.toggle_dupe(&path, cx)),
                            )
                    }
                })
                .child(if kept {
                    div()
                        .size(px(22.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(Icon::Shield).size(px(18.0)).text_color(p.accent))
                        .into_any_element()
                } else {
                    checkbox(theme, checked).into_any_element()
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(px(font::BODY))
                                .font_weight(if kept {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .truncate()
                                .child(file_name(&copy.path)),
                        )
                        .child(
                            div()
                                .id(("dupe-where", id))
                                .debug_selector(move || format!("dupe-where-{}", id))
                                .text_size(px(font::META))
                                .text_color(p.text_muted)
                                .truncate()
                                .tooltip(tip(full))
                                .child(if age.is_empty() {
                                    folder
                                } else {
                                    format!("{folder} · {age}")
                                }),
                        ),
                )
                .child(if kept {
                    status_pill(
                        theme,
                        if is_oldest { "Oldest · kept" } else { "Kept" },
                        Tone::Good,
                    )
                    .into_any_element()
                } else {
                    div()
                        .id(("keep-dupe", id))
                        .debug_selector(move || format!("keep-dupe-{id}"))
                        .px(px(10.0))
                        .py(px(5.0))
                        .rounded(px(8.0))
                        .text_size(px(font::DETAIL))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.text_muted)
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.control_hover).text_color(p.text))
                        .child("Keep This One")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.keep_dupe(&keep, cx);
                        }))
                        .into_any_element()
                })
                .child(
                    IconButton::new(("preview-dupe", id), Icon::Eye)
                        .plain()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.preview_file(&look);
                        })),
                )
                .child(
                    IconButton::new(("reveal-dupe", id), Icon::Reveal)
                        .plain()
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            cx.reveal_path(&reveal);
                        }),
                )
        });

        glass(theme)
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(header)
            .children(rows)
            .into_any_element()
    }
}

fn type_icon(kind: FileType) -> Icon {
    match kind {
        FileType::Image => Icon::Image,
        FileType::Video => Icon::Video,
        FileType::Document => Icon::File,
        FileType::Archive => Icon::Layers,
        FileType::Other => Icon::Copy,
    }
}
