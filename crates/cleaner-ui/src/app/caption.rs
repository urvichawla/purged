use gpui::{
    InteractiveElement, IntoElement, ParentElement, Styled, Window, WindowControlArea, div, hsla,
    px,
};

use crate::components::{Icon, icon};
use crate::theme::Theme;

const BUTTON_WIDTH: f32 = 46.0;
const BUTTON_HEIGHT: f32 = 32.0;

pub fn caption_buttons(theme: &Theme, window: &Window) -> impl IntoElement {
    let p = theme.palette;
    let close_red = hsla(4.0 / 360.0, 0.74, 0.44, 1.0);
    let button = |id: &'static str, glyph: Icon, area: WindowControlArea, danger: bool| {
        div()
            .id(id)
            .w(px(BUTTON_WIDTH))
            .h(px(BUTTON_HEIGHT))
            .flex()
            .items_center()
            .justify_center()
            .group(id)
            .window_control_area(area)
            .hover(move |s| s.bg(if danger { close_red } else { p.control_hover }))
            .child(
                icon(glyph)
                    .size(px(16.0))
                    .text_color(p.text_muted)
                    .group_hover(id, move |s| {
                        s.text_color(if danger { gpui::white() } else { p.text })
                    }),
            )
    };
    let resize = if window.is_maximized() {
        Icon::Restore
    } else {
        Icon::Maximize
    };
    div()
        .absolute()
        .top_0()
        .right_0()
        .flex()
        .child(button(
            "caption-min",
            Icon::Minimize,
            WindowControlArea::Min,
            false,
        ))
        .child(button("caption-max", resize, WindowControlArea::Max, false))
        .child(button(
            "caption-close",
            Icon::Close,
            WindowControlArea::Close,
            true,
        ))
}
