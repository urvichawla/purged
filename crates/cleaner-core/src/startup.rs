use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::SystemTime;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartupDir {
    pub path: PathBuf,
    pub removable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StartupKind {
    LoginItem,
    AlwaysOn,
    Scheduled,
    OnDemand,
}

impl StartupKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::LoginItem => "Opens at login",
            Self::AlwaysOn => "Always running",
            Self::Scheduled => "Runs on a schedule",
            Self::OnDemand => "Starts when asked",
        }
    }

    pub fn explain(self) -> &'static str {
        match self {
            Self::LoginItem => "Login item. Starts every time you sign in.",
            Self::AlwaysOn => "Background service. Starts at login and restarts if it quits.",
            Self::Scheduled => "Background task. Wakes up on a timer, does its job and stops.",
            Self::OnDemand => "Background service. Sleeps until its app or the system needs it.",
        }
    }

    pub fn is_login(self) -> bool {
        self == Self::LoginItem
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum StartupSource {
    #[default]
    LaunchAgent,
    Approved {
        key: String,
        value: String,
    },
    Task {
        folder: String,
        name: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartupItem {
    pub name: String,
    pub detail: String,
    pub path: PathBuf,
    pub removable: bool,
    pub at_login: bool,
    pub turned_off: bool,
    pub kind: StartupKind,
    pub program: Option<PathBuf>,
    pub source: StartupSource,
}

const SECURITY: &[&str] = &[
    "crowdstrike",
    "sentinelone",
    "jamf",
    "kandji",
    "sophos",
    "mcafee",
    "symantec",
    "norton",
    "malwarebytes",
    "bitdefender",
    "eset",
    "intune",
    "mosyle",
    "addigy",
    "1password",
    "bitwarden",
];
const HARDWARE: &[&str] = &[
    "logitech",
    "logioptions",
    "optionsplus",
    "driver",
    "audio",
    "mouse",
    "keyboard",
    "displaylink",
    "wacom",
    "printer",
    "scanner",
    "vpn",
    "tunnel",
    "wireguard",
    "tailscale",
    "cisco",
    "globalprotect",
    "karabiner",
];

const INSTALL_ROOTS: &[&str] = &[
    "program files",
    "program files (x86)",
    "programs",
    "local",
    "roaming",
    "programdata",
];

impl StartupItem {
    pub fn can_turn_off(&self) -> bool {
        self.source != StartupSource::LaunchAgent
    }

    pub fn owner(&self) -> Option<String> {
        if let Some(app) = self.program.as_deref().and_then(|p| {
            p.ancestors()
                .find(|a| a.extension().is_some_and(|e| e == "app"))
        }) {
            return app.file_stem().map(|s| s.to_string_lossy().into_owned());
        }
        if let Some(program) = &self.program {
            let text = program.to_string_lossy().replace('/', "\\");
            let parts: Vec<&str> = text.split('\\').collect();
            if let Some(i) = parts
                .iter()
                .position(|p| INSTALL_ROOTS.contains(&p.to_lowercase().as_str()))
                && let Some(next) = parts[i + 1..parts.len().saturating_sub(1).max(i + 1)]
                    .iter()
                    .find(|n| !n.is_empty() && !n.eq_ignore_ascii_case("common files"))
            {
                return Some((*next).to_string());
            }
        }
        let mut parts = self.detail.split('.');
        match (parts.next(), parts.next()) {
            (Some("com" | "org" | "net" | "io" | "us" | "de" | "co"), Some(vendor))
                if !vendor.is_empty() =>
            {
                let mut letters = vendor.chars();
                letters
                    .next()
                    .map(|first| first.to_uppercase().chain(letters).collect())
            }
            _ => None,
        }
    }

    pub fn reveal_target(&self) -> PathBuf {
        self.program
            .as_deref()
            .and_then(|p| {
                p.ancestors()
                    .find(|a| a.extension().is_some_and(|e| e == "app"))
                    .or(Some(p))
            })
            .filter(|p| p.exists())
            .map_or_else(|| self.path.clone(), Path::to_path_buf)
    }

    pub fn caution(&self) -> Option<&'static str> {
        let text = format!(
            "{} {} {}",
            self.detail,
            self.name,
            self.program
                .as_deref()
                .map(|p| p.display().to_string())
                .unwrap_or_default()
        )
        .to_lowercase();
        let words: Vec<&str> = text
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|w| !w.is_empty())
            .collect();
        let mentions = |list: &[&str]| {
            list.iter()
                .any(|needle| words.iter().any(|w| w.starts_with(needle)))
        };
        if self.detail.starts_with("com.apple.") || text.contains("/system/") {
            Some("Part of macOS. Removing it can break system features.")
        } else if mentions(SECURITY) {
            Some("Security or management software. Your company or antivirus may rely on it.")
        } else if mentions(HARDWARE) {
            Some(
                "Runs device or network software. A mouse, keyboard, audio device or VPN may stop working.",
            )
        } else if [
            "\\windows\\",
            "/windows/",
            "%windir%",
            "%systemroot%",
            "\\system32\\",
        ]
        .iter()
        .any(|w| text.contains(w))
        {
            Some("Part of Windows. Turning it off can break system features.")
        } else {
            None
        }
    }
}

fn dir(path: PathBuf, removable: bool) -> StartupDir {
    StartupDir { path, removable }
}

pub fn dirs(home: &Path) -> Vec<StartupDir> {
    if cfg!(target_os = "macos") {
        vec![
            dir(home.join("Library/LaunchAgents"), true),
            dir("/Library/LaunchAgents".into(), false),
            dir("/Library/LaunchDaemons".into(), false),
        ]
    } else if cfg!(target_os = "windows") {
        let roaming = std::env::var_os("APPDATA")
            .map_or_else(|| home.join("AppData\\Roaming"), PathBuf::from);
        let shared = std::env::var_os("ProgramData")
            .map_or_else(|| PathBuf::from("C:\\ProgramData"), PathBuf::from);
        let startup = "Microsoft\\Windows\\Start Menu\\Programs\\Startup";
        vec![
            dir(roaming.join(startup), true),
            dir(shared.join(startup), false),
        ]
    } else {
        vec![dir(home.join(".config/autostart"), true)]
    }
}

pub fn find(dirs: &[StartupDir]) -> Vec<StartupItem> {
    let mut items: Vec<StartupItem> = dirs
        .iter()
        .flat_map(|d| {
            fs::read_dir(&d.path)
                .into_iter()
                .flat_map(|entries| entries.flatten())
                .map(|e| e.path())
                .filter(|p| p.is_file() && !is_hidden(p))
                .map(|p| describe(&p, d.removable))
                .collect::<Vec<_>>()
        })
        .collect();
    items.sort_by_key(|i| (!i.removable, i.name.to_lowercase()));
    items
}

fn is_hidden(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|n| n.to_string_lossy().starts_with('.') || n == "desktop.ini")
}

fn describe(path: &Path, removable: bool) -> StartupItem {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let is_plist = path.extension().is_some_and(|e| e == "plist");
    if !is_plist {
        return StartupItem {
            name: stem.clone(),
            detail: path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or(stem),
            path: path.to_path_buf(),
            removable,
            at_login: true,
            turned_off: false,
            kind: StartupKind::LoginItem,
            program: None,
            source: StartupSource::LaunchAgent,
        };
    }
    let label = plist_value(path, "Label").unwrap_or_else(|| stem.clone());
    let program = plist_value(path, "Program").or_else(|| plist_value(path, "ProgramArguments.0"));
    let name = program
        .as_deref()
        .and_then(program_name)
        .unwrap_or_else(|| label_name(&label));
    let at_login = plist_value(path, "RunAtLoad").as_deref() == Some("true");
    let keep_alive = plist_value(path, "KeepAlive").is_some_and(|v| v != "false");
    let scheduled = plist_value(path, "StartInterval").is_some()
        || plist_value(path, "StartCalendarInterval").is_some();
    let kind = if keep_alive {
        StartupKind::AlwaysOn
    } else if at_login {
        StartupKind::LoginItem
    } else if scheduled {
        StartupKind::Scheduled
    } else {
        StartupKind::OnDemand
    };
    StartupItem {
        name,
        detail: label,
        path: path.to_path_buf(),
        removable,
        at_login,
        turned_off: plist_value(path, "Disabled").as_deref() == Some("true"),
        kind,
        program: program.map(PathBuf::from),
        source: StartupSource::LaunchAgent,
    }
}

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";
const FILETIME_FROM_UNIX: u64 = 11_644_473_600;

pub fn find_for(home: &Path) -> Vec<StartupItem> {
    if !cfg!(target_os = "windows") {
        return find(&dirs(home));
    }
    let mut items = Vec::new();
    for (hive, key, approved) in [
        ("HKCU", RUN, "Run"),
        ("HKLM", RUN, "Run"),
        ("HKLM", RUN32, "Run32"),
    ] {
        let key = format!("{hive}\\{key}");
        let approved = format!("{hive}\\{APPROVED}\\{approved}");
        for (value, command) in crate::platform::registry_values(&key) {
            if value.is_empty() {
                continue;
            }
            let off =
                crate::platform::registry_binary(&approved, &value).is_some_and(|b| is_off(&b));
            items.push(run_item(&key, &approved, &value, &command, off, &|name| {
                std::env::var(name).ok()
            }));
        }
    }
    for (dir, hive) in dirs(home).into_iter().zip(["HKCU", "HKLM"]) {
        let approved = format!("{hive}\\{APPROVED}\\StartupFolder");
        for path in fs::read_dir(&dir.path)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file() && !is_hidden(p))
        {
            let file = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let off =
                crate::platform::registry_binary(&approved, &file).is_some_and(|b| is_off(&b));
            items.push(StartupItem {
                name: path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                detail: "Startup folder".into(),
                path: path.clone(),
                removable: false,
                at_login: true,
                turned_off: off,
                kind: StartupKind::LoginItem,
                program: None,
                source: StartupSource::Approved {
                    key: approved.clone(),
                    value: file,
                },
            });
        }
    }
    items.extend(find_tasks());
    items.sort_by_key(|i| i.name.to_lowercase());
    items
}

pub fn is_off(state: &[u8]) -> bool {
    state.first().is_some_and(|b| b & 1 == 1)
}

pub fn approved_state(on: bool, now: SystemTime) -> Vec<u8> {
    let mut state = vec![if on { 0x02 } else { 0x03 }, 0, 0, 0];
    let stamp = if on {
        0
    } else {
        now.duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| (d.as_secs() + FILETIME_FROM_UNIX) * 10_000_000)
    };
    state.extend_from_slice(&stamp.to_le_bytes());
    state
}

pub fn expand_env(text: &str, lookup: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) if end > 0 => {
                let name = &after[..end];
                out.push_str(&rest[..start]);
                match lookup(name) {
                    Some(value) => out.push_str(&value),
                    None => out.push_str(&rest[start..start + end + 2]),
                }
                rest = &after[end + 1..];
            }
            _ => break,
        }
    }
    out.push_str(rest);
    out
}

pub fn run_item(
    key: &str,
    approved: &str,
    value: &str,
    command: &str,
    off: bool,
    lookup: &dyn Fn(&str) -> Option<String>,
) -> StartupItem {
    let program = crate::apps::split_command(command)
        .map(|(file, _)| PathBuf::from(expand_env(&file, lookup)));
    StartupItem {
        name: value.to_string(),
        detail: program
            .as_deref()
            .and_then(file_part)
            .unwrap_or_else(|| command.to_string()),
        path: PathBuf::from(format!("{key}\\{value}")),
        removable: false,
        at_login: true,
        turned_off: off,
        kind: StartupKind::LoginItem,
        program,
        source: StartupSource::Approved {
            key: approved.to_string(),
            value: value.to_string(),
        },
    }
}

fn find_tasks() -> Vec<StartupItem> {
    let script = "$ErrorActionPreference='SilentlyContinue'; [Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-ScheduledTask | Where-Object { $_.TaskPath -notlike '\\Microsoft\\*' } | ForEach-Object { $t=$_; $trig=(@($t.Triggers) | ForEach-Object { $_.CimClass.CimClassName }) -join ','; $exe=(@($t.Actions) | Where-Object { $_.Execute } | Select-Object -First 1).Execute; $t.TaskPath + [char]9 + $t.TaskName + [char]9 + [string]$t.State + [char]9 + [string]$t.Author + [char]9 + [string]$exe + [char]9 + $trig }";
    let Ok(output) = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .stderr(Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    parse_tasks(&String::from_utf8_lossy(&output.stdout), &|name| {
        std::env::var(name).ok()
    })
}

pub fn parse_tasks(text: &str, lookup: &dyn Fn(&str) -> Option<String>) -> Vec<StartupItem> {
    text.lines()
        .filter_map(|line| {
            let cols: Vec<&str> = line.trim_end_matches('\r').split('\t').collect();
            let [folder, name, state, author, exe, triggers] = cols[..] else {
                return None;
            };
            if name.is_empty() || !folder.starts_with('\\') {
                return None;
            }
            let triggers = triggers.to_lowercase();
            let kind = if triggers.contains("logon") || triggers.contains("boot") {
                StartupKind::LoginItem
            } else if ["time", "daily", "weekly", "monthly"]
                .iter()
                .any(|t| triggers.contains(t))
            {
                StartupKind::Scheduled
            } else {
                StartupKind::OnDemand
            };
            let program = (!exe.trim().is_empty())
                .then(|| PathBuf::from(expand_env(exe.trim().trim_matches('"'), lookup)));
            Some(StartupItem {
                name: name.to_string(),
                detail: program
                    .as_deref()
                    .and_then(file_part)
                    .or_else(|| (!author.is_empty()).then(|| author.to_string()))
                    .unwrap_or_else(|| "Scheduled task".into()),
                path: PathBuf::from(format!("Task Scheduler{folder}{name}")),
                removable: false,
                at_login: kind == StartupKind::LoginItem,
                turned_off: state.eq_ignore_ascii_case("disabled"),
                kind,
                program,
                source: StartupSource::Task {
                    folder: folder.to_string(),
                    name: name.to_string(),
                },
            })
        })
        .collect()
}

fn file_part(path: &Path) -> Option<String> {
    path.to_string_lossy()
        .rsplit(['\\', '/'])
        .next()
        .filter(|n| !n.is_empty())
        .map(str::to_string)
}

fn ps_quote(text: &str) -> Option<String> {
    (!text.chars().any(char::is_control)).then(|| format!("'{}'", text.replace('\'', "''")))
}

pub fn set_enabled(item: &StartupItem, on: bool) -> std::io::Result<()> {
    match &item.source {
        StartupSource::LaunchAgent => Err(std::io::ErrorKind::Unsupported.into()),
        StartupSource::Approved { key, value } => {
            crate::platform::registry_set_binary(key, value, &approved_state(on, SystemTime::now()))
        }
        StartupSource::Task { folder, name } => {
            let (Some(folder), Some(name)) = (ps_quote(folder), ps_quote(name)) else {
                return Err(std::io::ErrorKind::InvalidInput.into());
            };
            let verb = if on { "Enable" } else { "Disable" };
            let status = Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    &format!("{verb}-ScheduledTask -TaskPath {folder} -TaskName {name} -ErrorAction Stop | Out-Null"),
                ])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()?;
            if status.success() {
                Ok(())
            } else {
                Err(std::io::ErrorKind::PermissionDenied.into())
            }
        }
    }
}

fn program_name(program: &str) -> Option<String> {
    let path = Path::new(program);
    if let Some(app) = path
        .ancestors()
        .find(|a| a.extension().is_some_and(|e| e == "app"))
    {
        return app.file_stem().map(|s| s.to_string_lossy().into_owned());
    }
    path.file_name().map(|n| n.to_string_lossy().into_owned())
}

fn label_name(label: &str) -> String {
    label
        .rsplit('.')
        .find(|part| !part.is_empty() && !matches!(*part, "agent" | "plist" | "helper" | "daemon"))
        .unwrap_or(label)
        .to_string()
}

fn plist_value(path: &Path, key: &str) -> Option<String> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let output = Command::new("/usr/bin/plutil")
        .args(["-extract", key, "raw", "-o", "-"])
        .arg(path)
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let value = String::from_utf8(output.stdout).ok()?.trim().to_string();
    (output.status.success() && !value.is_empty()).then_some(value)
}

pub fn stop(path: &Path) {
    if !cfg!(target_os = "macos") || path.extension().is_none_or(|e| e != "plist") {
        return;
    }
    let uid = Command::new("/usr/bin/id")
        .arg("-u")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string());
    if let Some(uid) = uid {
        let _ = Command::new("/bin/launchctl")
            .arg("bootout")
            .arg(format!("gui/{uid}"))
            .arg(path)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

#[cfg(test)]
mod tests {
    fn env(name: &str) -> Option<String> {
        match name {
            "LOCALAPPDATA" => Some(r"C:\Users\sam\AppData\Local".into()),
            "windir" => Some(r"C:\Windows".into()),
            _ => None,
        }
    }

    #[test]
    fn startup_approved_bytes_match_task_manager() {
        assert!(!is_off(&[0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        assert!(!is_off(&[0x06, 0, 0, 0]));
        assert!(is_off(&[0x03, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8]));
        let off = approved_state(
            false,
            SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1),
        );
        assert_eq!(off.len(), 12);
        assert!(is_off(&off));
        assert_eq!(
            u64::from_le_bytes(off[4..].try_into().unwrap()),
            (FILETIME_FROM_UNIX + 1) * 10_000_000
        );
        assert_eq!(
            approved_state(true, SystemTime::now()),
            [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
        );
    }

    #[test]
    fn expands_known_variables_only() {
        assert_eq!(
            expand_env(r"%LOCALAPPDATA%\Discord\Update.exe", &env),
            r"C:\Users\sam\AppData\Local\Discord\Update.exe"
        );
        assert_eq!(expand_env("100% sure %NOPE% x", &env), "100% sure %NOPE% x");
    }

    #[test]
    fn run_entries_and_tasks_become_items() {
        let item = run_item(
            r"HKCU\Run",
            r"HKCU\Approved\Run",
            "Discord",
            r"%LOCALAPPDATA%\Discord\Update.exe --processStart Discord.exe",
            true,
            &env,
        );
        assert!(item.turned_off);
        assert!(item.can_turn_off());
        assert_eq!(item.detail, "Update.exe");
        assert_eq!(item.owner().as_deref(), Some("Discord"));
        assert_eq!(item.path, PathBuf::from(r"HKCU\Run\Discord"));
        assert_eq!(item.caution(), None);

        let health = run_item(
            "k",
            "a",
            "SecurityHealth",
            r"%windir%\system32\SecurityHealthSystray.exe",
            false,
            &env,
        );
        assert!(health.caution().is_some_and(|c| c.contains("Windows")));
        let logi = run_item(
            "k",
            "a",
            "Logitech Download Assistant",
            r"C:\Windows\system32\rundll32.exe LogiLDA.dll",
            false,
            &env,
        );
        assert!(logi.caution().is_some_and(|c| c.contains("device")));
        let adobe = run_item(
            "k",
            "a",
            "Adobe",
            r"C:\Program Files (x86)\Common Files\Adobe\ARM\AdobeARM.exe",
            false,
            &env,
        );
        assert_eq!(adobe.owner().as_deref(), Some("Adobe"));

        let tasks = parse_tasks(
            "\\\tUpdater Task\tReady\tAcme\tC:\\Program Files\\Acme\\up.exe\tMSFT_TaskLogonTrigger\r\n\
\\Vendor\\\tNightly\tDisabled\t\t\tMSFT_TaskDailyTrigger\r\n\
broken line\r\n",
            &env,
        );
        assert_eq!(tasks.len(), 2);
        assert_eq!(tasks[0].kind, StartupKind::LoginItem);
        assert_eq!(tasks[0].owner().as_deref(), Some("Acme"));
        assert!(!tasks[0].turned_off);
        assert_eq!(tasks[1].kind, StartupKind::Scheduled);
        assert!(tasks[1].turned_off);
        assert_eq!(
            tasks[1].source,
            StartupSource::Task {
                folder: r"\Vendor\".into(),
                name: "Nightly".into()
            }
        );
        assert_eq!(ps_quote("it's"), Some("'it''s'".into()));
        assert_eq!(ps_quote("a\nb"), None);
    }

    use super::*;

    #[test]
    fn lists_user_items_first_and_skips_hidden() {
        let tmp = tempfile::tempdir().unwrap();
        let user = tmp.path().join("user");
        let system = tmp.path().join("system");
        fs::create_dir_all(&user).unwrap();
        fs::create_dir_all(&system).unwrap();
        let plist = |id: &str, program: &str| {
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?><plist version=\"1.0\"><dict><key>Label</key><string>{id}</string><key>ProgramArguments</key><array><string>{program}</string></array><key>RunAtLoad</key><true/></dict></plist>"
            )
        };
        fs::write(
            user.join("com.acme.sync.plist"),
            plist(
                "com.acme.sync",
                "/Applications/Acme Sync.app/Contents/MacOS/sync",
            ),
        )
        .unwrap();
        fs::write(
            system.join("com.vendor.updater.plist"),
            plist("com.vendor.updater", "/usr/local/bin/updater"),
        )
        .unwrap();
        fs::write(user.join(".DS_Store"), b"x").unwrap();

        let items = find(&[dir(system, false), dir(user, true)]);
        assert_eq!(items.len(), 2);
        assert!(items[0].removable);
        if cfg!(target_os = "macos") {
            assert_eq!(items[0].name, "Acme Sync");
            assert_eq!(items[0].detail, "com.acme.sync");
            assert!(items[0].at_login);
            assert_eq!(items[1].name, "updater");
        }
    }

    #[test]
    fn owners_and_warnings() {
        let item = |label: &str, program: Option<&str>| StartupItem {
            name: "x".into(),
            detail: label.into(),
            path: "/tmp/x.plist".into(),
            removable: true,
            at_login: true,
            turned_off: false,
            kind: StartupKind::LoginItem,
            program: program.map(PathBuf::from),
            source: StartupSource::LaunchAgent,
        };
        let sync = item(
            "com.acme.sync",
            Some("/Applications/Acme Sync.app/Contents/MacOS/sync"),
        );
        assert_eq!(sync.owner().as_deref(), Some("Acme Sync"));
        assert_eq!(sync.caution(), None);
        assert_eq!(
            item("com.google.keystone", None).owner().as_deref(),
            Some("Google")
        );
        assert!(item("com.apple.thing", None).caution().is_some());
        assert!(item("com.logi.optionsplus.agent", None).caution().is_some());
        assert!(item("com.crowdstrike.falcon", None).caution().is_some());
        assert_eq!(item("us.zoom.updater.login.check", None).caution(), None);
    }

    #[test]
    fn names_from_labels() {
        assert_eq!(label_name("com.google.keystone.agent"), "keystone");
        assert_eq!(label_name("homebrew.mxcl.redis"), "redis");
    }
}
