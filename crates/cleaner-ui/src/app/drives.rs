use cleaner_core::{DiskUsage, Drive};
use gpui::Context;

use super::CleanerApp;

impl CleanerApp {
    pub(crate) fn other_drive(&self) -> Option<&Drive> {
        let mount = self.shown_drive.as_ref()?;
        self.drives.iter().find(|d| &d.mount == mount && !d.system)
    }

    pub(crate) fn shown_usage(&self) -> DiskUsage {
        self.other_drive()
            .map_or(self.snapshot.disk, |drive| drive.usage)
    }

    pub(crate) fn show_drive(&mut self, index: usize, cx: &mut Context<Self>) {
        self.shown_drive = self
            .drives
            .get(index)
            .filter(|d| !d.system)
            .map(|d| d.mount.clone());
        cx.notify();
    }
}
