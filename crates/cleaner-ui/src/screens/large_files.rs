use std::path::Path;
use std::time::SystemTime;

use cleaner_core::scan::LargeFile;
use cleaner_core::units::{format_ago, format_bytes, format_count};
use gpui::prelude::FluentBuilder;
use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};

use cleaner_core::duplicates::FileType;

use super::{
    Menu, chip, dropdown, kind_badge, notice_banner, page_title, status_card, summary_card,
};
use crate::app::{CleanerApp, LargeSort};
use crate::components::{Button, Icon, IconButton, checkbox, glass, icon, spinner};
use crate::theme::{Theme, font, space};

pub(crate) fn short_folder(path: &Path, home: Option<&Path>) -> String {
    let parent = path.parent().unwrap_or(path);
    match home.and_then(|h| parent.strip_prefix(h).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".into(),
        Some(rest) => format!("~/{}", rest.display()),
        None => parent.display().to_string(),
    }
}

pub(crate) fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

impl CleanerApp {
    pub(crate) fn large_files(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme.palette;
        let threshold = format_bytes(self.large_threshold());
        let drive = self
            .large_place
            .and_then(|i| self.drives.get(i))
            .map(|d| d.name.clone());
        let body = match (&drive, self.large_source()) {
            (Some(name), None) if self.large_drive.is_loading() => status_card(
                theme,
                spinner("large-drive-spinner", 34.0, p.text, cx),
                format!("Looking through {name}…"),
                "Big drives can take a minute.",
            )
            .into_any_element(),
            (Some(name), Some([])) => status_card(
                theme,
                icon(Icon::Check).size(px(38.0)).text_color(p.success),
                "No large files",
                format!("Nothing bigger than {threshold} on {name}."),
            )
            .into_any_element(),
            (Some(_), Some(files)) => self.large_list(theme, files, cx).into_any_element(),
            (Some(name), None) => status_card(
                theme,
                icon(Icon::Drive).size(px(38.0)).text_color(p.text_faint),
                format!("Can't read {name}"),
                "It may have been ejected.",
            )
            .into_any_element(),
            (None, _) => match &self.snapshot.scan {
                None if self.is_scanning() => status_card(
                    theme,
                    spinner("large-spinner", 34.0, p.text, cx),
                    "Scanning your disk…",
                    "Big files show up here when the scan finishes.",
                )
                .into_any_element(),
                None => status_card(
                    theme,
                    icon(Icon::File).size(px(38.0)).text_color(p.text_faint),
                    "No scan yet",
                    "Scan your disk to find big files.",
                )
                .child(
                    Button::new("large-scan", "Scan Now")
                        .on_click(cx.listener(|this, _, _, cx| this.start_scan(cx))),
                )
                .into_any_element(),
                Some(scan) if scan.large_files.is_empty() => status_card(
                    theme,
                    icon(Icon::Check).size(px(38.0)).text_color(p.success),
                    "No large files",
                    format!("Nothing bigger than {threshold} was found."),
                )
                .into_any_element(),
                Some(scan) => self
                    .large_list(theme, &scan.large_files, cx)
                    .into_any_element(),
            },
        };

        div()
            .flex()
            .flex_col()
            .gap(px(space::SECTION))
            .child(page_title(
                theme,
                "Large Files",
                format!("Files bigger than {threshold}. Pick the ones you don't need."),
            ))
            .when_some(self.notice.clone(), |d, message| {
                d.child(notice_banner(theme, message, cx))
            })
            .when(
                self.large_source().is_none_or(<[LargeFile]>::is_empty),
                |d| d.child(self.large_toolbar(theme, cx)),
            )
            .child(body)
    }

    fn large_toolbar(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let files = self.large_source().unwrap_or_default();
        let count = |t: Option<FileType>| {
            files
                .iter()
                .filter(|f| t.is_none_or(|t| FileType::of(&f.path) == t))
                .count()
        };
        let filters = std::iter::once(None)
            .chain(FileType::ALL.into_iter().map(Some))
            .filter(|t| t.is_none() || count(*t) > 0)
            .enumerate()
            .map(|(i, t)| {
                chip(
                    theme,
                    format!("{} {}", t.map_or("All", |t| t.label()), count(t)),
                    self.large_filter == t,
                )
                .id(("large-filter", i))
                .debug_selector(move || format!("large-filter-{}", i))
                .on_click(cx.listener(move |this, _, _, cx| this.set_large_filter(t, cx)))
            })
            .collect::<Vec<_>>();
        let sort = dropdown(
            theme,
            Menu {
                id: "large-sort",
                label: format!("Sort by: {}", self.large_sort.label()),
                current: self.large_sort,
                options: LargeSort::ALL
                    .into_iter()
                    .map(|s| (s, s.label().to_string()))
                    .collect(),
            },
            self.menu_open == Some("large-sort"),
            |this, sort, cx| this.set_large_sort(sort, cx),
            cx,
        )
        .into_any_element();
        let places: Vec<(Option<usize>, String)> =
            std::iter::once((None, "Your files".to_string()))
                .chain(
                    self.drives
                        .iter()
                        .enumerate()
                        .filter(|(_, d)| !d.system)
                        .map(|(i, d)| (Some(i), d.name.clone())),
                )
                .collect();
        let place_label = places
            .iter()
            .find(|(place, _)| *place == self.large_place)
            .map_or_else(|| "Your files".to_string(), |(_, name)| name.clone());
        let place = (places.len() > 1).then(|| {
            dropdown(
                theme,
                Menu {
                    id: "large-place",
                    label: format!("Where: {place_label}"),
                    current: self.large_place,
                    options: places,
                },
                self.menu_open == Some("large-place"),
                |this, place, cx| this.set_large_place(place, cx),
                cx,
            )
            .into_any_element()
        });
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .children((!files.is_empty()).then_some(filters).into_iter().flatten()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .children(place)
                    .when(!files.is_empty(), |d| d.child(sort)),
            )
    }

    fn large_list(
        &self,
        theme: &Theme,
        all_files: &[LargeFile],
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let files = self.shown_large(all_files);
        let p = theme.palette;
        let demo_home = self.demo.then(cleaner_core::demo::home);
        let home = demo_home
            .as_deref()
            .or(self.locations.as_ref().map(|l| l.home.as_path()));
        let picked: Vec<&LargeFile> = all_files
            .iter()
            .filter(|f| self.large_selected.contains(&f.path))
            .collect();
        let picked_bytes: u64 = picked.iter().map(|f| f.bytes).sum();
        let busy = self.is_trashing();
        let all_picked =
            !files.is_empty() && files.iter().all(|f| self.large_selected.contains(&f.path));
        let headline = if picked.is_empty() {
            format!("{} files", format_count(files.len() as u64))
        } else {
            format_bytes(picked_bytes)
        };
        let detail = if picked.is_empty() {
            format!(
                "{} in total · tick the ones to remove",
                format_bytes(files.iter().map(|f| f.bytes).sum())
            )
        } else {
            crate::words::local_string(format!(
                "{} selected · moved to the Trash",
                format_count(picked.len() as u64)
            ))
        };

        let rescanning = self.large_rescanning();
        let summary = summary_card(theme, headline, detail).child(
            div()
                .flex()
                .gap(px(12.0))
                .child(
                    Button::new(
                        "large-rescan",
                        if rescanning { "Scanning…" } else { "Rescan" },
                    )
                    .leading(Icon::Refresh)
                    .disabled(busy || rescanning)
                    .on_click(cx.listener(|this, _, _, cx| this.rescan_large(cx))),
                )
                .child(
                    Button::new(
                        "large-select-all",
                        if all_picked {
                            "Select None"
                        } else {
                            "Select All"
                        },
                    )
                    .disabled(busy)
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.select_all_large(!all_picked, cx)),
                    ),
                )
                .child(
                    Button::new(
                        "large-trash",
                        if busy {
                            "Moving…"
                        } else {
                            crate::words::local("Move to Trash")
                        },
                    )
                    .primary()
                    .disabled(busy || picked.is_empty())
                    .on_click(cx.listener(|this, _, _, cx| this.trash_large(cx))),
                ),
        );

        let rows = glass(theme).overflow_hidden().flex().flex_col().children(
            files.iter().copied().enumerate().map(|(i, file)| {
                let path = file.path.clone();
                let reveal = file.path.clone();
                let checked = self.large_selected.contains(&file.path);
                let age = file
                    .modified
                    .and_then(|m| SystemTime::now().duration_since(m).ok())
                    .map(|d| format!(" · {}", format_ago(d)))
                    .unwrap_or_default();
                let selector = format!("large-{}", file_name(&file.path));
                div()
                    .debug_selector(move || selector)
                    .id(("large-file", i))
                    .flex()
                    .items_center()
                    .gap(px(18.0))
                    .px(px(space::CARD_X))
                    .py(px(space::ROW_Y))
                    .when(i > 0, |d| d.border_t_1().border_color(p.divider))
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.control.opacity(0.5)))
                    .child(checkbox(theme, checked))
                    .child(kind_badge(
                        theme,
                        match FileType::of(&file.path) {
                            FileType::Image => Icon::Image,
                            FileType::Video => Icon::Video,
                            FileType::Archive => Icon::Layers,
                            _ => Icon::File,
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
                                    .text_size(px(font::LABEL))
                                    .font_weight(FontWeight::MEDIUM)
                                    .truncate()
                                    .child(file_name(&file.path)),
                            )
                            .child(
                                div()
                                    .text_size(px(font::DETAIL))
                                    .text_color(p.text_muted)
                                    .truncate()
                                    .child(format!("{}{age}", short_folder(&file.path, home))),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(font::LABEL))
                            .font_weight(FontWeight::MEDIUM)
                            .child(format_bytes(file.bytes)),
                    )
                    .child(
                        IconButton::new(("reveal-large", i), Icon::Reveal)
                            .plain()
                            .on_click(move |_, _, cx| {
                                cx.stop_propagation();
                                cx.reveal_path(&reveal);
                            }),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_large(&path, cx)))
            }),
        );

        div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(summary)
            .child(self.large_toolbar(theme, cx))
            .child(rows)
    }
}
