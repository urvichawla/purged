use std::time::Duration;

use cleaner_core::units::{format_bytes, format_count, format_duration_short};
use gpui::{
    Animation, AnimationExt, Context, FontWeight, Hsla, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, StatefulInteractiveElement, Styled, StyledImage, div, ease_out_quint, hsla, img,
    prelude::*, px,
};

use crate::app::after::Settling;
use crate::app::{CleanerApp, Screen};
use crate::components::{Icon, icon};
use crate::theme::{Mode, Theme, font, weight};

pub(crate) const BADGE_WIDTH: f32 = 420.0;
pub(crate) const BADGE_ASPECT: f32 = 300.0 / 360.0;
pub(crate) const LEFT_WIDTH: f32 = 500.0;
pub(crate) const RIGHT_WIDTH: f32 = 430.0;
pub(crate) const COLUMN_GAP: f32 = 64.0;
const BUTTON_HEIGHT: f32 = 52.0;
const SMALL_HEIGHT: f32 = 38.0;
const ROW_GAP: f32 = 14.0;
pub(crate) const ACTIONS_HEIGHT: f32 = BUTTON_HEIGHT + ROW_GAP + SMALL_HEIGHT;
pub(crate) const BUTTON_GAP: f32 = 28.0;
const SHOWN_GROUPS: usize = 5;

fn group_color(i: usize) -> Hsla {
    const HUES: [(f32, f32, f32); 5] = [
        (215.0, 0.85, 0.62),
        (165.0, 0.6, 0.5),
        (44.0, 0.95, 0.6),
        (268.0, 0.7, 0.7),
        (325.0, 0.75, 0.68),
    ];
    let (h, s, l) = HUES[i % HUES.len()];
    hsla(h / 360.0, s, l, 1.0)
}

impl CleanerApp {
    pub(crate) fn cleanup_complete(
        &self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let Some(summary) = self.snapshot.last_cleanup.clone() else {
            return div().into_any_element();
        };
        let all_deleted = summary.deleted > 0 && summary.deleted >= summary.freed;
        let k = self.scale();
        let z = move |v: f32| px(v * k);
        let white = gpui::white();
        let card = move |d: gpui::Div| {
            d.bg(white.opacity(0.12))
                .border_1()
                .border_color(white.opacity(0.24))
                .rounded(z(16.0))
        };

        let badge_width = BADGE_WIDTH * k;
        let trim = badge_width * BADGE_ASPECT * 0.14;
        let badge = div()
            .w(px(badge_width))
            .h(px(badge_width * BADGE_ASPECT))
            .mt(px(-trim))
            .mb(px(-trim))
            .flex()
            .items_center()
            .justify_center()
            .child({
                let art = img("art/success.svg")
                    .w(px(badge_width))
                    .h(px(badge_width * BADGE_ASPECT));
                if theme.animate(cx) {
                    art.with_animation(
                        "success-badge",
                        Animation::new(Duration::from_millis(650)).with_easing(ease_out_quint()),
                        move |el, t| {
                            let w = badge_width * (0.8 + 0.2 * t);
                            el.w(px(w)).h(px(w * BADGE_ASPECT)).opacity(t)
                        },
                    )
                    .into_any_element()
                } else {
                    art.into_any_element()
                }
            });

        let stats = [
            (
                Icon::Trash,
                if all_deleted {
                    "Files Deleted"
                } else {
                    "Files Moved"
                },
                format_count(summary.files),
            ),
            (Icon::Layers, "Space Reclaimed", format_bytes(summary.freed)),
            (
                Icon::Clock,
                "Time Taken",
                format_duration_short(summary.took),
            ),
        ];
        let stat_row =
            div()
                .flex()
                .gap(z(14.0))
                .children(stats.into_iter().map(|(glyph, label, value)| {
                    card(div())
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(z(4.0))
                        .py(z(18.0))
                        .child(icon(glyph).size(z(24.0)).text_color(white))
                        .child(
                            div()
                                .pt(z(4.0))
                                .text_size(z(font::DETAIL))
                                .text_color(white.opacity(0.8))
                                .child(label),
                        )
                        .child(
                            div()
                                .text_size(z(font::SECTION))
                                .font_weight(weight::CARD)
                                .child(value),
                        )
                }));

        let pill = move |id: &'static str, label: gpui::SharedString, primary: bool| {
            div()
                .id(id)
                .debug_selector(move || id.to_string())
                .h(z(BUTTON_HEIGHT))
                .px(z(28.0))
                .flex()
                .items_center()
                .justify_center()
                .gap(z(8.0))
                .rounded(z(12.0))
                .text_size(z(font::HEADING))
                .font_weight(weight::CARD)
                .text_color(white)
                .cursor_pointer()
                .map(|d| {
                    if primary {
                        d.bg(theme.palette.accent).shadow(theme.elevation())
                    } else {
                        d.bg(white.opacity(0.18))
                            .border_1()
                            .border_color(white.opacity(0.4))
                    }
                })
                .hover(|s| s.opacity(0.9))
                .active(|s| s.opacity(0.8))
                .child(label)
        };
        let back_label: gpui::SharedString = match self.return_target() {
            Screen::Overview => "Back to Dashboard".into(),
            other => format!("Back to {}", other.title()).into(),
        };
        let busy = self.is_trashing();
        let returned = self.returned;
        let in_trash = !all_deleted && returned.is_none_or(|r| r.left > 0);
        let small = move |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .debug_selector(move || id.to_string())
                .h(z(SMALL_HEIGHT))
                .px(z(16.0))
                .flex()
                .items_center()
                .rounded(z(10.0))
                .bg(white.opacity(0.09))
                .text_size(z(font::BODY))
                .font_weight(FontWeight::MEDIUM)
                .text_color(white.opacity(0.85))
                .when(busy, |d| d.opacity(0.5))
                .when(!busy, |d| {
                    d.cursor_pointer()
                        .hover(move |s| s.bg(white.opacity(0.18)).text_color(white))
                })
                .child(label)
        };
        let can_undo = returned.is_none() && self.undo.is_some();
        let undo_label = match self.settling {
            Some(Settling::PuttingBack(_)) => "Putting Back…",
            _ => "Undo",
        };
        let empty_label = match self.settling {
            Some(Settling::Emptying(_)) => "Emptying…",
            _ => crate::words::local("Empty Trash"),
        };
        let buttons = div()
            .h(z(ACTIONS_HEIGHT))
            .flex()
            .flex_col()
            .items_center()
            .gap(z(ROW_GAP))
            .child(
                div()
                    .flex()
                    .gap(z(14.0))
                    .when(can_undo, |d| {
                        d.child(
                            pill("undo-trash", undo_label.into(), false)
                                .when(busy, |d| d.opacity(0.5))
                                .on_click(cx.listener(|this, _, _, cx| this.undo_trash(cx))),
                        )
                    })
                    .child(pill("done", back_label, true).on_click(cx.listener(
                        |this, _, _, cx| {
                            let target = this.return_target();
                            this.navigate(target, cx)
                        },
                    ))),
            )
            .when(in_trash, |d| {
                d.child(
                    div()
                        .flex()
                        .gap(z(8.0))
                        .child(
                            small("open-trash", crate::words::local("Open Trash")).on_click(
                                cx.listener(|this, _, _, _| {
                                    if let Some(home) =
                                        this.locations.as_ref().map(|l| l.home.clone())
                                    {
                                        let _ = cleaner_core::trash::open_trash(&home);
                                    }
                                }),
                            ),
                        )
                        .when(returned.is_none(), |d| {
                            d.child(
                                small("empty-trash", empty_label)
                                    .on_click(cx.listener(|this, _, _, cx| this.ask_empty(cx))),
                            )
                        }),
                )
            });
        let heading = match returned {
            Some(returned) if returned.left == 0 => "All Put Back",
            Some(_) => "Partly Put Back",
            None => "Cleanup Complete!",
        };
        let summary_line = match returned {
            Some(returned) => returned.headline(),
            None => format!("You've cleared {} of space.", format_bytes(summary.freed)),
        };
        let note: gpui::SharedString = match (returned, self.notice.clone()) {
            (Some(returned), _) => returned.rest().unwrap_or_default().into(),
            (None, Some(notice)) => notice,
            (None, None) if all_deleted => "Deleted for good, so the space is free now.".into(),
            (None, None) if summary.deleted > 0 => crate::words::local(
                "Some of it is in the Trash. Empty it to get all the space back.",
            )
            .into(),
            (None, None) => {
                crate::words::local("It's in the Trash. Empty it to get the space back.").into()
            }
        };

        let left = div()
            .w(z(LEFT_WIDTH))
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .child(badge)
            .child(
                div()
                    .pt(z(12.0))
                    .text_size(z(font::HERO))
                    .font_weight(weight::NUMBER)
                    .child(heading),
            )
            .child(
                div()
                    .pt(z(8.0))
                    .text_size(z(font::SECTION))
                    .text_color(white.opacity(0.92))
                    .child(summary_line),
            )
            .child(
                div()
                    .pt(z(4.0))
                    .text_size(z(font::DETAIL))
                    .text_color(white.opacity(0.7))
                    .text_center()
                    .child(note),
            )
            .child(div().pt(z(BUTTON_GAP)).child(buttons));

        let mut groups = summary.groups.clone();
        if groups.len() > SHOWN_GROUPS {
            let rest: u64 = groups.drain(SHOWN_GROUPS - 1..).map(|(_, b)| b).sum();
            groups.push(("Other", rest));
        }
        let breakdown = (!groups.is_empty()).then(|| {
            card(div())
                .flex()
                .flex_col()
                .gap(z(16.0))
                .px(z(26.0))
                .py(z(24.0))
                .child(
                    div()
                        .pb(z(4.0))
                        .text_size(z(font::SECTION))
                        .font_weight(weight::CARD)
                        .child("What was cleaned?"),
                )
                .children(groups.into_iter().enumerate().map(|(i, (label, bytes))| {
                    div()
                        .flex()
                        .items_center()
                        .gap(z(12.0))
                        .text_size(z(font::LABEL))
                        .child(div().size(z(12.0)).rounded_full().bg(group_color(i)))
                        .child(div().flex_1().min_w_0().truncate().child(label))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(format_bytes(bytes)),
                        )
                }))
                .child(
                    div()
                        .mt(z(4.0))
                        .pt(z(14.0))
                        .border_t_1()
                        .border_color(white.opacity(0.2))
                        .flex()
                        .justify_between()
                        .text_size(z(font::LABEL))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Total")
                        .child(format_bytes(summary.freed)),
                )
        });

        let right = div()
            .w(z(RIGHT_WIDTH))
            .flex_none()
            .flex()
            .flex_col()
            .gap(z(16.0))
            .child(stat_row)
            .children(breakdown);

        div()
            .relative()
            .size_full()
            .text_color(white)
            .child(
                img("art/backdrop-done.svg")
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Cover),
            )
            .when(theme.mode == Mode::Dark, |d| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .bg(hsla(250.0 / 360.0, 0.4, 0.08, 0.45)),
                )
            })
            .child(
                div()
                    .relative()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(z(COLUMN_GAP))
                    .p(z(40.0))
                    .child(left)
                    .when(returned.is_none(), |d| d.child(right)),
            )
            .into_any_element()
    }
}
