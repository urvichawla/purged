use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use cleaner_core::history;
use cleaner_core::trash::{self, Progress, Report, Target};
use cleaner_core::units::format_bytes;
use cleaner_core::{CleanupSummary, DiskUsage};
use gpui::{Context, SharedString, Task};

use super::after::Undo;
use super::cleaning::demo_trash;
use super::{CleanerApp, Screen};

pub(crate) enum Load<T> {
    Idle,
    Loading { _task: Task<()> },
    Ready(T),
}

impl<T> Load<T> {
    pub(crate) fn is_loading(&self) -> bool {
        matches!(self, Self::Loading { .. })
    }

    pub(crate) fn ready(&self) -> Option<&T> {
        match self {
            Self::Ready(value) => Some(value),
            _ => None,
        }
    }

    pub(crate) fn ready_mut(&mut self) -> Option<&mut T> {
        match self {
            Self::Ready(value) => Some(value),
            _ => None,
        }
    }
}

impl CleanerApp {
    pub(crate) fn spawn_job<T: Send + 'static>(
        &self,
        cx: &mut Context<Self>,
        work: impl FnOnce() -> T + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) -> Task<()> {
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { work() }).await;
            let _ = this.update(cx, |this, cx| done(this, result, cx));
        })
    }

    pub(crate) fn is_trashing(&self) -> bool {
        self.trashing.is_some()
            || self.cleaning.is_some()
            || self.settling.is_some()
            || self.is_bursting()
    }

    pub(crate) fn trash(&mut self, targets: Vec<Target>, cx: &mut Context<Self>) {
        self.trash_explained(
            targets,
            crate::words::local("You can put it back from the Trash.").into(),
            cx,
        );
    }

    pub(crate) fn trash_explained(
        &mut self,
        mut targets: Vec<Target>,
        mut detail: String,
        cx: &mut Context<Self>,
    ) {
        if self.skips_bin() && targets.iter().any(|t| t.removal == trash::Removal::Trash) {
            trash::skip_bin(&mut targets);
            detail = "Deleted for good. You can't get it back.".into();
        }
        if self.settings.confirm_delete && !self.quiet_trash {
            let bytes: u64 = targets.iter().map(|t| t.bytes).sum();
            let title = if super::sheet::all_permanent(&targets) {
                format!("Delete {}?", format_bytes(bytes))
            } else if super::sheet::mixed_fate(&targets) {
                format!("Clean {}?", format_bytes(bytes))
            } else {
                crate::words::local_string(format!("Move {} to the Trash?", format_bytes(bytes)))
            };
            self.ask_trash(targets, title, detail, cx);
            return;
        }
        self.trash_now(targets, cx);
    }

    pub(crate) fn skips_bin(&self) -> bool {
        cfg!(target_os = "windows") && self.settings.skip_recycle_bin
    }

    pub(crate) fn trash_now(&mut self, mut targets: Vec<Target>, cx: &mut Context<Self>) {
        if targets.is_empty() || self.is_trashing() {
            return;
        }
        if self.skips_bin() {
            trash::skip_bin(&mut targets);
        }
        self.notice = None;
        let demo = self.demo;
        let home = match self.locations.as_ref() {
            Some(l) => Some(l.home.clone()),
            None if demo => None,
            None => return,
        };
        let live = Arc::new(Mutex::new(Progress::default()));
        let feed = live.clone();
        let put = self.bin.put;
        let before = self.before();
        self.undo = None;
        self.returned = None;
        let work_targets = targets.clone();
        let paths: Vec<_> = targets.iter().map(|t| t.path.clone()).collect();
        let permanent = targets.iter().any(|t| t.removal.is_permanent());
        let task = self.spawn_job(
            cx,
            move || {
                let report = |p: Progress| {
                    if let Ok(mut live) = feed.lock() {
                        *live = p;
                    }
                };
                match home {
                    Some(home) if !demo => trash::trash_all_with(&work_targets, &home, put, report),
                    _ => demo_trash(&work_targets, report),
                }
            },
            move |this, report, cx| {
                this.trashing = None;
                if !this.quiet_trash && !report.trashed.is_empty() {
                    this.undo = Some(Undo {
                        items: report.trashed.clone(),
                        before,
                    });
                }
                this.forget_folders();
                if demo {
                    this.forget(&paths);
                } else {
                    this.prune_missing();
                    if permanent {
                        this.junk = Load::Idle;
                        this.find_junk(cx);
                    }
                }
                this.cleaning_done(report, cx);
            },
        );
        self.trashing = Some(task);
        if !self.quiet_trash {
            self.begin_cleaning(&targets, live, cx);
        }
        cx.notify();
    }

    pub(crate) fn finish_trash(&mut self, report: Report, cx: &mut Context<Self>) {
        if report.in_use > 0 && report.failed.is_empty() {
            self.notice = Some(SharedString::from(match report.in_use {
                1 => "1 file was in use, so it was left alone. Close the app using it and clean again."
                    .to_string(),
                n => format!(
                    "{} files were in use, so they were left alone. Close the apps using them and clean again.",
                    cleaner_core::units::format_count(n)
                ),
            }));
        }
        if !report.failed.is_empty() {
            self.notice = Some(SharedString::from(match report.failed.len() {
                1 => crate::words::local(
                    "1 item couldn't be moved to the Trash. It may be in use or protected.",
                )
                .to_string(),
                n => crate::words::local_string(format!(
                    "{n} items couldn't be moved to the Trash. They may be in use or protected."
                )),
            }));
        }
        if !self.demo
            && let Some(disk) = DiskUsage::system()
        {
            self.snapshot.disk = disk;
            self.drives = cleaner_core::disk::drives();
        }
        self.refresh_reclaimable();
        if std::mem::take(&mut self.quiet_trash) {
            if report.moved > 0 && report.failed.is_empty() {
                let startup = report.groups.iter().any(|(g, _)| *g == "Startup items");
                let permanent = report.deleted > 0 && report.deleted >= report.bytes;
                self.notice = Some(
                    crate::words::local(match (startup, permanent) {
                        (true, _) => {
                            "Removed. It won't start next time. You can put it back from the Trash."
                        }
                        (false, true) => "Deleted.",
                        (false, false) => "Moved to the Trash. You can put it back from there.",
                    })
                    .into(),
                );
            }
            cx.notify();
            return;
        }
        if report.moved > 0 {
            self.snapshot.last_cleanup = Some(CleanupSummary {
                freed: report.bytes,
                deleted: report.deleted,
                took: report.took,
                files: report.files,
                groups: report.groups.clone(),
            });
            self.remember_cleanup(report.bytes, report.files);
            if self.screen != Screen::CleanupComplete {
                self.came_from = self.screen;
            }
            self.screen = Screen::CleanupComplete;
        }
        cx.notify();
    }

    fn remember_cleanup(&mut self, bytes: u64, files: u64) {
        let entry = history::Entry {
            at: SystemTime::now(),
            bytes,
            files,
        };
        match self.history_path() {
            Some(path) if !self.demo => {
                let _ = history::record(&path, &mut self.history, entry);
            }
            _ => self.history.insert(0, entry),
        }
    }

    pub(crate) fn history_path(&self) -> Option<std::path::PathBuf> {
        self.settings_path
            .as_ref()
            .map(|p| p.with_file_name("history.txt"))
    }

    pub(crate) fn dismiss_notice(&mut self, cx: &mut Context<Self>) {
        self.notice = None;
        cx.notify();
    }
}
