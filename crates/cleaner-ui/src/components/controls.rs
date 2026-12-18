use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::{
    Animation, AnimationExt, AnyElement, App, Bounds, Div, ElementId, InteractiveElement,
    IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement, Pixels, Point, Styled,
    Transformation, Window, canvas, div, percentage, px,
};

use super::{Icon, icon};
use crate::theme::Theme;

const CHECKBOX_SIZE: f32 = 22.0;

pub fn checkbox(theme: &Theme, checked: bool) -> Div {
    let p = theme.palette;
    div()
        .size(px(CHECKBOX_SIZE))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(7.0))
        .border_1()
        .map(|d| {
            if checked {
                d.bg(p.accent).border_color(p.accent)
            } else {
                d.bg(p.control).border_color(p.text.opacity(0.25))
            }
        })
        .when(checked, |d| {
            d.child(icon(Icon::Check).size(px(14.0)).text_color(gpui::white()))
        })
}

pub fn spinner(id: impl Into<ElementId>, size: f32, color: gpui::Hsla, cx: &App) -> AnyElement {
    let svg = icon(Icon::Refresh).size(px(size)).text_color(color);
    if cx.reduce_motion() {
        return svg.into_any_element();
    }
    svg.with_animation(
        id,
        Animation::new(Duration::from_millis(900)).repeat(),
        |svg, t| svg.with_transformation(Transformation::rotate(percentage(t))),
    )
    .into_any_element()
}

const SWITCH_WIDTH: f32 = 44.0;
const SWITCH_HEIGHT: f32 = 26.0;
const KNOB: f32 = 20.0;

pub fn switch(theme: &Theme, on: bool) -> Div {
    let p = theme.palette;
    div()
        .w(px(SWITCH_WIDTH))
        .h(px(SWITCH_HEIGHT))
        .flex_none()
        .flex()
        .items_center()
        .px(px((SWITCH_HEIGHT - KNOB) / 2.0))
        .rounded_full()
        .map(|d| {
            if on {
                d.justify_end().bg(p.accent)
            } else {
                d.justify_start().bg(p.text.opacity(0.18))
            }
        })
        .child(
            div()
                .size(px(KNOB))
                .rounded_full()
                .bg(gpui::white())
                .shadow(theme.elevation()),
        )
}

type SlideHandler = Rc<dyn Fn(&f32, &mut Window, &mut App)>;

fn fraction(bounds: &Cell<Bounds<Pixels>>, at: Point<Pixels>) -> f32 {
    let b = bounds.get();
    let width = f32::from(b.size.width).max(1.0);
    (f32::from(at.x - b.origin.x) / width).clamp(0.0, 1.0)
}

pub fn slider(
    theme: &Theme,
    id: impl Into<ElementId>,
    width: f32,
    value: f32,
    on_change: impl Fn(&f32, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let p = theme.palette;
    let bounds = Rc::new(Cell::new(Bounds::default()));
    let handler: SlideHandler = Rc::new(on_change);
    let value = value.clamp(0.0, 1.0);
    let (down_bounds, move_bounds, paint_bounds) = (bounds.clone(), bounds.clone(), bounds);
    let (down, moved) = (handler.clone(), handler);
    div()
        .id(id)
        .relative()
        .w(px(width))
        .h(px(KNOB))
        .flex_none()
        .cursor_pointer()
        .child(
            canvas(move |b, _, _| paint_bounds.set(b), |_, _, _, _| {})
                .absolute()
                .inset_0(),
        )
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(KNOB / 2.0 - 2.0))
                .h(px(4.0))
                .rounded_full()
                .bg(p.text.opacity(0.15)),
        )
        .child(
            div()
                .absolute()
                .left_0()
                .top(px(KNOB / 2.0 - 2.0))
                .w(px(width * value))
                .h(px(4.0))
                .rounded_full()
                .bg(p.accent),
        )
        .child(
            div()
                .absolute()
                .top(px(KNOB / 2.0 - 8.0))
                .left(px(width * value - 8.0))
                .size(px(16.0))
                .rounded_full()
                .bg(gpui::white())
                .border_2()
                .border_color(p.accent)
                .shadow(theme.elevation()),
        )
        .on_mouse_down(MouseButton::Left, move |e: &MouseDownEvent, window, cx| {
            down(&fraction(&down_bounds, e.position), window, cx)
        })
        .on_mouse_move(move |e: &MouseMoveEvent, window, cx| {
            if e.pressed_button == Some(MouseButton::Left) {
                moved(&fraction(&move_bounds, e.position), window, cx)
            }
        })
}
