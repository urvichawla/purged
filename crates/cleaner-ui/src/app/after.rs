use std::path::PathBuf;
use std::time::Duration;

use cleaner_core::apps::InstalledApp;
use cleaner_core::bin::{self, Contents, Moved, PutBack};
use cleaner_core::duplicates::DuplicateGroup;
use cleaner_core::junk::JunkGroup;
use cleaner_core::scan::LargeFile;
use cleaner_core::units::format_count;
use cleaner_core::{DiskUsage, ScanSummary, history};
use gpui::{Context, Task};

use super::{CleanerApp, Load, Screen, Sheet};

const DEMO_WAIT: Duration = Duration::from_millis(700);

#[derive(Default)]
pub(crate) struct Before {
    junk: Option<Vec<JunkGroup>>,
    scan: Option<ScanSummary>,
    dupes: Option<Vec<DuplicateGroup>>,
    drive: Option<(PathBuf, Vec<LargeFile>)>,
    apps: Option<Vec<InstalledApp>>,
}

pub(crate) struct Undo {
    pub(crate) items: Vec<Moved>,
    pub(crate) before: Before,
}

pub(crate) enum Settling {
    PuttingBack(#[allow(dead_code)] Task<()>),
    Emptying(#[allow(dead_code)] Task<()>),
}

#[derive(Clone, Copy)]
pub(crate) struct Returned {
    pub(crate) back: usize,
    pub(crate) left: usize,
    pub(crate) taken: bool,
}

impl Returned {
    pub(crate) fn headline(self) -> String {
        match self.back {
            1 => "1 item is back where it was.".into(),
            n => format!("{} items are back where they were.", format_count(n as u64)),
        }
    }

    pub(crate) fn rest(self) -> Option<String> {
        let text = match (self.left, self.taken) {
            (0, _) => return None,
            (1, true) => "1 item stayed in the Trash. Something new is in its place.".into(),
            (n, true) => format!("{n} items stayed in the Trash. Something new is in their place."),
            (1, false) => "1 item couldn't be put back. Look for it in the Trash.".into(),
            (n, false) => format!("{n} items couldn't be put back. Look for them in the Trash."),
        };
        Some(crate::words::local_string(text))
    }
}

impl CleanerApp {
    pub(crate) fn before(&self) -> Before {
        Before {
            junk: self.junk.ready().cloned(),
            scan: self.snapshot.scan.clone(),
            dupes: self.dupes.ready().cloned(),
            drive: self.large_drive.ready().cloned(),
            apps: self.apps.ready().cloned(),
        }
    }

    fn bring_back(&mut self, before: Before) {
        if let Some(junk) = before.junk {
            self.junk = Load::Ready(junk);
        }
        if let Some(scan) = before.scan
            && !self.is_scanning()
        {
            self.snapshot.scan = Some(scan);
        }
        if let Some(dupes) = before.dupes {
            self.dupes = Load::Ready(dupes);
        }
        if let Some(drive) = before.drive {
            self.large_drive = Load::Ready(drive);
        }
        if let Some(apps) = before.apps {
            self.apps = Load::Ready(apps);
        }
        self.startup = Load::Idle;
        self.browser = None;
        if !self.demo {
            self.prune_missing();
        }
        self.refresh_reclaimable();
    }

    fn refresh_disk(&mut self) {
        if !self.demo
            && let Some(disk) = DiskUsage::system()
        {
            self.snapshot.disk = disk;
            self.drives = cleaner_core::disk::drives();
        }
    }

    pub(crate) fn undo_trash(&mut self, cx: &mut Context<Self>) {
        if self.is_trashing() {
            return;
        }
        let Some(undo) = self.undo.as_ref() else {
            return;
        };
        let items = undo.items.clone();
        let demo = self.demo;
        let take_back = self.bin.take_back;
        self.notice = None;
        let task = self.spawn_job(
            cx,
            move || {
                if demo {
                    std::thread::sleep(DEMO_WAIT);
                    return PutBack {
                        back: items,
                        ..PutBack::default()
                    };
                }
                take_back(&items)
            },
            |this, result, cx| this.finish_undo(result, cx),
        );
        self.settling = Some(Settling::PuttingBack(task));
        cx.notify();
    }

    fn finish_undo(&mut self, result: PutBack, cx: &mut Context<Self>) {
        self.settling = None;
        let returned = Returned {
            back: result.back.len(),
            left: result.left.len(),
            taken: result.taken > 0,
        };
        cx.notify();
        if returned.back == 0 {
            self.notice = returned.rest().map(Into::into);
            return;
        }
        if let Some(undo) = self.undo.take() {
            self.bring_back(undo.before);
        }
        self.refresh_disk();
        let bytes = result.back.iter().map(|m| m.bytes).sum();
        let files = result.back.iter().map(|m| m.files).sum();
        history::take_off_latest(&mut self.history, bytes, files);
        if let Some(path) = self.history_path()
            && !self.demo
        {
            let _ = history::save(&path, &self.history);
        }
        if self.screen == Screen::CleanupComplete {
            self.returned = Some(returned);
        } else {
            let text = [Some(returned.headline()), returned.rest()];
            self.notice = Some(
                text.into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .into(),
            );
            self.prepare(self.screen, cx);
        }
    }

    pub(crate) fn ask_empty(&mut self, cx: &mut Context<Self>) {
        if self.is_trashing() {
            return;
        }
        let Some(home) = self.locations.as_ref().map(|l| l.home.clone()) else {
            return;
        };
        let look = self.bin.look;
        let pretend = self.demo.then(|| Contents {
            items: self.own_items().len() as u64 + 3,
            bytes: self
                .snapshot
                .last_cleanup
                .as_ref()
                .map_or(0, |c| c.freed - c.deleted)
                + 1_200_000_000,
        });
        let task = self.spawn_job(
            cx,
            move || pretend.or_else(|| look(&home)),
            |this, contents, cx| {
                this.bin_contents = Load::Ready(contents);
                if contents.is_some_and(|c| c.items == 0) {
                    this.sheet = None;
                    this.finish_empty(0, cx);
                }
                cx.notify();
            },
        );
        self.bin_contents = Load::Loading { _task: task };
        self.sheet = Some(Sheet::EmptyTrash);
        cx.notify();
    }

    pub(crate) fn own_items(&self) -> &[Moved] {
        self.undo.as_ref().map_or(&[], |u| &u.items)
    }

    pub(crate) fn empty_trash(&mut self, cx: &mut Context<Self>) {
        self.sheet = None;
        cx.notify();
        let Some(contents) = self.bin_contents.ready().copied() else {
            return;
        };
        let Some(home) = self.locations.as_ref().map(|l| l.home.clone()) else {
            return;
        };
        if self.is_trashing() {
            return;
        }
        let demo = self.demo;
        let items = self.own_items().to_vec();
        let (empty, look) = (self.bin.empty, self.bin.look);
        self.notice = None;
        let task = self.spawn_job(
            cx,
            move || {
                if demo {
                    std::thread::sleep(DEMO_WAIT);
                    0
                } else if contents.is_some() {
                    empty(&home);
                    look(&home).map_or(0, |c| c.items)
                } else {
                    bin::erase(&items)
                }
            },
            |this, left, cx| this.finish_empty(left, cx),
        );
        self.settling = Some(Settling::Emptying(task));
    }

    fn finish_empty(&mut self, left: u64, cx: &mut Context<Self>) {
        self.settling = None;
        self.bin_contents = Load::Idle;
        self.undo = None;
        if cfg!(windows) {
            self.junk = Load::Idle;
        }
        self.refresh_disk();
        if left > 0 {
            self.notice = Some(match left {
                1 => "1 item couldn't be deleted. It may be in use or locked.".into(),
                n => format!(
                    "{} items couldn't be deleted. They may be in use or locked.",
                    format_count(n)
                )
                .into(),
            });
        } else if let Some(summary) = self.snapshot.last_cleanup.as_mut() {
            summary.deleted = summary.freed;
        }
        cx.notify();
    }
}
