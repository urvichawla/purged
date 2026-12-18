use cleaner_core::maintenance::{Chore, Measured};
use cleaner_core::units::format_bytes;
use gpui::prelude::FluentBuilder;
use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};

use super::{kind_badge, notice_banner, page_title, status_card, summary_card};
use crate::app::{CleanerApp, Load};
use crate::components::{Button, Icon, checkbox, icon, spinner};
use crate::theme::{Theme, font, space};

fn chore_icon(chore: Chore) -> Icon {
    match chore {
        Chore::UpdateCache => Icon::Refresh,
        Chore::DeliveryCache => Icon::Recycle,
        Chore::SystemTemp => Icon::File,
        Chore::CrashDumps => Icon::Monitor,
        Chore::SystemLogs => Icon::Layers,
        Chore::ComponentStore => Icon::Settings,
        Chore::OldWindows => Icon::Drive,
        Chore::RestorePoints => Icon::Clock,
        Chore::DnsCache => Icon::Globe,
    }
}

impl CleanerApp {
    pub(crate) fn maintenance_screen(
        &self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = theme.palette;
        let body = match &self.maintenance {
            Load::Idle | Load::Loading { .. } => status_card(
                theme,
                spinner("maintenance-spinner", 34.0, p.text, cx),
                "Checking system folders…",
                "This only takes a moment.",
            )
            .into_any_element(),
            Load::Ready(_) => self.maintenance_list(theme, cx).into_any_element(),
        };
        div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(space::SECTION))
            .child(page_title(
                theme,
                "Maintenance",
                "Deeper cleanup for Windows. It asks for admin rights once.",
            ))
            .when_some(self.notice.clone(), |d, message| {
                d.child(notice_banner(theme, message, cx))
            })
            .child(body)
    }

    fn maintenance_list(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme.palette;
        let shown = self.shown_chores();
        let picked = self.picked_chores();
        let running = self.maint_running.is_some();
        let known: u64 = shown
            .iter()
            .filter(|m| picked.contains(&m.chore))
            .filter_map(|m| m.bytes)
            .sum();
        let run_label = if running {
            "Working…".to_string()
        } else if picked.len() == 1 {
            "Run 1 Task".to_string()
        } else {
            format!("Run {} Tasks", picked.len())
        };

        let summary = summary_card(
            theme,
            if running {
                "Working…".to_string()
            } else {
                format_bytes(known)
            },
            if running {
                "This can take a few minutes. Keep Purged open.".to_string()
            } else {
                format!(
                    "{} of {} picked · runs with admin rights",
                    picked.len(),
                    shown.len()
                )
            },
        )
        .child(
            div()
                .flex()
                .flex_none()
                .gap(px(12.0))
                .child(
                    Button::new("maintenance-refresh", "Refresh")
                        .disabled(running)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.maintenance = Load::Idle;
                            this.find_maintenance(cx);
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("run-maintenance", run_label)
                        .primary()
                        .disabled(running || picked.is_empty())
                        .on_click(cx.listener(|this, _, _, cx| this.ask_maintenance(cx))),
                ),
        );

        let working = running.then(|| spinner("maintenance-running", 16.0, p.text_muted, cx));
        let rows = glass_rows(theme, &shown, &picked, running, cx);
        div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(summary)
            .when(running, |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .text_size(px(font::DETAIL))
                        .text_color(p.text_muted)
                        .children(working)
                        .child("Running with admin rights. Windows may ask for permission first."),
                )
            })
            .child(rows)
    }
}

fn glass_rows(
    theme: &Theme,
    shown: &[Measured],
    picked: &[Chore],
    running: bool,
    cx: &mut Context<CleanerApp>,
) -> impl IntoElement {
    let p = theme.palette;
    crate::components::glass(theme)
        .overflow_hidden()
        .flex()
        .flex_col()
        .children(shown.iter().enumerate().map(|(i, m)| {
            let chore = m.chore;
            let on = picked.contains(&chore);
            let size = match m.bytes {
                Some(bytes) => format_bytes(bytes),
                None if chore.measurable() => "Size after it runs".to_string(),
                None => String::new(),
            };
            div()
                .id(("chore", i))
                .debug_selector(move || format!("chore-{}", chore.slug()))
                .flex()
                .items_center()
                .gap(px(16.0))
                .px(px(space::CARD_X))
                .py(px(space::ROW_Y))
                .when(i > 0, |d| d.border_t_1().border_color(p.divider))
                .when(!running, |d| d.cursor_pointer())
                .when(running, |d| d.opacity(0.6))
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_chore(chore, cx)))
                .child(checkbox(theme, on))
                .child(kind_badge(theme, chore_icon(chore)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(font::LABEL))
                                .font_weight(FontWeight::MEDIUM)
                                .child(chore.title()),
                        )
                        .child(
                            div()
                                .text_size(px(font::DETAIL))
                                .text_color(p.text_muted)
                                .child(chore.detail()),
                        )
                        .when_some(chore.warning(), |d, warning| {
                            d.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .text_size(px(font::DETAIL))
                                    .text_color(theme.warning())
                                    .child(icon(Icon::Alert).size(px(14.0)))
                                    .child(warning),
                            )
                        }),
                )
                .child(
                    div()
                        .flex_none()
                        .w(px(140.0))
                        .flex()
                        .justify_end()
                        .text_size(px(font::LABEL))
                        .font_weight(FontWeight::MEDIUM)
                        .when(m.bytes.is_none() || !on, |d| d.text_color(p.text_faint))
                        .when(m.bytes.is_none(), |d| {
                            d.text_size(px(font::DETAIL))
                                .font_weight(FontWeight::NORMAL)
                        })
                        .child(size),
                )
        }))
}
