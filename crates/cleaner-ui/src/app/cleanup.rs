use std::collections::HashSet;
use std::path::PathBuf;

use cleaner_core::demo;
use cleaner_core::junk::{self, JunkGroup, JunkKind};
use cleaner_core::trash::Target;
use gpui::Context;

use super::CleanerApp;
use super::jobs::Load;

impl CleanerApp {
    pub(crate) fn find_junk(&mut self, cx: &mut Context<Self>) {
        if self.junk.is_loading() {
            return;
        }
        if self.demo {
            self.junk = Load::Ready(
                if crate::theme::Platform::current() == crate::theme::Platform::Windows {
                    demo::junk_windows()
                } else {
                    demo::junk()
                },
            );
            cx.notify();
            return;
        }
        let Some(sources) = self.locations.as_ref().map(|l| l.cleanable.clone()) else {
            return;
        };
        let task = self.spawn_job(
            cx,
            move || junk::find(&sources),
            |this, groups, cx| {
                this.junk = Load::Ready(groups);
                this.apply_exclusions();
                this.refresh_reclaimable();
                if std::mem::take(&mut this.quick_pending) {
                    this.offer_quick_cleanup(cx);
                }
                cx.notify();
            },
        );
        self.junk = Load::Loading { _task: task };
        cx.notify();
    }

    pub(crate) fn toggle_junk(&mut self, kind: JunkKind, cx: &mut Context<Self>) {
        let on = !self.junk_off.contains(&kind) && self.junk_group_picked(kind) > 0;
        if on {
            self.junk_off.insert(kind);
        } else {
            self.junk_off.remove(&kind);
            if let Some(group) = self.junk_group(kind) {
                let paths: Vec<PathBuf> = group.entries.iter().map(|e| e.path.clone()).collect();
                for path in paths {
                    self.junk_skip.remove(&path);
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn toggle_junk_open(&mut self, kind: JunkKind, cx: &mut Context<Self>) {
        if !self.junk_open.remove(&kind) {
            self.junk_open.insert(kind);
        }
        cx.notify();
    }

    pub(crate) fn toggle_junk_entry(
        &mut self,
        kind: JunkKind,
        path: PathBuf,
        cx: &mut Context<Self>,
    ) {
        if self.junk_off.remove(&kind) {
            if let Some(group) = self.junk_group(kind) {
                let others: Vec<PathBuf> = group
                    .entries
                    .iter()
                    .filter(|e| e.path != path)
                    .map(|e| e.path.clone())
                    .collect();
                self.junk_skip.extend(others);
            }
            self.junk_skip.remove(&path);
        } else if !self.junk_skip.remove(&path) {
            self.junk_skip.insert(path);
        }
        cx.notify();
    }

    pub(crate) fn set_all_junk(&mut self, on: bool, cx: &mut Context<Self>) {
        self.junk_skip.clear();
        self.junk_off.clear();
        if !on {
            self.junk_off.extend(JunkKind::ALL);
        }
        cx.notify();
    }

    fn junk_group(&self, kind: JunkKind) -> Option<&JunkGroup> {
        self.junk.ready()?.iter().find(|g| g.kind == kind)
    }

    pub(crate) fn junk_entry_picked(&self, kind: JunkKind, path: &PathBuf) -> bool {
        !self.junk_off.contains(&kind) && !self.junk_skip.contains(path)
    }

    pub(crate) fn junk_group_picked(&self, kind: JunkKind) -> usize {
        self.junk_group(kind).map_or(0, |g| {
            g.entries
                .iter()
                .filter(|e| self.junk_entry_picked(kind, &e.path))
                .count()
        })
    }

    pub(crate) fn junk_targets(&self) -> Vec<Target> {
        self.junk
            .ready()
            .map(|groups| {
                groups
                    .iter()
                    .flat_map(|g| {
                        g.entries
                            .iter()
                            .filter(|e| self.junk_entry_picked(g.kind, &e.path))
                            .flat_map(|e| g.entry_targets(e))
                            .collect::<Vec<_>>()
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    pub(crate) fn clean_junk(&mut self, cx: &mut Context<Self>) {
        let targets = self.junk_targets();
        let mut kinds: Vec<&str> = Vec::new();
        for target in &targets {
            if !kinds.contains(&target.group) {
                kinds.push(target.group);
            }
        }
        if super::sheet::all_permanent(&targets) {
            let emptying = targets
                .iter()
                .any(|t| t.removal == cleaner_core::trash::Removal::EmptyRecycleBin);
            let detail = format!(
                "{}. These are deleted for good, not moved to the Recycle Bin. Apps and Windows make them again, and files in use are skipped.{}",
                kinds.join(", "),
                if emptying {
                    " The Recycle Bin is emptied too."
                } else {
                    ""
                }
            );
            self.trash_explained(targets, detail, cx);
            return;
        }
        if super::sheet::mixed_fate(&targets) {
            let names = |permanent: bool| {
                let mut kinds: Vec<&str> = targets
                    .iter()
                    .filter(|t| t.removal.is_permanent() == permanent)
                    .map(|t| t.group)
                    .collect();
                kinds.dedup();
                kinds.join(", ")
            };
            let detail = crate::words::local_string(format!(
                "Moved to the Trash: {}. Deleted for good: {}.",
                names(false),
                names(true)
            ));
            self.trash_explained(targets, detail, cx);
            return;
        }
        let detail = match kinds.as_slice() {
            [] => String::new(),
            [one] => {
                crate::words::local_string(format!("{one}. You can put them back from the Trash."))
            }
            [rest @ .., last] => crate::words::local_string(format!(
                "{} and {}. You can put them back from the Trash.",
                rest.join(", "),
                last.to_lowercase()
            )),
        };
        self.trash_explained(targets, detail, cx);
    }

    pub(crate) fn forget(&mut self, paths: &[PathBuf]) {
        let gone: HashSet<&PathBuf> = paths.iter().collect();
        self.retain_paths(|p| !gone.contains(p));
    }

    pub(crate) fn prune_missing(&mut self) {
        self.retain_paths(|p| p.symlink_metadata().is_ok());
    }

    fn retain_paths(&mut self, keep: impl Fn(&PathBuf) -> bool) {
        if let Some(groups) = self.junk.ready_mut() {
            for group in groups.iter_mut() {
                group.entries.retain(|e| keep(&e.path));
                group.bytes = group.entries.iter().map(|e| e.bytes).sum();
            }
            groups.retain(|g| g.bytes > 0);
        }
        if let Some(scan) = self.snapshot.scan.as_mut() {
            scan.large_files.retain(|f| keep(&f.path));
            for category in scan.categories.iter_mut() {
                let gone: u64 = category
                    .items
                    .iter()
                    .filter(|i| i.path.as_ref().is_some_and(|p| !keep(p)))
                    .map(|i| i.bytes)
                    .sum();
                category.items.retain(|i| i.path.as_ref().is_none_or(&keep));
                category.bytes = category.bytes.saturating_sub(gone);
            }
        }
        if let Some(browser) = self.browser.as_mut()
            && let Load::Ready(folder) = &mut browser.folder
        {
            let gone: u64 = folder
                .entries
                .iter()
                .filter(|e| !keep(&e.path))
                .map(|e| e.bytes)
                .sum();
            folder.entries.retain(|e| keep(&e.path));
            folder.bytes = folder.bytes.saturating_sub(gone);
        }
        if let Load::Ready((_, files)) = &mut self.large_drive {
            files.retain(|f| keep(&f.path));
        }
        self.large_selected.retain(|p| keep(p));
        self.retain_extra_paths(&keep);
    }

    pub(crate) fn refresh_reclaimable(&mut self) {
        let junk = self.junk.ready().map(|groups| {
            groups.iter().fold((0, 0), |(junk, caches), g| {
                if g.kind == JunkKind::OldProjects {
                    (junk, caches)
                } else if g.kind.is_cache() {
                    (junk, caches + g.bytes)
                } else {
                    (junk + g.bytes, caches)
                }
            })
        });
        let duplicates = self.duplicate_bytes();
        if let Some(scan) = self.snapshot.scan.as_mut() {
            if let Some((junk, caches)) = junk {
                scan.reclaimable.junk = junk;
                scan.reclaimable.caches = caches;
            }
            scan.reclaimable.large_files = scan.large_files.iter().map(|f| f.bytes).sum();
            if duplicates.is_some() {
                scan.reclaimable.duplicates = duplicates;
            }
        }
    }
}
