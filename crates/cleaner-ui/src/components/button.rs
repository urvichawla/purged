use gpui::prelude::FluentBuilder;
use gpui::{
    App, ClickEvent, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};

use super::{Icon, icon};
use crate::theme::{ActiveTheme, font};

const ICON_BUTTON_SIZE: f32 = 40.0;

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    leading: Option<Icon>,
    trailing: Option<Icon>,
    compact: bool,
    large: bool,
    full: bool,
    primary: bool,
    disabled: bool,
    on_click: Option<ClickHandler>,
}

impl Button {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            leading: None,
            trailing: None,
            compact: false,
            large: false,
            full: false,
            primary: false,
            disabled: false,
            on_click: None,
        }
    }

    pub fn primary(mut self) -> Self {
        self.primary = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn leading(mut self, icon: Icon) -> Self {
        self.leading = Some(icon);
        self
    }

    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    pub fn large(mut self) -> Self {
        self.large = true;
        self
    }

    pub fn full(mut self) -> Self {
        self.full = true;
        self
    }

    pub fn trailing(mut self, icon: Icon) -> Self {
        self.trailing = Some(icon);
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for Button {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let p = &theme.palette;
        let (bg, hover, fg) = if self.primary {
            (p.accent, p.accent.opacity(0.88), gpui::white())
        } else {
            (theme.outline_fill(), theme.outline_hover(), p.text)
        };
        let enabled = !self.disabled;
        let selector = self.id.to_string();
        div()
            .debug_selector(move || selector)
            .id(self.id)
            .flex()
            .items_center()
            .justify_center()
            .gap_1p5()
            .h(px(if self.large {
                52.0
            } else if self.compact {
                38.0
            } else {
                44.0
            }))
            .when(self.large || self.full, |b| b.w_full())
            .px(px(if self.compact { 16.0 } else { 20.0 }))
            .rounded(px(10.0))
            .bg(bg)
            .border_1()
            .border_color(if self.primary {
                gpui::white().opacity(0.35)
            } else {
                theme.outline_border()
            })
            .when(self.primary, |b| b.shadow(theme.elevation()))
            .text_size(px(if self.large { font::LABEL } else { font::BODY }))
            .font_weight(if self.primary {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::MEDIUM
            })
            .text_color(fg)
            .when(!enabled, |b| b.opacity(0.45))
            .when(enabled, |b| {
                b.cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .active(|s| s.opacity(0.85))
            })
            .when_some(self.leading, |b, i| {
                b.child(icon(i).size(px(17.0)).text_color(fg))
            })
            .child(self.label)
            .when_some(self.trailing, |b, i| {
                b.child(icon(i).size(px(16.0)).text_color(fg))
            })
            .when_some(self.on_click.filter(|_| enabled), |b, handler| {
                b.on_click(handler)
            })
    }
}

#[derive(IntoElement)]
pub struct IconButton {
    id: ElementId,
    icon: Icon,
    plain: bool,
    on_click: Option<ClickHandler>,
}

impl IconButton {
    pub fn new(id: impl Into<ElementId>, icon: Icon) -> Self {
        Self {
            id: id.into(),
            icon,
            plain: false,
            on_click: None,
        }
    }

    pub fn plain(mut self) -> Self {
        self.plain = true;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for IconButton {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let p = &theme.palette;
        let hover = theme.outline_hover();
        let fg = p.text;
        let selector = self.id.to_string();
        div()
            .debug_selector(move || selector)
            .id(self.id)
            .size(px(ICON_BUTTON_SIZE))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(10.0))
            .when(!self.plain, |b| {
                b.bg(theme.outline_fill())
                    .border_1()
                    .border_color(theme.outline_border())
            })
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .active(|s| s.opacity(0.8))
            .child(
                icon(self.icon)
                    .size(px(ICON_BUTTON_SIZE * 0.5))
                    .text_color(if self.plain { p.text } else { fg }),
            )
            .when_some(self.on_click, |b, handler| b.on_click(handler))
    }
}
