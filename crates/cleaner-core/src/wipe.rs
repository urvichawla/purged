use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use crate::platform::allocated_size;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wiped {
    pub bytes: u64,
    pub files: u64,
    pub in_use: u64,
}

impl Wiped {
    fn add(&mut self, other: Wiped) {
        self.bytes += other.bytes;
        self.files += other.files;
        self.in_use += other.in_use;
    }
}

pub fn delete_tree(path: &Path) -> Wiped {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return Wiped::default();
    };
    let kind = meta.file_type();
    if kind.is_symlink() {
        let removed = fs::remove_file(path).or_else(|_| fs::remove_dir(path));
        return Wiped {
            files: u64::from(removed.is_ok()),
            ..Wiped::default()
        };
    }
    if kind.is_file() {
        let bytes = allocated_size(&meta, || path.to_path_buf());
        return match remove_file(path) {
            Ok(()) => Wiped {
                bytes,
                files: 1,
                in_use: 0,
            },
            Err(_) => Wiped {
                in_use: 1,
                ..Wiped::default()
            },
        };
    }
    let mut total = Wiped::default();
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            total.add(delete_tree(&entry.path()));
        }
    }
    let _ = fs::remove_dir(path);
    total
}

fn remove_file(path: &Path) -> std::io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() == ErrorKind::PermissionDenied => {
            let mut permissions = fs::metadata(path)?.permissions();
            if !permissions.readonly() {
                return Err(e);
            }
            #[allow(clippy::permissions_set_readonly_false)]
            permissions.set_readonly(false);
            fs::set_permissions(path, permissions)?;
            fs::remove_file(path)
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deletes_everything_it_can_and_counts_it() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("cache");
        fs::create_dir_all(root.join("a/b")).unwrap();
        fs::write(root.join("one"), vec![0u8; 5000]).unwrap();
        fs::write(root.join("a/b/two"), vec![0u8; 9000]).unwrap();
        let wiped = delete_tree(&root);
        assert_eq!(wiped.files, 2);
        assert_eq!(wiped.in_use, 0);
        assert!(wiped.bytes >= 14_000);
        assert!(!root.exists());
    }

    #[test]
    fn read_only_files_are_deleted_too() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("locked.tmp");
        fs::write(&file, b"x").unwrap();
        let mut permissions = fs::metadata(&file).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&file, permissions).unwrap();
        let wiped = delete_tree(&file);
        assert_eq!(wiped.files, 1);
        assert!(!file.exists());
    }

    #[cfg(unix)]
    #[test]
    fn links_are_removed_without_touching_what_they_point_to() {
        let dir = tempfile::tempdir().unwrap();
        let keep = dir.path().join("keep");
        fs::create_dir_all(&keep).unwrap();
        fs::write(keep.join("photo.jpg"), b"precious").unwrap();
        let cache = dir.path().join("cache");
        fs::create_dir_all(&cache).unwrap();
        std::os::unix::fs::symlink(&keep, cache.join("link")).unwrap();
        delete_tree(&cache);
        assert!(keep.join("photo.jpg").exists());
        assert!(!cache.exists());
    }

    #[test]
    fn missing_paths_delete_nothing() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(delete_tree(&dir.path().join("gone")), Wiped::default());
    }
}
