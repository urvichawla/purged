use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rayon::prelude::*;

use crate::fsize::size_of;
use crate::last_used::LastUsed;
use crate::trash::Target;

const LIBRARY_DIRS: &[&str] = &[
    "Application Support",
    "Caches",
    "Preferences",
    "Containers",
    "Saved Application State",
    "Logs",
    "HTTPStorages",
    "WebKit",
    "Cookies",
    "LaunchAgents",
];
const NAMED_DIRS: &[&str] = &["Application Support", "Caches", "Logs"];

#[derive(Clone, Debug)]
pub struct Leftover {
    pub path: PathBuf,
    pub bytes: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LeftoverKind {
    Cache,
    Support,
    Container,
    Preferences,
    Logs,
    WebData,
    SavedState,
    Helper,
    Other,
}

impl LeftoverKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Cache => "Cache",
            Self::Support => "Support files",
            Self::Container => "App data",
            Self::Preferences => "Settings",
            Self::Logs => "Logs",
            Self::WebData => "Web data",
            Self::SavedState => "Window state",
            Self::Helper => "Background helper",
            Self::Other => "Other",
        }
    }

    pub fn explain(self) -> &'static str {
        match self {
            Self::Cache => "Temporary copies the app makes again if needed.",
            Self::Support => "The app's own data, like downloads, plugins and saved work.",
            Self::Container => "Sandboxed data the app keeps for itself.",
            Self::Preferences => "Your settings for this app.",
            Self::Logs => "Records the app wrote while running.",
            Self::WebData => "Cookies and website storage the app used.",
            Self::SavedState => "Which windows were open last time.",
            Self::Helper => "A helper that starts the app's background tasks.",
            Self::Other => "Files the app left in your Library.",
        }
    }
}

impl Leftover {
    pub fn kind(&self) -> LeftoverKind {
        let has = |dir: &str| {
            self.path
                .components()
                .any(|c| c.as_os_str().eq_ignore_ascii_case(dir))
        };
        if has("Packages") {
            LeftoverKind::Container
        } else if has("Roaming") {
            LeftoverKind::Support
        } else if has("Programs") {
            LeftoverKind::Other
        } else if has("LocalLow") || has("AppData") {
            LeftoverKind::Container
        } else if has("Caches") {
            LeftoverKind::Cache
        } else if has("Application Support") {
            LeftoverKind::Support
        } else if has("Containers") {
            LeftoverKind::Container
        } else if has("Preferences") {
            LeftoverKind::Preferences
        } else if has("Logs") {
            LeftoverKind::Logs
        } else if has("HTTPStorages") || has("WebKit") || has("Cookies") {
            LeftoverKind::WebData
        } else if has("Saved Application State") {
            LeftoverKind::SavedState
        } else if has("LaunchAgents") {
            LeftoverKind::Helper
        } else {
            LeftoverKind::Other
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum AppKind {
    #[default]
    Bundle,
    Program {
        key: String,
    },
    Store {
        package: String,
        family: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Removed,
    StillInstalled,
    Cancelled,
    Failed,
}

#[derive(Clone, Debug)]
pub struct InstalledApp {
    pub name: String,
    pub bundle_id: Option<String>,
    pub path: PathBuf,
    pub bytes: u64,
    pub icon: Option<PathBuf>,
    pub leftovers: Vec<Leftover>,
    pub uninstaller: Option<String>,
    pub installed: Option<SystemTime>,
    pub last_used: Option<LastUsed>,
    pub kind: AppKind,
    pub note: Option<&'static str>,
}

impl InstalledApp {
    pub fn leftover_bytes(&self) -> u64 {
        self.leftovers.iter().map(|l| l.bytes).sum()
    }

    pub fn total_bytes(&self) -> u64 {
        self.bytes + self.leftover_bytes()
    }

    pub fn leftovers_by_kind(&self) -> Vec<(LeftoverKind, u64)> {
        let mut kinds: Vec<(LeftoverKind, u64)> = Vec::new();
        for leftover in &self.leftovers {
            let kind = leftover.kind();
            match kinds.iter_mut().find(|(k, _)| *k == kind) {
                Some((_, bytes)) => *bytes += leftover.bytes,
                None => kinds.push((kind, leftover.bytes)),
            }
        }
        kinds.sort_by_key(|(k, _)| *k);
        kinds
    }

    pub fn leftover_targets(&self) -> Vec<Target> {
        self.leftovers
            .iter()
            .filter(|l| l.path.symlink_metadata().is_ok())
            .map(|l| Target {
                path: l.path.clone(),
                bytes: l.bytes,
                group: "App leftovers",
                removal: crate::trash::Removal::Trash,
            })
            .collect()
    }

    pub fn targets(&self) -> Vec<Target> {
        std::iter::once(Target {
            path: self.path.clone(),
            bytes: self.bytes,
            group: "Apps",
            removal: crate::trash::Removal::Trash,
        })
        .chain(self.leftovers.iter().map(|l| Target {
            path: l.path.clone(),
            bytes: l.bytes,
            group: "App leftovers",
            removal: crate::trash::Removal::Trash,
        }))
        .collect()
    }
}

pub fn find(app_dirs: &[PathBuf], library: &Path) -> Vec<InstalledApp> {
    let mut apps = if cfg!(target_os = "windows") {
        find_windows(library)
    } else {
        find_bundles(app_dirs, library)
    };
    crate::last_used::fill(&mut apps);
    apps
}

const UNINSTALL_KEYS: &[&str] = &[
    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall",
    r"HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall",
    r"HKLM\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
];
const SHARED_HINTS: &[&str] = &[
    "visual c++",
    "redistributable",
    ".net",
    "runtime",
    "webview2",
    "driver",
    " sdk",
    "directx",
];
const STORE_HIDDEN: &[&str] = &[
    "microsoftwindows.",
    "microsoft.windows.",
    "windows.",
    "microsoft.ui.",
    "microsoft.vclibs",
    "microsoft.net",
    "microsoft.services.",
    "microsoft.desktopappinstaller",
    "microsoft.storepurchaseapp",
    "microsoft.windowsstore",
    "microsoft.sechealthui",
    "microsoft.winappruntime",
];

fn find_windows(library: &Path) -> Vec<InstalledApp> {
    let mut apps: Vec<InstalledApp> = UNINSTALL_KEYS
        .iter()
        .flat_map(|key| crate::platform::registry_entries(key))
        .filter_map(|(key, values)| app_from_entry(&key, &values))
        .collect();
    apps.extend(find_store());
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps.dedup_by(|a, b| a.name.eq_ignore_ascii_case(&b.name));
    let index = AppData::under(library).index();
    apps.par_iter_mut().for_each(|app| {
        if app.bytes == 0 && app.path.is_dir() {
            app.bytes = size_of(&app.path);
        }
        app.leftovers = index.leftovers_for(app);
    });
    apps
}

fn app_from_entry(key: &str, values: &[(String, String)]) -> Option<InstalledApp> {
    let get = |name: &str| {
        values
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.trim().to_string())
            .filter(|v| !v.is_empty())
    };
    let hidden = get("SystemComponent").is_some_and(|v| v == "0x1")
        || get("ParentKeyName").is_some()
        || get("ReleaseType").is_some_and(|v| v.contains("Update") || v.contains("Hotfix"));
    if hidden {
        return None;
    }
    let name = get("DisplayName")?;
    let uninstaller = get("UninstallString").or_else(|| get("QuietUninstallString"))?;
    let kb = get("EstimatedSize")
        .and_then(|v| u64::from_str_radix(v.trim_start_matches("0x"), 16).ok())
        .unwrap_or(0);
    let path = get("InstallLocation")
        .map(|l| PathBuf::from(l.trim_matches('"').trim_end_matches('\\')))
        .filter(|l| l.is_absolute() || cfg!(not(windows)))
        .unwrap_or_else(|| PathBuf::from(key));
    let lower = name.to_lowercase();
    Some(InstalledApp {
        note: SHARED_HINTS
            .iter()
            .any(|h| lower.contains(h))
            .then_some("Other apps may need this. Only remove it if you know they don't."),
        name,
        bundle_id: get("Publisher"),
        path,
        bytes: kb * 1024,
        icon: None,
        leftovers: Vec::new(),
        uninstaller: Some(uninstaller),
        installed: get("InstallDate").and_then(|d| parse_install_date(&d)),
        last_used: None,
        kind: AppKind::Program { key: key.into() },
    })
}

pub fn parse_registry(text: &str) -> Vec<InstalledApp> {
    let mut entries: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for line in text.lines() {
        if line.starts_with("HKEY_") {
            entries.push((line.trim().to_string(), Vec::new()));
            continue;
        }
        let parts: Vec<&str> = line.trim().splitn(3, "    ").collect();
        if let ([name, kind, value], Some((_, values))) = (&parts[..], entries.last_mut())
            && kind.starts_with("REG_")
        {
            values.push((name.trim().to_string(), value.trim().to_string()));
        }
    }
    entries
        .iter()
        .filter_map(|(key, values)| app_from_entry(key, values))
        .collect()
}

fn find_store() -> Vec<InstalledApp> {
    let script = "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-AppxPackage | Where-Object { -not $_.IsFramework -and -not $_.IsResourcePackage -and -not $_.NonRemovable -and $_.SignatureKind -ne 'System' } | ForEach-Object { $_.Name + [char]9 + $_.PackageFullName + [char]9 + $_.PackageFamilyName + [char]9 + $_.InstallLocation + [char]9 + $_.Publisher }";
    let Ok(output) = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .stderr(Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    parse_store(&String::from_utf8_lossy(&output.stdout))
        .into_iter()
        .map(|mut app| {
            if let Some(name) = manifest_name(&app.path) {
                app.name = name;
            }
            app.installed = fs::metadata(&app.path).and_then(|m| m.created()).ok();
            app
        })
        .collect()
}

pub fn parse_store(text: &str) -> Vec<InstalledApp> {
    text.lines()
        .filter_map(|line| {
            let mut cols = line.trim_end_matches('\r').split('\t');
            let (name, package, family, location) =
                (cols.next()?, cols.next()?, cols.next()?, cols.next()?);
            let publisher = cols.next().unwrap_or_default();
            let lower = name.to_lowercase();
            if name.is_empty()
                || location.is_empty()
                || !safe_package(package)
                || STORE_HIDDEN.iter().any(|h| lower.starts_with(h))
            {
                return None;
            }
            Some(InstalledApp {
                name: pretty_package(name),
                bundle_id: publisher_name(publisher),
                path: PathBuf::from(location),
                bytes: 0,
                icon: None,
                leftovers: Vec::new(),
                uninstaller: None,
                installed: None,
                last_used: None,
                kind: AppKind::Store {
                    package: package.into(),
                    family: family.into(),
                },
                note: None,
            })
        })
        .collect()
}

fn safe_package(package: &str) -> bool {
    !package.is_empty()
        && package
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '~'))
}

fn publisher_name(publisher: &str) -> Option<String> {
    publisher
        .split(',')
        .find_map(|part| part.trim().strip_prefix("CN="))
        .map(|n| n.trim_matches('"').to_string())
        .filter(|n| !n.is_empty() && !n.contains('-'))
}

fn pretty_package(name: &str) -> String {
    let last = name.rsplit('.').next().unwrap_or(name);
    let mut out = String::new();
    let mut prev_lower = false;
    for c in last.chars() {
        if c.is_uppercase() && prev_lower {
            out.push(' ');
        }
        prev_lower = c.is_lowercase() || c.is_ascii_digit();
        out.push(c);
    }
    out
}

fn manifest_name(location: &Path) -> Option<String> {
    let text = fs::read_to_string(location.join("AppxManifest.xml")).ok()?;
    let start = text.find("<DisplayName>")? + "<DisplayName>".len();
    let end = start + text[start..].find("</DisplayName>")?;
    let name = text[start..end].trim();
    (!name.is_empty() && !name.starts_with("ms-resource:")).then(|| {
        name.replace("&amp;", "&")
            .replace("&apos;", "'")
            .replace("&quot;", "\"")
    })
}

pub fn split_command(command: &str) -> Option<(String, String)> {
    let command = command.trim();
    if let Some(rest) = command.strip_prefix('"') {
        let end = rest.find('"')?;
        return Some((rest[..end].to_string(), rest[end + 1..].trim().to_string()));
    }
    let lower = command.to_lowercase();
    if let Some(i) = lower.find(".exe") {
        let end = i + 4;
        return Some((
            command[..end].to_string(),
            command[end..].trim().to_string(),
        ));
    }
    let (file, params) = command.split_once(' ').unwrap_or((command, ""));
    (!file.is_empty()).then(|| (file.to_string(), params.trim().to_string()))
}

pub fn uninstall_command(command: &str) -> Option<(String, String)> {
    if command.to_lowercase().contains("msiexec") {
        let start = command.find('{')?;
        let end = start + command[start..].find('}')?;
        return Some((
            "msiexec.exe".into(),
            format!("/x {}", &command[start..=end]),
        ));
    }
    split_command(command)
}

pub fn still_installed(app: &InstalledApp) -> bool {
    match &app.kind {
        AppKind::Bundle => app.path.exists(),
        AppKind::Program { key } => crate::platform::registry_key_exists(key),
        AppKind::Store { family, .. } => {
            let name = family.split('_').next().unwrap_or(family);
            safe_package(name)
                && Command::new("powershell")
                    .args([
                        "-NoProfile",
                        "-NonInteractive",
                        "-Command",
                        &format!("(Get-AppxPackage -Name '{name}').PackageFullName"),
                    ])
                    .stderr(Stdio::null())
                    .output()
                    .is_ok_and(|o| !String::from_utf8_lossy(&o.stdout).trim().is_empty())
        }
    }
}

pub fn uninstall(app: &InstalledApp, cancel: &AtomicBool) -> Outcome {
    match &app.kind {
        AppKind::Bundle => return Outcome::Failed,
        AppKind::Program { .. } => {
            let Some((file, params)) = app.uninstaller.as_deref().and_then(uninstall_command)
            else {
                return Outcome::Failed;
            };
            if let Err(error) = crate::platform::run_and_wait(&file, &params, cancel) {
                return if error.raw_os_error() == Some(ERROR_CANCELLED) {
                    Outcome::Cancelled
                } else {
                    Outcome::Failed
                };
            }
        }
        AppKind::Store { package, .. } => {
            if !safe_package(package) {
                return Outcome::Failed;
            }
            let ran = Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    &format!("Remove-AppxPackage -Package '{package}'"),
                ])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            if ran.is_err() {
                return Outcome::Failed;
            }
        }
    }
    let deadline = Instant::now() + UNINSTALL_WAIT;
    loop {
        if !still_installed(app) {
            return Outcome::Removed;
        }
        if cancel.load(Ordering::Relaxed) {
            return Outcome::Cancelled;
        }
        if Instant::now() >= deadline {
            return Outcome::StillInstalled;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

const ERROR_CANCELLED: i32 = 1223;
const UNINSTALL_WAIT: Duration = Duration::from_secs(600);
const KNOWN_VENDORS: &[&str] = &[
    "microsoft",
    "google",
    "apple",
    "adobe",
    "mozilla",
    "intel",
    "nvidia",
    "amd",
    "packages",
    "programs",
    "temp",
    "windows",
    "crashdumps",
    "common files",
];

pub struct AppData {
    pub roaming: PathBuf,
    pub local: PathBuf,
    pub local_low: PathBuf,
}

impl AppData {
    pub fn under(app_data: &Path) -> Self {
        Self {
            roaming: app_data.join("Roaming"),
            local: app_data.join("Local"),
            local_low: app_data.join("LocalLow"),
        }
    }

    pub fn index(&self) -> AppDataIndex {
        let roots = [
            self.roaming.clone(),
            self.local.clone(),
            self.local_low.clone(),
            self.local.join("Programs"),
        ];
        AppDataIndex {
            packages: self.local.join("Packages"),
            roots: roots
                .into_iter()
                .map(|root| {
                    let names = fs::read_dir(&root)
                        .into_iter()
                        .flatten()
                        .flatten()
                        .filter(|e| e.path().is_dir())
                        .map(|e| (e.file_name().to_string_lossy().to_lowercase(), e.path()))
                        .collect();
                    (root, names)
                })
                .collect(),
        }
    }
}

pub struct AppDataIndex {
    packages: PathBuf,
    roots: Vec<(PathBuf, HashMap<String, PathBuf>)>,
}

fn short_name(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    let keep = words
        .iter()
        .rposition(|w| {
            let w = w.trim_matches(|c| c == '(' || c == ')').to_lowercase();
            !(w.chars().next().is_some_and(|c| c.is_ascii_digit())
                || matches!(
                    w.as_str(),
                    "x64" | "x86" | "64-bit" | "32-bit" | "arm64" | "version" | "-" | "v"
                )
                || w.starts_with('v') && w[1..].chars().all(|c| c.is_ascii_digit() || c == '.'))
        })
        .map_or(0, |i| i + 1);
    words[..keep].join(" ")
}

fn vendor_name(publisher: &str) -> String {
    let mut name = publisher.trim().to_string();
    for suffix in [
        ", Inc.",
        " Inc.",
        ", Inc",
        " Inc",
        " Corporation",
        " Corp.",
        " LLC",
        " Ltd.",
        " Ltd",
        " GmbH",
        " AB",
        " B.V.",
        " S.A.",
        " Limited",
        " Software",
    ] {
        if let Some(stripped) = name.strip_suffix(suffix) {
            name = stripped.trim_end_matches(',').trim().to_string();
        }
    }
    name
}

impl AppDataIndex {
    pub fn leftovers_for(&self, app: &InstalledApp) -> Vec<Leftover> {
        let mut paths: Vec<PathBuf> = Vec::new();
        if let AppKind::Store { family, .. } = &app.kind {
            let dir = self.packages.join(family);
            if dir.is_dir() {
                paths.push(dir);
            }
        }
        let vendor = app
            .bundle_id
            .as_deref()
            .map(vendor_name)
            .unwrap_or_default();
        let short = short_name(&app.name);
        let mut names: Vec<String> = vec![short.clone()];
        if matches!(app.kind, AppKind::Program { .. })
            && app.path.is_absolute()
            && let Some(folder) = app.path.file_name()
        {
            names.push(folder.to_string_lossy().into_owned());
        }
        if !vendor.is_empty()
            && let Some(rest) = short.strip_prefix(&vendor)
        {
            names.push(rest.trim().to_string());
        }
        let names: Vec<String> = names
            .into_iter()
            .map(|n| n.to_lowercase())
            .filter(|n| n.chars().count() >= 4 && !KNOWN_VENDORS.contains(&n.as_str()))
            .collect();
        for (_, top) in &self.roots {
            for name in &names {
                if let Some(path) = top.get(name) {
                    paths.push(path.clone());
                }
            }
            if let Some(dir) = top.get(&vendor.to_lowercase())
                && !vendor.is_empty()
            {
                for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
                    let file = entry.file_name().to_string_lossy().to_lowercase();
                    if names.contains(&file) && entry.path().is_dir() {
                        paths.push(entry.path());
                    }
                }
            }
        }
        paths.sort();
        paths.dedup();
        let mut found: Vec<Leftover> = paths
            .into_iter()
            .filter(|p| !crate::safety::is_protected(p))
            .map(|path| Leftover {
                bytes: size_of(&path),
                path,
            })
            .collect();
        found.sort_by_key(|l| std::cmp::Reverse(l.bytes));
        found
    }
}

pub fn parse_install_date(text: &str) -> Option<SystemTime> {
    let digits = text.trim();
    if digits.len() != 8 || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let year: i64 = digits[..4].parse().ok()?;
    let month: i64 = digits[4..6].parse().ok()?;
    let day: i64 = digits[6..].parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || year < 1970 {
        return None;
    }
    let (y, m) = if month <= 2 {
        (year - 1, month + 9)
    } else {
        (year, month - 3)
    };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * m + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(UNIX_EPOCH + Duration::from_secs(u64::try_from(days).ok()? * 86_400))
}

fn find_bundles(app_dirs: &[PathBuf], library: &Path) -> Vec<InstalledApp> {
    let bundles: Vec<PathBuf> = app_dirs
        .iter()
        .filter_map(|dir| fs::read_dir(dir).ok())
        .flat_map(|entries| entries.flatten().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "app"))
        .filter(|p| !p.is_symlink())
        .collect();

    let mut apps: Vec<InstalledApp> = bundles
        .into_par_iter()
        .filter_map(|path| {
            let bundle_id = read_key(&path, "CFBundleIdentifier");
            if bundle_id.as_deref().is_some_and(is_system) {
                return None;
            }
            let name = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let leftovers = leftovers_for(library, bundle_id.as_deref(), &name);
            let installed = fs::metadata(&path).and_then(|m| m.created()).ok();
            Some(InstalledApp {
                bytes: size_of(&path),
                icon: crate::icons::icon_for(&path),
                name,
                bundle_id,
                path,
                installed,
                last_used: None,
                leftovers,
                uninstaller: None,
                kind: AppKind::Bundle,
                note: None,
            })
        })
        .collect();
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps
}

fn is_system(bundle_id: &str) -> bool {
    bundle_id.starts_with("com.apple.") || bundle_id.starts_with(crate::APP_ID)
}

pub fn leftovers_for(library: &Path, bundle_id: Option<&str>, name: &str) -> Vec<Leftover> {
    let mut found = Vec::new();
    for dir in LIBRARY_DIRS {
        let root = library.join(dir);
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let file = entry.file_name();
            let file = file.to_string_lossy();
            let by_id = bundle_id.is_some_and(|id| {
                file.eq_ignore_ascii_case(id)
                    || file
                        .to_lowercase()
                        .starts_with(&format!("{}.", id.to_lowercase()))
            });
            let by_name = NAMED_DIRS.contains(dir) && name.chars().count() >= 3 && file == name;
            if by_id || by_name {
                let path = entry.path();
                found.push(Leftover {
                    bytes: size_of(&path),
                    path,
                });
            }
        }
    }
    found.sort_by_key(|l| std::cmp::Reverse(l.bytes));
    found
}

fn read_key(app: &Path, key: &str) -> Option<String> {
    let plist = app.join("Contents/Info.plist");
    if !plist.is_file() {
        return None;
    }
    let output = Command::new("/usr/bin/plutil")
        .args(["-extract", key, "raw", "-o", "-"])
        .arg(&plist)
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let value = String::from_utf8(output.stdout).ok()?.trim().to_string();
    (output.status.success() && !value.is_empty()).then_some(value)
}

#[cfg(test)]
mod tests {
    #[test]
    fn uninstall_commands_are_split_safely() {
        assert_eq!(
            uninstall_command(r#""C:\Program Files\7-Zip\Uninstall.exe""#),
            Some((
                r"C:\Program Files\7-Zip\Uninstall.exe".into(),
                String::new()
            ))
        );
        assert_eq!(
            uninstall_command(r"C:\Users\sam\AppData\Local\Discord\Update.exe --uninstall"),
            Some((
                r"C:\Users\sam\AppData\Local\Discord\Update.exe".into(),
                "--uninstall".into()
            ))
        );
        assert_eq!(
            uninstall_command("MsiExec.exe /I{23170F69-40C1-2702-2408-000001000000}"),
            Some((
                "msiexec.exe".into(),
                "/x {23170F69-40C1-2702-2408-000001000000}".into()
            ))
        );
    }

    #[test]
    fn reads_store_packages_and_skips_system_ones() {
        let text = "SpotifyAB.SpotifyMusic\tSpotifyAB.SpotifyMusic_1.2.3.0_x64__zpdnekdrzrea0\tSpotifyAB.SpotifyMusic_zpdnekdrzrea0\tC:\\Program Files\\WindowsApps\\SpotifyAB\tCN=Spotify AB, O=Spotify AB\r\n\
Microsoft.WindowsStore\tMicrosoft.WindowsStore_1_x64__8wekyb3d8bbwe\tMicrosoft.WindowsStore_8wekyb3d8bbwe\tC:\\x\tCN=Microsoft\r\n\
Evil.App\tEvil'; Remove-Item C:\\\tEvil_x\tC:\\y\tCN=Evil\r\n";
        let apps = parse_store(text);
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].name, "Spotify Music");
        assert_eq!(apps[0].bundle_id.as_deref(), Some("Spotify AB"));
        assert!(matches!(
            &apps[0].kind,
            AppKind::Store { family, .. } if family == "SpotifyAB.SpotifyMusic_zpdnekdrzrea0"
        ));
    }

    #[test]
    fn windows_leftovers_match_names_not_vendors() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("AppData");
        for folder in [
            "Roaming/Spotify",
            "Local/Spotify/Data",
            "Local/Google/Chrome/User Data",
            "Local/Google/Drive",
            "Roaming/Microsoft/Teams",
            "Local/Packages/SpotifyAB.SpotifyMusic_zpd",
        ] {
            write(&data.join(folder).join("f.bin"), &[1u8; 3000]);
        }
        let index = AppData::under(&data).index();
        let program = |name: &str, publisher: &str| InstalledApp {
            name: name.into(),
            bundle_id: Some(publisher.into()),
            path: PathBuf::from("HKCU\\x"),
            bytes: 0,
            icon: None,
            leftovers: Vec::new(),
            uninstaller: Some("u.exe".into()),
            installed: None,
            last_used: None,
            kind: AppKind::Program { key: "x".into() },
            note: None,
        };
        let names = |app: &InstalledApp| -> Vec<PathBuf> {
            let mut paths: Vec<PathBuf> = index
                .leftovers_for(app)
                .into_iter()
                .map(|l| l.path.strip_prefix(&data).unwrap().to_path_buf())
                .collect();
            paths.sort();
            paths
        };
        assert_eq!(
            names(&program("Spotify 1.2.48 (x64)", "Spotify AB")),
            [
                PathBuf::from("Local/Spotify"),
                PathBuf::from("Roaming/Spotify")
            ]
        );
        assert_eq!(
            names(&program("Google Chrome", "Google LLC")),
            [PathBuf::from("Local/Google/Chrome")]
        );
        assert_eq!(
            names(&program("Microsoft Teams", "Microsoft Corporation")),
            [PathBuf::from("Roaming/Microsoft/Teams")]
        );
        assert!(names(&program("Google Update", "Google LLC")).is_empty());
        let store = InstalledApp {
            kind: AppKind::Store {
                package: "p".into(),
                family: "SpotifyAB.SpotifyMusic_zpd".into(),
            },
            ..program("Spotify Music", "Spotify AB")
        };
        assert!(
            names(&store).contains(&PathBuf::from("Local/Packages/SpotifyAB.SpotifyMusic_zpd"))
        );
    }

    use super::*;

    #[test]
    fn install_dates_and_leftover_kinds() {
        let day = parse_install_date("20240301").unwrap();
        assert_eq!(
            day.duration_since(UNIX_EPOCH).unwrap().as_secs(),
            1_709_251_200
        );
        assert_eq!(parse_install_date("2024-03-01"), None);
        assert_eq!(parse_install_date("20241301"), None);
        let leftover = |p: &str| Leftover {
            path: p.into(),
            bytes: 1,
        };
        assert_eq!(leftover("/L/Caches/x").kind(), LeftoverKind::Cache);
        assert_eq!(
            leftover("/L/Application Support/x").kind(),
            LeftoverKind::Support
        );
        assert_eq!(leftover("/L/WebKit/x").kind(), LeftoverKind::WebData);
    }

    fn write(path: &Path, bytes: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    #[cfg(target_os = "macos")]
    fn fake_app(dir: &Path, name: &str, id: &str) {
        let plist = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>{id}</string></dict></plist>"
        );
        write(
            &dir.join(format!("{name}.app/Contents/Info.plist")),
            plist.as_bytes(),
        );
        write(
            &dir.join(format!("{name}.app/Contents/MacOS/bin")),
            &[1u8; 5000],
        );
    }

    #[test]
    fn reads_windows_uninstall_entries() {
        let text = "\r
HKEY_LOCAL_MACHINE\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\7-Zip\r
    DisplayName    REG_SZ    7-Zip 24.08 (x64)\r
    Publisher    REG_SZ    Igor Pavlov\r
    UninstallString    REG_SZ    \"C:\\Program Files\\7-Zip\\Uninstall.exe\"\r
    InstallLocation    REG_SZ    C:\\Program Files\\7-Zip\\\r
    EstimatedSize    REG_DWORD    0x16a8\r
\r
HKEY_LOCAL_MACHINE\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\KB123\r
    DisplayName    REG_SZ    Security Update\r
    UninstallString    REG_SZ    x\r
    ParentKeyName    REG_SZ    OperatingSystem\r
\r
HKEY_LOCAL_MACHINE\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Driver\r
    DisplayName    REG_SZ    Some Driver\r
    UninstallString    REG_SZ    y\r
    SystemComponent    REG_DWORD    0x1\r
";
        let apps = parse_registry(text);
        assert_eq!(apps.len(), 1);
        let app = &apps[0];
        assert_eq!(app.name, "7-Zip 24.08 (x64)");
        assert_eq!(app.bytes, 0x16a8 * 1024);
        assert_eq!(
            app.uninstaller.as_deref(),
            Some("\"C:\\Program Files\\7-Zip\\Uninstall.exe\"")
        );
        assert!(app.path.to_string_lossy().contains("7-Zip"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn finds_apps_with_their_leftovers() {
        let tmp = tempfile::tempdir().unwrap();
        let apps = tmp.path().join("Applications");
        let lib = tmp.path().join("Library");
        fake_app(&apps, "Notely", "com.acme.notely");
        fake_app(&apps, "Safari", "com.apple.Safari");
        write(&lib.join("Application Support/Notely/db"), &[0u8; 3000]);
        write(&lib.join("Caches/com.acme.notely/c"), &[0u8; 2000]);
        write(&lib.join("Preferences/com.acme.notely.plist"), b"x");
        write(&lib.join("Preferences/com.acme.notelyx.plist"), b"x");
        write(
            &lib.join("Saved Application State/com.acme.notely.savedState/s"),
            b"x",
        );
        write(&lib.join("Caches/com.other.app/c"), b"x");

        let found = find_bundles(&[apps], &lib);
        assert_eq!(found.len(), 1);
        let app = &found[0];
        assert_eq!(app.name, "Notely");
        assert_eq!(app.bundle_id.as_deref(), Some("com.acme.notely"));
        assert_eq!(app.leftovers.len(), 4);
        assert!(
            app.leftovers
                .iter()
                .all(|l| !l.path.to_string_lossy().contains("notelyx"))
        );
        assert_eq!(app.targets().len(), 5);
        assert!(app.bytes > 0 && app.leftover_bytes() > 0);
    }
}
