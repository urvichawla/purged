mod applications;
mod cleaning;
mod cleanup_complete;
mod duplicates;
mod folder_view;
mod item_menu;
mod large_files;
mod maintenance;
mod overview;
mod purge;
mod settings;
mod smart_cleanup;
mod startup;
mod storage_map;
mod update;

use gpui::prelude::FluentBuilder;
use gpui::{
    Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, anchored, deferred, div, px,
};

use crate::app::CleanerApp;
use crate::components::{Icon, glass, icon};
use crate::theme::{Theme, font, space, weight};

fn header_block(
    theme: &Theme,
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
    size: f32,
) -> Div {
    let line = (size * 1.2).round();
    div()
        .w_full()
        .pt(px(space::HEADER_TOP))
        .flex()
        .items_end()
        .justify_between()
        .gap(px(16.0))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(size))
                        .line_height(px(line))
                        .font_weight(weight::PAGE)
                        .text_color(theme.palette.heading)
                        .child(title.into()),
                )
                .child(
                    div()
                        .text_size(px(if size > font::TITLE {
                            font::LABEL
                        } else {
                            font::BODY
                        }))
                        .line_height(px(22.0))
                        .text_color(theme.palette.text_muted)
                        .child(subtitle.into()),
                ),
        )
}

pub(crate) fn heading(
    theme: &Theme,
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
) -> Div {
    header_block(theme, title, subtitle, font::DISPLAY)
}

pub(crate) fn page_title(
    theme: &Theme,
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
) -> Div {
    header_block(theme, title, subtitle, font::TITLE)
}

pub(crate) fn summary_card(
    theme: &Theme,
    value: impl Into<SharedString>,
    detail: impl Into<SharedString>,
) -> Div {
    glass(theme)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.0))
        .px(px(space::CARD_X))
        .py(px(space::CARD_Y))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(font::NUMBER))
                        .line_height(px(44.0))
                        .font_weight(weight::NUMBER)
                        .text_color(theme.palette.heading)
                        .child(value.into()),
                )
                .child(
                    div()
                        .text_size(px(font::BODY))
                        .text_color(theme.palette.text_muted)
                        .truncate()
                        .child(detail.into()),
                ),
        )
}

pub(crate) fn status_card(
    theme: &Theme,
    visual: impl IntoElement,
    title: impl Into<SharedString>,
    detail: impl Into<SharedString>,
) -> Div {
    let p = theme.palette;
    glass(theme)
        .min_h(px(240.0))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(12.0))
        .p(px(32.0))
        .child(visual)
        .child(
            div()
                .text_size(px(font::SECTION))
                .font_weight(weight::CARD)
                .child(title.into()),
        )
        .child(
            div()
                .text_size(px(font::BODY))
                .text_color(p.text_muted)
                .child(detail.into()),
        )
}

pub(crate) fn notice_banner(
    theme: &Theme,
    message: SharedString,
    cx: &mut gpui::Context<crate::app::CleanerApp>,
) -> impl IntoElement {
    let p = theme.palette;
    glass(theme)
        .flex()
        .items_center()
        .gap(px(12.0))
        .px(px(20.0))
        .py(px(14.0))
        .child(icon(Icon::Shield).size(px(20.0)).text_color(p.text))
        .child(div().flex_1().text_size(px(font::BODY)).child(message))
        .child(
            div()
                .id("dismiss-notice")
                .debug_selector(|| "dismiss-notice".into())
                .text_size(px(font::DETAIL))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.text_muted)
                .cursor_pointer()
                .hover(move |s| s.text_color(p.text))
                .child("Dismiss")
                .on_click(cx.listener(|this, _, _, cx| this.dismiss_notice(cx))),
        )
}

pub(crate) fn kind_badge(theme: &Theme, glyph: Icon) -> Div {
    let p = theme.palette;
    div()
        .size(px(44.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(10.0))
        .bg(p.highlight.opacity(0.6))
        .border_1()
        .border_color(p.surface_border)
        .child(icon(glyph).size(px(22.0)).text_color(p.text))
}

pub(crate) struct Menu<T> {
    pub id: &'static str,
    pub label: String,
    pub current: T,
    pub options: Vec<(T, String)>,
}

pub(crate) fn dropdown<T: Copy + PartialEq + 'static>(
    theme: &Theme,
    menu: Menu<T>,
    open: bool,
    pick: fn(&mut CleanerApp, T, &mut Context<CleanerApp>),
    cx: &mut Context<CleanerApp>,
) -> impl IntoElement {
    let Menu {
        id,
        label,
        current,
        options,
    } = menu;
    let p = theme.palette;
    let trigger = div()
        .id(id)
        .debug_selector(move || id.to_string())
        .flex()
        .items_center()
        .gap(px(8.0))
        .h(px(40.0))
        .px(px(16.0))
        .rounded(px(10.0))
        .bg(theme.outline_fill())
        .border_1()
        .border_color(theme.outline_border())
        .text_size(px(font::DETAIL))
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.text)
        .cursor_pointer()
        .hover({
            let hover = theme.outline_hover();
            move |s| s.bg(hover)
        })
        .child(label)
        .child(
            icon(Icon::ChevronDown)
                .size(px(14.0))
                .text_color(p.text_muted),
        )
        .on_click(cx.listener(move |this, _, _, cx| this.toggle_menu(id, cx)));
    let menu = open.then(|| menu_list(theme, id, current, options, pick, cx));
    div().flex().flex_col().child(trigger).children(menu)
}

pub(crate) fn menu_list<T: Copy + PartialEq + 'static>(
    theme: &Theme,
    id: &'static str,
    current: T,
    options: Vec<(T, String)>,
    pick: fn(&mut CleanerApp, T, &mut Context<CleanerApp>),
    cx: &mut Context<CleanerApp>,
) -> impl IntoElement + use<T> {
    let p = theme.palette;
    {
        deferred(
            anchored().child(
                div()
                    .mt(px(6.0))
                    .min_w(px(150.0))
                    .p(px(6.0))
                    .flex()
                    .flex_col()
                    .rounded(px(12.0))
                    .bg(theme.solid())
                    .border_1()
                    .border_color(p.surface_border)
                    .shadow(theme.elevation())
                    .occlude()
                    .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close_menu(cx)))
                    .children(options.into_iter().enumerate().map(|(i, (value, text))| {
                        let selector = format!("{id}-{i}");
                        div()
                            .id((id, i))
                            .debug_selector(move || selector)
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(12.0))
                            .px(px(12.0))
                            .py(px(8.0))
                            .rounded(px(8.0))
                            .text_size(px(font::DETAIL))
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.control))
                            .child(text)
                            .when(value == current, |d| {
                                d.child(icon(Icon::Check).size(px(14.0)).text_color(theme.link()))
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.menu_open = None;
                                pick(this, value, cx);
                            }))
                    })),
            ),
        )
        .with_priority(1)
    }
}

pub(crate) fn chip(theme: &Theme, label: impl Into<SharedString>, active: bool) -> Div {
    let p = theme.palette;
    div()
        .h(px(32.0))
        .px(px(14.0))
        .flex()
        .items_center()
        .rounded(px(8.0))
        .text_size(px(font::DETAIL))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .map(|d| {
            if active {
                d.bg(p.text).text_color(theme.solid())
            } else {
                d.text_color(p.text_muted)
                    .hover(move |s| s.bg(p.control_hover).text_color(p.text))
            }
        })
        .child(label.into())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tone {
    Good,
    Warn,
    Quiet,
}

pub(crate) fn status_pill(theme: &Theme, label: impl Into<gpui::SharedString>, tone: Tone) -> Div {
    let white = gpui::white();
    let (bg, edge, fg) = match tone {
        Tone::Good => (theme.palette.accent, white.opacity(0.35), white),
        Tone::Warn => (
            theme.palette.accent.opacity(0.16),
            theme.palette.accent.opacity(0.55),
            theme.warning(),
        ),
        Tone::Quiet => (
            theme.outline_fill(),
            theme.palette.surface_border,
            theme.palette.text,
        ),
    };
    div()
        .flex_none()
        .px(px(14.0))
        .py(px(5.0))
        .rounded(px(8.0))
        .bg(bg)
        .border_1()
        .border_color(edge)
        .text_color(fg)
        .text_size(px(font::DETAIL))
        .font_weight(FontWeight::SEMIBOLD)
        .child(label.into())
}
