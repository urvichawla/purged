use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use sha2::{Digest, Sha256};

pub const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

pub const BUILD: &str = if cfg!(target_os = "windows") {
    "-windows-x64.exe"
} else {
    "-macos.dmg"
};
const STAGED: &str = "Purged-update";
const REPLACED: &str = "Purged-old";
const POLL: Duration = Duration::from_millis(60);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32, pub u32);

impl Version {
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let mut parts = text.strip_prefix('v').unwrap_or(text).split('.');
        let mut next = || parts.next()?.parse().ok();
        let version = Self(next()?, next()?, next()?);
        parts.next().is_none().then_some(version)
    }

    pub fn current() -> Self {
        Self::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Self(0, 0, 0))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    pub bytes: u64,
    pub page: String,
    url: String,
    sha256: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    Offline,
    Refused,
    NoBuild,
    Damaged,
    NoSpace,
    Blocked,
    Cancelled,
}

impl Fault {
    pub fn message(self) -> &'static str {
        match self {
            Self::Offline => "Couldn't reach GitHub. Check your internet and try again.",
            Self::Refused => "GitHub didn't give an answer. Try again in a few minutes.",
            Self::NoBuild => "The newest release has no download for this computer yet.",
            Self::Damaged => "The download didn't match the release, so it was thrown away.",
            Self::NoSpace => "There isn't enough free space for the update.",
            Self::Blocked => "Purged isn't allowed to replace itself in this folder.",
            Self::Cancelled => "The update was cancelled.",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Source {
    feed: String,
    files: String,
    protocols: &'static str,
}

impl Source {
    pub fn github() -> Self {
        let name = REPOSITORY.trim_start_matches("https://github.com/");
        Self {
            feed: format!("https://api.github.com/repos/{name}/releases/latest"),
            files: format!("{REPOSITORY}/releases/download/"),
            protocols: "=https",
        }
    }

    pub fn folder(dir: &Path) -> Self {
        let path = dir.display().to_string().replace('\\', "/");
        let base = format!(
            "file://{}{}/",
            if path.starts_with('/') { "" } else { "/" },
            path.replace(' ', "%20")
        );
        Self {
            feed: format!("{base}latest.json"),
            files: base,
            protocols: "=file",
        }
    }

    pub fn current() -> Self {
        if cfg!(debug_assertions)
            && let Some(dir) = std::env::var_os("CLEANER_UPDATES")
        {
            return Self::folder(Path::new(&dir));
        }
        Self::github()
    }

    pub fn file_url(&self, name: &str) -> String {
        format!("{}{name}", self.files)
    }

    fn curl(&self) -> Command {
        let program = if cfg!(windows) {
            PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()))
                .join("System32")
                .join("curl.exe")
        } else {
            PathBuf::from("/usr/bin/curl")
        };
        let mut command = quiet(program);
        command
            .args(["-q", "--fail", "--silent", "--location"])
            .args(["--proto", self.protocols, "--proto-redir", self.protocols])
            .args(["--connect-timeout", "15", "--user-agent", crate::APP_NAME]);
        command
    }
}

fn quiet(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut command = Command::new(program);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

fn curl_fault(code: Option<i32>) -> Fault {
    match code {
        Some(22) => Fault::Refused,
        Some(23) => Fault::NoSpace,
        _ => Fault::Offline,
    }
}

fn read_release(text: &[u8], source: &Source, build: &str) -> Result<Release, Fault> {
    let json: serde_json::Value = serde_json::from_slice(text).map_err(|_| Fault::Refused)?;
    let version = json["tag_name"]
        .as_str()
        .and_then(Version::parse)
        .ok_or(Fault::Refused)?;
    let asset = json["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|a| a["name"].as_str().is_some_and(|n| n.ends_with(build)))
        .ok_or(Fault::NoBuild)?;
    let url = asset["browser_download_url"]
        .as_str()
        .filter(|u| u.starts_with(&source.files))
        .ok_or(Fault::Damaged)?;
    let sha256 = asset["digest"]
        .as_str()
        .and_then(|d| d.strip_prefix("sha256:"))
        .filter(|d| d.len() == 64)
        .ok_or(Fault::Damaged)?;
    Ok(Release {
        version,
        bytes: asset["size"].as_u64().unwrap_or(0),
        page: json["html_url"]
            .as_str()
            .filter(|u| u.starts_with(REPOSITORY))
            .map_or_else(|| format!("{REPOSITORY}/releases"), str::to_string),
        url: url.to_string(),
        sha256: sha256.to_ascii_lowercase(),
    })
}

pub fn check(source: &Source, current: Version) -> Result<Option<Release>, Fault> {
    let output = source
        .curl()
        .args(["--max-time", "30"])
        .arg(&source.feed)
        .stdout(Stdio::piped())
        .output()
        .map_err(|_| Fault::Offline)?;
    if !output.status.success() {
        return Err(curl_fault(output.status.code()));
    }
    let newest = serde_json::from_slice::<serde_json::Value>(&output.stdout)
        .ok()
        .and_then(|json| Version::parse(json["tag_name"].as_str()?))
        .ok_or(Fault::Refused)?;
    if newest <= current {
        return Ok(None);
    }
    read_release(&output.stdout, source, BUILD).map(Some)
}

#[derive(Debug, Default)]
pub struct Live {
    done: AtomicU64,
    stop: AtomicBool,
}

impl Live {
    pub fn done(&self) -> u64 {
        self.done.load(Ordering::Relaxed)
    }

    pub fn cancel(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
}

pub fn work_dir() -> PathBuf {
    std::env::temp_dir().join("purged-update")
}

pub fn download(
    source: &Source,
    release: &Release,
    dir: &Path,
    live: &Live,
) -> Result<PathBuf, Fault> {
    if dir.exists() {
        fs::remove_dir_all(dir).map_err(|_| Fault::Blocked)?;
    }
    fs::create_dir_all(dir).map_err(|_| Fault::NoSpace)?;
    let file = dir.join(format!("Purged-{}{BUILD}", release.version));
    let mut child = source
        .curl()
        .args(["--speed-limit", "1", "--speed-time", "30", "--output"])
        .arg(&file)
        .arg(&release.url)
        .spawn()
        .map_err(|_| Fault::Offline)?;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if live.stopped() => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = fs::remove_dir_all(dir);
                return Err(Fault::Cancelled);
            }
            Ok(None) => std::thread::sleep(POLL),
            Err(_) => return Err(Fault::Offline),
        }
        if let Ok(meta) = fs::metadata(&file) {
            live.done.store(meta.len(), Ordering::Relaxed);
        }
    };
    if live.stopped() {
        let _ = fs::remove_dir_all(dir);
        return Err(Fault::Cancelled);
    }
    if !status.success() {
        let _ = fs::remove_dir_all(dir);
        return Err(curl_fault(status.code()));
    }
    if sha256(&file).ok().as_deref() != Some(release.sha256.as_str()) {
        let _ = fs::remove_dir_all(dir);
        return Err(Fault::Damaged);
    }
    live.done.store(release.bytes, Ordering::Relaxed);
    Ok(file)
}

fn sha256(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0; 1 << 16];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

pub fn installed_at() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    if cfg!(target_os = "macos") {
        return exe
            .ancestors()
            .nth(3)
            .filter(|p| p.extension().is_some_and(|e| e == "app"))
            .map(Path::to_path_buf);
    }
    (cfg!(windows) && !cfg!(debug_assertions)).then_some(exe)
}

struct Spots {
    staged: PathBuf,
    replaced: PathBuf,
}

impl Spots {
    fn beside(place: &Path) -> Option<Self> {
        let dir = place.parent()?;
        let kind = place.extension()?.to_str()?;
        Some(Self {
            staged: dir.join(format!(".{STAGED}.{kind}")),
            replaced: dir.join(format!(".{REPLACED}.{kind}")),
        })
    }
}

fn remove(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(_) => Ok(()),
    }
}

fn swap(place: &Path, spots: &Spots) -> Result<(), Fault> {
    remove(&spots.replaced).map_err(|_| Fault::Blocked)?;
    fs::rename(place, &spots.replaced).map_err(|_| Fault::Blocked)?;
    if fs::rename(&spots.staged, place).is_err() {
        let _ = fs::rename(&spots.replaced, place);
        return Err(Fault::Blocked);
    }
    let _ = remove(&spots.replaced);
    Ok(())
}

pub fn install(file: &Path, place: &Path, version: Version) -> Result<(), Fault> {
    let spots = Spots::beside(place).ok_or(Fault::Blocked)?;
    remove(&spots.staged).map_err(|_| Fault::Blocked)?;
    let staged = if place.extension().is_some_and(|e| e == "app") {
        stage_bundle(file, &spots.staged, version)
    } else {
        stage_file(file, &spots.staged)
    };
    let result = staged.and_then(|()| swap(place, &spots));
    let _ = remove(&spots.staged);
    result
}

pub fn sweep(place: &Path) {
    let Some(spots) = Spots::beside(place) else {
        return;
    };
    for _ in 0..20 {
        if remove(&spots.replaced).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn space_or_blocked(err: io::Error) -> Fault {
    match err.kind() {
        io::ErrorKind::StorageFull => Fault::NoSpace,
        _ => Fault::Blocked,
    }
}

fn stage_file(file: &Path, staged: &Path) -> Result<(), Fault> {
    fs::copy(file, staged).map(|_| ()).map_err(space_or_blocked)
}

fn ran(command: &mut Command) -> bool {
    command.status().is_ok_and(|s| s.success())
}

fn stage_bundle(dmg: &Path, staged: &Path, version: Version) -> Result<(), Fault> {
    fs::create_dir(staged).map_err(space_or_blocked)?;
    let mount = dmg.with_extension("mount");
    fs::create_dir_all(&mount).map_err(space_or_blocked)?;
    if !ran(quiet("/usr/bin/hdiutil")
        .args(["attach", "-nobrowse", "-readonly", "-noautoopen"])
        .arg("-mountpoint")
        .arg(&mount)
        .arg(dmg))
    {
        return Err(Fault::Damaged);
    }
    let app = mount.join(format!("{}.app", crate::APP_NAME));
    let found = app.is_dir();
    let copied = found && ran(quiet("/usr/bin/ditto").arg(&app).arg(staged));
    let _ = ran(quiet("/usr/bin/hdiutil")
        .args(["detach", "-force"])
        .arg(&mount));
    if !copied {
        return Err(if found {
            Fault::NoSpace
        } else {
            Fault::Damaged
        });
    }
    let info = staged.join("Contents").join("Info.plist");
    let genuine = plist_value(&info, "CFBundleIdentifier").as_deref() == Some(crate::APP_ID)
        && plist_value(&info, "CFBundleShortVersionString")
            .and_then(|v| Version::parse(&v))
            .is_some_and(|v| v == version)
        && ran(quiet("/usr/bin/codesign")
            .args(["--verify", "--deep", "--strict"])
            .arg(staged));
    if genuine { Ok(()) } else { Err(Fault::Damaged) }
}

fn plist_value(info: &Path, key: &str) -> Option<String> {
    let output = quiet("/usr/bin/plutil")
        .args(["-extract", key, "raw", "-o", "-"])
        .arg(info)
        .stdout(Stdio::piped())
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
}

pub fn keep_download(file: &Path, downloads: &Path) -> Result<PathBuf, Fault> {
    let name = file.file_name().ok_or(Fault::Blocked)?;
    let kept = downloads.join(name);
    fs::copy(file, &kept).map_err(space_or_blocked)?;
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(source: &Source, tag: &str, body: &[u8], digest: Option<&str>) -> String {
        let digest = digest.map_or_else(
            || {
                Sha256::digest(body)
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect()
            },
            str::to_string,
        );
        let name = format!("Purged{BUILD}");
        let url = source.file_url(&name);
        format!(
            r#"{{"tag_name":"{tag}","html_url":"{REPOSITORY}/releases/tag/{tag}","assets":[{{"name":"notes.txt"}},{{"name":"{name}","size":{},"digest":"sha256:{digest}","browser_download_url":"{url}"}}]}}"#,
            body.len()
        )
    }

    fn server(tag: &str, body: &[u8], digest: Option<&str>) -> (tempfile::TempDir, Source) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let root = PathBuf::from(root.display().to_string().trim_start_matches(r"\\?\"));
        let source = Source::folder(&root);
        fs::write(root.join(format!("Purged{BUILD}")), body).unwrap();
        fs::write(root.join("latest.json"), feed(&source, tag, body, digest)).unwrap();
        (dir, source)
    }

    #[test]
    fn versions_compare_by_number() {
        let v = |t| Version::parse(t).unwrap();
        assert!(v("v0.1.10") > v("0.1.9"));
        assert!(v("1.0.0") > v("0.99.99"));
        assert_eq!(v("v0.2.0").to_string(), "0.2.0");
        for odd in ["", "v1", "1.2", "1.2.3.4", "1.2.3-beta", "latest"] {
            assert_eq!(Version::parse(odd), None, "{odd}");
        }
        assert_eq!(Version::current().to_string(), env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn only_newer_releases_are_offered() {
        let (_dir, source) = server("v0.2.0", b"new app", None);
        let found = check(&source, Version(0, 1, 0)).unwrap().unwrap();
        assert_eq!(found.version, Version(0, 2, 0));
        assert_eq!(found.bytes, 7);
        assert_eq!(check(&source, Version(0, 2, 0)), Ok(None));
        assert_eq!(check(&source, Version(0, 3, 0)), Ok(None));
    }

    #[test]
    fn odd_releases_are_turned_down() {
        let source = Source::github();
        let good = feed(&source, "v9.0.0", b"x", None);
        assert!(read_release(good.as_bytes(), &source, BUILD).is_ok());
        let elsewhere = good.replace(&source.files, "https://example.com/");
        assert_eq!(
            read_release(elsewhere.as_bytes(), &source, BUILD),
            Err(Fault::Damaged)
        );
        let unsigned = good.replace("sha256:", "md5:");
        assert_eq!(
            read_release(unsigned.as_bytes(), &source, BUILD),
            Err(Fault::Damaged)
        );
        assert_eq!(
            read_release(good.as_bytes(), &source, "-linux"),
            Err(Fault::NoBuild)
        );
        assert_eq!(read_release(b"{}", &source, BUILD), Err(Fault::Refused));
        assert_eq!(read_release(b"oops", &source, BUILD), Err(Fault::Refused));
    }

    #[test]
    fn a_missing_feed_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        assert!(check(&Source::folder(dir.path()), Version(0, 1, 0)).is_err());
    }

    #[test]
    fn downloads_install_and_leave_nothing_behind() {
        let (_dir, source) = server("v0.2.0", b"new app", None);
        let release = check(&source, Version(0, 1, 0)).unwrap().unwrap();
        let home = tempfile::tempdir().unwrap();
        let work = home.path().join("work");
        let live = Live::default();
        let file = download(&source, &release, &work, &live).unwrap();
        assert_eq!(live.done(), 7);

        let apps = home.path().join("apps");
        fs::create_dir(&apps).unwrap();
        let place = apps.join("Purged.exe");
        fs::write(&place, b"old app").unwrap();
        install(&file, &place, release.version).unwrap();
        assert_eq!(fs::read(&place).unwrap(), b"new app");
        sweep(&place);
        assert_eq!(fs::read_dir(&apps).unwrap().count(), 1);

        let kept = keep_download(&file, &apps).unwrap();
        assert_eq!(fs::read(kept).unwrap(), b"new app");
    }

    #[test]
    fn a_changed_download_is_thrown_away() {
        let (_dir, source) = server("v0.2.0", b"new app", Some(&"0".repeat(64)));
        let release = check(&source, Version(0, 1, 0)).unwrap().unwrap();
        let home = tempfile::tempdir().unwrap();
        let work = home.path().join("work");
        assert_eq!(
            download(&source, &release, &work, &Live::default()),
            Err(Fault::Damaged)
        );
        assert!(!work.exists());
    }

    #[test]
    fn cancelling_removes_the_download() {
        let (_dir, source) = server("v0.2.0", b"new app", None);
        let release = check(&source, Version(0, 1, 0)).unwrap().unwrap();
        let home = tempfile::tempdir().unwrap();
        let work = home.path().join("work");
        let live = Live::default();
        live.cancel();
        assert_eq!(
            download(&source, &release, &work, &live),
            Err(Fault::Cancelled)
        );
        assert!(!work.exists());
    }

    #[test]
    fn a_failed_swap_keeps_the_old_app() {
        let home = tempfile::tempdir().unwrap();
        let place = home.path().join("Purged.exe");
        fs::write(&place, b"old app").unwrap();
        let spots = Spots::beside(&place).unwrap();
        assert_eq!(swap(&place, &spots), Err(Fault::Blocked));
        assert_eq!(fs::read(&place).unwrap(), b"old app");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_broken_dmg_keeps_the_old_app() {
        let home = tempfile::tempdir().unwrap();
        let dmg = home.path().join("bad.dmg");
        fs::write(&dmg, b"not a disk image").unwrap();
        let place = home.path().join("Purged.app");
        fs::create_dir_all(place.join("Contents")).unwrap();
        assert_eq!(install(&dmg, &place, Version(0, 2, 0)), Err(Fault::Damaged));
        assert!(place.join("Contents").is_dir());
        assert!(!home.path().join(".Purged-update.app").exists());
    }
}
