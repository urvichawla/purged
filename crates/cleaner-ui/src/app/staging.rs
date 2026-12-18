use std::path::PathBuf;

use gpui::Context;

use super::{CleanerApp, Load, Screen};

impl CleanerApp {
    pub(crate) fn prepare(&mut self, screen: Screen, cx: &mut Context<Self>) {
        match screen {
            Screen::SmartCleanup if matches!(self.junk, Load::Idle) => self.find_junk(cx),
            Screen::Applications if matches!(self.apps, Load::Idle) => self.find_apps(cx),
            Screen::Startup if matches!(self.startup, Load::Idle) => self.find_startup(cx),
            Screen::Maintenance if matches!(self.maintenance, Load::Idle) => {
                self.find_maintenance(cx)
            }
            Screen::Settings | Screen::StorageMap => self.refresh_access(cx),
            Screen::Duplicates if matches!(self.dupes, Load::Idle) && self.demo => {
                self.find_duplicates(cx)
            }
            _ => {}
        }
    }

    pub(crate) fn retain_extra_paths(&mut self, keep: &dyn Fn(&PathBuf) -> bool) {
        self.retain_dupe_paths(keep);
        self.retain_app_paths(keep);
        self.retain_startup_paths(keep);
    }
}
