use std::path::{Path, PathBuf};

use crate::disk::Os;

const MAC_SYSTEM: &[&str] = &["/System", "/Library", "/usr", "/bin", "/sbin", "/cores"];
const MAC_ANYWHERE: &[&str] = &[
    ".Spotlight-V100",
    ".fseventsd",
    ".DocumentRevisions-V100",
    ".Trashes",
    ".MobileBackups",
];
const WINDOWS_ANYWHERE: &[&str] = &[
    "system volume information",
    "$recycle.bin",
    "$winreagent",
    "$windows.~bt",
    "$windows.~ws",
];
const WINDOWS_ROOT: &[&str] = &[
    "windows",
    "program files",
    "program files (x86)",
    "programdata",
    "recovery",
    "boot",
    "pagefile.sys",
    "hiberfil.sys",
    "swapfile.sys",
    "dumpstack.log.tmp",
];

fn windows_dir() -> PathBuf {
    std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from)
}

pub fn is_protected(path: &Path) -> bool {
    protected_on(path, Os::current(), &windows_dir())
}

pub fn is_off_limits(path: &Path) -> bool {
    off_limits_on(path, Os::current(), &windows_dir())
}

fn windows_parts(path: &Path) -> String {
    let text = path.to_string_lossy().replace('/', "\\").to_lowercase();
    text.strip_prefix(r"\\?\").unwrap_or(&text).to_string()
}

pub fn off_limits_on(path: &Path, os: Os, windows_dir: &Path) -> bool {
    match os {
        Os::Windows => {
            let text = windows_parts(path);
            let windows = windows_dir.to_string_lossy().to_lowercase();
            text == windows
                || text.starts_with(&format!("{windows}\\"))
                || text.split('\\').any(|p| WINDOWS_ANYWHERE.contains(&p))
        }
        _ => path
            .components()
            .any(|c| MAC_ANYWHERE.iter().any(|name| c.as_os_str() == *name)),
    }
}

pub fn protected_on(path: &Path, os: Os, windows_dir: &Path) -> bool {
    if off_limits_on(path, os, windows_dir) {
        return true;
    }
    match os {
        Os::Windows => {
            let text = windows_parts(path);
            let parts: Vec<&str> = text.split('\\').filter(|p| !p.is_empty()).collect();
            parts.len() >= 2 && parts[0].ends_with(':') && WINDOWS_ROOT.contains(&parts[1])
        }
        _ => MAC_SYSTEM.iter().any(|root| path.starts_with(root)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn windows(path: &str) -> bool {
        protected_on(Path::new(path), Os::Windows, Path::new(r"C:\WINDOWS"))
    }

    #[test]
    fn only_hidden_system_folders_are_off_limits_for_scans() {
        let off = |p: &str| off_limits_on(Path::new(p), Os::Windows, Path::new(r"C:\Windows"));
        assert!(off(r"C:\Windows\WinSxS"));
        assert!(off(r"D:\System Volume Information"));
        assert!(!off(r"C:\Program Files\App"));
        assert!(!off(r"C:\Users\sam\AppData"));
    }

    fn mac(path: &str) -> bool {
        protected_on(Path::new(path), Os::Mac, Path::new(""))
    }

    #[test]
    fn windows_system_places_are_protected() {
        assert!(windows(r"C:\Windows\System32\drivers\etc\hosts"));
        assert!(windows(r"c:\windows"));
        assert!(windows(r"C:\Program Files\App\app.exe"));
        assert!(windows(r"D:\Program Files (x86)\Game\game.exe"));
        assert!(windows(r"C:\pagefile.sys"));
        assert!(windows(r"E:\System Volume Information\x"));
        assert!(windows(r"D:\$Recycle.Bin\S-1-5\$R1.txt"));
        assert!(windows(r"\\?\C:\Windows\Temp\a.tmp"));
    }

    #[test]
    fn windows_user_files_are_not_protected() {
        assert!(!windows(r"C:\Users\sam\Videos\holiday.mp4"));
        assert!(!windows(r"C:\Users\sam\AppData\Local\Temp\setup.tmp"));
        assert!(!windows(r"D:\Games\Windows Backup.zip"));
        assert!(!windows(r"D:\Media\Program Files List.txt"));
    }

    #[test]
    fn mac_system_places_are_protected() {
        assert!(mac("/System/Library/Kernels/kernel"));
        assert!(mac("/Library/LaunchDaemons/x.plist"));
        assert!(mac("/usr/bin/zip"));
        assert!(mac("/Volumes/Backup/.Spotlight-V100/Store"));
        assert!(!mac("/Users/sam/Library/Caches/com.app"));
        assert!(!mac("/Applications/Notely.app"));
        assert!(!mac("/Volumes/Backup/Movies/trip.mov"));
    }
}
