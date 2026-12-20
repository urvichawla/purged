use cleaner_core::units::{format_bytes, format_count};
use gpui::{
    Context, FontWeight, IntoElement, ObjectFit, ParentElement, Styled, div, hsla, img, prelude::*,
    px,
};

use super::cleanup_complete::{
    ACTIONS_HEIGHT, BADGE_ASPECT, BADGE_WIDTH, BUTTON_GAP, COLUMN_GAP, LEFT_WIDTH, RIGHT_WIDTH,
};
use crate::app::CleanerApp;
use crate::app::cleaning::Step;
use crate::components::{Icon, RingStyle, icon, ring, spinner};
use crate::theme::{Mode, Theme, font, weight};

const RING_SHARE: f32 = 0.6;

impl CleanerApp {
    pub(crate) fn cleaning_view(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(cleaning) = self.cleaning.as_ref() else {
            return div().into_any_element();
        };
        let now = cx.background_executor().now();
        let k = self.scale();
        let z = move |v: f32| px(v * k);
        let shown = cleaning.shown(now);
        let white = gpui::white();
        let freed = cleaning.bytes(now);
        let status = match cleaning.current(now) {
            Some(group) if shown < 1.0 && cleaning.permanent => {
                format!("Deleting {}", group.to_lowercase())
            }
            Some(group) if shown < 1.0 => {
                crate::words::local_string(format!("Moving {} to the Trash", group.to_lowercase()))
            }
            _ => "Almost done".to_string(),
        };

        let badge_width = BADGE_WIDTH * k;
        let trim = badge_width * BADGE_ASPECT * 0.14;
        let ring_size = badge_width * RING_SHARE;
        let style = RingStyle {
            track: white.opacity(0.16),
            rim: white.opacity(0.32),
            well: white.opacity(0.07),
            from: hsla(194.0 / 360.0, 0.92, 0.66, 1.0),
            to: hsla(168.0 / 360.0, 0.75, 0.64, 1.0),
        };
        let dial = div()
            .w(px(badge_width))
            .h(px(badge_width * BADGE_ASPECT))
            .mt(px(-trim))
            .mb(px(-trim))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .relative()
                    .size(px(ring_size))
                    .child(ring(ring_size, 14.0 * k, shown.max(0.01), style))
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
                                    .text_size(z(font::HERO + 8.0))
                                    .font_weight(weight::NUMBER)
                                    .child(format!("{}%", (shown * 100.0).round() as u32)),
                            )
                            .child(
                                div()
                                    .text_size(z(font::DETAIL))
                                    .text_color(white.opacity(0.8))
                                    .child(format_bytes(freed)),
                            ),
                    ),
            );

        let left = div()
            .w(z(LEFT_WIDTH))
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .child(dial)
            .child(
                div()
                    .pt(z(12.0))
                    .text_size(z(font::HERO))
                    .font_weight(weight::NUMBER)
                    .child("Cleaning up…"),
            )
            .child(
                div()
                    .pt(z(8.0))
                    .text_size(z(font::SECTION))
                    .text_color(white.opacity(0.92))
                    .child(status),
            )
            .child(
                div()
                    .pt(z(4.0))
                    .text_size(z(font::DETAIL))
                    .text_color(white.opacity(0.7))
                    .child(format!(
                        "{} of {} · {} files",
                        format_bytes(freed),
                        format_bytes(cleaning.total),
                        format_count(cleaning.files(now))
                    )),
            )
            .child(div().pt(z(BUTTON_GAP)).child(div().h(z(ACTIONS_HEIGHT))));

        let list = div()
            .w(z(RIGHT_WIDTH))
            .flex_none()
            .flex()
            .flex_col()
            .gap(z(16.0))
            .p(z(24.0))
            .bg(white.opacity(0.12))
            .border_1()
            .border_color(white.opacity(0.24))
            .rounded(z(16.0))
            .child(
                div()
                    .text_size(z(font::SECTION))
                    .font_weight(weight::CARD)
                    .child("Cleaning"),
            )
            .children(cleaning.groups(now).into_iter().enumerate().map(
                |(i, (group, bytes, step))| {
                    let mark = match step {
                        Step::Done => div()
                            .size(z(20.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(theme.palette.success)
                            .child(icon(Icon::Check).size(z(12.0)).text_color(white))
                            .into_any_element(),
                        Step::Active => div()
                            .size(z(20.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(spinner(("cleaning-step", i), 16.0 * k, white, cx))
                            .into_any_element(),
                        Step::Waiting => div()
                            .size(z(20.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(div().size(z(8.0)).rounded_full().bg(white.opacity(0.35)))
                            .into_any_element(),
                    };
                    div()
                        .flex()
                        .items_center()
                        .gap(z(12.0))
                        .text_size(z(font::BODY))
                        .when(step == Step::Waiting, |d| d.opacity(0.55))
                        .child(mark)
                        .child(div().flex_1().min_w_0().truncate().child(group))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(format_bytes(bytes)),
                        )
                },
            ));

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
                    .child(list),
            )
            .into_any_element()
    }
}
