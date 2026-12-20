use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use cleaner_core::demo;
use cleaner_core::duplicates::{self, DuplicateGroup, FileType};
use cleaner_core::scan::Progress;
use cleaner_core::trash::Target;
use gpui::Context;

use super::CleanerApp;
use super::jobs::Load;

const MIN_DUPLICATE_BYTES: u64 = 1_000_000;
const THUMB_GROUPS: usize = 60;
const THUMB_SIZE: u32 = 160;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DupeSort {
    Size,
    Date,
    Type,
}

impl DupeSort {
    pub(crate) const ALL: [Self; 3] = [Self::Size, Self::Date, Self::Type];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Size => "Size",
            Self::Date => "Date",
            Self::Type => "Type",
        }
    }
}

impl CleanerApp {
    pub(crate) fn find_duplicates(&mut self, cx: &mut Context<Self>) {
        if self.dupes.is_loading() {
            return;
        }
        self.dupe_picked.clear();
        if self.demo {
            self.finish_duplicates(demo::duplicates(), cx);
            return;
        }
        let Some(roots) = self.locations.as_ref().map(|l| l.personal_folders()) else {
            return;
        };
        let progress = Arc::new(Progress::default());
        let worker = Arc::clone(&progress);
        let task = self.spawn_job(
            cx,
            move || duplicates::find(&roots, MIN_DUPLICATE_BYTES, &worker),
            |this, result, cx| {
                this.dupe_progress = None;
                match result {
                    Ok(groups) => this.finish_duplicates(groups, cx),
                    Err(_) => {
                        this.dupes = Load::Idle;
                        cx.notify();
                    }
                }
            },
        );
        self.dupe_progress = Some(progress);
        self.dupes = Load::Loading { _task: task };
        cx.notify();
    }

    fn finish_duplicates(&mut self, groups: Vec<DuplicateGroup>, cx: &mut Context<Self>) {
        self.dupe_picked = groups
            .iter()
            .flat_map(|g| g.extras().map(|c| c.path.clone()))
            .collect();
        self.dupes = Load::Ready(groups);
        self.apply_exclusions();
        self.make_thumbnails(cx);
        cx.notify();
    }

    fn make_thumbnails(&mut self, cx: &mut Context<Self>) {
        if self.demo || cfg!(test) {
            return;
        }
        let Some(groups) = self.dupes.ready() else {
            return;
        };
        let wanted: Vec<Vec<PathBuf>> = groups
            .iter()
            .filter(|g| matches!(g.file_type(), FileType::Image | FileType::Video))
            .take(THUMB_GROUPS)
            .map(|g| g.copies.iter().map(|c| c.path.clone()).collect())
            .collect();
        if wanted.is_empty() {
            return;
        }
        let cache = std::env::temp_dir().join("purged-thumbs");
        self._thumb_task = Some(self.spawn_job(
            cx,
            move || {
                wanted
                    .into_iter()
                    .filter_map(|paths| {
                        let thumb =
                            cleaner_core::preview::thumbnail(&paths[0], &cache, THUMB_SIZE)?;
                        Some((paths, thumb))
                    })
                    .collect::<Vec<_>>()
            },
            |this, found, cx| {
                for (paths, thumb) in found {
                    for path in paths {
                        this.dupe_thumbs.insert(path, thumb.clone());
                    }
                }
                cx.notify();
            },
        ));
    }

    pub(crate) fn set_dupe_filter(&mut self, filter: Option<FileType>, cx: &mut Context<Self>) {
        self.dupe_filter = filter;
        cx.notify();
    }

    pub(crate) fn set_dupe_sort(&mut self, sort: DupeSort, cx: &mut Context<Self>) {
        self.dupe_sort = sort;
        cx.notify();
    }

    pub(crate) fn keep_dupe(&mut self, path: &Path, cx: &mut Context<Self>) {
        let Some(groups) = self.dupes.ready_mut() else {
            return;
        };
        let Some(previous) = groups
            .iter_mut()
            .find(|g| g.copies.iter().any(|c| c.path == path))
            .and_then(|g| g.keep(path))
        else {
            return;
        };
        self.dupe_picked.remove(path);
        self.dupe_picked.insert(previous);
        cx.notify();
    }

    pub(crate) fn preview_file(&mut self, path: &Path) {
        if !self.demo {
            let _ = cleaner_core::preview::open(path);
        }
    }

    pub(crate) fn shown_dupes<'a>(
        &self,
        groups: &'a [DuplicateGroup],
    ) -> Vec<(usize, &'a DuplicateGroup)> {
        let mut shown: Vec<(usize, &DuplicateGroup)> = groups
            .iter()
            .enumerate()
            .filter(|(_, g)| self.dupe_filter.is_none_or(|f| g.file_type() == f))
            .collect();
        match self.dupe_sort {
            DupeSort::Size => shown.sort_by_key(|(_, g)| std::cmp::Reverse(g.wasted())),
            DupeSort::Date => shown.sort_by_key(|(_, g)| std::cmp::Reverse(g.newest_change())),
            DupeSort::Type => {
                shown.sort_by_key(|(_, g)| (g.file_type(), std::cmp::Reverse(g.wasted())))
            }
        }
        shown
    }

    pub(crate) fn stop_duplicates(&mut self, cx: &mut Context<Self>) {
        if let Some(progress) = &self.dupe_progress {
            progress.cancel();
        }
        cx.notify();
    }

    pub(crate) fn toggle_dupe(&mut self, path: &Path, cx: &mut Context<Self>) {
        if self
            .dupes
            .ready()
            .is_some_and(|groups| duplicates::is_kept(groups, path))
        {
            return;
        }
        if !self.dupe_picked.remove(path) {
            self.dupe_picked.insert(path.to_path_buf());
        }
        cx.notify();
    }

    pub(crate) fn trash_dupes(&mut self, cx: &mut Context<Self>) {
        self.trash(self.dupe_targets(), cx);
    }

    pub(crate) fn dupe_targets(&self) -> Vec<Target> {
        self.dupes.ready().map_or_else(Vec::new, |groups| {
            duplicates::targets(groups, &self.dupe_picked).collect()
        })
    }

    pub(crate) fn duplicate_bytes(&self) -> Option<u64> {
        self.dupes
            .ready()
            .map(|groups| groups.iter().map(|g| g.wasted()).sum())
    }

    pub(crate) fn retain_dupe_paths(&mut self, keep: &dyn Fn(&PathBuf) -> bool) {
        if let Some(groups) = self.dupes.ready_mut() {
            for group in groups.iter_mut() {
                group.copies.retain(|c| keep(&c.path));
            }
            groups.retain(|g| g.copies.len() > 1);
        }
        let live: HashSet<PathBuf> = self
            .dupes
            .ready()
            .map(|groups| {
                groups
                    .iter()
                    .flat_map(|g| g.copies.iter().map(|c| c.path.clone()))
                    .collect()
            })
            .unwrap_or_default();
        self.dupe_picked.retain(|p| live.contains(p));
    }
}
