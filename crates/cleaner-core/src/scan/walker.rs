use std::collections::{HashMap, HashSet};
use std::fs::{self, Metadata};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime};

use rayon::prelude::*;

use crate::platform::{allocated_size, device, hard_link_id};

const MAX_THREADS: usize = 8;

#[derive(Clone, Debug)]
pub struct ScanRoot {
    pub path: PathBuf,
    pub collect_large: bool,
}

#[derive(Clone, Debug)]
pub struct ScanPlan {
    pub roots: Vec<ScanRoot>,
    pub watched: Vec<PathBuf>,
    pub record_depth: usize,
    pub large_file_threshold: u64,
    pub large_file_limit: usize,
}

#[derive(Default, Debug)]
pub struct Progress {
    files: AtomicU64,
    bytes: AtomicU64,
    skipped: AtomicU64,
    cancelled: AtomicBool,
}

impl Progress {
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    pub fn files(&self) -> u64 {
        self.files.load(Ordering::Relaxed)
    }

    pub fn bytes(&self) -> u64 {
        self.bytes.load(Ordering::Relaxed)
    }

    pub(crate) fn add_file(&self, bytes: u64) {
        self.files.fetch_add(1, Ordering::Relaxed);
        self.bytes.fetch_add(bytes, Ordering::Relaxed);
    }

    pub fn skipped(&self) -> u64 {
        self.skipped.load(Ordering::Relaxed)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LargeFile {
    pub path: PathBuf,
    pub bytes: u64,
    pub modified: Option<SystemTime>,
}

#[derive(Debug, Default)]
pub struct ScanOutput {
    pub sizes: HashMap<PathBuf, u64>,
    pub large_files: Vec<LargeFile>,
    pub files: u64,
    pub skipped: u64,
    pub elapsed: Duration,
}

impl ScanOutput {
    pub fn size_of(&self, path: &Path) -> u64 {
        self.sizes.get(path).copied().unwrap_or(0)
    }

    pub fn children_of(&self, dir: &Path) -> Vec<(&Path, u64)> {
        let mut children: Vec<_> = self
            .sizes
            .iter()
            .filter(|(p, _)| p.parent() == Some(dir))
            .map(|(p, s)| (p.as_path(), *s))
            .collect();
        children.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        children
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cancelled;

pub fn scan(plan: &ScanPlan, progress: &Progress) -> Result<ScanOutput, Cancelled> {
    let started = Instant::now();
    let threads = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .min(MAX_THREADS);
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .thread_name(|i| format!("cleaner-scan-{i}"))
        .build()
        .expect("scan thread pool");

    let walk = Walk {
        plan,
        progress,
        watched: plan.watched.iter().cloned().collect(),
        sizes: Mutex::default(),
        large: Mutex::default(),
        linked: Mutex::default(),
    };

    pool.install(|| {
        plan.roots.par_iter().for_each(|root| {
            if let Ok(meta) = fs::symlink_metadata(&root.path)
                && meta.is_dir()
            {
                walk.dir(&root.path, 0, device(&meta), root.collect_large);
            }
        });
    });

    if progress.is_cancelled() {
        return Err(Cancelled);
    }

    let mut large_files = walk.large.into_inner().unwrap_or_default();
    large_files.sort_by_key(|f| std::cmp::Reverse(f.bytes));
    large_files.truncate(plan.large_file_limit);

    Ok(ScanOutput {
        sizes: walk.sizes.into_inner().unwrap_or_default(),
        large_files,
        files: progress.files(),
        skipped: progress.skipped(),
        elapsed: started.elapsed(),
    })
}

pub fn large_files_in(
    root: &Path,
    threshold: u64,
    limit: usize,
    progress: &Progress,
) -> Result<Vec<LargeFile>, Cancelled> {
    let plan = ScanPlan {
        roots: vec![ScanRoot {
            path: root.to_path_buf(),
            collect_large: true,
        }],
        watched: Vec::new(),
        record_depth: 0,
        large_file_threshold: threshold,
        large_file_limit: limit.saturating_mul(2),
    };
    let mut files = scan(&plan, progress)?.large_files;
    files.retain(|f| {
        !crate::safety::is_protected(&f.path)
            && !f.path.components().any(|c| {
                let c = c.as_os_str().to_string_lossy();
                c.ends_with(".app") || c.ends_with(".photoslibrary")
            })
    });
    files.truncate(limit);
    Ok(files)
}

struct Walk<'a> {
    plan: &'a ScanPlan,
    progress: &'a Progress,
    watched: HashSet<PathBuf>,
    sizes: Mutex<HashMap<PathBuf, u64>>,
    large: Mutex<Vec<LargeFile>>,
    linked: Mutex<HashSet<(u64, u64)>>,
}

impl Walk<'_> {
    fn dir(&self, path: &Path, depth: usize, root_device: Option<u64>, collect_large: bool) -> u64 {
        if self.progress.is_cancelled() {
            return 0;
        }
        let Ok(entries) = fs::read_dir(path) else {
            self.progress.skipped.fetch_add(1, Ordering::Relaxed);
            return 0;
        };

        let record_children = depth < self.plan.record_depth;
        let mut own = 0;
        let mut subdirs = Vec::new();
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else {
                self.progress.skipped.fetch_add(1, Ordering::Relaxed);
                continue;
            };
            let kind = meta.file_type();
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                let path = entry.path();
                if crate::safety::is_off_limits(&path) {
                    continue;
                }
                if root_device.is_none() || device(&meta) == root_device {
                    subdirs.push(entry.path());
                }
                continue;
            }
            if !kind.is_file() {
                continue;
            }

            let allocated = allocated_size(&meta, || entry.path());
            let size = if self.first_link(&meta) { allocated } else { 0 };
            own += size;
            self.progress.files.fetch_add(1, Ordering::Relaxed);
            self.progress.bytes.fetch_add(size, Ordering::Relaxed);

            if collect_large && size >= self.plan.large_file_threshold {
                self.lock_large().push(LargeFile {
                    path: entry.path(),
                    bytes: size,
                    modified: meta.modified().ok(),
                });
            }
            if record_children {
                self.record(entry.path(), size);
            }
        }

        let nested: u64 = subdirs
            .par_iter()
            .map(|sub| self.dir(sub, depth + 1, root_device, collect_large))
            .sum();
        let total = own + nested;
        if depth <= self.plan.record_depth || self.watched.contains(path) {
            self.record(path.to_path_buf(), total);
        }
        total
    }

    fn first_link(&self, meta: &Metadata) -> bool {
        hard_link_id(meta).is_none_or(|id| {
            self.linked
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(id)
        })
    }

    fn record(&self, path: PathBuf, size: u64) {
        self.sizes
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(path, size);
    }

    fn lock_large(&self) -> std::sync::MutexGuard<'_, Vec<LargeFile>> {
        self.large.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn large_files_on_a_drive_skip_app_bundles() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("Films")).unwrap();
        std::fs::create_dir_all(root.join("Tool.app/Contents")).unwrap();
        std::fs::write(root.join("Films/trip.mov"), vec![1u8; 300_000]).unwrap();
        std::fs::write(root.join("Tool.app/Contents/blob"), vec![1u8; 300_000]).unwrap();
        std::fs::write(root.join("small.txt"), vec![1u8; 1_000]).unwrap();
        let files = super::large_files_in(root, 100_000, 10, &super::Progress::default()).unwrap();
        let names: Vec<_> = files.iter().map(|f| f.path.clone()).collect();
        assert_eq!(names, [root.join("Films/trip.mov")]);
    }
}
