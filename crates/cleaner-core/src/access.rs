use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Granted,
    Missing,
    Unknown,
    NotNeeded,
}

pub fn full_disk_access(home: &Path) -> Access {
    if !cfg!(target_os = "macos") {
        return Access::NotNeeded;
    }
    probe(&[
        home.join("Library/Application Support/com.apple.TCC/TCC.db"),
        home.join("Library/Safari"),
        home.join("Library/Mail"),
    ])
}

pub fn probe(paths: &[PathBuf]) -> Access {
    let mut answer = Access::Unknown;
    for path in paths {
        let result = if path.is_dir() {
            fs::read_dir(path).map(|_| ())
        } else {
            fs::File::open(path).map(|_| ())
        };
        match result {
            Ok(()) => return Access::Granted,
            Err(e) if e.kind() == ErrorKind::PermissionDenied => answer = Access::Missing,
            Err(_) => {}
        }
    }
    answer
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn reads_blocked_readable_and_missing_paths() {
        let dir = tempfile::tempdir().unwrap();
        let blocked = dir.path().join("blocked");
        let open = dir.path().join("open.db");
        let missing = dir.path().join("missing");
        fs::create_dir(&blocked).unwrap();
        fs::set_permissions(&blocked, fs::Permissions::from_mode(0o000)).unwrap();
        fs::write(&open, b"x").unwrap();

        assert_eq!(probe(std::slice::from_ref(&missing)), Access::Unknown);
        assert_eq!(probe(&[missing.clone(), blocked.clone()]), Access::Missing);
        assert_eq!(probe(&[blocked.clone(), open]), Access::Granted);

        fs::set_permissions(&blocked, fs::Permissions::from_mode(0o755)).unwrap();
    }
}
