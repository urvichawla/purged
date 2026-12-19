use cleaner_core::units::{format_bytes, format_count};
use cleaner_core::{CategoryKind, ScanSummary, StorageCategory, StorageItem};
use gpui::{
    AnyElement, BoxShadow, Context, Div, FontWeight, Hsla, InteractiveElement, IntoElement,
    MouseButton, MouseDownEvent, ParentElement, Pixels, StatefulInteractiveElement, Styled, div,
    hsla, img, linear_color_stop, linear_gradient, point, prelude::*, px, relative,
};

use super::{notice_banner, page_title};
use crate::app::CleanerApp;
use crate::components::{Button, Icon, glass, icon, letter_badge};
use crate::theme::{Platform, Theme, font, space, weight};

const GRID: [[(CategoryKind, f32); 3]; 2] = [
    [
        (CategoryKind::Applications, 0.39),
        (CategoryKind::Documents, 0.31),
        (CategoryKind::Photos, 0.30),
    ],
    [
        (CategoryKind::Downloads, 0.39),
        (CategoryKind::Movies, 0.31),
        (CategoryKind::Other, 0.30),
    ],
];
const ROW_HEIGHTS: [f32; 2] = [196.0, 160.0];
const TILE_GAP: f32 = 12.0;
const TILE_RADIUS: f32 = 16.0;
const ITEM_ICON_SIZE: f32 = 30.0;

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
                        d.child(self.grid(scan, cx)).children(
                            scan.category(self.selected_category)
                                .map(|c| self.category_detail(theme, c, cx)),
                        )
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

        let drives =
            div()
                .flex()
                .flex_none()
                .gap(px(8.0))
                .children(self.drives.iter().enumerate().map(|(i, drive)| {
                    let mount = drive.mount.clone();
                    Button::new(("browse-drive", i), drive.name.clone())
                        .leading(Icon::Drive)
                        .compact()
                        .on_click(cx.listener(move |this, _, _, cx| this.browse(mount.clone(), cx)))
                }));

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
                    .when(self.snapshot.scan.is_some(), |d| d.child(drives)),
            )
            .when_some(self.notice.clone(), |d, message| {
                d.child(notice_banner(theme, message, cx))
            })
            .child(body)
            .children(self.item_menu_view(theme, cx))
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

    fn grid(&self, scan: &ScanSummary, cx: &mut Context<Self>) -> impl IntoElement {
        div()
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
                        self.tile(kind, bytes, row, col, cx)
                            .flex_basis(relative(share))
                            .flex_shrink(1.0)
                    }))
            }))
    }

    fn tile(
        &self,
        kind: CategoryKind,
        bytes: u64,
        row: usize,
        col: usize,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let selected = kind == self.selected_category;
        let (from, to) = swatch(kind);
        let large = row == 0;
        let art_size = if large { 64.0 } else { 46.0 };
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
                160.0,
                linear_color_stop(from, 0.0),
                linear_color_stop(to, 1.0),
            ))
            .border_1()
            .border_color(white.opacity(if selected { 0.85 } else { 0.35 }))
            .shadow(vec![BoxShadow {
                color: hsla(250.0 / 360.0, 0.5, 0.25, 0.18),
                offset: point(px(0.0), px(8.0)),
                blur_radius: px(22.0),
                spread_radius: px(-6.0),
                inset: false,
            }])
            .text_color(white)
            .cursor_pointer()
            .hover(|s| s.opacity(0.93))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(relative(0.55))
                    .rounded_tl(px(TILE_RADIUS - 1.0))
                    .rounded_tr(px(TILE_RADIUS - 1.0))
                    .bg(linear_gradient(
                        180.0,
                        linear_color_stop(white.opacity(0.22), 0.0),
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
                    .px(px(26.0))
                    .pt(px(if large { 28.0 } else { 22.0 }))
                    .pb(px(if large { 22.0 } else { 18.0 }))
                    .child(img(tile_art(kind)).size(px(art_size)).flex_none())
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(font::LEAD))
                                    .font_weight(weight::SECTION)
                                    .truncate()
                                    .child(kind.label()),
                            )
                            .child(div().text_size(px(font::HEADING)).opacity(0.92).child(
                                if bytes == 0 {
                                    "Empty".to_string()
                                } else {
                                    format_bytes(bytes)
                                },
                            )),
                    ),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.select_category(kind, cx)))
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
                        div()
                            .id(("category-item", i))
                            .debug_selector(move || format!("category-item-{}", i))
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
                            .hover(move |s| s.bg(p.control))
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
                            .child(
                                icon(Icon::ChevronRight)
                                    .size(px(15.0))
                                    .text_color(p.text_faint),
                            )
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
