use std::time::SystemTime;

use cleaner_core::units::{format_ago, format_bytes, format_count};
use cleaner_core::{CategoryKind, ScanSummary, StorageCategory, StorageItem};
use gpui::{
    AnyElement, BoxShadow, Context, Div, FontWeight, Hsla, InteractiveElement, IntoElement,
    MouseButton, MouseDownEvent, ObjectFit, ParentElement, Pixels, StatefulInteractiveElement,
    Styled, div, hsla, img, linear_color_stop, linear_gradient, point, prelude::*, px, relative,
};

use super::{Menu, dropdown, notice_banner, page_title};
use crate::app::{CleanerApp, Screen};
use crate::components::{Button, Icon, donut, glass, icon, letter_badge};
use crate::theme::{Mode, Platform, Theme, font, space, weight};

const GRID: [[(CategoryKind, f32); 3]; 2] = [
    [
        (CategoryKind::Applications, 0.38),
        (CategoryKind::Documents, 0.33),
        (CategoryKind::Downloads, 0.29),
    ],
    [
        (CategoryKind::Photos, 0.36),
        (CategoryKind::Movies, 0.34),
        (CategoryKind::Other, 0.30),
    ],
];
const ROW_HEIGHTS: [f32; 2] = [176.0, 136.0];
const TILE_GAP: f32 = 14.0;
const TILE_RADIUS: f32 = 18.0;
const ITEM_ICON_SIZE: f32 = 30.0;
const SIDE_WIDTH: f32 = 290.0;
const RING_SIZE: f32 = 208.0;
const RING_MID: f32 = 180.0;
const RING_SMALL: f32 = 176.0;
const RING_WIDTH: f32 = 18.0;
const LEGEND_WIDTH: f32 = 268.0;
const LEGEND_MID: f32 = 226.0;
const LEGEND_SMALL: f32 = 228.0;
const NARROW_WIDTH: f32 = 1200.0;
const WIDE_WIDTH: f32 = 1400.0;
const LARGEST_SHOWN: usize = 5;
const DRIVE_MENU: &str = "map-drive";

struct Look {
    from: Hsla,
    to: Hsla,
    dot: Hsla,
    badge: (Hsla, Hsla),
    glyph: Icon,
}

fn tone(h: f32, s: f32, l: f32, a: f32) -> Hsla {
    hsla(h / 360.0, s, l, a)
}

fn look(kind: CategoryKind) -> Look {
    let (from, to, badge, glyph) = match kind {
        CategoryKind::Applications => (
            tone(328.0, 0.78, 0.66, 0.95),
            tone(300.0, 0.55, 0.52, 0.95),
            (tone(218.0, 0.95, 0.66, 1.0), tone(224.0, 0.85, 0.55, 1.0)),
            Icon::Apps,
        ),
        CategoryKind::Documents => (
            tone(318.0, 0.62, 0.70, 0.93),
            tone(288.0, 0.45, 0.56, 0.93),
            (tone(10.0, 0.95, 0.74, 1.0), tone(355.0, 0.80, 0.64, 1.0)),
            Icon::File,
        ),
        CategoryKind::Downloads => (
            tone(258.0, 0.72, 0.70, 0.93),
            tone(246.0, 0.60, 0.58, 0.93),
            (tone(212.0, 0.95, 0.66, 1.0), tone(218.0, 0.85, 0.55, 1.0)),
            Icon::Download,
        ),
        CategoryKind::Photos => (
            tone(272.0, 0.60, 0.68, 0.92),
            tone(258.0, 0.50, 0.55, 0.92),
            (tone(270.0, 0.95, 0.76, 1.0), tone(262.0, 0.80, 0.64, 1.0)),
            Icon::Image,
        ),
        CategoryKind::Movies => (
            tone(292.0, 0.52, 0.64, 0.92),
            tone(274.0, 0.45, 0.52, 0.92),
            (tone(285.0, 0.85, 0.72, 1.0), tone(275.0, 0.70, 0.60, 1.0)),
            Icon::Video,
        ),
        CategoryKind::Other => (
            tone(248.0, 0.30, 0.68, 0.82),
            tone(244.0, 0.24, 0.56, 0.82),
            (tone(248.0, 0.45, 0.76, 1.0), tone(246.0, 0.35, 0.64, 1.0)),
            Icon::Ellipsis,
        ),
    };
    let mut dot = to;
    dot.l = (dot.l + 0.08).min(0.75);
    dot.a = 1.0;
    Look {
        from,
        to,
        dot,
        badge,
        glyph,
    }
}

fn system_dot() -> Hsla {
    tone(226.0, 0.40, 0.62, 1.0)
}

pub(crate) fn swatch(kind: CategoryKind) -> (Hsla, Hsla) {
    let rgb = |hex: u32, a: f32| {
        let mut c: Hsla = gpui::rgb(hex).into();
        c.a = a;
        c
    };
    match kind {
        CategoryKind::Applications => (rgb(0x5FA8FF, 0.94), rgb(0x2F66E8, 0.94)),
        CategoryKind::Documents => (rgb(0xB48AF2, 0.92), rgb(0x8653DA, 0.92)),
        CategoryKind::Photos => (rgb(0xF58CC0, 0.92), rgb(0xDE4F95, 0.92)),
        CategoryKind::Downloads => (rgb(0x7FD39E, 0.9), rgb(0x45A86C, 0.9)),
        CategoryKind::Movies => (rgb(0xFFB56E, 0.93), rgb(0xF07F3E, 0.93)),
        CategoryKind::Other => (
            hsla(245.0 / 360.0, 0.2, 0.72, 0.6),
            hsla(245.0 / 360.0, 0.16, 0.58, 0.6),
        ),
    }
}

pub(crate) fn tile_art(kind: CategoryKind) -> &'static str {
    match kind {
        CategoryKind::Applications => "art/tiles/applications.svg",
        CategoryKind::Documents => "art/tiles/documents.svg",
        CategoryKind::Photos => "art/tiles/photos.svg",
        CategoryKind::Downloads => "art/tiles/downloads.svg",
        CategoryKind::Movies => "art/tiles/movies.svg",
        CategoryKind::Other => "art/tiles/others.svg",
    }
}

impl CleanerApp {
    pub(crate) fn storage_map(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let header = page_title(
            theme,
            "Storage Map",
            format!(
                "See what's taking up space on your {}.",
                theme.platform.device_noun()
            ),
        );

        let body = match &self.snapshot.scan {
            Some(scan) => div()
                .flex()
                .flex_col()
                .gap(px(16.0))
                .map(|d| {
                    if self.browser.is_some() {
                        d.child(self.folder_view(theme, cx))
                    } else {
                        d.child(self.map_summary(theme, scan, cx))
                            .child(
                                div()
                                    .flex()
                                    .gap(px(TILE_GAP))
                                    .child(self.grid(scan, cx))
                                    .child(self.largest_folders(theme, scan, cx)),
                            )
                            .children(
                                scan.category(self.selected_category)
                                    .map(|c| self.category_detail(theme, c, cx)),
                            )
                            .child(self.scan_footer(theme, scan, cx))
                    }
                })
                .when(scan.skipped > 0, |d| {
                    d.child(access_notice(
                        theme,
                        scan.skipped,
                        self.disk_access != cleaner_core::access::Access::Granted,
                        cx,
                    ))
                }),
            None => div().child(self.empty_state(theme, cx)),
        };

        div()
            .flex()
            .flex_col()
            .gap(px(space::SECTION))
            .child(
                div()
                    .flex()
                    .items_end()
                    .justify_between()
                    .gap(px(16.0))
                    .child(header)
                    .when(
                        self.snapshot.scan.is_some() && !self.drives.is_empty(),
                        |d| d.child(self.drive_menu(theme, cx)),
                    ),
            )
            .when_some(self.notice.clone(), |d, message| {
                d.child(notice_banner(theme, message, cx))
            })
            .child(body)
            .children(self.item_menu_view(theme, cx))
    }

    fn narrow(&self) -> bool {
        self.viewport.width < px(NARROW_WIDTH)
    }

    fn drive_menu(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self
            .browser
            .as_ref()
            .and_then(|b| b.trail.first())
            .and_then(|root| self.drives.iter().position(|d| &d.mount == root))
            .unwrap_or(usize::MAX);
        let label = self
            .drives
            .get(current)
            .or_else(|| self.drives.iter().find(|d| d.system))
            .or(self.drives.first())
            .map_or_else(String::new, |d| d.name.clone());
        dropdown(
            theme,
            Menu {
                id: DRIVE_MENU,
                label,
                current,
                options: self
                    .drives
                    .iter()
                    .enumerate()
                    .map(|(i, d)| (i, d.name.clone()))
                    .collect(),
            },
            self.menu_open == Some(DRIVE_MENU),
            |this, i, cx| {
                if let Some(mount) = this.drives.get(i).map(|d| d.mount.clone()) {
                    this.browse(mount, cx);
                }
            },
            cx,
        )
    }

    fn map_summary(
        &self,
        theme: &Theme,
        scan: &ScanSummary,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = theme.palette;
        let disk = self.snapshot.disk;
        let total = disk.total.max(1) as f32;
        let mut parts: Vec<(Option<CategoryKind>, &'static str, u64, Hsla)> = GRID
            .iter()
            .flatten()
            .map(|&(kind, _)| {
                let bytes = scan.category(kind).map_or(0, |c| c.bytes);
                (Some(kind), kind.label(), bytes, look(kind).dot)
            })
            .collect();
        let counted: u64 = parts.iter().map(|(_, _, b, _)| b).sum();
        parts.push((
            None,
            "System",
            disk.used().saturating_sub(counted),
            system_dot(),
        ));
        let segments = parts
            .iter()
            .map(|(_, _, bytes, color)| (*bytes as f32 / total, *color))
            .collect();
        let narrow = self.narrow();
        let wide = self.viewport.width >= px(WIDE_WIDTH);
        let (ring_size, legend_width, text) = match (narrow, wide) {
            (true, _) => (RING_SMALL, LEGEND_SMALL, font::DETAIL),
            (false, false) => (RING_MID, LEGEND_MID, font::DETAIL),
            (false, true) => (RING_SIZE, LEGEND_WIDTH, font::BODY),
        };
        let track = match theme.mode {
            Mode::Dark => gpui::white().opacity(0.07),
            Mode::Light => p.accent.opacity(0.1),
        };

        let ring = div()
            .relative()
            .size(px(ring_size))
            .flex_none()
            .child(donut(ring_size, RING_WIDTH, segments, track))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .text_size(px(if wide { 34.0 } else { font::STAT + 2.0 }))
                            .font_weight(weight::NUMBER)
                            .child(format_bytes(disk.total)),
                    )
                    .child(
                        div()
                            .text_size(px(text))
                            .text_color(p.text_muted)
                            .child("Total"),
                    ),
            );

        let selected = self.selected_category;
        let legend_row =
            |i: usize,
             (kind, label, bytes, color): (Option<CategoryKind>, &'static str, u64, Hsla),
             cx: &mut Context<Self>| {
                let share = bytes as f32 / total * 100.0;
                let active = kind == Some(selected);
                div()
                    .id(("map-legend", i))
                    .debug_selector(move || format!("map-legend-{i}"))
                    .h(px(if narrow { 32.0 } else { 38.0 }))
                    .px(px(if wide { 10.0 } else { 8.0 }))
                    .flex()
                    .items_center()
                    .gap(px(if wide { 10.0 } else { 8.0 }))
                    .rounded(px(8.0))
                    .when(active, |d| d.bg(p.control))
                    .child(div().size(px(10.0)).flex_none().rounded_full().bg(color))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(text))
                            .text_color(p.text_muted)
                            .child(label),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(text))
                            .font_weight(weight::CARD)
                            .child(format_bytes(bytes)),
                    )
                    .child(
                        div()
                            .w(px(if wide { 50.0 } else { 42.0 }))
                            .flex_none()
                            .flex()
                            .justify_end()
                            .text_size(px(if wide { font::DETAIL } else { font::META }))
                            .text_color(p.text_faint)
                            .child(format!("{share:.1}%")),
                    )
                    .when_some(kind, |d, kind| {
                        d.cursor_pointer().hover(move |s| s.bg(p.control)).on_click(
                            cx.listener(move |this, _, _, cx| this.select_category(kind, cx)),
                        )
                    })
            };
        let mut rows: Vec<_> = parts
            .into_iter()
            .enumerate()
            .map(|(i, part)| legend_row(i, part, cx))
            .collect();
        let second = rows.split_off(4);
        let column = |rows: Vec<gpui::Stateful<Div>>| {
            div()
                .w(px(legend_width))
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .children(rows)
        };

        glass(theme)
            .relative()
            .overflow_hidden()
            .flex()
            .items_center()
            .gap(px(if wide { 28.0 } else { 16.0 }))
            .pl(px(18.0))
            .pr(px(space::CARD_X))
            .py(px(if narrow { 12.0 } else { 22.0 }))
            .child(ring)
            .child(
                div()
                    .flex_none()
                    .flex()
                    .gap(px(if wide { 20.0 } else { 12.0 }))
                    .child(column(rows))
                    .child(column(second)),
            )
            .when(!narrow, |d| {
                d.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h(px(ring_size + 24.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            img("art/glass.svg")
                                .size_full()
                                .object_fit(ObjectFit::Contain),
                        ),
                )
            })
    }

    fn grid(&self, scan: &ScanSummary, cx: &mut Context<Self>) -> impl IntoElement {
        let total = self.snapshot.disk.total.max(1) as f32;
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(TILE_GAP))
            .children(GRID.iter().enumerate().map(|(row, cells)| {
                div()
                    .flex()
                    .gap(px(TILE_GAP))
                    .h(px(ROW_HEIGHTS[row]))
                    .children(cells.iter().enumerate().map(|(col, &(kind, share))| {
                        let bytes = scan.category(kind).map_or(0, |c| c.bytes);
                        self.tile(kind, bytes, bytes as f32 / total, row, col, cx)
                            .flex_basis(relative(share))
                            .flex_shrink(1.0)
                    }))
            }))
    }

    fn tile(
        &self,
        kind: CategoryKind,
        bytes: u64,
        share: f32,
        row: usize,
        col: usize,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let selected = kind == self.selected_category;
        let colors = look(kind);
        let large = row == 0;
        let narrow = self.narrow();
        let badge = if large { 44.0 } else { 36.0 };
        let white = gpui::white();

        div()
            .id(("map-tile", row * 3 + col))
            .debug_selector(move || format!("map-tile-{}", row * 3 + col))
            .relative()
            .h_full()
            .min_w_0()
            .overflow_hidden()
            .rounded(px(TILE_RADIUS))
            .bg(linear_gradient(
                150.0,
                linear_color_stop(colors.from, 0.0),
                linear_color_stop(colors.to, 1.0),
            ))
            .border_1()
            .border_color(white.opacity(if selected { 0.8 } else { 0.22 }))
            .shadow(vec![BoxShadow {
                color: colors.to.opacity(if selected { 0.45 } else { 0.22 }),
                offset: point(px(0.0), px(10.0)),
                blur_radius: px(26.0),
                spread_radius: px(-8.0),
                inset: false,
            }])
            .text_color(white)
            .cursor_pointer()
            .hover(|s| s.opacity(0.94))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(relative(0.6))
                    .rounded_tl(px(TILE_RADIUS - 1.0))
                    .rounded_tr(px(TILE_RADIUS - 1.0))
                    .bg(linear_gradient(
                        180.0,
                        linear_color_stop(white.opacity(0.18), 0.0),
                        linear_color_stop(white.opacity(0.0), 1.0),
                    )),
            )
            .child(
                div()
                    .relative()
                    .size_full()
                    .flex()
                    .flex_col()
                    .justify_between()
                    .px(px(if large && !narrow { 20.0 } else { 14.0 }))
                    .pt(px(if large { 20.0 } else { 16.0 }))
                    .pb(px(if large { 18.0 } else { 14.0 }))
                    .child(
                        div()
                            .size(px(badge))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(badge * 0.28))
                            .bg(linear_gradient(
                                160.0,
                                linear_color_stop(colors.badge.0, 0.0),
                                linear_color_stop(colors.badge.1, 1.0),
                            ))
                            .border_1()
                            .border_color(white.opacity(0.35))
                            .shadow(vec![BoxShadow {
                                color: hsla(0.0, 0.0, 0.0, 0.18),
                                offset: point(px(0.0), px(4.0)),
                                blur_radius: px(10.0),
                                spread_radius: px(-2.0),
                                inset: false,
                            }])
                            .child(icon(colors.glyph).size(px(badge * 0.5)).text_color(white)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(if large && !narrow {
                                        font::LEAD - 2.0
                                    } else {
                                        font::LABEL
                                    }))
                                    .font_weight(weight::SECTION)
                                    .truncate()
                                    .child(kind.label()),
                            )
                            .child(
                                div()
                                    .text_size(px(match (large, narrow) {
                                        (true, false) => 24.0,
                                        (true, true) => 20.0,
                                        _ => 18.0,
                                    }))
                                    .font_weight(FontWeight::BOLD)
                                    .truncate()
                                    .child(if bytes == 0 {
                                        "Empty".to_string()
                                    } else {
                                        format_bytes(bytes)
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(px(if large { font::DETAIL } else { font::META }))
                                    .opacity(0.78)
                                    .child(format!("{:.1}%", share * 100.0)),
                            ),
                    ),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.select_category(kind, cx)))
    }

    fn largest_folders(
        &self,
        theme: &Theme,
        scan: &ScanSummary,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = theme.palette;
        let demo = self.demo;
        let mut folders: Vec<&StorageItem> = scan
            .categories
            .iter()
            .filter(|c| c.kind != CategoryKind::Applications)
            .flat_map(|c| c.items.iter())
            .filter(|i| i.path.as_ref().is_some_and(|p| demo || p.is_dir()))
            .collect();
        folders.sort_by_key(|i| std::cmp::Reverse(i.bytes));
        folders.truncate(LARGEST_SHOWN);
        let biggest = folders.first().map_or(1, |i| i.bytes.max(1));
        let home = self.browse_home();
        let folder = look(CategoryKind::Applications);

        glass(theme)
            .w(px(if self.narrow() {
                SIDE_WIDTH - 40.0
            } else {
                SIDE_WIDTH
            }))
            .flex_none()
            .h(px(ROW_HEIGHTS[0] + ROW_HEIGHTS[1] + TILE_GAP))
            .flex()
            .flex_col()
            .px(px(18.0))
            .pt(px(18.0))
            .pb(px(14.0))
            .child(
                div()
                    .text_size(px(font::SECTION))
                    .font_weight(weight::SECTION)
                    .pb(px(10.0))
                    .child("Largest Folders"),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .justify_around()
                    .when(folders.is_empty(), |d| {
                        d.items_center().child(
                            div()
                                .text_size(px(font::DETAIL))
                                .text_color(p.text_muted)
                                .child("Nothing big yet."),
                        )
                    })
                    .children(folders.into_iter().enumerate().map(|(i, item)| {
                        let path = item.path.clone().unwrap_or_default();
                        let menu_path = path.clone();
                        let bytes = item.bytes;
                        let fill = (bytes as f32 / biggest as f32).max(0.04);
                        div()
                            .id(("largest-folder", i))
                            .debug_selector(move || format!("largest-folder-{i}"))
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .px(px(6.0))
                            .py(px(5.0))
                            .rounded(px(10.0))
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.control))
                            .child(
                                div()
                                    .size(px(32.0))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(9.0))
                                    .bg(linear_gradient(
                                        150.0,
                                        linear_color_stop(folder.from, 0.0),
                                        linear_color_stop(folder.to, 1.0),
                                    ))
                                    .border_1()
                                    .border_color(gpui::white().opacity(0.3))
                                    .child(
                                        icon(Icon::Folder).size(px(16.0)).text_color(gpui::white()),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(font::DETAIL))
                                            .font_weight(weight::CARD)
                                            .child(item.name.clone()),
                                    )
                                    .child(div().h(px(4.0)).rounded_full().bg(p.control).child(
                                        div().h_full().w(relative(fill)).rounded_full().bg(
                                            linear_gradient(
                                                90.0,
                                                linear_color_stop(p.accent, 0.0),
                                                linear_color_stop(
                                                    look(CategoryKind::Downloads).dot,
                                                    1.0,
                                                ),
                                            ),
                                        ),
                                    )),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .text_size(px(font::META))
                                    .text_color(p.text_muted)
                                    .child(format_bytes(bytes)),
                            )
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                    this.open_item_menu(
                                        menu_path.clone(),
                                        bytes,
                                        true,
                                        event.position,
                                        cx,
                                    )
                                }),
                            )
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.browse(path.clone(), cx)),
                            )
                    })),
            )
            .when_some(home, |d, home| {
                d.child(
                    div().flex().justify_end().pt(px(6.0)).child(
                        div()
                            .id("largest-view-all")
                            .debug_selector(|| "largest-view-all".into())
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .text_size(px(font::META))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.link())
                            .cursor_pointer()
                            .hover(|s| s.opacity(0.8))
                            .child("View All")
                            .child(
                                icon(Icon::ArrowRight)
                                    .size(px(12.0))
                                    .text_color(theme.link()),
                            )
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.browse(home.clone(), cx)),
                            ),
                    ),
                )
            })
    }

    fn scan_footer(
        &self,
        theme: &Theme,
        scan: &ScanSummary,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = theme.palette;
        let when = SystemTime::now()
            .duration_since(scan.completed_at)
            .map_or_else(|_| "just now".to_string(), format_ago);
        let status = match self.scan_state.progress() {
            Some(progress) => format!("Scanning… {} files so far", format_count(progress.files())),
            None => format!("Last scanned {when}"),
        };
        glass(theme)
            .flex()
            .items_center()
            .justify_between()
            .px(px(space::CARD_X))
            .py(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .text_size(px(font::DETAIL))
                    .text_color(p.text_muted)
                    .child(icon(Icon::Clock).size(px(15.0)).text_color(p.text_muted))
                    .child(status),
            )
            .when(!self.is_scanning(), |d| {
                d.child(
                    div()
                        .id("map-scan-again")
                        .debug_selector(|| "map-scan-again".into())
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .text_size(px(font::DETAIL))
                        .font_weight(FontWeight::MEDIUM)
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.75))
                        .child(icon(Icon::Refresh).size(px(15.0)).text_color(p.text))
                        .child("Scan Again")
                        .on_click(cx.listener(|this, _, _, cx| this.start_scan(cx))),
                )
            })
    }

    fn empty_state(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme.palette;
        let (title, detail): (&str, String) = match self.scan_state.progress() {
            Some(progress) => (
                "Scanning your disk…",
                format!(
                    "{} files so far · {}",
                    format_count(progress.files()),
                    format_bytes(progress.bytes())
                ),
            ),
            None => ("No scan yet", "Scan to see what's taking up space.".into()),
        };
        glass(theme)
            .h(px(ROW_HEIGHTS[0] + ROW_HEIGHTS[1] + TILE_GAP))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .child(icon(Icon::Map).size(px(40.0)).text_color(p.text_faint))
            .child(
                div()
                    .text_size(px(font::HEADING))
                    .font_weight(weight::CARD)
                    .child(title),
            )
            .child(
                div()
                    .text_size(px(font::DETAIL))
                    .text_color(p.text_muted)
                    .child(detail),
            )
            .when(!self.is_scanning(), |d| {
                d.child(
                    Button::new("scan-now", "Scan Now")
                        .on_click(cx.listener(|this, _, _, cx| this.start_scan(cx))),
                )
            })
    }

    fn category_detail(
        &self,
        theme: &Theme,
        category: &StorageCategory,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = theme.palette;
        let m = theme.metrics;
        let share = category.bytes as f64 / self.snapshot.disk.total.max(1) as f64 * 100.0;
        let demo = self.demo;
        let location = category.path.clone().filter(|l| demo || l.exists());
        let browsable = category.kind != CategoryKind::Applications;
        let everything = location.clone();

        glass(theme)
            .flex()
            .flex_col()
            .px(px(24.0))
            .pt(px(22.0))
            .pb(px(14.0))
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(font::SECTION))
                                    .font_weight(weight::CARD)
                                    .child(category.kind.label()),
                            )
                            .child(
                                div()
                                    .text_size(px(font::DETAIL))
                                    .text_color(p.text_muted)
                                    .child(format!(
                                        "{} · {share:.0}% of disk",
                                        format_bytes(category.bytes)
                                    )),
                            ),
                    )
                    .when_some(location, |row, path| {
                        let reveal = path.clone();
                        row.child(
                            div()
                                .flex()
                                .gap(px(8.0))
                                .child(
                                    Button::new(
                                        "open-folder",
                                        crate::words::local("Show in Finder"),
                                    )
                                    .on_click(move |_, _, cx| cx.reveal_path(&reveal)),
                                )
                                .when(browsable, |d| {
                                    d.child(
                                        Button::new("browse-folder", "Look Inside")
                                            .trailing(Icon::ArrowRight)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.browse(path.clone(), cx)
                                            })),
                                    )
                                }),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .children(category.items.iter().enumerate().map(|(i, item)| {
                        let path = item.path.clone();
                        let bytes = item.bytes;
                        let drill = browsable && path.as_ref().is_some_and(|p| demo || p.is_dir());
                        let rest = everything.clone().filter(|_| path.is_none());
                        let opens = path.is_some() || rest.is_some();
                        div()
                            .id(("category-item", i))
                            .debug_selector(move || format!("category-item-{}", i))
                            .when_some(rest, |row, folder| {
                                row.cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if browsable {
                                            this.browse(folder.clone(), cx);
                                        } else {
                                            this.navigate(Screen::Applications, cx);
                                        }
                                    }))
                            })
                            .when_some(path, |row, path| {
                                let menu_path = path.clone();
                                row.cursor_pointer()
                                    .on_mouse_down(
                                        MouseButton::Right,
                                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                            this.open_item_menu(
                                                menu_path.clone(),
                                                bytes,
                                                drill,
                                                event.position,
                                                cx,
                                            )
                                        }),
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if drill {
                                            this.browse(path.clone(), cx);
                                        } else {
                                            cx.reveal_path(&path);
                                        }
                                    }))
                            })
                            .h(px(46.0))
                            .flex()
                            .items_center()
                            .gap(px(14.0))
                            .px(px(6.0))
                            .rounded(m.radius_control)
                            .when(opens, |row| row.hover(move |s| s.bg(p.control)))
                            .child(item_icon(theme, item))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(font::LABEL))
                                    .child(item.name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(font::LABEL))
                                    .child(format_bytes(item.bytes)),
                            )
                            .when(opens, |row| {
                                row.child(
                                    icon(Icon::ChevronRight)
                                        .size(px(15.0))
                                        .text_color(p.text_faint),
                                )
                            })
                    })),
            )
    }
}

fn item_icon(theme: &Theme, item: &StorageItem) -> AnyElement {
    let size: Pixels = px(ITEM_ICON_SIZE);
    if let Some(path) = &item.icon {
        return img(path.clone()).size(size).flex_none().into_any_element();
    }
    if item.path.is_none() {
        return div()
            .size(size)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(theme.palette.text.opacity(0.18))
            .child(
                icon(Icon::Ellipsis)
                    .size(px(16.0))
                    .text_color(gpui::white()),
            )
            .into_any_element();
    }
    letter_badge(&item.name, ITEM_ICON_SIZE).into_any_element()
}

fn access_notice(
    theme: &Theme,
    skipped: u64,
    granted_missing: bool,
    cx: &mut Context<CleanerApp>,
) -> impl IntoElement {
    let p = theme.palette;
    let detail = match skipped {
        1 => "1 folder couldn't be read, so sizes may be low.".to_string(),
        n => format!(
            "{} folders couldn't be read, so sizes may be low.",
            format_count(n)
        ),
    };
    div()
        .flex()
        .items_center()
        .gap_2()
        .px_2()
        .child(icon(Icon::Shield).size(px(16.0)).text_color(p.text_muted))
        .child(
            div()
                .flex_1()
                .text_size(px(font::META))
                .text_color(p.text_muted)
                .child(detail),
        )
        .when(
            theme.platform == Platform::MacOs && granted_missing,
            |row| {
                row.child(
                    div()
                        .id("full-disk-access")
                        .debug_selector(|| "full-disk-access".into())
                        .text_size(px(font::META))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.link())
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.8))
                        .child("Allow Full Disk Access")
                        .on_click(cx.listener(|_, _, _, cx| cx.open_url(FULL_DISK_ACCESS_URL))),
                )
            },
        )
}

const FULL_DISK_ACCESS_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles";
