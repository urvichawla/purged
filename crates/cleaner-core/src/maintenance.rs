use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

use crate::fsize::size_of;
use crate::wipe::delete_tree;

pub const ELEVATED_ARG: &str = "--purged-maintain";
const REPORT_PREFIX: &str = "purged-maintain-";
const LOG_AGE: Duration = Duration::from_secs(7 * 86_400);
const LOG_TYPES: &[&str] = &["log", "etl", "cab", "old", "bak"];
const CANCELLED_BY_USER: i32 = 1223;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Chore {
    UpdateCache,
    DeliveryCache,
    SystemTemp,
    CrashDumps,
    SystemLogs,
    ComponentStore,
    OldWindows,
    RestorePoints,
    DnsCache,
}

impl Chore {
    pub const ALL: [Self; 9] = [
        Self::UpdateCache,
        Self::DeliveryCache,
        Self::SystemTemp,
        Self::CrashDumps,
        Self::SystemLogs,
        Self::ComponentStore,
        Self::OldWindows,
        Self::RestorePoints,
        Self::DnsCache,
    ];

    pub fn slug(self) -> &'static str {
        match self {
            Self::UpdateCache => "update-cache",
            Self::DeliveryCache => "delivery-cache",
            Self::SystemTemp => "system-temp",
            Self::CrashDumps => "crash-dumps",
            Self::SystemLogs => "system-logs",
            Self::ComponentStore => "component-store",
            Self::OldWindows => "old-windows",
            Self::RestorePoints => "restore-points",
            Self::DnsCache => "dns-cache",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.slug() == slug)
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::UpdateCache => "Windows Update files",
            Self::DeliveryCache => "Delivery Optimization",
            Self::SystemTemp => "System temp files",
            Self::CrashDumps => "Crash dumps",
            Self::SystemLogs => "Old system logs",
            Self::ComponentStore => "Old Windows components",
            Self::OldWindows => "Previous Windows install",
            Self::RestorePoints => "Older restore points",
            Self::DnsCache => "DNS cache",
        }
    }

    pub fn detail(self) -> &'static str {
        match self {
            Self::UpdateCache => {
                "Updates that are already installed. Windows downloads again if it needs to."
            }
            Self::DeliveryCache => "Update pieces Windows shares with other PCs.",
            Self::SystemTemp => "Leftovers in the Windows Temp folder. Files in use are skipped.",
            Self::CrashDumps => "Memory dumps saved after a crash or a blue screen.",
            Self::SystemLogs => "Error reports and setup logs older than a week.",
            Self::ComponentStore => {
                "Runs Windows' own cleanup for replaced system files. Can take 10 minutes or more."
            }
            Self::OldWindows => "The Windows.old folder left after a big update.",
            Self::RestorePoints => "Keeps your newest restore point and removes the rest.",
            Self::DnsCache => "Clears saved website addresses. Helps when a site won't load.",
        }
    }

    pub fn warning(self) -> Option<&'static str> {
        match self {
            Self::OldWindows => {
                Some("You can't go back to your previous Windows version after this.")
            }
            Self::RestorePoints => {
                Some("You can only restore to your newest restore point after this.")
            }
            _ => None,
        }
    }

    pub fn needs_admin(self) -> bool {
        self != Self::DnsCache
    }

    pub fn picked_by_default(self) -> bool {
        !matches!(
            self,
            Self::ComponentStore | Self::OldWindows | Self::RestorePoints | Self::DnsCache
        )
    }

    pub fn measurable(self) -> bool {
        !matches!(
            self,
            Self::ComponentStore | Self::RestorePoints | Self::DnsCache
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Places {
    pub windows: PathBuf,
    pub program_data: PathBuf,
    pub system_drive: PathBuf,
}

impl Places {
    pub fn current() -> Self {
        let var = |name: &str, fallback: &str| {
            PathBuf::from(std::env::var(name).unwrap_or_else(|_| fallback.to_string()))
        };
        let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        Self {
            windows: var("SystemRoot", r"C:\Windows"),
            program_data: var("ProgramData", r"C:\ProgramData"),
            system_drive: PathBuf::from(format!("{}\\", drive.trim_end_matches('\\'))),
        }
    }

    pub fn under(root: &Path) -> Self {
        Self {
            windows: root.join("Windows"),
            program_data: root.join("ProgramData"),
            system_drive: root.to_path_buf(),
        }
    }

    fn wer(&self) -> PathBuf {
        self.program_data
            .join("Microsoft")
            .join("Windows")
            .join("WER")
    }

    fn folders(&self, chore: Chore) -> Vec<PathBuf> {
        let w = &self.windows;
        match chore {
            Chore::UpdateCache => vec![w.join("SoftwareDistribution").join("Download")],
            Chore::DeliveryCache => vec![
                w.join("ServiceProfiles")
                    .join("NetworkService")
                    .join("AppData")
                    .join("Local")
                    .join("Microsoft")
                    .join("Windows")
                    .join("DeliveryOptimization")
                    .join("Cache"),
            ],
            Chore::SystemTemp => vec![w.join("Temp")],
            Chore::CrashDumps => vec![w.join("Minidump"), w.join("LiveKernelReports")],
            Chore::SystemLogs => ["ReportArchive", "ReportQueue", "Temp"]
                .iter()
                .map(|d| self.wer().join(d))
                .collect(),
            Chore::OldWindows => vec![self.system_drive.join("Windows.old")],
            Chore::ComponentStore | Chore::RestorePoints | Chore::DnsCache => Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Measured {
    pub chore: Chore,
    pub bytes: Option<u64>,
    pub present: bool,
}

pub fn measure(chore: Chore, places: &Places) -> Measured {
    let folders = places.folders(chore);
    let present = match chore {
        Chore::OldWindows => folders.iter().any(|f| f.is_dir()),
        _ => true,
    };
    if !chore.measurable() {
        return Measured {
            chore,
            bytes: None,
            present,
        };
    }
    let mut total = 0;
    for folder in &folders {
        if !folder.exists() {
            continue;
        }
        if fs::read_dir(folder).is_err() {
            return Measured {
                chore,
                bytes: None,
                present,
            };
        }
        total += size_of(folder);
    }
    if chore == Chore::CrashDumps {
        total += size_of(&places.windows.join("MEMORY.DMP"));
    }
    if chore == Chore::SystemLogs {
        total += old_logs(&places.windows.join("Logs"), SystemTime::now())
            .iter()
            .map(|p| size_of(p))
            .sum::<u64>();
    }
    Measured {
        chore,
        bytes: Some(total),
        present,
    }
}

fn old_logs(dir: &Path, now: SystemTime) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return found;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            found.extend(old_logs(&path, now));
            continue;
        }
        let typed = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| LOG_TYPES.contains(&e.to_ascii_lowercase().as_str()));
        let old = meta
            .modified()
            .ok()
            .and_then(|m| now.duration_since(m).ok())
            .is_some_and(|age| age >= LOG_AGE);
        if meta.is_file() && typed && old {
            found.push(path);
        }
    }
    found
}

fn clear_inside(folder: &Path) -> u64 {
    fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| delete_tree(&e.path()).bytes)
        .sum()
}

pub fn clean_files(chore: Chore, places: &Places, now: SystemTime) -> u64 {
    let folders = places.folders(chore);
    match chore {
        Chore::OldWindows => folders.iter().map(|f| delete_tree(f).bytes).sum(),
        Chore::CrashDumps => {
            delete_tree(&places.windows.join("MEMORY.DMP")).bytes
                + folders.iter().map(|f| clear_inside(f)).sum::<u64>()
        }
        Chore::SystemLogs => {
            folders.iter().map(|f| clear_inside(f)).sum::<u64>()
                + old_logs(&places.windows.join("Logs"), now)
                    .iter()
                    .map(|p| delete_tree(p).bytes)
                    .sum::<u64>()
        }
        _ => folders.iter().map(|f| clear_inside(f)).sum(),
    }
}

fn quiet(program: &str, args: &[&str]) -> io::Result<()> {
    let status = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("{program} failed")))
    }
}

fn powershell(script: &str) -> io::Result<()> {
    quiet(
        "powershell",
        &["-NoProfile", "-NonInteractive", "-Command", script],
    )
}

pub fn run(chore: Chore, places: &Places) -> io::Result<u64> {
    if !cfg!(target_os = "windows") {
        return Err(io::ErrorKind::Unsupported.into());
    }
    let now = SystemTime::now();
    match chore {
        Chore::DnsCache => quiet("ipconfig", &["/flushdns"]).map(|()| 0),
        Chore::ComponentStore => quiet(
            "Dism.exe",
            &[
                "/Online",
                "/Cleanup-Image",
                "/StartComponentCleanup",
                "/NoRestart",
            ],
        )
        .map(|()| 0),
        Chore::RestorePoints => powershell(
            "$ErrorActionPreference='Stop'; $id=(Get-CimInstance Win32_Volume -Filter \"DriveLetter='$env:SystemDrive'\").DeviceID; Get-CimInstance Win32_ShadowCopy | Where-Object { $_.VolumeName -eq $id } | Sort-Object InstallDate | Select-Object -SkipLast 1 | Remove-CimInstance",
        )
        .map(|()| 0),
        Chore::UpdateCache => {
            for service in ["wuauserv", "bits"] {
                let _ = quiet("net", &["stop", service, "/y"]);
            }
            let freed = clean_files(chore, places, now);
            for service in ["bits", "wuauserv"] {
                let _ = quiet("net", &["start", service]);
            }
            Ok(freed)
        }
        Chore::DeliveryCache => {
            let before = measure(chore, places).bytes.unwrap_or(0);
            match powershell("Delete-DeliveryOptimizationCache -Force -ErrorAction Stop") {
                Ok(()) => Ok(before.saturating_sub(measure(chore, places).bytes.unwrap_or(0))),
                Err(_) => Ok(clean_files(chore, places, now)),
            }
        }
        Chore::OldWindows => {
            let folder = places.system_drive.join("Windows.old");
            let Some(text) = folder.to_str() else {
                return Err(io::ErrorKind::InvalidInput.into());
            };
            let _ = quiet("takeown", &["/F", text, "/R", "/A", "/D", "Y"]);
            let _ = quiet("icacls", &[text, "/grant", "*S-1-5-32-544:F", "/T", "/C", "/Q"]);
            let freed = clean_files(chore, places, now);
            if folder.exists() {
                Err(io::Error::other("Windows.old is still there"))
            } else {
                Ok(freed)
            }
        }
        _ => Ok(clean_files(chore, places, now)),
    }
}

pub fn elevated_params(chores: &[Chore], report: &Path) -> Option<String> {
    let report = report.to_str()?;
    if report.contains('"') || chores.is_empty() {
        return None;
    }
    let slugs: Vec<&str> = chores.iter().map(|c| c.slug()).collect();
    Some(format!("{ELEVATED_ARG} {} \"{report}\"", slugs.join(",")))
}

pub fn run_from_args(args: impl IntoIterator<Item = String>) -> Option<i32> {
    let args: Vec<String> = args.into_iter().collect();
    if args.get(1).map(String::as_str) != Some(ELEVATED_ARG) {
        return None;
    }
    let (Some(list), Some(report)) = (args.get(2), args.get(3)) else {
        return Some(2);
    };
    let report = PathBuf::from(report);
    let named_right = report
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with(REPORT_PREFIX) && n.ends_with(".txt"));
    if !named_right {
        return Some(2);
    }
    let chores: Vec<Chore> = list.split(',').filter_map(Chore::from_slug).collect();
    let places = Places::current();
    let lines: String = chores
        .iter()
        .map(|&chore| match run(chore, &places) {
            Ok(bytes) => format!("{}\tok\t{bytes}\n", chore.slug()),
            Err(_) => format!("{}\tfail\n", chore.slug()),
        })
        .collect();
    let written = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&report)
        .and_then(|mut f| f.write_all(lines.as_bytes()));
    Some(if written.is_ok() { 0 } else { 1 })
}

pub fn parse_report(text: &str) -> Vec<(Chore, Option<u64>)> {
    text.lines()
        .filter_map(|line| {
            let mut cols = line.trim_end_matches('\r').split('\t');
            let chore = Chore::from_slug(cols.next()?)?;
            let bytes = match cols.next()? {
                "ok" => Some(cols.next().and_then(|b| b.parse().ok()).unwrap_or(0)),
                _ => None,
            };
            Some((chore, bytes))
        })
        .collect()
}

pub fn declined(error: &io::Error) -> bool {
    error.raw_os_error() == Some(CANCELLED_BY_USER)
}

pub fn run_as_admin(chores: &[Chore]) -> io::Result<Vec<(Chore, Option<u64>)>> {
    let exe = std::env::current_exe()?;
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let report =
        std::env::temp_dir().join(format!("{REPORT_PREFIX}{}-{stamp}.txt", std::process::id()));
    let params = elevated_params(chores, &report).ok_or(io::ErrorKind::InvalidInput)?;
    let exe = exe.to_str().ok_or(io::ErrorKind::InvalidInput)?;
    crate::platform::run_elevated(exe, &params)?;
    let text = fs::read_to_string(&report).unwrap_or_default();
    let _ = fs::remove_file(&report);
    let mut results = parse_report(&text);
    for &chore in chores {
        if !results.iter().any(|(c, _)| *c == chore) {
            results.push((chore, None));
        }
    }
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(path: &Path, bytes: usize) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![7u8; bytes]).unwrap();
    }

    #[test]
    fn slugs_round_trip_and_defaults_are_safe() {
        for chore in Chore::ALL {
            assert_eq!(Chore::from_slug(chore.slug()), Some(chore));
        }
        assert!(!Chore::OldWindows.picked_by_default());
        assert!(!Chore::RestorePoints.picked_by_default());
        assert!(Chore::OldWindows.warning().is_some());
        assert!(!Chore::DnsCache.needs_admin());
        assert_eq!(Chore::from_slug("rm -rf"), None);
    }

    #[test]
    fn cleans_only_inside_the_known_folders() {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::under(dir.path());
        let w = &places.windows;
        put(
            &w.join("SoftwareDistribution/Download/abc/update.cab"),
            5000,
        );
        put(
            &w.join("SoftwareDistribution/DataStore/DataStore.edb"),
            5000,
        );
        put(&w.join("Temp/x.tmp"), 3000);
        put(&w.join("MEMORY.DMP"), 4000);
        put(&w.join("Minidump/1.dmp"), 2000);
        put(&w.join("Logs/CBS/old.log"), 2000);
        put(&w.join("Logs/CBS/new.log"), 2000);
        put(&w.join("Logs/CBS/keep.txt"), 2000);
        put(
            &places
                .program_data
                .join("Microsoft/Windows/WER/ReportArchive/r/Report.wer"),
            1000,
        );
        put(&dir.path().join("Windows.old/Windows/x.dll"), 6000);

        let later = SystemTime::now() + Duration::from_secs(8 * 86_400);
        let now = SystemTime::now();
        assert!(measure(Chore::UpdateCache, &places).bytes.unwrap() >= 5000);
        assert!(measure(Chore::OldWindows, &places).present);

        assert!(clean_files(Chore::UpdateCache, &places, now) >= 5000);
        assert!(w.join("SoftwareDistribution/Download").is_dir());
        assert!(!w.join("SoftwareDistribution/Download/abc").exists());
        assert!(
            w.join("SoftwareDistribution/DataStore/DataStore.edb")
                .exists()
        );

        clean_files(Chore::CrashDumps, &places, now);
        assert!(!w.join("MEMORY.DMP").exists());
        assert!(!w.join("Minidump/1.dmp").exists());

        clean_files(Chore::SystemLogs, &places, now);
        assert!(w.join("Logs/CBS/old.log").exists());
        clean_files(Chore::SystemLogs, &places, later);
        assert!(!w.join("Logs/CBS/old.log").exists());
        assert!(w.join("Logs/CBS/keep.txt").exists());
        assert!(
            !places
                .program_data
                .join("Microsoft/Windows/WER/ReportArchive/r")
                .exists()
        );

        clean_files(Chore::OldWindows, &places, now);
        assert!(!dir.path().join("Windows.old").exists());
        assert!(!measure(Chore::OldWindows, &places).present);
        assert!(w.join("Temp/x.tmp").exists());
    }

    #[test]
    fn elevated_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let report = dir.path().join("purged-maintain-1-2.txt");
        let params = elevated_params(&[Chore::SystemTemp, Chore::DnsCache], &report).unwrap();
        assert!(params.starts_with("--purged-maintain system-temp,dns-cache \""));
        assert_eq!(elevated_params(&[], &report), None);
        assert_eq!(
            elevated_params(&[Chore::SystemTemp], Path::new("C:\\a\"b.txt")),
            None
        );

        assert_eq!(run_from_args(["cleaner".to_string()]), None);
        let bad = dir.path().join("evil.txt");
        let args = [
            "cleaner".to_string(),
            ELEVATED_ARG.to_string(),
            "system-temp".to_string(),
            bad.to_string_lossy().into_owned(),
        ];
        assert_eq!(run_from_args(args), Some(2));
        assert!(!bad.exists());

        assert_eq!(
            parse_report("system-temp\tok\t1200\r\nold-windows\tfail\nnope\tok\t1\n"),
            vec![(Chore::SystemTemp, Some(1200)), (Chore::OldWindows, None)]
        );
    }
}
