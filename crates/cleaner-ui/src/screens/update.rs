use cleaner_core::APP_NAME;
use cleaner_core::access::Access;
use cleaner_core::units::format_bytes;
use cleaner_core::update::Version;
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px, relative,
};

use crate::app::CleanerApp;
use crate::app::updates::Updating;
use crate::components::{Button, checkbox, spinner};
use crate::theme::{Theme, font, weight};

impl CleanerApp {
    pub(crate) fn auto_update_box(
        &self,
        id: &'static str,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> AnyElement {
        div()
            .id(id)
            .debug_selector(move || id.into())
            .flex()
            .items_center()
            .gap(px(10.0))
            .cursor_pointer()
            .text_size(px(font::DETAIL))
            .child(checkbox(theme, self.settings.auto_update))
            .child("Check for updates automatically")
            .on_click(cx.listener(|this, _, _, cx| this.toggle_auto_update(cx)))
            .into_any_element()
    }

    pub(crate) fn update_body(&self, theme: &Theme, cx: &Context<Self>) -> Div {
        let p = theme.palette;
        let now = Version::current();
        let heading = |text: SharedString| {
            div()
                .text_size(px(font::LEAD))
                .font_weight(weight::SECTION)
                .child(text)
        };
        let words = |text: SharedString| {
            div()
                .text_size(px(font::BODY))
                .line_height(px(22.0))
                .text_color(p.text_muted)
                .child(text)
        };
        let close = |label: &'static str| {
            Button::new("close-update", label)
                .on_click(cx.listener(|this, _, _, cx| this.close_sheet(cx)))
        };
        let buttons = || div().pt(px(12.0)).flex().justify_end().gap(px(10.0));
        let working = |text: SharedString| {
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(spinner("update-spinner", 20.0, p.accent, cx))
                .child(heading(text))
        };
        let body = div().flex().flex_col().gap(px(10.0));

        match &self.updates.state {
            Updating::Idle | Updating::Checking => body
                .child(working("Checking for updates…".into()))
                .child(buttons().child(close("Close"))),
            Updating::Current => body
                .child(heading("You're up to date".into()))
                .child(words(
                    format!("{APP_NAME} {now} is the newest version.").into(),
                ))
                .child(
                    buttons()
                        .items_center()
                        .justify_between()
                        .child(self.auto_update_box("auto-update-sheet", theme, cx))
                        .child(close("OK")),
                ),
            Updating::Found(release) => {
                let page = release.page.clone();
                body.child(heading(
                    format!("{APP_NAME} {} is out", release.version).into(),
                ))
                .child(words(
                    format!(
                        "You have {now}. The download is {}.",
                        format_bytes(release.bytes)
                    )
                    .into(),
                ))
                .child(
                    buttons()
                        .child(close("Later"))
                        .child(
                            Button::new("update-notes", "What's New")
                                .on_click(move |_, _, cx| cx.open_url(&page)),
                        )
                        .child(
                            Button::new("start-update", "Update")
                                .primary()
                                .on_click(cx.listener(|this, _, _, cx| this.start_update(cx))),
                        ),
                )
            }
            Updating::Downloading { release, live } => {
                let done = live.done().min(release.bytes);
                let share = done as f32 / release.bytes.max(1) as f32;
                body.child(heading(
                    format!("Downloading {APP_NAME} {}", release.version).into(),
                ))
                .child(
                    div()
                        .my(px(6.0))
                        .w_full()
                        .h(px(8.0))
                        .rounded_full()
                        .bg(p.text.opacity(0.1))
                        .child(
                            div()
                                .h_full()
                                .w(relative(share))
                                .min_w(px(8.0))
                                .rounded_full()
                                .bg(p.accent),
                        ),
                )
                .child(words(
                    format!("{} of {}", format_bytes(done), format_bytes(release.bytes)).into(),
                ))
                .child(
                    buttons().child(
                        Button::new("cancel-update", "Cancel")
                            .on_click(cx.listener(|this, _, _, cx| this.cancel_update(cx))),
                    ),
                )
            }
            Updating::Installing(release) => body
                .child(working(
                    format!("Installing {APP_NAME} {}", release.version).into(),
                ))
                .child(words("This takes a few seconds.".into())),
            Updating::Ready(release) => {
                let mac = theme.platform == crate::theme::Platform::MacOs;
                body.child(heading(
                    format!("{APP_NAME} {} is installed", release.version).into(),
                ))
                .child(words("Restart to start using it.".into()))
                .when(mac && self.disk_access == Access::Granted, |d| {
                    d.child(words(
                        "macOS may ask you to turn on Full Disk Access again.".into(),
                    ))
                })
                .child(
                    buttons().child(close("Later")).child(
                        Button::new("restart-update", "Restart Now")
                            .primary()
                            .disabled(!self.can_restart())
                            .on_click(cx.listener(|this, _, _, cx| this.restart_updated(cx))),
                    ),
                )
            }
            Updating::Kept(path) => {
                let shown = path.clone();
                body.child(heading("The new version is in Downloads".into()))
                    .child(words(
                        format!(
                            "{APP_NAME} can't replace itself from where it's running. Open the download to finish."
                        )
                        .into(),
                    ))
                    .child(
                        buttons().child(close("Close")).child(
                            Button::new(
                                "show-update",
                                crate::words::local("Show in Finder"),
                            )
                            .primary()
                            .on_click(move |_, _, cx| cx.reveal_path(&shown)),
                        ),
                    )
            }
            Updating::Failed(fault) => body
                .child(heading("Couldn't update".into()))
                .child(words(fault.message().into()))
                .child(
                    buttons().child(close("Close")).child(
                        Button::new("retry-update", "Try Again")
                            .primary()
                            .on_click(cx.listener(|this, _, _, cx| this.show_updates(cx))),
                    ),
                ),
        }
    }
}
