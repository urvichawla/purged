use gpui::{
    Div, FontWeight, ParentElement, Styled, div, hsla, linear_color_stop, linear_gradient, px,
};

use crate::theme::Theme;

pub fn glass(theme: &Theme) -> Div {
    let p = &theme.palette;
    div()
        .bg(linear_gradient(
            155.0,
            linear_color_stop(p.surface_from, 0.0),
            linear_color_stop(p.surface_to, 1.0),
        ))
        .border_1()
        .border_color(p.surface_border)
        .rounded(theme.metrics.radius_card)
        .shadow(theme.elevation())
}

pub fn letter_badge(name: &str, size: f32) -> Div {
    let hue = name
        .bytes()
        .fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32))
        % 360;
    let base = hsla(hue as f32 / 360.0, 0.62, 0.56, 1.0);
    div()
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(size * 0.3))
        .bg(linear_gradient(
            160.0,
            linear_color_stop(base.opacity(0.75), 0.0),
            linear_color_stop(base, 1.0),
        ))
        .text_size(px(size * 0.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(gpui::white())
        .child(
            name.chars()
                .find(|c| c.is_alphanumeric())
                .unwrap_or('?')
                .to_uppercase()
                .to_string(),
        )
}
