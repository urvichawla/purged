use std::time::SystemTime;

use cleaner_core::junk::JunkKind;
use cleaner_core::trash::Target;
use cleaner_core::units::{format_ago, format_bytes, format_count};
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, hsla, px,
};

use super::CleanerApp;
use crate::components::{Button, Icon, icon};
use crate::theme::{Theme, font, weight};

const QUICK_KINDS: [JunkKind; 5] = [
    JunkKind::AppCaches,
    JunkKind::SystemCaches,
    JunkKind::Logs,
    JunkKind::CrashReports,
    JunkKind::TempFiles,
];

pub(crate) fn all_permanent(targets: &[Target]) -> bool {
    !targets.is_empty() && targets.iter().all(|t| t.removal.is_permanent())
}

pub(crate) enum Sheet {
    Ask {
        title: SharedString,
        detail: SharedString,
        button: SharedString,
        targets: Vec<Target>,
    },
    Info {
        title: SharedString,
        detail: SharedString,
    },
    Uninstall {
        title: SharedString,
        detail: SharedString,
        app: std::path::PathBuf,
    },
    Maintenance {
        title: SharedString,
        detail: SharedString,
    },
    History,
}

impl CleanerApp {
    pub(crate) fn ask_trash(
        &mut self,
        targets: Vec<Target>,
        title: impl Into<SharedString>,
        detail: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        if targets.is_empty() {
            return;
        }
        self.sheet = Some(Sheet::Ask {
            title: title.into(),
            detail: detail.into(),
            button: if all_permanent(&targets) {
                "Delete".into()
            } else {
                crate::words::local("Move to Trash").into()
            },
            targets,
        });
        cx.notify();
    }

    pub(crate) fn show_history(&mut self, cx: &mut Context<Self>) {
        self.sheet = Some(Sheet::History);
        cx.notify();
    }

    pub(crate) fn close_sheet(&mut self, cx: &mut Context<Self>) {
        self.sheet = None;
        cx.notify();
    }

    pub(crate) fn confirm_sheet(&mut self, cx: &mut Context<Self>) {
        if let Some(Sheet::Ask { targets, .. }) = self.sheet.take() {
            for target in targets.iter().filter(|t| t.group == "Startup items") {
                self.stop_startup(&target.path);
            }
            if targets
                .iter()
                .all(|t| t.group == super::browse::STORAGE_GROUP)
            {
                self.quiet_trash = true;
            }
            self.trash_now(targets, cx);
        }
        cx.notify();
    }

    pub(crate) fn quick_cleanup(&mut self, cx: &mut Context<Self>) {
        if self.junk.ready().is_none() {
            self.quick_pending = true;
            self.find_junk(cx);
            if self.junk.ready().is_none() {
                return;
            }
        }
        self.quick_pending = false;
        self.offer_quick_cleanup(cx);
    }

    pub(crate) fn offer_quick_cleanup(&mut self, cx: &mut Context<Self>) {
        let targets: Vec<Target> = self
            .junk
            .ready()
            .into_iter()
            .flatten()
            .filter(|g| QUICK_KINDS.contains(&g.kind))
            .flat_map(|g| g.targets())
            .collect();
        let bytes: u64 = targets.iter().map(|t| t.bytes).sum();
        if targets.is_empty() {
            self.sheet = Some(Sheet::Info {
                title: "Nothing to clean".into(),
                detail: "Caches, logs and temp files are already tidy.".into(),
            });
            cx.notify();
            return;
        }
        let (title, detail) = if all_permanent(&targets) {
            (
                format!(
                    "Delete {} of caches, logs and temp files?",
                    format_bytes(bytes)
                ),
                "Apps make these again when they need them. Files in use are skipped.",
            )
        } else {
            (
                crate::words::local_string(format!(
                    "Move {} of caches and logs to the Trash?",
                    format_bytes(bytes)
                )),
                crate::words::local(
                    "Apps rebuild these when they need them. You can put anything back from the Trash.",
                ),
            )
        };
        self.ask_trash(targets, title, detail, cx);
    }

    pub(crate) fn sheet_view(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let sheet = self.sheet.as_ref()?;
        let p = theme.palette;
        let card_bg = theme.solid();
        let title = |text: SharedString| {
            div()
                .text_size(px(font::LEAD))
                .font_weight(weight::SECTION)
                .child(text)
        };
        let detail = |text: SharedString| {
            div()
                .text_size(px(font::BODY))
                .line_height(px(22.0))
                .text_color(p.text_muted)
                .child(text)
        };
        let cancel = |label: &'static str| {
            Button::new("cancel-sheet", label)
                .on_click(cx.listener(|this, _, _, cx| this.close_sheet(cx)))
        };

        let body = match sheet {
            Sheet::Ask {
                title: t,
                detail: d,
                button,
                targets,
            } => div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(title(t.clone()))
                .child(detail(d.clone()))
                .child(
                    div()
                        .text_size(px(font::DETAIL))
                        .text_color(p.text_faint)
                        .child(match targets.len() {
                            1 => "1 item".to_string(),
                            n => format!("{} items", format_count(n as u64)),
                        }),
                )
                .child(
                    div()
                        .pt(px(12.0))
                        .flex()
                        .justify_end()
                        .gap(px(10.0))
                        .child(cancel("Cancel"))
                        .child(
                            Button::new("confirm-sheet", button.clone())
                                .primary()
                                .disabled(self.is_trashing())
                                .on_click(cx.listener(|this, _, _, cx| this.confirm_sheet(cx))),
                        ),
                ),
            Sheet::Info {
                title: t,
                detail: d,
            } => div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(title(t.clone()))
                .child(detail(d.clone()))
                .child(div().pt(px(12.0)).flex().justify_end().child(cancel("OK"))),
            Sheet::Uninstall {
                title: t,
                detail: d,
                app,
            } => {
                let app = app.clone();
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(title(t.clone()))
                    .child(detail(d.clone()))
                    .child(
                        div()
                            .pt(px(12.0))
                            .flex()
                            .justify_end()
                            .gap(px(10.0))
                            .child(cancel("Cancel"))
                            .child(
                                Button::new("confirm-uninstall", "Uninstall")
                                    .primary()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.sheet = None;
                                        this.start_uninstall(app.clone(), cx)
                                    })),
                            ),
                    )
            }
            Sheet::Maintenance {
                title: t,
                detail: d,
            } => div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(title(t.clone()))
                .child(detail(d.clone()))
                .child(
                    div()
                        .pt(px(12.0))
                        .flex()
                        .justify_end()
                        .gap(px(10.0))
                        .child(cancel("Cancel"))
                        .child(
                            Button::new("confirm-maintenance", "Run Anyway")
                                .primary()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.sheet = None;
                                    this.start_maintenance(cx)
                                })),
                        ),
                ),
            Sheet::History => {
                let now = SystemTime::now();
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(title("Cleanup history".into()))
                    .when(self.history.is_empty(), |d| {
                        d.child(detail("Nothing cleaned yet.".into()))
                    })
                    .children(self.history.iter().take(8).enumerate().map(|(i, entry)| {
                        let ago = now
                            .duration_since(entry.at)
                            .map(format_ago)
                            .unwrap_or_else(|_| "just now".into());
                        div()
                            .flex()
                            .items_center()
                            .gap(px(14.0))
                            .py(px(10.0))
                            .when(i > 0, |d| d.border_t_1().border_color(p.divider))
                            .child(
                                div()
                                    .size(px(30.0))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_full()
                                    .bg(p.success.opacity(0.18))
                                    .child(icon(Icon::Check).size(px(16.0)).text_color(p.success)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_size(px(font::BODY))
                                            .font_weight(FontWeight::MEDIUM)
                                            .child(format!(
                                                "Cleaned {}",
                                                format_bytes(entry.bytes)
                                            )),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(font::META))
                                            .text_color(p.text_muted)
                                            .child(format!("{} files", format_count(entry.files))),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(font::META))
                                    .text_color(p.text_muted)
                                    .child(ago),
                            )
                    }))
                    .child(
                        div()
                            .pt(px(12.0))
                            .flex()
                            .justify_end()
                            .child(cancel("Close")),
                    )
            }
        };

        Some(
            div()
                .id("sheet-backdrop")
                .debug_selector(|| "sheet-backdrop".into())
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(hsla(250.0 / 360.0, 0.3, 0.08, 0.38))
                .occlude()
                .on_click(cx.listener(|this, _, _, cx| this.close_sheet(cx)))
                .child(
                    div()
                        .id("sheet")
                        .debug_selector(|| "sheet".into())
                        .w(px(460.0))
                        .p(px(28.0))
                        .rounded(theme.metrics.radius_panel)
                        .bg(card_bg)
                        .border_1()
                        .border_color(p.surface_border)
                        .shadow(theme.elevation())
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(body),
                )
                .into_any_element(),
        )
    }
}
