use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Removal {
    #[default]
    Trash,
    Delete,
    EmptyRecycleBin,
}

impl Removal {
    pub fn is_permanent(self) -> bool {
        self != Self::Trash
    }
}

#[derive(Clone, Debug)]
pub struct Target {
    pub path: PathBuf,
    pub bytes: u64,
    pub group: &'static str,
    pub removal: Removal,
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub moved: usize,
    pub bytes: u64,
    pub deleted: u64,
    pub files: u64,
    pub in_use: u64,
    pub groups: Vec<(&'static str, u64)>,
    pub failed: Vec<PathBuf>,
    pub took: Duration,
}

impl Report {
    pub fn add(&mut self, target: &Target, files: u64) {
        self.add_bytes(target, target.bytes, files);
    }

    pub fn add_bytes(&mut self, target: &Target, bytes: u64, files: u64) {
        self.moved += 1;
        self.bytes += bytes;
        if target.removal.is_permanent() {
            self.deleted += bytes;
        }
        self.files += files;
        match self.groups.iter_mut().find(|(g, _)| *g == target.group) {
            Some((_, total)) => *total += bytes,
            None => self.groups.push((target.group, bytes)),
        }
    }
}

pub fn skip_bin(targets: &mut [Target]) {
    for target in targets.iter_mut().filter(|t| t.removal == Removal::Trash) {
        target.removal = Removal::Delete;
    }
}

pub fn move_to_trash(path: &Path) -> io::Result<()> {
    context()
        .delete(path)
        .map_err(|e| io::Error::other(e.to_string()))
}

#[cfg(target_os = "macos")]
fn context() -> trash::TrashContext {
    use trash::macos::{DeleteMethod, TrashContextExtMacos};
    let mut context = trash::TrashContext::default();
    context.set_delete_method(DeleteMethod::NsFileManager);
    context
}

#[cfg(not(target_os = "macos"))]
fn context() -> trash::TrashContext {
    trash::TrashContext::default()
}

pub fn is_safe(path: &Path, home: &Path) -> bool {
    !crate::safety::is_protected(path)
        && path.is_absolute()
        && path.components().count() > 2
        && path != home
        && !home.starts_with(path)
        && path.symlink_metadata().is_ok()
}

pub fn open_trash(home: &Path) -> io::Result<()> {
    let mut command = if cfg!(target_os = "macos") {
        let mut c = std::process::Command::new("open");
        c.arg(home.join(".Trash"));
        c
    } else if cfg!(target_os = "windows") {
        let mut c = std::process::Command::new("explorer");
        c.arg("shell:RecycleBinFolder");
        c
    } else {
        let mut c = std::process::Command::new("xdg-open");
        c.arg("trash:///");
        c
    };
    command.spawn().map(|_| ())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub done: usize,
    pub bytes: u64,
    pub files: u64,
}

pub fn trash_all(
    targets: &[Target],
    home: &Path,
    remove: impl Fn(&Path) -> io::Result<()>,
) -> Report {
    trash_all_with(targets, home, remove, |_| {})
}

pub fn trash_all_with(
    targets: &[Target],
    home: &Path,
    remove: impl Fn(&Path) -> io::Result<()>,
    mut on_progress: impl FnMut(Progress),
) -> Report {
    let started = Instant::now();
    let mut report = Report::default();
    for (i, target) in targets.iter().enumerate() {
        match target.removal {
            Removal::Trash => {
                let files = crate::fsize::count_files(&target.path);
                if is_safe(&target.path, home) && remove(&target.path).is_ok() {
                    report.add(target, files);
                } else {
                    report.failed.push(target.path.clone());
                }
            }
            Removal::Delete => {
                let wiped = if is_safe(&target.path, home) {
                    crate::wipe::delete_tree(&target.path)
                } else {
                    crate::wipe::Wiped::default()
                };
                report.in_use += wiped.in_use;
                if wiped.files > 0 || wiped.bytes > 0 || !target.path.exists() {
                    report.add_bytes(target, wiped.bytes, wiped.files);
                } else {
                    report.failed.push(target.path.clone());
                }
            }
            Removal::EmptyRecycleBin => {
                let before = crate::platform::recycle_bin();
                let emptied = crate::platform::empty_recycle_bin().is_ok();
                let after = crate::platform::recycle_bin();
                match (emptied, before) {
                    (true, Some(before)) => {
                        let left = after.unwrap_or_default();
                        report.add_bytes(
                            target,
                            before.bytes.saturating_sub(left.bytes),
                            before.items.saturating_sub(left.items),
                        );
                    }
                    _ => report.failed.push(target.path.clone()),
                }
            }
        }
        on_progress(Progress {
            done: i + 1,
            bytes: report.bytes,
            files: report.files,
        });
    }
    report
        .groups
        .sort_by_key(|(_, bytes)| std::cmp::Reverse(*bytes));
    report.took = started.elapsed();
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn skipping_the_bin_only_changes_bin_moves() {
        let target = |removal| Target {
            path: PathBuf::from("/x"),
            bytes: 1,
            group: "x",
            removal,
        };
        let mut targets = vec![
            target(Removal::Trash),
            target(Removal::Delete),
            target(Removal::EmptyRecycleBin),
        ];
        skip_bin(&mut targets);
        let kinds: Vec<Removal> = targets.iter().map(|t| t.removal).collect();
        assert_eq!(
            kinds,
            [Removal::Delete, Removal::Delete, Removal::EmptyRecycleBin]
        );
        assert!(!crate::settings::Settings::default().skip_recycle_bin);
    }

    fn remove(path: &Path) -> io::Result<()> {
        if path.is_dir() {
            fs::remove_dir_all(path)
        } else {
            fs::remove_file(path)
        }
    }

    #[test]
    fn refuses_home_root_and_parents() {
        let home = Path::new("/Users/someone");
        assert!(!is_safe(home, home));
        assert!(!is_safe(Path::new("/Users"), home));
        assert!(!is_safe(Path::new("/"), home));
        assert!(!is_safe(Path::new("relative/path"), home));
    }

    #[test]
    fn moves_targets_and_reports_failures() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_path_buf();
        let cache = home.join("Library/Caches/app");
        fs::create_dir_all(&cache).unwrap();
        fs::write(cache.join("blob"), b"x").unwrap();
        let targets = [
            Target {
                path: cache.clone(),
                bytes: 100,
                group: "Caches",
                removal: Removal::Trash,
            },
            Target {
                path: home.join("gone"),
                bytes: 50,
                group: "Caches",
                removal: Removal::Trash,
            },
            Target {
                path: home.clone(),
                bytes: 1,
                group: "Home",
                removal: Removal::Trash,
            },
        ];
        let report = trash_all(&targets, &home, remove);
        assert_eq!(report.moved, 1);
        assert_eq!(report.bytes, 100);
        assert_eq!(report.files, 1);
        assert_eq!(report.groups, [("Caches", 100)]);
        assert_eq!(report.failed.len(), 2);
        assert!(!cache.exists());
        assert!(home.exists());
    }

    #[test]
    #[ignore = "moves a temp file to the real Trash"]
    fn real_trash_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("cleaner-trash-test.txt");
        fs::write(&file, b"cleaner").unwrap();
        move_to_trash(&file).unwrap();
        assert!(!file.exists());
    }

    #[test]
    fn reports_progress_after_each_target() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let first = home.join("a.bin");
        let second = home.join("b.bin");
        fs::write(&first, vec![0u8; 30]).unwrap();
        fs::write(&second, vec![0u8; 70]).unwrap();
        let targets = [
            Target {
                path: first,
                bytes: 30,
                group: "Caches",
                removal: Removal::Trash,
            },
            Target {
                path: second,
                bytes: 70,
                group: "Logs",
                removal: Removal::Trash,
            },
        ];
        let mut seen = Vec::new();
        trash_all_with(&targets, home, remove, |p| seen.push(p));
        assert_eq!(
            seen,
            vec![
                Progress {
                    done: 1,
                    bytes: 30,
                    files: 1
                },
                Progress {
                    done: 2,
                    bytes: 100,
                    files: 2
                },
            ]
        );
    }

    #[test]
    fn deleted_targets_report_what_was_actually_freed() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let temp = home.join("Temp/run");
        fs::create_dir_all(&temp).unwrap();
        fs::write(temp.join("a.tmp"), vec![0u8; 20_000]).unwrap();
        let targets = [Target {
            path: temp.clone(),
            bytes: 999_999,
            group: "Temporary files",
            removal: Removal::Delete,
        }];
        let report = trash_all(&targets, home, |_| panic!("delete never uses the Trash"));
        assert!(!temp.exists());
        assert_eq!(report.moved, 1);
        assert_eq!(report.files, 1);
        assert!(report.bytes >= 20_000 && report.bytes < 999_999);
        assert_eq!(report.deleted, report.bytes);
        assert_eq!(report.in_use, 0);
    }
}
