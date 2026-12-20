use std::path::{Path, PathBuf};

use cleaner_core::settings::{Accent, Appearance, Settings};
use gpui::{Context, PathPromptOptions, Window};

use super::{CleanerApp, Load};
use crate::theme::{ActiveTheme, Mode, Theme};

impl CleanerApp {
    pub(crate) fn set_appearance(
        &mut self,
        appearance: Appearance,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.settings.appearance = appearance;
        self.follow_system = appearance == Appearance::System;
        let mode = match appearance {
            Appearance::System => Mode::from_appearance(window.appearance()),
            Appearance::Light => Mode::Light,
            Appearance::Dark => Mode::Dark,
        };
        self.apply_mode(mode, cx);
        self.save_settings();
        cx.notify();
    }

    pub(crate) fn set_threshold(&mut self, bytes: u64, cx: &mut Context<Self>) {
        self.settings.large_file_threshold = bytes;
        if let Some(locations) = self.locations.as_mut() {
            locations.large_file_threshold = bytes;
        }
        if let Some(scan) = self.snapshot.scan.as_mut() {
            scan.large_files.retain(|f| f.bytes >= bytes);
            let live: std::collections::HashSet<_> =
                scan.large_files.iter().map(|f| f.path.clone()).collect();
            self.large_selected.retain(|p| live.contains(p));
        }
        self.large_place = None;
        self.large_drive = Load::Idle;
        self.refresh_reclaimable();
        self.save_settings();
        cx.notify();
    }

    pub(crate) fn restyle(&mut self, cx: &mut Context<Self>) {
        let theme = cx.theme();
        let styled = Theme::styled(theme.platform, theme.mode, &self.settings);
        cx.set_global(styled);
        self.save_settings();
        cx.notify();
    }

    pub(crate) fn set_accent(&mut self, accent: Accent, cx: &mut Context<Self>) {
        self.settings.accent = accent;
        self.restyle(cx);
    }

    pub(crate) fn toggle_glass(&mut self, cx: &mut Context<Self>) {
        self.settings.glass = !self.settings.glass;
        self.restyle(cx);
    }

    pub(crate) fn toggle_animations(&mut self, cx: &mut Context<Self>) {
        self.settings.animations = !self.settings.animations;
        self.restyle(cx);
    }

    pub(crate) fn set_transparency(&mut self, fraction: f32, cx: &mut Context<Self>) {
        let value = (fraction.clamp(0.0, 1.0) * 100.0).round() as u8;
        if value != self.settings.transparency {
            self.settings.transparency = value;
            self.restyle(cx);
        }
    }

    pub(crate) fn toggle_confirm(&mut self, cx: &mut Context<Self>) {
        self.settings.confirm_delete = !self.settings.confirm_delete;
        self.save_settings();
        cx.notify();
    }

    pub(crate) fn toggle_skip_bin(&mut self, cx: &mut Context<Self>) {
        self.settings.skip_recycle_bin = !self.settings.skip_recycle_bin;
        self.save_settings();
        cx.notify();
    }

    pub(crate) fn toggle_auto_update(&mut self, cx: &mut Context<Self>) {
        self.settings.auto_update = !self.settings.auto_update;
        self.save_settings();
        cx.notify();
    }

    pub(crate) fn toggle_login(&mut self, cx: &mut Context<Self>) {
        let on = !self.login_on;
        let done = self.demo
            || self
                .locations
                .as_ref()
                .is_some_and(|l| cleaner_core::login::set(&l.home, on).is_ok());
        if done {
            self.login_on = on;
        } else {
            self.notice = Some(crate::words::local("Couldn't change the login setting.").into());
        }
        cx.notify();
    }

    pub(crate) fn add_excluded(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: Some("Skip".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = picked.await {
                let _ = this.update(cx, |this, cx| {
                    for path in paths {
                        if !this.settings.excluded.contains(&path) {
                            this.settings.excluded.push(path);
                        }
                    }
                    this.apply_exclusions();
                    this.save_settings();
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(crate) fn remove_excluded(&mut self, path: &Path, cx: &mut Context<Self>) {
        self.settings.excluded.retain(|p| p != path);
        self.save_settings();
        cx.notify();
    }

    pub(crate) fn reset_settings(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.settings = Settings::default();
        if let Some(locations) = self.locations.as_mut() {
            locations.large_file_threshold = self.settings.large_file_threshold;
        }
        self.follow_system = true;
        let mode = Mode::from_appearance(window.appearance());
        self.apply_mode(mode, cx);
        self.restyle(cx);
        self.notice = Some("Settings are back to their defaults.".into());
        cx.notify();
    }

    pub(crate) fn apply_exclusions(&mut self) {
        if self.settings.excluded.is_empty() {
            self.refresh_reclaimable();
            return;
        }
        let settings = self.settings.clone();
        let keep = move |p: &PathBuf| !settings.is_excluded(p);
        if let Some(groups) = self.junk.ready_mut() {
            for group in groups.iter_mut() {
                group
                    .entries
                    .retain(|e| keep(&e.path) && e.extra.iter().all(&keep));
                group.bytes = group.entries.iter().map(|e| e.bytes).sum();
            }
            groups.retain(|g| g.bytes > 0);
        }
        if let Some(scan) = self.snapshot.scan.as_mut() {
            scan.large_files.retain(|f| keep(&f.path));
            for category in scan.categories.iter_mut() {
                category.items.retain(|i| i.path.as_ref().is_none_or(&keep));
            }
        }
        if let Load::Ready((_, files)) = &mut self.large_drive {
            files.retain(|f| keep(&f.path));
        }
        self.large_selected.retain(|p| keep(p));
        self.retain_dupe_paths(&keep);
        self.refresh_reclaimable();
    }

    fn save_settings(&self) {
        if self.demo {
            return;
        }
        if let Some(path) = &self.settings_path {
            let _ = self.settings.save_to(path);
        }
    }
}
