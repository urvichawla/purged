use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rayon::prelude::*;

use crate::duplicates::FileType;
use crate::fsize::size_of;

#[derive(Clone, Debug)]
pub struct FolderEntry {
    pub name: String,
    pub path: PathBuf,
    pub bytes: u64,
    pub is_dir: bool,
    pub hidden: bool,
    pub protected: bool,
    pub kind: FileType,
    pub modified: Option<SystemTime>,
}

#[derive(Clone, Debug)]
pub struct Folder {
    pub path: PathBuf,
    pub bytes: u64,
    pub entries: Vec<FolderEntry>,
}

impl Folder {
    pub fn shown(&self, hidden: bool) -> impl Iterator<Item = &FolderEntry> {
        self.entries.iter().filter(move |e| hidden || !e.hidden)
    }

    pub fn hidden_bytes(&self) -> u64 {
        self.entries
            .iter()
            .filter(|e| e.hidden)
            .map(|e| e.bytes)
            .sum()
    }
}

pub fn list(dir: &Path) -> io::Result<Folder> {
    let paths: Vec<PathBuf> = fs::read_dir(dir)?.flatten().map(|e| e.path()).collect();
    let mut entries: Vec<FolderEntry> = paths
        .par_iter()
        .filter_map(|path| {
            let meta = fs::symlink_metadata(path).ok()?;
            if meta.file_type().is_symlink() {
                return None;
            }
            let is_dir = meta.is_dir();
            let off_limits = crate::safety::is_off_limits(path);
            Some(FolderEntry {
                name: path.file_name()?.to_string_lossy().into_owned(),
                bytes: if off_limits { 0 } else { size_of(path) },
                is_dir,
                hidden: is_hidden(path, &meta),
                protected: crate::safety::is_protected(path),
                kind: if is_dir {
                    FileType::Other
                } else {
                    FileType::of(path)
                },
                modified: meta.modified().ok(),
                path: path.clone(),
            })
        })
        .collect();
    entries.sort_by(|a, b| {
        b.bytes
            .cmp(&a.bytes)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(Folder {
        path: dir.to_path_buf(),
        bytes: entries.iter().map(|e| e.bytes).sum(),
        entries,
    })
}

#[cfg(windows)]
fn is_hidden(path: &Path, meta: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const HIDDEN: u32 = 0x2;
    const SYSTEM: u32 = 0x4;
    meta.file_attributes() & (HIDDEN | SYSTEM) != 0 || dot_name(path)
}

#[cfg(not(windows))]
fn is_hidden(path: &Path, _meta: &fs::Metadata) -> bool {
    dot_name(path)
}

fn dot_name(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|n| n.to_string_lossy().starts_with('.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_children_biggest_first_with_hidden_marked() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("Movies")).unwrap();
        fs::write(root.join("Movies/trip.mov"), vec![1u8; 90_000]).unwrap();
        fs::write(root.join("notes.txt"), vec![1u8; 10_000]).unwrap();
        fs::write(root.join(".cache.db"), vec![1u8; 40_000]).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join("Movies"), root.join("link")).unwrap();

        let folder = list(root).unwrap();
        let names: Vec<&str> = folder.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["Movies", ".cache.db", "notes.txt"]);
        assert!(folder.entries[0].is_dir);
        assert!(folder.entries[1].hidden);
        assert_eq!(folder.entries[2].kind, FileType::Document);
        assert_eq!(folder.shown(false).count(), 2);
        assert!(folder.hidden_bytes() >= 40_000);
        assert_eq!(
            folder.bytes,
            folder.entries.iter().map(|e| e.bytes).sum::<u64>()
        );
    }

    #[test]
    fn missing_folder_is_an_error() {
        assert!(list(Path::new("/no/such/folder/here")).is_err());
    }
}
