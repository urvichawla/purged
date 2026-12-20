use std::path::Path;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, MouseButton, ParentElement,
    Stateful, StatefulInteractiveElement, Styled, black, div, px, white,
};

use crate::app::CleanerApp;
use crate::app::purge::Pile;
use crate::components::{Button, dither_fill, dust, fading};
use crate::theme::{ActiveTheme, Theme, font, weight};

const RADIUS: f32 = 10.0;

impl CleanerApp {
    pub(crate) fn trash_button(
        &self,
        id: &'static str,
        pile: Pile,
        empty: bool,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let busy = self.is_trashing() && !self.is_bursting();
        if busy || !self.can_hold() {
            let label = if busy {
                "Moving…"
            } else {
                crate::words::local("Move to Trash")
            };
            return Button::new(id, label)
                .primary()
                .disabled(busy || empty)
                .on_click(cx.listener(move |this, _, _, cx| match pile {
                    Pile::Large => this.trash_large(cx),
                    Pile::Dupes => this.trash_dupes(cx),
                }))
                .into_any_element();
        }
        let p = theme.palette;
        let filled = self.hold_fill(pile, cx.background_executor().now());
        div()
            .id(id)
            .debug_selector(move || id.into())
            .relative()
            .h(px(44.0))
            .px(px(20.0))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded(px(RADIUS))
            .bg(p.accent)
            .shadow(theme.elevation())
            .text_size(px(font::BODY))
            .font_weight(weight::CARD)
            .text_color(white())
            .child(dither_fill(
                filled,
                RADIUS,
                p.accent.blend(black().opacity(0.42)),
                p.accent.blend(white().opacity(0.55)),
                theme.animate(cx),
            ))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(RADIUS))
                    .border_1()
                    .border_color(white().opacity(0.35)),
            )
            .child(
                div()
                    .relative()
                    .child(crate::words::local("Hold to Move to Trash")),
            )
            .when(empty, |b| b.opacity(0.45))
            .when(!empty, |b| {
                b.cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| this.press_purge(pile, cx)),
                    )
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| this.release_purge(true, cx)),
                    )
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| this.release_purge(false, cx)),
                    )
                    .on_hover(cx.listener(|this, inside: &bool, _, cx| {
                        if !inside {
                            this.release_purge(false, cx);
                        }
                    }))
            })
            .into_any_element()
    }

    pub(crate) fn dissolving(
        &self,
        row: Stateful<Div>,
        path: &Path,
        salt: usize,
        cx: &Context<Self>,
    ) -> AnyElement {
        let Some(share) = self.burst_share(path, cx.background_executor().now()) else {
            return row.into_any_element();
        };
        let p = cx.theme().palette;
        div()
            .relative()
            .child(row.opacity(fading(share)))
            .child(dust(
                share,
                salt as u32,
                [p.accent, p.accent.blend(white().opacity(0.4)), p.heading],
            ))
            .into_any_element()
    }
}
