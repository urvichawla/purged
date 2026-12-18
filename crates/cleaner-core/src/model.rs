use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use crate::DiskUsage;
use crate::scan::LargeFile;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CategoryKind {
    Applications,
    Documents,
    Photos,
    Downloads,
    Movies,
    Other,
}

impl CategoryKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Applications => "Applications",
            Self::Documents => "Documents",
            Self::Photos => "Photos",
            Self::Downloads => "Downloads",
            Self::Movies => "Movies",
            Self::Other => "Others",
        }
    }
}

#[derive(Clone, Debug)]
pub struct StorageItem {
    pub name: String,
    pub bytes: u64,
    pub path: Option<PathBuf>,
    pub icon: Option<PathBuf>,
}

#[derive(Clone, Debug)]
pub struct StorageCategory {
    pub kind: CategoryKind,
    pub bytes: u64,
    pub path: Option<PathBuf>,
    pub items: Vec<StorageItem>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Reclaimable {
    pub junk: u64,
    pub caches: u64,
    pub duplicates: Option<u64>,
    pub large_files: u64,
}

#[derive(Clone, Debug)]
pub struct ScanSummary {
    pub completed_at: SystemTime,
    pub categories: Vec<StorageCategory>,
    pub reclaimable: Reclaimable,
    pub large_files: Vec<LargeFile>,
    pub files: u64,
    pub skipped: u64,
    pub elapsed: Duration,
}

impl ScanSummary {
    pub fn category(&self, kind: CategoryKind) -> Option<&StorageCategory> {
        self.categories.iter().find(|c| c.kind == kind)
    }

    pub fn largest_category(&self) -> Option<CategoryKind> {
        self.categories
            .iter()
            .max_by_key(|c| c.bytes)
            .map(|c| c.kind)
    }

    pub fn default_category(&self) -> Option<CategoryKind> {
        self.category(CategoryKind::Applications)
            .map(|c| c.kind)
            .or_else(|| self.largest_category())
    }
}

#[derive(Clone, Debug)]
pub struct CleanupSummary {
    pub freed: u64,
    pub deleted: u64,
    pub took: Duration,
    pub files: u64,
    pub groups: Vec<(&'static str, u64)>,
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub disk: DiskUsage,
    pub scan: Option<ScanSummary>,
    pub last_cleanup: Option<CleanupSummary>,
}
