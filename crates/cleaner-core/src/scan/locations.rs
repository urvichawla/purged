use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::walker::{Cancelled, Progress, ScanOutput, ScanPlan, ScanRoot, scan};
use crate::junk::{Cleanable, JunkKind};
use crate::model::{CategoryKind, Reclaimable, ScanSummary, StorageCategory, StorageItem};

pub const DEFAULT_LARGE_FILE_THRESHOLD: u64 = 100_000_000;
const LARGE_FILE_LIMIT: usize = 500;
const ITEMS_PER_CATEGORY: usize = 3;

#[derive(Clone, Debug)]
pub struct Locations {
    pub home: PathBuf,
    pub system_roots: Vec<PathBuf>,
    pub applications: Vec<PathBuf>,
    pub documents: PathBuf,
    pub photos: PathBuf,
    pub downloads: PathBuf,
    pub movies: PathBuf,
    pub cleanable: Vec<Cleanable>,
    pub large_file_threshold: u64,
}

impl Locations {
    #[cfg(target_os = "macos")]
    pub fn current() -> Option<Self> {
        let home = PathBuf::from(std::env::var_os("HOME")?);
        Some(Self {
            system_roots: vec!["/Applications".into()],
            applications: vec!["/Applications".into(), home.join("Applications")],
            documents: home.join("Documents"),
            photos: home.join("Pictures"),
            downloads: home.join("Downloads"),
            movies: home.join("Movies"),
            cleanable: vec![
                clean(JunkKind::AppCaches, home.join("Library/Caches")),
                clean(JunkKind::Logs, home.join("Library/Logs")),
                clean(
                    JunkKind::BuildFiles,
                    home.join("Library/Developer/Xcode/DerivedData"),
                ),
                Cleanable::folder(
                    JunkKind::BuildFiles,
                    home.join("Library/Developer/Xcode/UserData/Previews"),
                    "SwiftUI previews",
                ),
                Cleanable::folder(
                    JunkKind::DevCaches,
                    home.join("Library/Developer/CoreSimulator/Caches"),
                    "Simulator caches",
                ),
                clean(
                    JunkKind::DevCaches,
                    home.join("Library/Developer/Xcode/iOS DeviceSupport"),
                ),
                clean(
                    JunkKind::DevCaches,
                    home.join("Library/Developer/Xcode/watchOS DeviceSupport"),
                ),
                clean(
                    JunkKind::DevCaches,
                    home.join("Library/Developer/Xcode/tvOS DeviceSupport"),
                ),
            ]
            .into_iter()
            .chain(package_caches(&home, home.join(".npm/_cacache")))
            .chain([Cleanable::old_projects(home.clone())])
            .collect(),
            large_file_threshold: DEFAULT_LARGE_FILE_THRESHOLD,
            home,
        })
    }

    #[cfg(target_os = "windows")]
    pub fn current() -> Option<Self> {
        let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
        let home = var("USERPROFILE")?;
        let local = var("LOCALAPPDATA").unwrap_or_else(|| home.join("AppData\\Local"));
        let program_files: Vec<PathBuf> = ["ProgramFiles", "ProgramFiles(x86)"]
            .iter()
            .filter_map(|v| var(v))
            .collect();
        let mut applications = program_files.clone();
        applications.push(local.join("Programs"));
        Some(Self {
            system_roots: program_files,
            applications,
            documents: home.join("Documents"),
            photos: home.join("Pictures"),
            downloads: home.join("Downloads"),
            movies: home.join("Videos"),
            cleanable: windows_cleanable(&home, &local),
            large_file_threshold: DEFAULT_LARGE_FILE_THRESHOLD,
            home,
        })
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    pub fn current() -> Option<Self> {
        let home = PathBuf::from(std::env::var_os("HOME")?);
        Some(Self {
            system_roots: Vec::new(),
            applications: vec![home.join(".local/share/applications")],
            documents: home.join("Documents"),
            photos: home.join("Pictures"),
            downloads: home.join("Downloads"),
            movies: home.join("Videos"),
            cleanable: [clean(JunkKind::AppCaches, home.join(".cache"))]
                .into_iter()
                .chain(package_caches(&home, home.join(".npm/_cacache")))
                .chain([Cleanable::old_projects(home.clone())])
                .collect(),
            large_file_threshold: DEFAULT_LARGE_FILE_THRESHOLD,
            home,
        })
    }

    pub fn library(&self) -> PathBuf {
        if cfg!(target_os = "windows") {
            self.home.join("AppData")
        } else {
            self.home.join("Library")
        }
    }

    pub fn personal_folders(&self) -> Vec<PathBuf> {
        let mut folders = vec![
            self.home.join("Desktop"),
            self.documents.clone(),
            self.downloads.clone(),
            self.photos.clone(),
            self.movies.clone(),
            self.home.join("Music"),
        ];
        folders.dedup();
        folders
    }

    pub fn plan(&self) -> ScanPlan {
        let mut roots = vec![ScanRoot {
            path: self.home.clone(),
            collect_large: true,
        }];
        roots.extend(
            self.system_roots
                .iter()
                .filter(|p| !p.starts_with(&self.home))
                .map(|p| ScanRoot {
                    path: p.clone(),
                    collect_large: false,
                }),
        );
        let watched = self
            .applications
            .iter()
            .chain(self.cleanable.iter().filter_map(|c| c.scanned_path()))
            .chain([&self.documents, &self.photos, &self.downloads, &self.movies])
            .cloned()
            .collect();
        ScanPlan {
            roots,
            watched,
            record_depth: 2,
            large_file_threshold: self.large_file_threshold,
            large_file_limit: LARGE_FILE_LIMIT,
        }
    }

    pub fn scan(&self, progress: &Progress) -> Result<ScanSummary, Cancelled> {
        let mut summary = scan(&self.plan(), progress).map(|output| self.summarize(&output))?;
        crate::icons::attach(&mut summary);
        Ok(summary)
    }

    pub fn summarize(&self, output: &ScanOutput) -> ScanSummary {
        let folders = [
            (CategoryKind::Documents, &self.documents),
            (CategoryKind::Photos, &self.photos),
            (CategoryKind::Downloads, &self.downloads),
            (CategoryKind::Movies, &self.movies),
        ];

        let apps_total: u64 = self.applications.iter().map(|p| output.size_of(p)).sum();
        let mut app_children: Vec<(&Path, u64)> = self
            .applications
            .iter()
            .flat_map(|p| output.children_of(p))
            .collect();
        app_children.sort_by_key(|c| std::cmp::Reverse(c.1));

        let mut categories = vec![StorageCategory {
            kind: CategoryKind::Applications,
            bytes: apps_total,
            path: self.applications.first().cloned(),
            items: items(&app_children, apps_total, display_app_name),
        }];
        categories.extend(folders.iter().map(|(kind, path)| {
            let bytes = output.size_of(path);
            StorageCategory {
                kind: *kind,
                bytes,
                path: Some((*path).clone()),
                items: items(&output.children_of(path), bytes, display_name),
            }
        }));

        let claimed: Vec<&PathBuf> = folders
            .iter()
            .map(|(_, p)| *p)
            .chain(self.applications.iter())
            .filter(|p| p.starts_with(&self.home))
            .collect();
        let claimed_bytes: u64 = claimed.iter().map(|p| output.size_of(p)).sum();
        let other_bytes = output.size_of(&self.home).saturating_sub(claimed_bytes);
        let other_children: Vec<(&Path, u64)> = output
            .children_of(&self.home)
            .into_iter()
            .filter(|(p, _)| !claimed.iter().any(|c| c.as_path() == *p))
            .collect();
        categories.push(StorageCategory {
            kind: CategoryKind::Other,
            bytes: other_bytes,
            path: Some(self.home.clone()),
            items: items(&other_children, other_bytes, display_name),
        });
        categories.retain(|c| c.bytes > 0);

        let sum = |caches: bool| {
            self.cleanable
                .iter()
                .filter(|c| c.kind.is_cache() == caches)
                .filter_map(|c| c.scanned_path())
                .map(|p| output.size_of(p))
                .sum()
        };
        ScanSummary {
            completed_at: SystemTime::now(),
            categories,
            reclaimable: Reclaimable {
                junk: sum(false),
                caches: sum(true),
                duplicates: None,
                large_files: output.large_files.iter().map(|f| f.bytes).sum(),
            },
            large_files: output.large_files.clone(),
            files: output.files,
            skipped: output.skipped,
            elapsed: output.elapsed,
        }
    }
}

#[cfg(target_os = "windows")]
fn windows_cleanable(home: &Path, local: &Path) -> Vec<Cleanable> {
    let roaming =
        std::env::var_os("APPDATA").map_or_else(|| home.join("AppData\\Roaming"), PathBuf::from);
    let system_drive = crate::disk::Os::Windows.system_mount();
    let mut sources = windows_sources(home, local, &roaming, &system_drive);
    sources.push(Cleanable::old_projects(home.to_path_buf()));
    sources
}

#[cfg(any(target_os = "windows", test))]
pub fn windows_sources(
    home: &Path,
    local: &Path,
    roaming: &Path,
    system_drive: &Path,
) -> Vec<Cleanable> {
    let electron = |root: PathBuf, name: &str| {
        Cleanable::folders(
            JunkKind::AppCaches,
            name,
            [
                "Cache",
                "Code Cache",
                "GPUCache",
                "Service Worker\\CacheStorage",
            ]
            .iter()
            .map(|d| root.join(d))
            .collect(),
        )
    };
    let mut sources = vec![
        clean(JunkKind::TempFiles, local.join("Temp")),
        clean(
            JunkKind::AppCaches,
            local.join("Microsoft\\Windows\\INetCache"),
        ),
        electron(roaming.join("discord"), "Discord"),
        electron(roaming.join("Slack"), "Slack"),
        electron(roaming.join("Microsoft\\Teams"), "Microsoft Teams"),
        Cleanable::folders(
            JunkKind::AppCaches,
            "Visual Studio Code",
            [
                "Cache",
                "CachedData",
                "Code Cache",
                "GPUCache",
                "CachedExtensionVSIXs",
            ]
            .iter()
            .map(|d| roaming.join("Code").join(d))
            .collect(),
        ),
        Cleanable::folders(
            JunkKind::AppCaches,
            "Spotify",
            vec![local.join("Spotify\\Data"), local.join("Spotify\\Storage")],
        ),
        Cleanable::folder(
            JunkKind::AppCaches,
            local.join("Steam\\htmlcache"),
            "Steam web pages",
        ),
        Cleanable::files_starting(
            JunkKind::SystemCaches,
            local.join("Microsoft\\Windows\\Explorer"),
            "thumbcache_",
            "Thumbnail cache",
        ),
        Cleanable::folder(
            JunkKind::SystemCaches,
            local.join("D3DSCache"),
            "DirectX shader cache",
        ),
        Cleanable::folders(
            JunkKind::SystemCaches,
            "NVIDIA shader cache",
            vec![local.join("NVIDIA\\DXCache"), local.join("NVIDIA\\GLCache")],
        ),
        Cleanable::folders(
            JunkKind::SystemCaches,
            "AMD shader cache",
            vec![local.join("AMD\\DxCache"), local.join("AMD\\GLCache")],
        ),
        Cleanable::folder(
            JunkKind::SystemCaches,
            local.join("Intel\\ShaderCache"),
            "Intel shader cache",
        ),
        Cleanable::children_of(JunkKind::CrashReports, local.join("CrashDumps")),
        Cleanable::folders(
            JunkKind::CrashReports,
            "Error reports",
            vec![
                local.join("Microsoft\\Windows\\WER\\ReportArchive"),
                local.join("Microsoft\\Windows\\WER\\ReportQueue"),
            ],
        ),
        Cleanable::folder(
            JunkKind::DevCaches,
            local.join("npm-cache\\_cacache"),
            "npm downloads",
        ),
        Cleanable::folder(
            JunkKind::DevCaches,
            local.join("pip\\Cache"),
            "pip downloads",
        ),
        Cleanable::folder(
            JunkKind::DevCaches,
            local.join("Yarn\\Cache"),
            "Yarn downloads",
        ),
        Cleanable::folder(
            JunkKind::DevCaches,
            local.join("NuGet\\v3-cache"),
            "NuGet downloads",
        ),
        Cleanable::folder(
            JunkKind::DevCaches,
            home.join(".gradle\\caches"),
            "Gradle downloads",
        ),
        Cleanable::recycle_bin(system_drive.join("$Recycle.Bin")),
    ];
    for (name, root) in [
        ("Chrome", local.join("Google\\Chrome\\User Data")),
        ("Microsoft Edge", local.join("Microsoft\\Edge\\User Data")),
        (
            "Brave",
            local.join("BraveSoftware\\Brave-Browser\\User Data"),
        ),
    ] {
        sources.extend(chromium_profiles(&root, name));
    }
    sources.extend(firefox_profiles(&local.join("Mozilla\\Firefox\\Profiles")));
    sources
}

#[cfg(any(target_os = "windows", test))]
fn chromium_profiles(root: &Path, browser: &str) -> Vec<Cleanable> {
    let mut profiles: Vec<PathBuf> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name().is_some_and(|n| {
                let n = n.to_string_lossy();
                n == "Default" || n.starts_with("Profile ")
            }) && p.is_dir()
        })
        .collect();
    profiles.sort();
    let many = profiles.len() > 1;
    let mut sources: Vec<Cleanable> = profiles
        .into_iter()
        .map(|profile| {
            let name = match profile
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
            {
                Some(n) if many => format!("{browser} · {n}"),
                _ => browser.to_string(),
            };
            Cleanable::folders(
                JunkKind::BrowserCaches,
                name,
                [
                    "Cache",
                    "Code Cache",
                    "GPUCache",
                    "Service Worker\\CacheStorage",
                ]
                .iter()
                .map(|d| profile.join(d))
                .collect(),
            )
        })
        .collect();
    sources.push(Cleanable::folders(
        JunkKind::BrowserCaches,
        format!("{browser} · graphics cache"),
        ["ShaderCache", "GrShaderCache", "GraphiteDawnCache"]
            .iter()
            .map(|d| root.join(d))
            .collect(),
    ));
    sources
}

#[cfg(any(target_os = "windows", test))]
fn firefox_profiles(root: &Path) -> Vec<Cleanable> {
    let mut profiles: Vec<PathBuf> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    profiles.sort();
    let many = profiles.len() > 1;
    profiles
        .into_iter()
        .map(|profile| {
            let name = match profile
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
            {
                Some(n) if many => format!(
                    "Firefox · {}",
                    n.split_once('.').map_or(n.as_str(), |(_, rest)| rest)
                ),
                _ => "Firefox".to_string(),
            };
            Cleanable::folders(
                JunkKind::BrowserCaches,
                name,
                ["cache2", "startupCache", "thumbnails"]
                    .iter()
                    .map(|d| profile.join(d))
                    .collect(),
            )
        })
        .collect()
}

fn clean(kind: JunkKind, path: PathBuf) -> Cleanable {
    Cleanable::children_of(kind, path)
}

#[cfg(not(target_os = "windows"))]
fn package_caches(home: &Path, npm: PathBuf) -> [Cleanable; 2] {
    [
        Cleanable::folder(JunkKind::DevCaches, npm, "npm downloads"),
        Cleanable::folder(
            JunkKind::DevCaches,
            home.join(".gradle/caches"),
            "Gradle downloads",
        ),
    ]
}

fn display_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

fn display_app_name(path: &Path) -> String {
    let name = display_name(path);
    name.strip_suffix(".app").map(str::to_owned).unwrap_or(name)
}

fn items(children: &[(&Path, u64)], total: u64, name: fn(&Path) -> String) -> Vec<StorageItem> {
    let mut items: Vec<StorageItem> = children
        .iter()
        .filter(|(_, bytes)| *bytes > 0)
        .take(ITEMS_PER_CATEGORY)
        .map(|(path, bytes)| StorageItem {
            name: name(path),
            bytes: *bytes,
            path: Some(path.to_path_buf()),
            icon: None,
        })
        .collect();
    let shown: u64 = items.iter().map(|i| i.bytes).sum();
    let rest = total.saturating_sub(shown);
    if rest > 0 && children.len() > items.len() {
        items.push(StorageItem {
            name: "Others".into(),
            bytes: rest,
            path: None,
            icon: None,
        });
    }
    items
}

#[cfg(test)]
mod tests {
    use crate::junk::{JunkKind, find};

    #[test]
    fn windows_sources_find_browser_app_and_shader_caches() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_path_buf();
        let local = home.join("Local");
        let roaming = home.join("Roaming");
        let put = |path: PathBuf, bytes: usize| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, vec![1u8; bytes]).unwrap();
        };
        put(local.join("Temp").join("setup.tmp"), 5000);
        put(roaming.join("discord").join("Cache").join("data"), 7000);
        put(roaming.join("discord").join("GPUCache").join("data"), 3000);
        let chrome = local.join("Google\\Chrome\\User Data");
        put(chrome.join("Default").join("Cache").join("a"), 9000);
        put(chrome.join("Profile 1").join("Code Cache").join("b"), 4000);
        put(chrome.join("Default").join("Bookmarks"), 4000);
        let explorer = local.join("Microsoft\\Windows\\Explorer");
        put(explorer.join("thumbcache_32.db"), 6000);
        put(explorer.join("thumbcache_96.db"), 6000);
        put(explorer.join("iconcache_32.db"), 6000);
        put(
            local
                .join("Mozilla\\Firefox\\Profiles")
                .join("ab12.default-release")
                .join("cache2")
                .join("entry"),
            8000,
        );

        let groups = find(&windows_sources(&home, &local, &roaming, &home.join("C")));
        let names = |kind: JunkKind| -> Vec<String> {
            groups
                .iter()
                .find(|g| g.kind == kind)
                .map(|g| g.entries.iter().map(|e| e.name.clone()).collect())
                .unwrap_or_default()
        };
        let mut browsers = names(JunkKind::BrowserCaches);
        browsers.sort();
        assert_eq!(
            browsers,
            ["Chrome · Default", "Chrome · Profile 1", "Firefox"]
        );
        assert_eq!(names(JunkKind::AppCaches), ["Discord"]);
        assert_eq!(names(JunkKind::TempFiles), ["setup.tmp"]);
        assert_eq!(names(JunkKind::SystemCaches), ["Thumbnail cache"]);
        assert!(names(JunkKind::RecycleBin).is_empty());

        let thumbs = &groups
            .iter()
            .find(|g| g.kind == JunkKind::SystemCaches)
            .unwrap()
            .entries[0];
        let mut picked: Vec<PathBuf> = std::iter::once(thumbs.path.clone())
            .chain(thumbs.extra.clone())
            .collect();
        picked.sort();
        assert_eq!(
            picked,
            [
                explorer.join("thumbcache_32.db"),
                explorer.join("thumbcache_96.db")
            ]
        );
        let discord = &groups
            .iter()
            .find(|g| g.kind == JunkKind::AppCaches)
            .unwrap()
            .entries[0];
        assert_eq!(discord.extra.len(), 1);
        assert!(discord.bytes >= 10_000);
    }

    use super::*;
    use std::collections::HashMap;
    use std::time::Duration;

    fn locations(home: &Path) -> Locations {
        Locations {
            home: home.into(),
            system_roots: vec!["/sys/Apps".into()],
            applications: vec!["/sys/Apps".into(), home.join("Applications")],
            documents: home.join("Documents"),
            photos: home.join("Pictures"),
            downloads: home.join("Downloads"),
            movies: home.join("Movies"),
            cleanable: vec![
                clean(JunkKind::AppCaches, home.join("Library/Caches")),
                clean(JunkKind::Logs, home.join("Library/Logs")),
            ],
            large_file_threshold: DEFAULT_LARGE_FILE_THRESHOLD,
        }
    }

    fn output(entries: &[(&str, u64)]) -> ScanOutput {
        ScanOutput {
            sizes: entries
                .iter()
                .map(|(p, s)| (PathBuf::from(p), *s))
                .collect::<HashMap<_, _>>(),
            large_files: Vec::new(),
            files: 0,
            skipped: 0,
            elapsed: Duration::ZERO,
        }
    }

    #[test]
    fn other_is_home_minus_claimed_folders() {
        let locs = locations(Path::new("/h"));
        let out = output(&[
            ("/h", 1_000),
            ("/h/Documents", 300),
            ("/h/Downloads", 200),
            ("/h/Applications", 50),
            ("/h/Library", 400),
            ("/h/Library/Caches", 120),
            ("/h/Library/Logs", 50),
            ("/sys/Apps", 900),
            ("/sys/Apps/Big.app", 600),
            ("/sys/Apps/Small.app", 300),
        ]);
        let summary = locs.summarize(&out);
        let bytes = |k| summary.category(k).map(|c| c.bytes);

        assert_eq!(bytes(CategoryKind::Applications), Some(950));
        assert_eq!(bytes(CategoryKind::Other), Some(450));
        assert_eq!(
            bytes(CategoryKind::Photos),
            None,
            "empty folders are hidden"
        );
        assert_eq!(summary.reclaimable.caches, 120);
        assert_eq!(summary.reclaimable.junk, 50);

        let apps = summary.category(CategoryKind::Applications).unwrap();
        assert_eq!(apps.items[0].name, "Big");
        let other = summary.category(CategoryKind::Other).unwrap();
        assert!(
            other
                .items
                .iter()
                .all(|i| i.name != "Documents" && i.name != "Applications")
        );
    }

    #[test]
    fn items_keep_top_entries_and_fold_the_rest() {
        let children = [
            (Path::new("/d/a"), 50),
            (Path::new("/d/b"), 30),
            (Path::new("/d/c"), 10),
            (Path::new("/d/e"), 5),
        ];
        let list = items(&children, 100, display_name);
        assert_eq!(list.len(), 4);
        assert_eq!(list[3].name, "Others");
        assert_eq!(list[3].bytes, 10);
    }
}
