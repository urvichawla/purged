use std::time::{Duration, SystemTime};

use cleaner_core::units::{format_ago, format_bytes, format_count};
use cleaner_core::{CategoryKind, DiskUsage};
use gpui::prelude::FluentBuilder;
use gpui::{
    Animation, AnimationExt, AnyElement, Context, FontWeight, Hsla, InteractiveElement,
    IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, ease_out_quint, hsla, px,
};

use super::{heading, menu_list};
use crate::app::{CleanerApp, Screen};
use crate::components::{Button, Icon, IconButton, RingStyle, glass, globe, icon, ring};
use crate::theme::{Mode, Theme, font, space, weight};

const TILE_HEIGHT: f32 = 104.0;
const ORB_WIDTH: f32 = 470.0;
const ORB_TOP: f32 = 30.0;
const ORB_RIGHT: f32 = -10.0;
const RING_SIZE: f32 = 150.0;
const RING_WIDTH: f32 = 12.0;
const WARN_FRACTION: f32 = 0.9;
const CRITICAL_FRACTION: f32 = 0.95;
const HISTORY_SPAN: Duration = Duration::from_secs(30 * 86_400);
const SPARK_HEIGHT: f32 = 26.0;

struct Tile {
    label: &'static str,
    bytes: Option<u64>,
    missing: &'static str,
    icon: Icon,
    target: Screen,
}

fn apps_color() -> Hsla {
    hsla(206.0 / 360.0, 0.77, 0.62, 1.0)
}

fn files_color() -> Hsla {
    hsla(248.0 / 360.0, 0.66, 0.63, 1.0)
}

fn others_color() -> Hsla {
    hsla(240.0 / 360.0, 0.14, 0.6, 1.0)
}

fn ring_colors(fraction: f32) -> (Hsla, Hsla) {
    if fraction >= CRITICAL_FRACTION {
        (
            hsla(14.0 / 360.0, 0.9, 0.6, 1.0),
            hsla(356.0 / 360.0, 0.78, 0.58, 1.0),
        )
    } else if fraction >= WARN_FRACTION {
        (
            hsla(40.0 / 360.0, 0.95, 0.56, 1.0),
            hsla(22.0 / 360.0, 0.92, 0.57, 1.0),
        )
    } else {
        (apps_color(), files_color())
    }
}

fn signed_bytes(delta: i64) -> String {
    let size = format_bytes(delta.unsigned_abs());
    match delta.signum() {
        1 => format!("+{size}"),
        -1 => format!("−{size}"),
        _ => size,
    }
}

fn sparkline(samples: &[cleaner_core::usage::Sample], color: Hsla, faint: Hsla) -> gpui::Div {
    let low = samples.iter().map(|s| s.used).min().unwrap_or(0);
    let high = samples.iter().map(|s| s.used).max().unwrap_or(0);
    let range = (high - low).max(1) as f32;
    let last = samples.len().saturating_sub(1);
    div()
        .h(px(SPARK_HEIGHT))
        .flex()
        .items_end()
        .gap(px(3.0))
        .children(samples.iter().enumerate().map(|(i, s)| {
            let t = (s.used - low) as f32 / range;
            div()
                .w(px(5.0))
                .h(px(5.0 + t * (SPARK_HEIGHT - 5.0)))
                .rounded(px(2.0))
                .bg(if i == last { color } else { faint })
        }))
}

impl CleanerApp {
    pub(crate) fn overview(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let k = self.scale();
        let p = theme.palette;
        let disk = self.snapshot.disk;
        let scan = self.snapshot.scan.as_ref();
        let r = scan.map(|s| s.reclaimable);
        let pending = if self.is_scanning() {
            "Scanning…"
        } else {
            "—"
        };
        let unchecked = if r.is_some() { "Not checked" } else { pending };
        let tiles = [
            Tile {
                label: "Junk Files",
                bytes: r.map(|r| r.junk),
                missing: pending,
                icon: Icon::Trash,
                target: Screen::SmartCleanup,
            },
            Tile {
                label: "Caches",
                bytes: r.map(|r| r.caches),
                missing: pending,
                icon: Icon::Layers,
                target: Screen::SmartCleanup,
            },
            Tile {
                label: "Duplicates",
                bytes: r.and_then(|r| r.duplicates),
                missing: unchecked,
                icon: Icon::Copy,
                target: Screen::Duplicates,
            },
            Tile {
                label: "Large Files",
                bytes: r.map(|r| r.large_files),
                missing: pending,
                icon: Icon::Folder,
                target: Screen::LargeFiles,
            },
        ];
        let mode_icon = match theme.mode {
            Mode::Light => Icon::Sun,
            Mode::Dark => Icon::Moon,
        };

        let header = div().relative().child(greeting(theme, disk)).child(
            div()
                .absolute()
                .top(px(space::HEADER_TOP + 6.0))
                .right(px(-8.0))
                .child(
                    IconButton::new("toggle-mode", mode_icon)
                        .plain()
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_mode(cx))),
                ),
        );

        let other = self.other_drive().cloned();
        let shown = self.shown_usage();
        let used = shown.used();
        let split = scan.filter(|_| other.is_none()).map(|scan| {
            let size = |kinds: &[CategoryKind]| -> u64 {
                kinds
                    .iter()
                    .filter_map(|k| scan.category(*k))
                    .map(|c| c.bytes)
                    .sum()
            };
            let apps = size(&[CategoryKind::Applications]);
            let files = size(&[
                CategoryKind::Documents,
                CategoryKind::Photos,
                CategoryKind::Downloads,
                CategoryKind::Movies,
            ]);
            (apps, files, used.saturating_sub(apps + files))
        });
        let mode = theme.mode;
        let (arc_from, arc_to) = ring_colors(shown.used_fraction());
        let style = move || match mode {
            Mode::Light => RingStyle {
                track: hsla(250.0 / 360.0, 0.4, 0.5, 0.08),
                rim: gpui::white().opacity(0.85),
                well: gpui::white().opacity(0.16),
                from: arc_from,
                to: arc_to,
            },
            Mode::Dark => RingStyle {
                track: gpui::white().opacity(0.07),
                rim: gpui::white().opacity(0.14),
                well: gpui::white().opacity(0.03),
                from: arc_from,
                to: arc_to,
            },
        };
        let filled = shown.used_fraction();
        let percent = (shown.used_fraction() * 100.0).round() as u32;
        let dial = div()
            .id("storage-ring")
            .debug_selector(|| "storage-ring".into())
            .relative()
            .size(px(RING_SIZE * k))
            .flex_none()
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| this.navigate(Screen::StorageMap, cx)))
            .child({
                let animate = theme.animate(cx);
                let fill = div().absolute().inset_0();
                if animate {
                    fill.with_animation(
                        "ring-fill",
                        Animation::new(Duration::from_millis(900)).with_easing(ease_out_quint()),
                        move |el, t| {
                            el.child(ring(RING_SIZE * k, RING_WIDTH * k, filled * t, style()))
                        },
                    )
                    .into_any_element()
                } else {
                    fill.child(ring(RING_SIZE * k, RING_WIDTH * k, filled, style()))
                        .into_any_element()
                }
            })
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
                            .text_size(px(font::NUMBER))
                            .line_height(px(40.0))
                            .font_weight(weight::NUMBER)
                            .text_color(theme.palette.heading)
                            .when(shown.used_fraction() >= WARN_FRACTION, |d| {
                                d.text_color(arc_to)
                            })
                            .child(format!("{percent}%")),
                    )
                    .child(
                        div()
                            .text_size(px(font::BODY))
                            .text_color(p.text_muted)
                            .child("Disk Used"),
                    ),
            );

        let value = |bytes: Option<u64>| bytes.map_or_else(|| pending.to_string(), format_bytes);
        let files_kind = scan.and_then(|scan| {
            [
                CategoryKind::Documents,
                CategoryKind::Photos,
                CategoryKind::Downloads,
                CategoryKind::Movies,
            ]
            .into_iter()
            .filter_map(|k| scan.category(k))
            .max_by_key(|c| c.bytes)
            .map(|c| c.kind)
        });
        let legend = if other.is_some() {
            [
                (apps_color(), "Used", Some(shown.used()), None),
                (others_color(), "Free", Some(shown.available), None),
            ]
            .to_vec()
        } else {
            [
                (
                    apps_color(),
                    "Apps",
                    split.map(|s| s.0),
                    Some(CategoryKind::Applications),
                ),
                (files_color(), "Files", split.map(|s| s.1), files_kind),
                (
                    others_color(),
                    "Others",
                    split.map(|s| s.2),
                    Some(CategoryKind::Other),
                ),
            ]
            .to_vec()
        };
        let drive_line = self.drive_line(theme, shown, cx);
        let legend_rows = legend
            .into_iter()
            .enumerate()
            .map(|(i, (color, label, bytes, kind))| {
                div()
                    .id(("legend", i))
                    .debug_selector(move || format!("legend-{label}"))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .px(px(8.0))
                    .py(px(4.0))
                    .mx(px(-8.0))
                    .rounded(px(8.0))
                    .text_size(px(font::BODY))
                    .child(div().size(px(10.0)).rounded_full().bg(color))
                    .child(div().w(px(64.0)).child(label))
                    .child(div().w(px(76.0)).flex().justify_end().child(value(bytes)))
                    .when(kind.is_some(), |d| {
                        d.child(
                            icon(Icon::ChevronRight)
                                .size(px(14.0))
                                .text_color(p.text_faint),
                        )
                    })
                    .when_some(kind, |d, kind| {
                        d.cursor_pointer()
                            .hover(move |s| s.bg(p.control_hover))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.select_category(kind, cx);
                                this.navigate(Screen::StorageMap, cx);
                            }))
                    })
            });
        let numbers = div()
            .flex()
            .flex_col()
            .child(
                div()
                    .text_size(px(font::STAT))
                    .line_height(px(34.0))
                    .font_weight(weight::NUMBER)
                    .text_color(theme.palette.heading)
                    .child(format_bytes(used)),
            )
            .child(drive_line)
            .child(
                div()
                    .pt(px(10.0))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .children(legend_rows),
            );

        let now = SystemTime::now();
        let recent = cleaner_core::usage::within(&self.usage, now, HISTORY_SPAN);
        let trend = cleaner_core::usage::change(recent);
        let days = recent
            .first()
            .and_then(|s| now.duration_since(s.at).ok())
            .map_or(0, |d| (d.as_secs() / 86_400).max(1));
        let (trend_text, trend_note) = match (&other, trend) {
            (Some(drive), _) => (
                format!("{} free", format_bytes(drive.usage.available)),
                if drive.removable {
                    "External drive"
                } else {
                    "Other drive"
                },
            ),
            (None, Some(0)) => (format!("No change in {days} days"), "Disk usage over time"),
            (None, Some(delta)) => (
                format!("{} in {days} days", signed_bytes(delta)),
                "Disk usage over time",
            ),
            (None, None) => ("Tracking starts today".to_string(), "Disk usage over time"),
        };
        let history = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .when(other.is_none() && recent.len() >= 2, |d| {
                d.child(sparkline(recent, arc_to, p.text_faint.opacity(0.35)))
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(px(font::DETAIL))
                            .font_weight(FontWeight::MEDIUM)
                            .child(trend_text),
                    )
                    .child(
                        div()
                            .text_size(px(font::META))
                            .text_color(p.text_muted)
                            .child(trend_note),
                    ),
            );

        let storage = glass(theme)
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .px(px(20.0))
            .py(px(16.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(22.0))
                    .child(dial)
                    .child(div().w(px(1.0)).h(px(RING_SIZE * k * 0.72)).bg(p.divider))
                    .child(numbers),
            )
            .child(div().h(px(1.0)).bg(p.divider))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(16.0))
                    .child(history)
                    .child(
                        Button::new("manage-storage", "Manage Storage")
                            .compact()
                            .trailing(Icon::ArrowRight)
                            .on_click(
                                cx.listener(|this, _, _, cx| this.navigate(Screen::StorageMap, cx)),
                            ),
                    ),
            );

        let tile_row = div()
            .flex()
            .gap(px(16.0))
            .children(tiles.into_iter().enumerate().map(|(i, tile)| {
                let target = tile.target;
                glass(theme)
                    .id(("tile", i))
                    .debug_selector(move || format!("tile-{}", i))
                    .flex_1()
                    .min_w_0()
                    .h(px(TILE_HEIGHT * k))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(22.0))
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.control_hover))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                icon(tile.icon)
                                    .size(px(24.0))
                                    .mb(px(12.0))
                                    .text_color(p.text),
                            )
                            .child(
                                div()
                                    .text_size(px(font::LABEL))
                                    .font_weight(FontWeight::MEDIUM)
                                    .truncate()
                                    .child(tile.label),
                            )
                            .child(
                                div()
                                    .text_size(px(font::LABEL))
                                    .text_color(p.text.opacity(0.85))
                                    .truncate()
                                    .child(
                                        tile.bytes
                                            .map_or_else(|| tile.missing.to_string(), format_bytes),
                                    ),
                            ),
                    )
                    .child(
                        icon(Icon::ChevronRight)
                            .size(px(18.0))
                            .flex_none()
                            .text_color(p.text_muted),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.navigate(target, cx)))
            }));

        let shown = if self.viewport.height >= px(820.0) {
            4
        } else {
            3
        };
        let entry_rows: Vec<gpui::AnyElement> = if self.history.is_empty() {
            vec![
                div()
                    .py(px(10.0))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(font::BODY))
                            .font_weight(FontWeight::MEDIUM)
                            .child("Nothing cleaned yet"),
                    )
                    .child(
                        div()
                            .text_size(px(font::DETAIL))
                            .text_color(p.text_muted)
                            .child("Your cleanups show up here."),
                    )
                    .into_any_element(),
            ]
        } else {
            self.history
                .iter()
                .take(shown)
                .enumerate()
                .map(|(i, e)| {
                    let ago = now
                        .duration_since(e.at)
                        .map(format_ago)
                        .unwrap_or_else(|_| "just now".into());
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .py(px(7.0))
                        .when(i > 0, |d| d.border_t_1().border_color(p.divider))
                        .child(
                            div()
                                .size(px(26.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .bg(p.success.opacity(0.16))
                                .child(icon(Icon::Check).size(px(14.0)).text_color(p.success)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(font::BODY))
                                .child(format!("Cleaned {}", format_bytes(e.bytes))),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_size(px(font::DETAIL))
                                .text_color(p.text_muted)
                                .child(format!("{} files", format_count(e.files))),
                        )
                        .child(
                            div()
                                .w(px(96.0))
                                .flex_none()
                                .flex()
                                .justify_end()
                                .text_size(px(font::DETAIL))
                                .text_color(p.text_muted)
                                .child(ago),
                        )
                        .into_any_element()
                })
                .collect()
        };
        let scanning = self.is_scanning();
        let quick = div()
            .id("quick-cleanup")
            .debug_selector(|| "quick-cleanup".into())
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(10.0))
            .py(px(8.0))
            .mx(px(-10.0))
            .rounded(px(10.0))
            .when(!(self.quick_pending || self.is_trashing()), |d| {
                d.cursor_pointer()
                    .hover(move |s| s.bg(p.control_hover))
                    .on_click(cx.listener(|this, _, _, cx| this.quick_cleanup(cx)))
            })
            .child(
                div()
                    .size(px(34.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(10.0))
                    .bg(p.control)
                    .child(icon(Icon::Layers).size(px(17.0)).text_color(p.text)),
            )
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
                            .child(if self.quick_pending {
                                "Checking…"
                            } else {
                                "Quick Cleanup"
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(font::META))
                            .text_color(p.text_muted)
                            .truncate()
                            .child("Caches, logs and temp files"),
                    ),
            )
            .child(
                icon(Icon::ChevronRight)
                    .size(px(14.0))
                    .text_color(p.text_faint),
            );
        let actions = div()
            .w(px(300.0 * k.min(1.15)))
            .flex_none()
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(12.0))
            .child(quick)
            .child(
                div()
                    .flex()
                    .gap(px(10.0))
                    .child(
                        div().flex_1().child(
                            Button::new(
                                "scan-mac",
                                if scanning {
                                    "Scanning…"
                                } else {
                                    crate::words::local("Scan Mac")
                                },
                            )
                            .leading(Icon::Scan)
                            .full()
                            .disabled(scanning || self.locations.is_none())
                            .on_click(cx.listener(|this, _, _, cx| this.start_scan(cx))),
                        ),
                    )
                    .child(
                        div().flex_1().child(
                            Button::new("smart-scan", "Smart Cleanup")
                                .primary()
                                .leading(Icon::Zap)
                                .full()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.navigate(Screen::SmartCleanup, cx)
                                })),
                        ),
                    ),
            );

        let activity = glass(theme)
            .flex()
            .flex_col()
            .gap(px(8.0))
            .px(px(22.0))
            .py(px(16.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(icon(Icon::Clock).size(px(18.0)).text_color(p.text))
                            .child(
                                div()
                                    .text_size(px(font::SECTION))
                                    .font_weight(weight::CARD)
                                    .child("Recent Activity"),
                            ),
                    )
                    .child(
                        div()
                            .id("view-history")
                            .debug_selector(|| "view-history".into())
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .text_size(px(font::DETAIL))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_muted)
                            .cursor_pointer()
                            .hover(move |s| s.text_color(p.text))
                            .child("View History")
                            .child(
                                icon(Icon::ArrowRight)
                                    .size(px(14.0))
                                    .text_color(p.text_muted),
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.show_history(cx))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(24.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .children(entry_rows),
                    )
                    .child(div().w(px(1.0)).flex_none().bg(p.divider))
                    .child(actions),
            );

        div()
            .relative()
            .w_full()
            .flex_1()
            .flex()
            .flex_col()
            .child(
                div()
                    .absolute()
                    .top(px(ORB_TOP))
                    .right(px(ORB_RIGHT))
                    .child(globe(
                        ORB_WIDTH * k,
                        disk.used_fraction(),
                        theme.animate(cx),
                    )),
            )
            .child(header)
            .child(
                div()
                    .flex_1()
                    .min_h(px(space::SECTION))
                    .flex()
                    .items_center()
                    .py(px(space::SECTION))
                    .child(storage),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(space::SECTION))
                    .child(tile_row)
                    .child(activity),
            )
    }
}

const LOW_SPACE_FRACTION: f32 = 0.9;

impl CleanerApp {
    fn drive_line(&self, theme: &Theme, shown: DiskUsage, cx: &mut Context<Self>) -> AnyElement {
        let p = theme.palette;
        let total = format!("Used of {}", format_bytes(shown.total));
        if self.drives.len() < 2 {
            return div()
                .text_size(px(font::DETAIL))
                .text_color(p.text_muted)
                .child(total)
                .into_any_element();
        }
        let name = self
            .other_drive()
            .or_else(|| self.drives.iter().find(|d| d.system))
            .map(|d| d.name.clone())
            .unwrap_or_default();
        let current = self
            .drives
            .iter()
            .position(|d| Some(&d.mount) == self.shown_drive.as_ref() && !d.system)
            .unwrap_or(0);
        let options = self
            .drives
            .iter()
            .enumerate()
            .map(|(i, d)| {
                (
                    i,
                    format!("{} · {} free", d.name, format_bytes(d.usage.available)),
                )
            })
            .collect();
        let open = self.menu_open == Some("drive-menu");
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .id("drive-menu")
                    .debug_selector(|| "drive-menu".into())
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .text_size(px(font::DETAIL))
                    .text_color(p.text_muted)
                    .cursor_pointer()
                    .hover(move |s| s.text_color(p.text))
                    .child(icon(Icon::Drive).size(px(13.0)).text_color(p.text_faint))
                    .child(format!("{total} · {name}"))
                    .child(
                        icon(Icon::ChevronDown)
                            .size(px(12.0))
                            .text_color(p.text_faint),
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_menu("drive-menu", cx))),
            )
            .children(open.then(|| {
                menu_list(
                    theme,
                    "drive-menu",
                    current,
                    options,
                    |this, i, cx| this.show_drive(i, cx),
                    cx,
                )
            }))
            .into_any_element()
    }
}

fn greeting(theme: &Theme, disk: DiskUsage) -> impl IntoElement {
    let device = theme.platform.device_noun();
    if disk.used_fraction() >= LOW_SPACE_FRACTION {
        heading(
            theme,
            "Almost full!",
            format!(
                "Only {} left on your {device}.",
                format_bytes(disk.available)
            ),
        )
    } else {
        heading(
            theme,
            "You're all set!",
            format!("Your {device} is running smoothly."),
        )
    }
}
