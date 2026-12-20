use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rayon::prelude::*;

use crate::apps::{AppKind, InstalledApp};

pub const UNUSED_AFTER: Duration = Duration::from_secs(182 * 86_400);
const USER_ASSIST: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\UserAssist";
const PROGRAM_FOLDERS: &[(&str, &str, &str)] = &[
    (
        "{6d809377-6af0-444b-8957-a3773f02200e}",
        "ProgramFiles",
        r"C:\Program Files",
    ),
    (
        "{7c5a40ef-a0fb-4bfc-874a-c0f2e0b9fa8e}",
        "ProgramFiles(x86)",
        r"C:\Program Files (x86)",
    ),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Launch {
    pub what: String,
    pub at: SystemTime,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LastUsed {
    pub at: SystemTime,
    pub seen_opening: bool,
}

impl InstalledApp {
    pub fn unused_for(&self, now: SystemTime) -> Option<Duration> {
        if self.note.is_some() {
            return None;
        }
        let since = self.last_used?.at.max(self.installed.unwrap_or(UNIX_EPOCH));
        now.duration_since(since)
            .ok()
            .filter(|idle| *idle >= UNUSED_AFTER)
    }
}

pub fn fill(apps: &mut [InstalledApp]) {
    let now = SystemTime::now();
    let records = if cfg!(target_os = "macos") {
        spotlight(apps)
    } else {
        let launches = launches();
        apps.iter().map(|app| last_launch(app, &launches)).collect()
    };
    let running = running();
    apps.par_iter_mut()
        .zip(records)
        .for_each(|(app, recorded)| {
            let open = running.iter().any(|p| p.starts_with(&app.path));
            let data = app
                .leftovers
                .iter()
                .filter_map(|left| newest(&left.path))
                .max();
            let at = if open { Some(now) } else { recorded.max(data) };
            app.last_used = at.map(|at| LastUsed {
                at: at.min(now),
                seen_opening: open || recorded.is_some(),
            });
        });
}

fn newest(path: &Path) -> Option<SystemTime> {
    let meta = fs::symlink_metadata(path).ok()?;
    let own = meta.modified().ok();
    if !meta.is_dir() {
        return own;
    }
    let children: Vec<PathBuf> = fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name() != ".DS_Store")
        .map(|e| e.path())
        .collect();
    children
        .par_iter()
        .filter_map(|child| newest(child))
        .max()
        .max(own)
}

fn running() -> Vec<PathBuf> {
    if !cfg!(target_os = "macos") {
        return Vec::new();
    }
    let Ok(output) = Command::new("/bin/ps")
        .args(["-axo", "comm="])
        .stderr(Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|line| PathBuf::from(line.trim()))
        .collect()
}

fn spotlight(apps: &[InstalledApp]) -> Vec<Option<SystemTime>> {
    let unknown = || vec![None; apps.len()];
    if apps.is_empty() {
        return Vec::new();
    }
    let Ok(output) = Command::new("/usr/bin/mdls")
        .args(["-raw", "-name", "kMDItemLastUsedDate"])
        .args(apps.iter().map(|a| &a.path))
        .stderr(Stdio::null())
        .output()
    else {
        return unknown();
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let dates: Vec<Option<SystemTime>> = text.split('\0').map(parse_date).collect();
    if output.status.success() && dates.len() == apps.len() {
        dates
    } else {
        unknown()
    }
}

fn parse_date(text: &str) -> Option<SystemTime> {
    let mut parts = text.split_whitespace();
    let (date, time) = (parts.next()?, parts.next()?);
    let numbers = |text: &str, by: char| -> Option<[i64; 3]> {
        let found: Vec<i64> = text
            .split(by)
            .map(str::parse)
            .collect::<Result<_, _>>()
            .ok()?;
        found.try_into().ok()
    };
    let [year, month, day] = numbers(date, '-')?;
    let [hour, minute, second] = numbers(time, ':')?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let shifted = if month <= 2 { year - 1 } else { year };
    let era = shifted.div_euclid(400);
    let of_era = shifted.rem_euclid(400);
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468;
    let seconds = days * 86_400 + hour * 3_600 + minute * 60 + second;
    Some(UNIX_EPOCH + Duration::from_secs(u64::try_from(seconds).ok()?))
}

fn launches() -> Vec<Launch> {
    crate::platform::registry_subkeys(USER_ASSIST)
        .into_iter()
        .flat_map(|key| crate::platform::registry_binaries(&format!("{key}\\Count")))
        .filter_map(|(name, data)| parse_launch(&name, &data))
        .collect()
}

pub fn parse_launch(name: &str, data: &[u8]) -> Option<Launch> {
    const TO_UNIX: u64 = 11_644_473_600;
    let ticks = u64::from_le_bytes(data.get(60..68)?.try_into().ok()?);
    let seconds = (ticks / 10_000_000)
        .checked_sub(TO_UNIX)
        .filter(|s| *s > 0)?;
    let turned: String = name
        .chars()
        .map(|c| match c {
            'a'..='z' => char::from((c as u8 - b'a' + 13) % 26 + b'a'),
            'A'..='Z' => char::from((c as u8 - b'A' + 13) % 26 + b'A'),
            other => other,
        })
        .collect();
    let mut what = turned.to_lowercase();
    for (id, variable, fallback) in PROGRAM_FOLDERS {
        if let Some(rest) = what.strip_prefix(id) {
            let folder = std::env::var(variable).unwrap_or_else(|_| (*fallback).into());
            what = format!("{}{rest}", folder.to_lowercase());
            break;
        }
    }
    Some(Launch {
        what,
        at: UNIX_EPOCH + Duration::from_secs(seconds),
    })
}

pub fn last_launch(app: &InstalledApp, launches: &[Launch]) -> Option<SystemTime> {
    let name = app.name.to_lowercase();
    let folder = app.path.to_string_lossy().to_lowercase();
    let folder = folder.trim_end_matches('\\');
    let own_folder = folder.matches('\\').count() >= 2 && folder.contains(":\\");
    launches
        .iter()
        .filter(|launch| match &app.kind {
            AppKind::Store { family, .. } => launch
                .what
                .strip_prefix(&family.to_lowercase())
                .is_some_and(|rest| rest.starts_with('!')),
            _ => {
                let inside = own_folder
                    && launch
                        .what
                        .strip_prefix(folder)
                        .is_some_and(|rest| rest.starts_with('\\'));
                let shortcut = launch
                    .what
                    .rsplit('\\')
                    .next()
                    .and_then(|file| file.strip_suffix(".lnk"))
                    .is_some_and(|stem| stem == name);
                inside || shortcut
            }
        })
        .map(|launch| launch.at)
        .max()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use crate::apps::Leftover;

    const DAY: u64 = 86_400;

    fn app(name: &str, path: &str, kind: AppKind) -> InstalledApp {
        InstalledApp {
            name: name.into(),
            bundle_id: None,
            path: path.into(),
            bytes: 1,
            icon: None,
            leftovers: Vec::new(),
            uninstaller: None,
            installed: None,
            last_used: None,
            kind,
            note: None,
        }
    }

    fn rot(text: &str) -> String {
        text.chars()
            .map(|c| match c {
                'a'..='m' | 'A'..='M' => char::from(c as u8 + 13),
                'n'..='z' | 'N'..='Z' => char::from(c as u8 - 13),
                other => other,
            })
            .collect()
    }

    fn launch(what: &str, seconds: u64) -> Launch {
        let mut data = vec![0u8; 72];
        data[60..68].copy_from_slice(&((seconds + 11_644_473_600) * 10_000_000).to_le_bytes());
        parse_launch(&rot(what), &data).unwrap()
    }

    #[test]
    fn reads_spotlight_dates() {
        let at = |s| Some(UNIX_EPOCH + Duration::from_secs(s));
        assert_eq!(parse_date("1970-01-02 00:00:01 +0000"), at(86_401));
        assert_eq!(parse_date("2024-02-29 12:30:15 +0000"), at(1_709_209_815));
        assert_eq!(parse_date("(null)"), None);
        assert_eq!(parse_date("2024-99-29 12:30:15 +0000"), None);
    }

    #[test]
    fn matches_windows_launches_to_apps() {
        let launches = [
            launch(r"C:\Users\sam\AppData\Local\Discord\app\Discord.exe", 1_000),
            launch(
                r"{6D809377-6AF0-444B-8957-A3773F02200E}\7-Zip\7zFM.exe",
                2_000,
            ),
            launch(r"{A77F5D77-2E2B-44C3-A6A2-ABA601054A51}\Spotify.lnk", 3_000),
            launch("Sam.Notes_abc123!App", 4_000),
        ];
        let program =
            |name: &str, path: &str| app(name, path, AppKind::Program { key: "k".into() });
        let at = |s| Some(UNIX_EPOCH + Duration::from_secs(s));
        let discord = program("Discord", r"C:\Users\sam\AppData\Local\Discord");
        assert_eq!(last_launch(&discord, &launches), at(1_000));
        if std::env::var("ProgramFiles").is_err() {
            let zip = program("7-Zip 24", r"C:\Program Files\7-Zip\");
            assert_eq!(last_launch(&zip, &launches), at(2_000));
        }
        let spotify = program("Spotify", "registry-key");
        assert_eq!(last_launch(&spotify, &launches), at(3_000));
        let store = app(
            "Notes",
            r"C:\Program Files\WindowsApps\x",
            AppKind::Store {
                package: "p".into(),
                family: "Sam.Notes_abc123".into(),
            },
        );
        assert_eq!(last_launch(&store, &launches), at(4_000));
        assert_eq!(
            last_launch(
                &program("Disc", r"C:\Users\sam\AppData\Local\Disc"),
                &launches
            ),
            None
        );
        assert_eq!(last_launch(&program("Odd", r"C:\"), &launches), None);
        assert!(parse_launch("k", &[0; 72]).is_none());
        assert!(parse_launch("k", &[0; 8]).is_none());
    }

    #[test]
    fn only_calls_an_app_unused_with_proof() {
        let now = SystemTime::now();
        let ago = |days: u64| Some(now - Duration::from_secs(days * DAY));
        let used = |days: u64| {
            ago(days).map(|at| LastUsed {
                at,
                seen_opening: true,
            })
        };
        let mut one = app("One", "/x/One.app", AppKind::Bundle);
        assert_eq!(one.unused_for(now), None);
        one.installed = ago(900);
        assert_eq!(one.unused_for(now), None);
        one.last_used = used(300);
        assert_eq!(one.unused_for(now), Some(Duration::from_secs(300 * DAY)));
        one.installed = ago(20);
        assert_eq!(one.unused_for(now), None);
        one.installed = ago(900);
        one.last_used = used(30);
        assert_eq!(one.unused_for(now), None);
        one.last_used = used(300);
        one.note = Some("shared");
        assert_eq!(one.unused_for(now), None);
    }

    #[cfg(unix)]
    #[test]
    fn an_apps_own_data_shows_when_it_was_used() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("Application Support/Thing");
        fs::create_dir_all(data.join("deep/er")).unwrap();
        let file = data.join("deep/er/state.json");
        fs::write(&file, "x").unwrap();
        let old = SystemTime::now() - Duration::from_secs(400 * DAY);
        let recent = SystemTime::now() - Duration::from_secs(10 * DAY);
        for path in [data.clone(), data.join("deep"), data.join("deep/er")] {
            fs::File::open(path).unwrap().set_modified(old).unwrap();
        }
        let file = fs::File::options().write(true).open(&file).unwrap();
        file.set_modified(recent).unwrap();
        let mut thing = app("Thing", "/nowhere/Thing.app", AppKind::Bundle);
        thing.leftovers = vec![Leftover {
            path: data,
            bytes: 1,
        }];
        let mut apps = [thing];
        fill(&mut apps);
        assert!(apps[0].last_used.unwrap().at > old + Duration::from_secs(300 * DAY));
        assert!(apps[0].last_used.unwrap().at < SystemTime::now() - Duration::from_secs(9 * DAY));
        file.set_modified(old).unwrap();
        fill(&mut apps);
        assert!(apps[0].unused_for(SystemTime::now()).is_some());
    }
}
