use std::time::{Duration, SystemTime};

use crate::apps::{InstalledApp, Leftover};
use crate::duplicates::{Copy, DuplicateGroup};
use crate::junk::{JunkEntry, JunkGroup, JunkKind};
use crate::last_used::LastUsed;
use crate::scan::LargeFile;
use crate::startup::StartupItem;
use crate::{
    CategoryKind, CleanupSummary, DiskUsage, Reclaimable, ScanSummary, Snapshot, StorageCategory,
    StorageItem,
};

const GB: u64 = 1_000_000_000;
const MB: u64 = 1_000_000;

fn item(name: &str, bytes: u64) -> StorageItem {
    StorageItem {
        name: name.into(),
        bytes,
        path: None,
        icon: None,
    }
}

fn app(name: &str, bytes: u64) -> StorageItem {
    StorageItem {
        path: Some(format!("/Applications/{name}.app").into()),
        ..item(name, bytes)
    }
}

pub fn home() -> std::path::PathBuf {
    if cfg!(target_os = "windows") {
        r"C:\Users\demo".into()
    } else {
        "/Users/demo".into()
    }
}

fn category(kind: CategoryKind, items: Vec<StorageItem>) -> StorageCategory {
    let bytes = items.iter().map(|i| i.bytes).sum();
    let path = match kind {
        CategoryKind::Applications => None,
        CategoryKind::Other => Some(home()),
        _ => Some(home().join(kind.label())),
    };
    let items = items
        .into_iter()
        .map(|mut i| {
            if i.path.is_none() && i.name != "Others" {
                i.path = path.as_ref().map(|p| p.join(&i.name));
            }
            i
        })
        .collect();
    StorageCategory {
        kind,
        bytes,
        path,
        items,
    }
}

pub fn folder(path: &std::path::Path) -> crate::browse::Folder {
    use crate::browse::FolderEntry;
    use crate::duplicates::FileType;
    let seed = path
        .to_string_lossy()
        .bytes()
        .fold(7u64, |h, b| h.wrapping_mul(31).wrapping_add(u64::from(b)));
    let depth = path.components().count() as u64;
    let scale = (40 * GB) >> depth.min(12);
    let names: [(&str, bool); 10] = [
        ("Client Work", true),
        ("Archive 2024", true),
        ("Exports", true),
        ("final-cut.mov", false),
        ("Old Projects", true),
        ("backup.zip", false),
        ("Assets", true),
        ("presentation.key", false),
        (".DS_Store", false),
        ("notes.md", false),
    ];
    let mut entries: Vec<FolderEntry> = names
        .iter()
        .enumerate()
        .map(|(i, (name, is_dir))| {
            let share = 1 + (seed >> (i * 3)) % 9;
            let bytes = if name.starts_with('.') {
                12 * 1024
            } else {
                scale * share / (i as u64 + 2) / 4
            };
            let path = path.join(name);
            FolderEntry {
                name: (*name).into(),
                bytes,
                is_dir: *is_dir,
                hidden: name.starts_with('.'),
                protected: false,
                kind: if *is_dir {
                    FileType::Other
                } else {
                    FileType::of(&path)
                },
                modified: Some(
                    SystemTime::now() - Duration::from_secs(86_400 * (i as u64 * 9 + 2)),
                ),
                path,
            }
        })
        .collect();
    entries.sort_by_key(|e| std::cmp::Reverse(e.bytes));
    crate::browse::Folder {
        path: path.to_path_buf(),
        bytes: entries.iter().map(|e| e.bytes).sum(),
        entries,
    }
}

pub fn drives(disk: DiskUsage) -> Vec<crate::Drive> {
    let windows = cfg!(target_os = "windows");
    vec![
        crate::Drive {
            name: if windows {
                "Local Disk (C:)"
            } else {
                "Macintosh HD"
            }
            .into(),
            mount: if windows { "C:\\" } else { "/" }.into(),
            usage: disk,
            removable: false,
            system: true,
        },
        crate::Drive {
            name: if windows { "Backup (E:)" } else { "Backup" }.into(),
            mount: if windows { "E:\\" } else { "/Volumes/Backup" }.into(),
            usage: DiskUsage {
                total: 1_000_000_000_000,
                available: 412_000_000_000,
            },
            removable: true,
            system: false,
        },
    ]
}

pub fn snapshot(disk: Option<DiskUsage>) -> Snapshot {
    use CategoryKind::*;
    let mut snapshot = Snapshot {
        disk: disk.unwrap_or(DiskUsage {
            total: 512 * GB,
            available: 12_600 * MB,
        }),
        scan: Some(ScanSummary {
            completed_at: SystemTime::now()
                .checked_sub(Duration::from_secs(2 * 3_600))
                .unwrap_or(SystemTime::UNIX_EPOCH),
            reclaimable: Reclaimable {
                junk: 3_200 * MB,
                caches: 1_100 * MB,
                duplicates: Some(2_400 * MB),
                large_files: 5_900 * MB,
            },
            large_files: large_files(),
            files: 412_538,
            skipped: 0,
            elapsed: Duration::from_secs(38),
            categories: vec![
                category(
                    Applications,
                    vec![
                        app("Google Chrome", 8_900 * MB),
                        app("Visual Studio Code", 6_700 * MB),
                        app("Spotify", 5_100 * MB),
                        item("Others", 13_500 * MB),
                    ],
                ),
                category(
                    Documents,
                    vec![
                        item("Projects", 9_400 * MB),
                        item("Design Files", 6_800 * MB),
                        item("PDFs", 3_100 * MB),
                        item("Others", 2_500 * MB),
                    ],
                ),
                category(
                    Photos,
                    vec![
                        item("Photos Library", 16_200 * MB),
                        item("Screenshots", 2_200 * MB),
                    ],
                ),
                category(
                    Downloads,
                    vec![
                        item("Installers", 6_300 * MB),
                        item("Archives", 3_900 * MB),
                        item("Others", 1_900 * MB),
                    ],
                ),
                category(
                    Movies,
                    vec![
                        item("Screen Recordings", 5_400 * MB),
                        item("Exports", 3_300 * MB),
                    ],
                ),
                category(
                    Other,
                    vec![
                        item("Mail", 4_100 * MB),
                        item("Messages", 3_700 * MB),
                        item("Misc", 2_500 * MB),
                    ],
                ),
            ],
        }),
        last_cleanup: Some(CleanupSummary {
            freed: 8_700 * MB,
            deleted: 0,
            took: Duration::from_secs(105),
            files: 12_480,
            groups: vec![
                ("App caches", 3_100 * MB),
                ("Temp files", 2_600 * MB),
                ("Large files", 1_800 * MB),
                ("Log files", 1_200 * MB),
            ],
        }),
    };
    if let Some(scan) = snapshot.scan.as_mut() {
        if let Some(apps) = scan.categories.iter_mut().find(|c| c.kind == Applications) {
            apps.path = Some("/Applications".into());
        }
        crate::icons::attach(scan);
    }
    snapshot
}

pub fn trashed() -> Vec<crate::bin::Moved> {
    ["App caches", "Temp files", "Large files", "Log files"]
        .iter()
        .map(|name| crate::bin::Moved {
            from: std::path::Path::new("/demo").join(name),
            held: None,
            bytes: 2_175 * MB,
            files: 3_120,
        })
        .collect()
}

fn last_opened(name: &str) -> Option<LastUsed> {
    let days = match name {
        "Zoom" | "Steam" => 410,
        "Docker" => 260,
        "Notion" | "7-Zip 24.08 (x64)" => 215,
        _ => name.len() as u64,
    };
    Some(LastUsed {
        at: SystemTime::now().checked_sub(Duration::from_secs(days * 86_400))?,
        seen_opening: name != "Docker",
    })
}

fn old_projects() -> JunkGroup {
    let entries: Vec<JunkEntry> = [
        ("shop-website", "node_modules", 1_240 * MB, 210),
        ("photo-sorter", "target", 3_800 * MB, 320),
        ("weather-app", "node_modules", 690 * MB, 140),
        ("hackathon-2025", "node_modules", 410 * MB, 430),
        ("photo-sorter", "node_modules", 180 * MB, 320),
    ]
    .into_iter()
    .map(|(project, folder, bytes, days)| JunkEntry {
        name: project.into(),
        path: home().join("code").join(project).join(folder),
        extra: Vec::new(),
        bytes,
        touched: SystemTime::now().checked_sub(Duration::from_secs(days * 86_400)),
    })
    .collect();
    JunkGroup {
        kind: JunkKind::OldProjects,
        bytes: entries.iter().map(|e| e.bytes).sum(),
        entries,
    }
}

fn junk_group(kind: JunkKind, entries: &[(&str, &str, u64)]) -> JunkGroup {
    let entries: Vec<JunkEntry> = entries
        .iter()
        .map(|(root, name, bytes)| {
            let path: std::path::PathBuf = format!("/demo/{root}/{name}").into();
            let label = match crate::junk::source(&path) {
                "Other" | "Xcode DerivedData" => (*name).to_string(),
                "Device support files" => format!("iOS {name}"),
                source => source.to_string(),
            };
            JunkEntry {
                name: label,
                path,
                extra: Vec::new(),
                bytes: *bytes,
                touched: None,
            }
        })
        .collect();
    JunkGroup {
        kind,
        bytes: entries.iter().map(|e| e.bytes).sum(),
        entries,
    }
}

fn large_files() -> Vec<LargeFile> {
    let home = home();
    [
        ("Movies/Trip to Ladakh.mov", 2_400 * MB, 210),
        ("Downloads/Xcode_16.xip", 1_900 * MB, 95),
        ("Downloads/ubuntu-24.04.iso", 900 * MB, 400),
        ("Documents/Design/Brand assets.zip", 450 * MB, 30),
        ("Pictures/Exports/Panorama Hampi.tiff", 320 * MB, 640),
        ("Documents/Reports/Annual Report scans.pdf", 280 * MB, 820),
        ("Movies/Screen Recording 2026-11-02.mov", 250 * MB, 12),
    ]
    .into_iter()
    .map(|(path, bytes, age)| fake_file(home.join(path), bytes, age))
    .collect()
}

fn fake_file(path: std::path::PathBuf, bytes: u64, age: u64) -> LargeFile {
    LargeFile {
        path,
        bytes,
        modified: SystemTime::now().checked_sub(Duration::from_secs(age * 86_400)),
    }
}

pub fn large_files_on(mount: &std::path::Path) -> Vec<LargeFile> {
    [
        ("Backups/MacBook 2023.sparsebundle.zip", 48_000 * MB, 700),
        ("Video Projects/Wedding raw footage.mov", 21_500 * MB, 410),
        ("Video Projects/Wedding final 4K.mp4", 6_200 * MB, 395),
        ("Installers/Windows 11.iso", 5_400 * MB, 300),
        ("Photos 2019/Library export.zip", 3_100 * MB, 1_900),
    ]
    .into_iter()
    .map(|(path, bytes, age)| fake_file(mount.join(path), bytes, age))
    .collect()
}

pub fn installed_apps() -> Vec<InstalledApp> {
    [
        (
            "Figma",
            "com.figma.Desktop",
            520 * MB,
            vec![
                ("Application Support/Figma", 410 * MB),
                ("Caches/com.figma.Desktop", 96 * MB),
            ],
        ),
        (
            "Google Chrome",
            "com.google.Chrome",
            1_300 * MB,
            vec![
                ("Application Support/Google/Chrome", 1_800 * MB),
                ("Caches/com.google.Chrome", 640 * MB),
            ],
        ),
        (
            "Slack",
            "com.tinyspeck.slackmacgap",
            480 * MB,
            vec![("Containers/com.tinyspeck.slackmacgap", 900 * MB)],
        ),
        (
            "Spotify",
            "com.spotify.client",
            330 * MB,
            vec![
                ("Caches/com.spotify.client", 310 * MB),
                ("Preferences/com.spotify.client.plist", MB / 100),
            ],
        ),
        (
            "Zoom",
            "us.zoom.xos",
            260 * MB,
            vec![("Application Support/zoom.us", 45 * MB)],
        ),
        (
            "Visual Studio Code",
            "com.microsoft.VSCode",
            610 * MB,
            vec![
                ("Application Support/Code", 380 * MB),
                ("Caches/com.microsoft.VSCode", 120 * MB),
            ],
        ),
        (
            "Docker",
            "com.docker.docker",
            1_900 * MB,
            vec![("Containers/com.docker.docker", 640 * MB)],
        ),
        (
            "Notion",
            "notion.id",
            410 * MB,
            vec![("Application Support/Notion", 230 * MB)],
        ),
        (
            "Discord",
            "com.hnc.Discord",
            390 * MB,
            vec![
                ("Application Support/discord", 180 * MB),
                ("Caches/com.hnc.Discord", 60 * MB),
            ],
        ),
        (
            "WhatsApp",
            "net.whatsapp.WhatsApp",
            290 * MB,
            vec![("Containers/net.whatsapp.WhatsApp", 150 * MB)],
        ),
    ]
    .into_iter()
    .map(|(name, id, bytes, left)| {
        let path = std::path::PathBuf::from(format!("/Applications/{name}.app"));
        InstalledApp {
            icon: crate::icons::icon_for(&path),
            last_used: last_opened(name),
            name: name.into(),
            bundle_id: Some(id.into()),
            path,
            bytes,
            leftovers: left
                .into_iter()
                .map(|(p, b)| Leftover {
                    path: format!("/demo/Library/{p}").into(),
                    bytes: b,
                })
                .collect(),
            uninstaller: None,
            installed: SystemTime::now()
                .checked_sub(Duration::from_secs((440 + name.len() as u64 * 23) * 86_400)),
            kind: crate::apps::AppKind::Bundle,
            note: None,
        }
    })
    .collect()
}

pub fn installed_apps_windows() -> Vec<InstalledApp> {
    use crate::apps::AppKind;
    let data = home().join("AppData");
    let key = |id: &str| format!(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\{id}");
    let mut apps: Vec<InstalledApp> = [
        (
            "Google Chrome",
            "Google LLC",
            r"C:\Program Files\Google\Chrome\Application",
            1_100 * MB,
            vec![("Local/Google/Chrome", 2_100 * MB)],
            None,
        ),
        (
            "Discord",
            "Discord Inc.",
            r"C:\Users\demo\AppData\Local\Discord",
            410 * MB,
            vec![("Roaming/discord", 620 * MB)],
            None,
        ),
        (
            "Spotify",
            "Spotify AB",
            r"C:\Users\demo\AppData\Roaming\Spotify",
            380 * MB,
            vec![("Local/Spotify", 940 * MB)],
            None,
        ),
        (
            "Steam",
            "Valve Corporation",
            r"C:\Program Files (x86)\Steam",
            1_600 * MB,
            vec![("Local/Steam", 210 * MB)],
            None,
        ),
        (
            "7-Zip 24.08 (x64)",
            "Igor Pavlov",
            r"C:\Program Files\7-Zip",
            6 * MB,
            vec![],
            None,
        ),
        (
            "Microsoft Visual C++ 2015-2022 Redistributable (x64)",
            "Microsoft Corporation",
            r"C:\ProgramData\Package Cache",
            25 * MB,
            vec![],
            Some("Other apps may need this. Only remove it if you know they don't."),
        ),
    ]
    .into_iter()
    .map(|(name, publisher, path, bytes, left, note)| InstalledApp {
        icon: None,
        last_used: last_opened(name),
        name: name.into(),
        bundle_id: Some(publisher.into()),
        path: path.into(),
        bytes,
        leftovers: left
            .into_iter()
            .map(|(p, b)| Leftover {
                path: data.join(p),
                bytes: b,
            })
            .collect(),
        uninstaller: Some(format!("\"{path}\\uninstall.exe\"")),
        installed: SystemTime::now()
            .checked_sub(Duration::from_secs((430 + name.len() as u64 * 17) * 86_400)),
        kind: AppKind::Program { key: key(name) },
        note,
    })
    .collect();
    apps.push(InstalledApp {
        icon: None,
        last_used: last_opened("WhatsApp"),
        name: "WhatsApp".into(),
        bundle_id: Some("WhatsApp Inc.".into()),
        path:
            r"C:\Program Files\WindowsApps\5319275A.WhatsAppDesktop_2.2450.6.0_x64__cv1g1gvanyjgm"
                .into(),
        bytes: 310 * MB,
        leftovers: vec![Leftover {
            path: data.join("Local/Packages/5319275A.WhatsAppDesktop_cv1g1gvanyjgm"),
            bytes: 1_200 * MB,
        }],
        uninstaller: None,
        installed: SystemTime::now().checked_sub(Duration::from_secs(120 * 86_400)),
        kind: AppKind::Store {
            package: "5319275A.WhatsAppDesktop_2.2450.6.0_x64__cv1g1gvanyjgm".into(),
            family: "5319275A.WhatsAppDesktop_cv1g1gvanyjgm".into(),
        },
        note: None,
    });
    apps
}

pub fn startup_items() -> Vec<StartupItem> {
    use crate::startup::StartupKind::*;
    [
        (
            "Dropbox",
            "com.dropbox.DropboxMacUpdate.agent",
            Some("/Applications/Dropbox.app/Contents/MacOS/DropboxMacUpdate"),
            true,
            Scheduled,
        ),
        (
            "Spotify",
            "com.spotify.webhelper",
            Some("/Applications/Spotify.app/Contents/MacOS/SpotifyWebHelper"),
            true,
            LoginItem,
        ),
        (
            "Logi Options+",
            "com.logi.optionsplus.agent",
            Some("/Applications/logioptionsplus.app/Contents/MacOS/logioptionsplus_agent"),
            true,
            AlwaysOn,
        ),
        (
            "Zoom",
            "us.zoom.updater.login.check",
            Some("/Applications/zoom.us.app/Contents/Frameworks/ZoomUpdater"),
            true,
            OnDemand,
        ),
        (
            "Google Updater",
            "com.google.GoogleUpdater.wake",
            None,
            false,
            Scheduled,
        ),
        ("Docker", "com.docker.vmnetd", None, false, AlwaysOn),
    ]
    .into_iter()
    .map(|(name, label, program, removable, kind)| StartupItem {
        name: name.into(),
        detail: label.into(),
        path: format!("/demo/Library/LaunchAgents/{label}.plist").into(),
        removable,
        at_login: matches!(kind, LoginItem | AlwaysOn),
        turned_off: false,
        kind,
        program: program.map(Into::into),
        source: crate::startup::StartupSource::LaunchAgent,
    })
    .collect()
}

pub fn startup_items_windows() -> Vec<StartupItem> {
    let env = |name: &str| match name {
        "ProgramFiles" => Some(r"C:\Program Files".to_string()),
        "LOCALAPPDATA" => Some(r"C:\Users\demo\AppData\Local".to_string()),
        _ => None,
    };
    let run = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    let machine = r"HKLM\Software\Microsoft\Windows\CurrentVersion\Run";
    let approved = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    let mut items = vec![
        crate::startup::run_item(
            run,
            approved,
            "Discord",
            r"%LOCALAPPDATA%\Discord\Update.exe --processStart Discord.exe",
            false,
            &env,
        ),
        crate::startup::run_item(
            run,
            approved,
            "Spotify",
            r#""C:\Users\demo\AppData\Roaming\Spotify\Spotify.exe" --autostart --minimized"#,
            false,
            &env,
        ),
        crate::startup::run_item(
            run,
            approved,
            "Steam",
            r#""C:\Program Files (x86)\Steam\steam.exe" -silent"#,
            true,
            &env,
        ),
        crate::startup::run_item(
            machine,
            approved,
            "Logitech Download Assistant",
            r"C:\Windows\system32\rundll32.exe C:\Windows\System32\LogiLDA.dll,LogiFetch",
            false,
            &env,
        ),
        crate::startup::run_item(
            machine,
            approved,
            "SecurityHealth",
            r"%windir%\system32\SecurityHealthSystray.exe",
            false,
            &env,
        ),
    ];
    items.extend(crate::startup::parse_tasks(
        "\\\tGoogleUpdaterTaskUser\tReady\tGoogle LLC\tC:\\Users\\demo\\AppData\\Local\\Google\\GoogleUpdater\\updater.exe\tMSFT_TaskLogonTrigger,MSFT_TaskDailyTrigger\n\
\\\tAdobe Acrobat Update Task\tReady\tAdobe Systems\tC:\\Program Files (x86)\\Common Files\\Adobe\\ARM\\1.0\\AdobeARM.exe\tMSFT_TaskDailyTrigger\n\
\\\tOneDrive Reporting Task\tDisabled\tMicrosoft\t%LOCALAPPDATA%\\Microsoft\\OneDrive\\OneDriveStandaloneUpdater.exe\tMSFT_TaskTimeTrigger\n",
        &env,
    ));
    items.sort_by_key(|i| i.name.to_lowercase());
    items
}

pub fn duplicates() -> Vec<DuplicateGroup> {
    let now = SystemTime::now();
    let copy = |path: &str, days: u64| Copy {
        path: path.into(),
        modified: now.checked_sub(Duration::from_secs(days * 86_400)),
    };
    vec![
        DuplicateGroup {
            bytes: 820 * MB,
            copies: vec![
                copy("/demo/Movies/Wedding highlights.mp4", 400),
                copy("/demo/Downloads/Wedding highlights.mp4", 20),
            ],
        },
        DuplicateGroup {
            bytes: 18 * MB,
            copies: vec![
                copy("/demo/Pictures/Goa sunset.jpg", 300),
                copy("/demo/Desktop/Goa sunset.jpg", 120),
                copy("/demo/Downloads/Goa sunset copy.jpg", 6),
            ],
        },
        DuplicateGroup {
            bytes: 240 * MB,
            copies: vec![
                copy("/demo/Downloads/Figma-124.5.dmg", 45),
                copy("/demo/Desktop/Figma-124.5.dmg", 44),
            ],
        },
        DuplicateGroup {
            bytes: 64 * MB,
            copies: vec![
                copy("/demo/Documents/Taxes 2025.pdf", 200),
                copy("/demo/Desktop/Taxes 2025.pdf", 90),
                copy("/demo/Downloads/Taxes 2025 (1).pdf", 3),
            ],
        },
    ]
}

pub fn history() -> Vec<crate::history::Entry> {
    let now = SystemTime::now();
    [
        (26, 5_600, 3_412),
        (24 * 4, 820, 214),
        (24 * 9, 2_100, 880),
        (24 * 17, 1_350, 402),
        (24 * 30, 11_400, 9_026),
    ]
    .into_iter()
    .map(|(hours, mb, files)| crate::history::Entry {
        at: now - Duration::from_secs(hours * 3_600),
        bytes: mb * MB,
        files,
    })
    .collect()
}

pub fn usage(used: u64) -> Vec<crate::usage::Sample> {
    let now = SystemTime::now();
    let steps: [i64; 14] = [
        -21, -19, -18, -18, -15, -13, -14, -10, -8, -6, -7, -4, -2, 0,
    ];
    steps
        .iter()
        .enumerate()
        .map(|(i, gb)| crate::usage::Sample {
            at: now - Duration::from_secs((13 - i as u64) * 2 * 86_400),
            used: (used as i64 + gb * 1_000 * MB as i64).max(0) as u64,
        })
        .collect()
}

pub fn junk_windows() -> Vec<JunkGroup> {
    let mut groups = vec![
        old_projects(),
        junk_group(
            JunkKind::BrowserCaches,
            &[
                ("AppData/Local/Google/Chrome", "Chrome", 1_240 * MB),
                ("AppData/Local/Microsoft/Edge", "Microsoft Edge", 640 * MB),
                ("AppData/Local/Mozilla/Firefox", "Firefox", 330 * MB),
                ("AppData/Local/BraveSoftware", "Brave", 210 * MB),
            ],
        ),
        junk_group(
            JunkKind::AppCaches,
            &[
                ("AppData/Local/Spotify", "Spotify", 950 * MB),
                ("AppData/Roaming/discord", "Discord", 420 * MB),
                (
                    "AppData/Roaming/Microsoft/Teams",
                    "Microsoft Teams",
                    260 * MB,
                ),
                ("AppData/Roaming/Slack", "Slack", 180 * MB),
                ("AppData/Roaming/Code", "Visual Studio Code", 140 * MB),
            ],
        ),
        junk_group(
            JunkKind::SystemCaches,
            &[
                ("AppData/Local/NVIDIA", "NVIDIA shader cache", 760 * MB),
                ("AppData/Local/D3DSCache", "DirectX shader cache", 520 * MB),
                (
                    "AppData/Local/Microsoft/Windows/Explorer",
                    "Thumbnail cache",
                    180 * MB,
                ),
            ],
        ),
        junk_group(
            JunkKind::TempFiles,
            &[
                ("AppData/Local/Temp", "chrome_installer", 310 * MB),
                ("AppData/Local/Temp", "WinGet", 140 * MB),
                ("AppData/Local/Temp", "setup-2026-11.log", 2 * MB),
            ],
        ),
        junk_group(
            JunkKind::CrashReports,
            &[
                ("AppData/Local/CrashDumps", "Crash dumps", 640 * MB),
                (
                    "AppData/Local/Microsoft/Windows/WER",
                    "Error reports",
                    95 * MB,
                ),
            ],
        ),
        junk_group(
            JunkKind::DevCaches,
            &[
                ("AppData/Local/npm-cache", "_cacache", 900 * MB),
                ("AppData/Local/pip", "pip cache", 260 * MB),
            ],
        ),
        junk_group(
            JunkKind::RecycleBin,
            &[("C:/$Recycle.Bin", "Recycle Bin", 2_300 * MB)],
        ),
    ];
    groups.sort_by_key(|g| std::cmp::Reverse(g.bytes));
    groups
}

pub fn junk() -> Vec<JunkGroup> {
    vec![
        old_projects(),
        junk_group(
            JunkKind::AppCaches,
            &[
                ("Library/Caches", "com.google.Chrome", 640 * MB),
                ("Library/Caches", "com.spotify.client", 310 * MB),
                ("Library/Caches", "com.tinyspeck.slackmacgap", 150 * MB),
                ("Library/Caches", "com.apple.Safari", 96 * MB),
            ],
        ),
        junk_group(
            JunkKind::BuildFiles,
            &[
                (
                    "Library/Developer/Xcode/DerivedData",
                    "MyApp-abcdef",
                    2_100 * MB,
                ),
                (
                    "Library/Developer/Xcode/DerivedData",
                    "Widgets-123456",
                    600 * MB,
                ),
                ("Library/Developer/Xcode/UserData", "Previews", 340 * MB),
            ],
        ),
        junk_group(
            JunkKind::DevCaches,
            &[
                (
                    "Library/Developer/Xcode/iOS DeviceSupport",
                    "16.4 (20E247)",
                    3_200 * MB,
                ),
                ("Library/Developer/CoreSimulator", "Caches", 1_400 * MB),
                (".npm", "_cacache", 900 * MB),
                (".gradle", "caches", 420 * MB),
            ],
        ),
        junk_group(
            JunkKind::Logs,
            &[
                ("Library/Logs", "DiagnosticReports", 380 * MB),
                ("Library/Logs", "JetBrains", 120 * MB),
            ],
        ),
    ]
}

pub fn maintenance() -> Vec<crate::maintenance::Measured> {
    use crate::maintenance::{Chore, Measured};
    Chore::ALL
        .into_iter()
        .map(|chore| Measured {
            chore,
            bytes: match chore {
                Chore::UpdateCache => Some(3_400 * MB),
                Chore::DeliveryCache => Some(1_100 * MB),
                Chore::SystemTemp => Some(620 * MB),
                Chore::CrashDumps => Some(2_300 * MB),
                Chore::SystemLogs => Some(240 * MB),
                Chore::OldWindows => Some(18_600 * MB),
                _ => None,
            },
            present: true,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categories_sum_their_items() {
        let scan = snapshot(None).scan.unwrap();
        let apps = scan.category(CategoryKind::Applications).unwrap();
        assert_eq!(apps.bytes, 34_200 * MB);
        assert_eq!(scan.largest_category(), Some(CategoryKind::Applications));
        assert_eq!(scan.categories.len(), 6);
    }
}
