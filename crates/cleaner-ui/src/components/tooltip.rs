use gpui::{
    AnyView, App, AppContext, Context, IntoElement, ParentElement, Render, SharedString, Styled,
    Window, div, px,
};

use crate::theme::{ActiveTheme, font};

struct Tip(SharedString);

impl Render for Tip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let p = theme.palette;
        div()
            .font_family(theme.font_family.clone())
            .max_w(px(300.0))
            .px(px(12.0))
            .py(px(9.0))
            .rounded(px(10.0))
            .bg(theme.solid())
            .border_1()
            .border_color(p.surface_border)
            .shadow(theme.elevation())
            .text_size(px(font::DETAIL))
            .line_height(px(19.0))
            .text_color(p.text)
            .child(self.0.clone())
    }
}

pub fn tip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |_, cx| cx.new(|_| Tip(text.clone())).into()
}
