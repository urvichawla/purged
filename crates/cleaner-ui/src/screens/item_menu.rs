use gpui::prelude::FluentBuilder;
use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, anchored, deferred, div, px,
};

use crate::app::{CleanerApp, ItemPick};
use crate::components::{Icon, icon};
use crate::theme::{Theme, font};

impl CleanerApp {
    pub(crate) fn item_menu_view(
        &self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let menu = self.item_menu.as_ref()?;
        let p = theme.palette;
        let mut rows: Vec<(ItemPick, Icon, SharedString, bool)> = Vec::new();
        if menu.inside {
            rows.push((ItemPick::Inside, Icon::Folder, "Look Inside".into(), true));
        } else {
            rows.push((ItemPick::Open, Icon::File, "Open".into(), true));
        }
        rows.push((
            ItemPick::Reveal,
            Icon::Reveal,
            crate::words::local("Show in Finder").into(),
            true,
        ));
        rows.push((ItemPick::CopyPath, Icon::Copy, "Copy Path".into(), true));
        rows.push((
            ItemPick::Trash,
            Icon::Trash,
            crate::words::local("Move to Trash").into(),
            !menu.locked,
        ));

        Some(
            deferred(
                anchored()
                    .position(menu.at)
                    .snap_to_window_with_margin(px(8.0))
                    .child(
                        div()
                            .id("item-menu")
                            .debug_selector(|| "item-menu".into())
                            .min_w(px(190.0))
                            .p(px(6.0))
                            .flex()
                            .flex_col()
                            .rounded(px(12.0))
                            .bg(theme.solid())
                            .border_1()
                            .border_color(p.surface_border)
                            .shadow(theme.elevation())
                            .occlude()
                            .on_mouse_down_out(
                                cx.listener(|this, _, _, cx| this.close_item_menu(cx)),
                            )
                            .children(rows.into_iter().enumerate().map(
                                |(i, (pick, glyph, label, enabled))| {
                                    let trash = pick == ItemPick::Trash;
                                    let tint = if enabled { p.text } else { p.text_faint };
                                    div()
                                        .id(("item-menu", i))
                                        .debug_selector(move || format!("item-menu-{i}"))
                                        .when(trash, |d| {
                                            d.mt(px(4.0))
                                                .border_t_1()
                                                .border_color(p.surface_border)
                                        })
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(10.0))
                                                .px(px(10.0))
                                                .py(px(7.0))
                                                .rounded(px(8.0))
                                                .text_size(px(font::DETAIL))
                                                .text_color(tint)
                                                .when(enabled, |d| {
                                                    d.cursor_pointer()
                                                        .hover(move |s| s.bg(p.control))
                                                })
                                                .child(icon(glyph).size(px(15.0)).text_color(tint))
                                                .child(label),
                                        )
                                        .when(enabled, |d| {
                                            d.on_click(cx.listener(move |this, _, _, cx| {
                                                this.item_menu_pick(pick, cx)
                                            }))
                                        })
                                },
                            )),
                    ),
            )
            .with_priority(2),
        )
    }
}
