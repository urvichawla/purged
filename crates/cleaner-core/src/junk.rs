use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rayon::prelude::*;

use crate::fsize::size_of;
use crate::projects;
use crate::trash::{Removal, Target};

const ENTRY_FLOOR: u64 = 1;
const SKIPPED: &[&str] = &[crate::APP_ID];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum JunkKind {
    AppCaches,
    BrowserCaches,
    SystemCaches,
    Logs,
    CrashReports,
    BuildFiles,
    DevCaches,
    OldProjects,
    TempFiles,
    RecycleBin,
}

impl JunkKind {
    pub const ALL: [Self; 10] = [
        Self::AppCaches,
        Self::BrowserCaches,
        Self::SystemCaches,
        Self::Logs,
        Self::CrashReports,
        Self::BuildFiles,
        Self::DevCaches,
        Self::OldProjects,
        Self::TempFiles,
        Self::RecycleBin,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::AppCaches => "App caches",
            Self::BrowserCaches => "Browser caches",
            Self::SystemCaches => "Windows caches",
            Self::Logs => "Log files",
            Self::CrashReports => "Crash reports",
            Self::BuildFiles => "Developer build files",
            Self::DevCaches => "Developer caches",
            Self::OldProjects => "Old project files",
            Self::TempFiles => "Temporary files",
            Self::RecycleBin => "Recycle Bin",
        }
    }

    pub fn detail(self) -> &'static str {
        match self {
            Self::AppCaches => "Apps rebuild these when they need them.",
            Self::BrowserCaches => "Saved copies of web pages. Sites load them again.",
            Self::SystemCaches => "Thumbnail and shader caches Windows makes again.",
            Self::Logs => "Old diagnostic logs from apps.",
            Self::CrashReports => "Error reports and crash dumps from apps that stopped.",
            Self::BuildFiles => "Xcode rebuilds these on the next build.",
            Self::DevCaches if cfg!(target_os = "windows") => {
                "Package downloads. They come back when a project needs them."
            }
            Self::DevCaches => {
                "Simulator caches, old device files and package downloads. They come back when needed."
            }
            Self::OldProjects => {
                "Packages and builds in projects you haven't touched for 3 months."
            }
            Self::TempFiles => "Leftovers apps forgot to clean up.",
            Self::RecycleBin => "Files you already deleted.",
        }
    }

    pub fn explain(self) -> &'static str {
        match self {
            Self::AppCaches => {
                "Files apps keep to open things faster. Apps make them again, so the first launch after cleaning can be a little slower."
            }
            Self::Logs => {
                "Records apps write while they run, mostly for crash reports. Nothing reads old ones."
            }
            Self::BuildFiles => {
                "Xcode DerivedData and SwiftUI previews. Your next build of each project takes longer while Xcode rebuilds them."
            }
            Self::BrowserCaches => {
                "Chrome, Edge, Brave and Firefox keep copies of pages and pictures. Clearing them doesn't sign you out or touch history, bookmarks or passwords. Close the browser first for a full clean: files it's using are skipped."
            }
            Self::SystemCaches => {
                "Thumbnail pictures for File Explorer and DirectX shader caches from games and graphics drivers. They're made again, so the first load can be a little slower."
            }
            Self::CrashReports => {
                "Reports Windows saved when apps crashed, plus crash dumps. They only help if you're sending them to a developer."
            }
            Self::DevCaches if cfg!(target_os = "windows") => {
                "Downloads from npm, pip, Yarn, NuGet and Gradle. They download again when a project needs them."
            }
            Self::DevCaches => {
                "Simulator caches, device support files for old iOS versions, and npm or Gradle downloads. They download again when a project needs them."
            }
            Self::OldProjects => {
                "The node_modules and Rust target folders only. Your code stays. Run npm install or cargo build to get them back."
            }
            Self::TempFiles => {
                "Scratch files apps left behind after they finished. Files still in use are skipped."
            }
            Self::RecycleBin => {
                "Everything in the Recycle Bin on every drive. Emptying it deletes these files for good."
            }
        }
    }

    pub fn is_developer(self) -> bool {
        matches!(self, Self::BuildFiles | Self::DevCaches | Self::OldProjects)
    }

    pub fn is_cache(self) -> bool {
        matches!(
            self,
            Self::AppCaches | Self::DevCaches | Self::BrowserCaches | Self::SystemCaches
        )
    }

    pub fn removal(self) -> Removal {
        match self {
            Self::RecycleBin => Removal::EmptyRecycleBin,
            Self::OldProjects => Removal::Trash,
            _ if cfg!(target_os = "windows") => Removal::Delete,
            _ => Removal::Trash,
        }
    }
}

pub fn source(path: &Path) -> &'static str {
    if path.ends_with("node_modules") {
        return "node_modules";
    }
    if path.ends_with("target") {
        return "Rust target";
    }
    let text = path.to_string_lossy();
    let has = |part: &str| text.contains(part);
    if has("DerivedData") {
        "Xcode DerivedData"
    } else if has("UserData/Previews") {
        "SwiftUI previews"
    } else if has("CoreSimulator") {
        "Simulator caches"
    } else if has("DeviceSupport") {
        "Device support files"
    } else if has(".npm") {
        "npm cache"
    } else if has(".gradle") {
        "Gradle cache"
    } else if has("npm-cache") {
        "npm cache"
    } else if has("\\pip\\") {
        "pip cache"
    } else if has("Yarn") {
        "Yarn cache"
    } else if has("NuGet") {
        "NuGet cache"
    } else {
        "Other"
    }
}

#[derive(Clone, Debug)]
enum Shape {
    Children,
    Whole(String),
    Folders(String, Vec<PathBuf>),
    FilesStarting(String, &'static str),
    RecycleBin,
    OldProjects,
}

#[derive(Clone, Debug)]
pub struct Cleanable {
    pub kind: JunkKind,
    pub path: PathBuf,
    shape: Shape,
}

impl Cleanable {
    pub fn children_of(kind: JunkKind, path: PathBuf) -> Self {
        Self {
            kind,
            path,
            shape: Shape::Children,
        }
    }

    pub fn folder(kind: JunkKind, path: PathBuf, name: impl Into<String>) -> Self {
        Self {
            kind,
            path,
            shape: Shape::Whole(name.into()),
        }
    }

    pub fn folders(kind: JunkKind, name: impl Into<String>, paths: Vec<PathBuf>) -> Self {
        Self {
            kind,
            path: paths.first().cloned().unwrap_or_default(),
            shape: Shape::Folders(name.into(), paths),
        }
    }

    pub fn files_starting(
        kind: JunkKind,
        dir: PathBuf,
        prefix: &'static str,
        name: impl Into<String>,
    ) -> Self {
        Self {
            kind,
            path: dir,
            shape: Shape::FilesStarting(name.into(), prefix),
        }
    }

    pub fn recycle_bin(path: PathBuf) -> Self {
        Self {
            kind: JunkKind::RecycleBin,
            path,
            shape: Shape::RecycleBin,
        }
    }

    pub fn old_projects(home: PathBuf) -> Self {
        Self {
            kind: JunkKind::OldProjects,
            path: home,
            shape: Shape::OldProjects,
        }
    }

    pub fn scanned_path(&self) -> Option<&PathBuf> {
        matches!(self.shape, Shape::Children | Shape::Whole(_)).then_some(&self.path)
    }

    fn entries(&self) -> Vec<Candidate> {
        if let Shape::OldProjects = self.shape {
            return projects::find_old(&self.path, SystemTime::now())
                .into_iter()
                .map(|old| Candidate {
                    name: old.project,
                    path: old.path,
                    extra: old.extra,
                    touched: Some(old.touched),
                })
                .collect();
        }
        self.named_paths()
            .into_iter()
            .map(|(name, path, extra)| Candidate {
                name,
                path,
                extra,
                touched: None,
            })
            .collect()
    }

    fn named_paths(&self) -> Vec<(String, PathBuf, Vec<PathBuf>)> {
        match &self.shape {
            Shape::Whole(name) if self.path.is_dir() => {
                vec![(name.clone(), self.path.clone(), Vec::new())]
            }
            Shape::Whole(_) => Vec::new(),
            Shape::Children => children(&self.path)
                .into_iter()
                .map(|p| (name_of(&p), p, Vec::new()))
                .collect(),
            Shape::Folders(name, paths) => {
                let mut found = paths.iter().filter(|p| p.is_dir()).cloned();
                match found.next() {
                    Some(first) => vec![(name.clone(), first, found.collect())],
                    None => Vec::new(),
                }
            }
            Shape::FilesStarting(name, prefix) => {
                let mut found = children(&self.path).into_iter().filter(|p| {
                    p.is_file()
                        && p.file_name()
                            .is_some_and(|n| n.to_string_lossy().starts_with(prefix))
                });
                match found.next() {
                    Some(first) => vec![(name.clone(), first, found.collect())],
                    None => Vec::new(),
                }
            }
            Shape::OldProjects => Vec::new(),
            Shape::RecycleBin => vec![("Recycle Bin".into(), self.path.clone(), Vec::new())],
        }
    }

    fn measure(&self, path: &Path, extra: &[PathBuf]) -> u64 {
        match self.shape {
            Shape::RecycleBin => crate::platform::recycle_bin().map_or(0, |bin| bin.bytes),
            _ => size_of(path) + extra.iter().map(|p| size_of(p)).sum::<u64>(),
        }
    }
}

struct Candidate {
    name: String,
    path: PathBuf,
    extra: Vec<PathBuf>,
    touched: Option<SystemTime>,
}

#[derive(Clone, Debug)]
pub struct JunkEntry {
    pub name: String,
    pub path: PathBuf,
    pub extra: Vec<PathBuf>,
    pub bytes: u64,
    pub touched: Option<SystemTime>,
}

#[derive(Clone, Debug)]
pub struct JunkGroup {
    pub kind: JunkKind,
    pub bytes: u64,
    pub entries: Vec<JunkEntry>,
}

impl JunkGroup {
    pub fn entry_targets(&self, entry: &JunkEntry) -> Vec<Target> {
        let removal = self.kind.removal();
        std::iter::once((entry.path.clone(), entry.bytes))
            .chain(entry.extra.iter().map(|p| (p.clone(), 0)))
            .map(|(path, bytes)| Target {
                path,
                bytes,
                group: self.kind.label(),
                removal,
            })
            .collect()
    }

    pub fn targets(&self) -> impl Iterator<Item = Target> + '_ {
        self.entries.iter().flat_map(|e| self.entry_targets(e))
    }
}

pub fn find(sources: &[Cleanable]) -> Vec<JunkGroup> {
    let mut groups: Vec<JunkGroup> = JunkKind::ALL
        .iter()
        .filter_map(|&kind| {
            let mut entries: Vec<JunkEntry> = sources
                .iter()
                .filter(|s| s.kind == kind)
                .flat_map(|s| s.entries().into_iter().map(move |found| (s, found)))
                .collect::<Vec<_>>()
                .into_par_iter()
                .map(|(source, found)| JunkEntry {
                    bytes: source.measure(&found.path, &found.extra),
                    name: found.name,
                    path: found.path,
                    extra: found.extra,
                    touched: found.touched,
                })
                .filter(|e| e.bytes >= ENTRY_FLOOR)
                .collect();
            entries.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.name.cmp(&b.name)));
            let bytes = entries.iter().map(|e| e.bytes).sum();
            (bytes > 0).then_some(JunkGroup {
                kind,
                bytes,
                entries,
            })
        })
        .collect();
    groups.sort_by_key(|g| std::cmp::Reverse(g.bytes));
    groups
}

fn children(root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            !SKIPPED.contains(&name.as_ref()) && name != ".DS_Store"
        })
        .map(|e| e.path())
        .collect()
}

fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_children_by_kind_largest_first() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let caches = root.join("Caches");
        let logs = root.join("Logs");
        fs::create_dir_all(caches.join("com.big")).unwrap();
        fs::create_dir_all(caches.join("com.small")).unwrap();
        fs::create_dir_all(caches.join(crate::APP_ID)).unwrap();
        fs::create_dir_all(&logs).unwrap();
        fs::write(caches.join("com.big/data"), vec![1u8; 300_000]).unwrap();
        fs::write(caches.join("com.small/data"), vec![1u8; 10_000]).unwrap();
        fs::write(caches.join(crate::APP_ID).join("icon"), vec![1u8; 10_000]).unwrap();
        fs::write(logs.join("app.log"), vec![1u8; 50_000]).unwrap();

        let groups = find(&[
            Cleanable::children_of(JunkKind::AppCaches, caches.clone()),
            Cleanable::children_of(JunkKind::Logs, logs),
            Cleanable::children_of(JunkKind::BuildFiles, root.join("missing")),
        ]);

        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].kind, JunkKind::AppCaches);
        assert_eq!(groups[0].entries[0].name, "com.big");
        assert_eq!(groups[0].entries.len(), 2, "our own cache is skipped");
        assert_eq!(groups[1].kind, JunkKind::Logs);
        assert_eq!(groups[0].targets().count(), 2);
    }

    #[test]
    fn whole_folders_show_as_one_named_entry() {
        let dir = tempfile::tempdir().unwrap();
        let sim = dir.path().join("CoreSimulator/Caches");
        let support = dir.path().join("iOS DeviceSupport");
        fs::create_dir_all(sim.join("dyld/a")).unwrap();
        fs::write(sim.join("dyld/a/cache"), vec![1u8; 40_000]).unwrap();
        fs::create_dir_all(support.join("17.1 (21B80)")).unwrap();
        fs::write(support.join("17.1 (21B80)/symbols"), vec![1u8; 90_000]).unwrap();

        let groups = find(&[
            Cleanable::folder(JunkKind::DevCaches, sim.clone(), "Simulator caches"),
            Cleanable::children_of(JunkKind::DevCaches, support.clone()),
            Cleanable::folder(
                JunkKind::DevCaches,
                dir.path().join("no-npm"),
                "npm downloads",
            ),
        ]);

        assert_eq!(groups.len(), 1);
        let names: Vec<&str> = groups[0].entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["17.1 (21B80)", "Simulator caches"]);
        assert_eq!(groups[0].entries[1].path, sim);
        assert!(JunkKind::DevCaches.is_cache());
        assert_eq!(source(&sim), "Simulator caches");
        assert_eq!(
            source(&support.join("17.1 (21B80)")),
            "Device support files"
        );
    }
}
