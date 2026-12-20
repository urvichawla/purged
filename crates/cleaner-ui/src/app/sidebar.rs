use std::time::Duration;

use cleaner_core::units::{format_ago, format_bytes};
use gpui::prelude::FluentBuilder;
use gpui::{
    Animation, AnimationExt, AnyElement, Context, FontWeight, Hsla, InteractiveElement,
    IntoElement, ParentElement, SharedString, SpringAnimation, SpringConfig,
    StatefulInteractiveElement, Styled, Transformation, div, img, percentage, px,
};

use super::{CleanerApp, Screen};
use crate::components::{Icon, glass, icon};
use crate::theme::{Theme, font, weight};

const ROW_HEIGHT: f32 = 40.0;
const ROW_GAP: f32 = 6.0;
const HOVER_SHARE: f32 = 0.55;
const LOGO_SIZE: f32 = 64.0;
const BADGE_SIZE: f32 = 36.0;
const SIDEBAR_GAP: f32 = 10.0;
const SIDEBAR_RADIUS: f32 = 20.0;

impl CleanerApp {
    pub(super) fn sidebar(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let m = theme.metrics;

        div()
            .w(m.sidebar_width)
            .h_full()
            .flex_none()
            .p(px(SIDEBAR_GAP))
            .pr(px(0.0))
            .child(
                glass(theme)
                    .size_full()
                    .flex()
                    .flex_col()
                    .rounded(px(SIDEBAR_RADIUS))
                    .pt(m.titlebar_inset - px(SIDEBAR_GAP))
                    .px(m.inset - px(4.0))
                    .pb(m.inset - px(4.0))
                    .child(brand(theme))
                    .child(self.navigation(theme, cx))
                    .child(div().flex_1())
                    .child(self.scan_card(theme, cx)),
            )
    }

    fn navigation(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme.palette;
        let m = theme.metrics;
        let items = Screen::navigation(theme.platform);
        let active = items.iter().position(|s| *s == self.screen);

        let pill = active.map(|index| {
            let top = px(index as f32 * (ROW_HEIGHT + ROW_GAP));
            div()
                .absolute()
                .left_0()
                .right_0()
                .h(px(ROW_HEIGHT))
                .rounded(m.radius_control)
                .bg(p.selection)
                .border_1()
                .border_color(p.surface_border)
                .shadow(theme.elevation())
                .with_spring(
                    "nav-pill",
                    SpringAnimation::new(SpringConfig::new(420.0, 34.0, 1.0)).to(top),
                    |el, top| el.top(top),
                )
        });

        let rows = items.iter().enumerate().map(|(index, &screen)| {
            let selected = Some(index) == active;
            div()
                .debug_selector(move || format!("nav-{screen:?}"))
                .id(("nav", index))
                .h(px(ROW_HEIGHT))
                .flex()
                .items_center()
                .gap(px(18.0))
                .px(px(18.0))
                .rounded(m.radius_control)
                .cursor_pointer()
                .text_size(px(font::LABEL))
                .font_weight(if selected {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                })
                .text_color(p.text.opacity(if selected { 1.0 } else { 0.86 }))
                .when(!selected, |row| {
                    row.hover(move |s| s.bg(p.selection.opacity(HOVER_SHARE)))
                })
                .child(icon(screen.icon()).size(px(24.0)).text_color(p.text))
                .child(screen.title())
                .on_click(cx.listener(move |this, _, _, cx| this.navigate(screen, cx)))
        });

        div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(ROW_GAP))
            .children(pill)
            .children(rows)
    }

    fn scan_card(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme.palette;
        let badge = |bg: Hsla, child: AnyElement| {
            div()
                .size(px(BADGE_SIZE))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(bg)
                .child(child)
        };
        let lines = |title: SharedString, detail: SharedString| {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().text_size(px(font::LABEL)).child(title))
                .child(
                    div()
                        .text_size(px(font::DETAIL))
                        .text_color(p.text_muted)
                        .truncate()
                        .child(detail),
                )
        };

        let card = glass(theme)
            .id("scan-card")
            .debug_selector(|| "scan-card".into())
            .flex()
            .items_center()
            .gap(px(16.0))
            .px(px(18.0))
            .py(px(20.0))
            .rounded(theme.metrics.radius_card);

        if let Some(progress) = self.scan_state.progress() {
            let spinner = icon(Icon::Refresh).size(px(16.0)).text_color(gpui::white());
            let spinner = if cx.reduce_motion() {
                spinner.into_any_element()
            } else {
                spinner
                    .with_animation(
                        "scan-spinner",
                        Animation::new(Duration::from_millis(900)).repeat(),
                        |svg, t| svg.with_transformation(Transformation::rotate(percentage(t))),
                    )
                    .into_any_element()
            };
            let title = if progress.is_cancelled() {
                "Stopping…"
            } else {
                "Scanning…"
            };
            return card
                .child(badge(p.accent, spinner))
                .child(lines(title.into(), format_bytes(progress.bytes()).into()))
                .child(
                    div()
                        .id("stop-scan")
                        .debug_selector(|| "stop-scan".into())
                        .text_size(px(font::META))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.text_muted)
                        .cursor_pointer()
                        .hover(move |s| s.text_color(p.text))
                        .child("Stop")
                        .on_click(cx.listener(|this, _, _, cx| this.cancel_scan(cx))),
                )
                .into_any_element();
        }

        let (status, title, detail) = match &self.snapshot.scan {
            Some(scan) => (
                badge(
                    p.success,
                    icon(Icon::Zap)
                        .size(px(18.0))
                        .text_color(gpui::white())
                        .into_any_element(),
                ),
                "Last scan",
                scan.completed_at
                    .elapsed()
                    .map(format_ago)
                    .unwrap_or_else(|_| "Just now".into()),
            ),
            None => (
                badge(
                    p.control,
                    icon(Icon::Scan)
                        .size(px(16.0))
                        .text_color(p.text_muted)
                        .into_any_element(),
                ),
                "Not scanned yet",
                "Click to scan".into(),
            ),
        };
        card.cursor_pointer()
            .hover(move |s| s.bg(p.control_hover))
            .child(status)
            .child(lines(title.into(), detail.into()))
            .on_click(cx.listener(|this, _, _, cx| this.start_scan(cx)))
            .into_any_element()
    }
}

fn brand(theme: &Theme) -> impl IntoElement {
    let p = theme.palette;
    div()
        .flex()
        .items_center()
        .gap(px(11.0))
        .pl(px(15.0))
        .pt(px(18.0))
        .pb(px(24.0))
        .child(img("art/logo.svg").size(px(LOGO_SIZE)).flex_none())
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(font::LEAD))
                        .font_weight(weight::SECTION)
                        .child(cleaner_core::APP_NAME),
                )
                .child(
                    div()
                        .text_size(px(font::DETAIL))
                        .line_height(px(20.0))
                        .text_color(p.text_muted)
                        .child(format!("A cleaner {},", theme.platform.device_noun()))
                        .child(div().child("A happier you.")),
                ),
        )
}
