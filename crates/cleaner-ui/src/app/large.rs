use std::path::{Path, PathBuf};

use cleaner_core::demo;
use cleaner_core::duplicates::FileType;
use cleaner_core::scan::{DEFAULT_LARGE_FILE_THRESHOLD, LargeFile, Progress, large_files_in};
use cleaner_core::trash::Target;
use gpui::Context;

use super::{CleanerApp, Load};

const DRIVE_LIMIT: usize = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LargeSort {
    Size,
    Oldest,
    Name,
}

impl LargeSort {
    pub(crate) const ALL: [Self; 3] = [Self::Size, Self::Oldest, Self::Name];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Size => "Size",
            Self::Oldest => "Oldest",
            Self::Name => "Name",
        }
    }
}

impl CleanerApp {
    pub(crate) fn large_threshold(&self) -> u64 {
        self.locations
            .as_ref()
            .map_or(DEFAULT_LARGE_FILE_THRESHOLD, |l| l.large_file_threshold)
    }

    pub(crate) fn large_drive_path(&self) -> Option<PathBuf> {
        self.large_place
            .and_then(|i| self.drives.get(i))
            .map(|d| d.mount.clone())
    }

    pub(crate) fn large_source(&self) -> Option<&[LargeFile]> {
        match self.large_drive_path() {
            Some(mount) => match &self.large_drive {
                Load::Ready((path, files)) if *path == mount => Some(files.as_slice()),
                _ => None,
            },
            None => self
                .snapshot
                .scan
                .as_ref()
                .map(|s| s.large_files.as_slice()),
        }
    }

    pub(crate) fn shown_large<'a>(&self, files: &'a [LargeFile]) -> Vec<&'a LargeFile> {
        let mut shown: Vec<&LargeFile> = files
            .iter()
            .filter(|f| self.large_filter.is_none_or(|t| FileType::of(&f.path) == t))
            .collect();
        match self.large_sort {
            LargeSort::Size => shown.sort_by_key(|f| std::cmp::Reverse(f.bytes)),
            LargeSort::Oldest => {
                shown.sort_by_key(|f| f.modified.unwrap_or(std::time::SystemTime::UNIX_EPOCH))
            }
            LargeSort::Name => shown.sort_by_cached_key(|f| {
                f.path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_lowercase())
                    .unwrap_or_default()
            }),
        }
        shown
    }

    pub(crate) fn set_large_filter(&mut self, filter: Option<FileType>, cx: &mut Context<Self>) {
        self.large_filter = filter;
        cx.notify();
    }

    pub(crate) fn set_large_sort(&mut self, sort: LargeSort, cx: &mut Context<Self>) {
        self.large_sort = sort;
        cx.notify();
    }

    pub(crate) fn set_large_place(&mut self, place: Option<usize>, cx: &mut Context<Self>) {
        if self.large_place == place {
            return;
        }
        self.large_place = place;
        self.large_selected.clear();
        self.large_filter = None;
        let Some(mount) = self.large_drive_path() else {
            cx.notify();
            return;
        };
        if matches!(&self.large_drive, Load::Ready((path, _)) if *path == mount) {
            cx.notify();
            return;
        }
        self.load_large_drive(mount, cx);
    }

    pub(crate) fn large_rescanning(&self) -> bool {
        match self.large_place {
            Some(_) => matches!(self.large_drive, Load::Loading { .. }),
            None => self.is_scanning(),
        }
    }

    pub(crate) fn rescan_large(&mut self, cx: &mut Context<Self>) {
        if self.large_rescanning() || self.is_trashing() {
            return;
        }
        self.large_selected.clear();
        match self.large_drive_path() {
            Some(mount) => self.load_large_drive(mount, cx),
            None => self.start_scan(cx),
        }
        cx.notify();
    }

    fn load_large_drive(&mut self, mount: PathBuf, cx: &mut Context<Self>) {
        if self.demo {
            self.large_drive = Load::Ready((mount.clone(), demo::large_files_on(&mount)));
            cx.notify();
            return;
        }
        let threshold = self.large_threshold();
        let root = mount.clone();
        let task = self.spawn_job(
            cx,
            move || large_files_in(&root, threshold, DRIVE_LIMIT, &Progress::default()),
            move |this, result, cx| {
                if this.large_drive_path().as_ref() != Some(&mount) {
                    return;
                }
                this.large_drive = Load::Ready((mount, result.unwrap_or_default()));
                cx.notify();
            },
        );
        self.large_drive = Load::Loading { _task: task };
        cx.notify();
    }

    pub(crate) fn toggle_large(&mut self, path: &Path, cx: &mut Context<Self>) {
        if !self.large_selected.remove(path) {
            self.large_selected.insert(path.to_path_buf());
        }
        cx.notify();
    }

    pub(crate) fn select_all_large(&mut self, all: bool, cx: &mut Context<Self>) {
        self.large_selected.clear();
        if all && let Some(files) = self.large_source() {
            let picked: Vec<PathBuf> = self
                .shown_large(files)
                .into_iter()
                .map(|f| f.path.clone())
                .collect();
            self.large_selected.extend(picked);
        }
        cx.notify();
    }

    pub(crate) fn trash_large(&mut self, cx: &mut Context<Self>) {
        self.trash(self.large_targets(), cx);
    }

    pub(crate) fn large_targets(&self) -> Vec<Target> {
        self.large_source()
            .into_iter()
            .flatten()
            .filter(|f| self.large_selected.contains(&f.path))
            .map(|f| Target {
                path: f.path.clone(),
                bytes: f.bytes,
                group: "Large files",
                removal: cleaner_core::trash::Removal::Trash,
            })
            .collect()
    }
}
