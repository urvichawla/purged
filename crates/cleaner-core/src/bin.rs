use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::wipe::delete_tree;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moved {
    pub from: PathBuf,
    pub held: Option<PathBuf>,
    pub bytes: u64,
    pub files: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Contents {
    pub items: u64,
    pub bytes: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PutBack {
    pub back: Vec<Moved>,
    pub left: Vec<Moved>,
    pub taken: usize,
}

#[derive(Clone, Copy)]
pub struct Bin {
    pub put: fn(&Path) -> io::Result<Option<PathBuf>>,
    pub take_back: fn(&[Moved]) -> PutBack,
    pub look: fn(&Path) -> Option<Contents>,
    pub empty: fn(&Path),
}

impl Bin {
    pub const fn system() -> Self {
        Self {
            put: system::put,
            take_back,
            look: system::look,
            empty: system::empty,
        }
    }
}

enum Stuck {
    Taken,
    Failed,
}

impl From<io::Error> for Stuck {
    fn from(_: io::Error) -> Self {
        Self::Failed
    }
}

pub fn take_back(items: &[Moved]) -> PutBack {
    sort(items, system::finder())
}

pub fn take_back_held(items: &[Moved]) -> PutBack {
    sort(items, from_held)
}

fn sort(items: &[Moved], restore: impl Fn(&Moved) -> Result<(), Stuck>) -> PutBack {
    let mut result = PutBack::default();
    for item in items {
        match make_room(item).and_then(|()| restore(item)) {
            Ok(()) => result.back.push(item.clone()),
            Err(stuck) => {
                result.taken += usize::from(matches!(stuck, Stuck::Taken));
                result.left.push(item.clone());
            }
        }
    }
    result
}

fn make_room(item: &Moved) -> Result<(), Stuck> {
    if let Some(held) = &item.held {
        held.symlink_metadata()?;
    }
    if let Ok(meta) = item.from.symlink_metadata()
        && (!meta.is_dir() || fs::remove_dir(&item.from).is_err())
    {
        return Err(Stuck::Taken);
    }
    if let Some(parent) = item.from.parent() {
        fs::create_dir_all(parent)?;
    }
    Ok(())
}

fn from_held(item: &Moved) -> Result<(), Stuck> {
    let held = item.held.as_ref().ok_or(Stuck::Failed)?;
    fs::rename(held, &item.from)?;
    Ok(())
}

pub fn erase(items: &[Moved]) -> u64 {
    items
        .iter()
        .filter_map(|item| item.held.as_ref())
        .filter(|held| {
            delete_tree(held);
            held.symlink_metadata().is_ok()
        })
        .count() as u64
}

pub fn look_in(folders: &[PathBuf]) -> Option<Contents> {
    let mut contents = Contents::default();
    for folder in folders {
        let entries = match fs::read_dir(folder) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(_) => return None,
        };
        for entry in entries.flatten() {
            if entry.file_name() != ".DS_Store" {
                contents.items += 1;
                contents.bytes += crate::fsize::size_of(&entry.path());
            }
        }
    }
    Some(contents)
}

pub fn empty_folders(folders: &[PathBuf]) {
    for folder in folders {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            delete_tree(&entry.path());
        }
    }
}

#[cfg(target_os = "macos")]
mod system {
    use std::os::unix::fs::MetadataExt;

    use objc2_foundation::{NSFileManager, NSURL};
    use trash::macos::{DeleteMethod, TrashContextExtMacos};

    use super::*;

    pub(super) fn put(path: &Path) -> io::Result<Option<PathBuf>> {
        let url = if path.symlink_metadata()?.is_dir() {
            NSURL::from_directory_path(path)
        } else {
            NSURL::from_file_path(path)
        };
        let exact = |url: &NSURL| {
            url.to_file_path()
                .is_some_and(|same| same.components().eq(path.components()))
        };
        let Some(url) = url.filter(|url| exact(url)) else {
            let mut context = trash::TrashContext::default();
            context.set_delete_method(DeleteMethod::NsFileManager);
            return context
                .delete(path)
                .map(|()| None)
                .map_err(|e| io::Error::other(e.to_string()));
        };
        let mut held = None;
        NSFileManager::defaultManager()
            .trashItemAtURL_resultingItemURL_error(&url, Some(&mut held))
            .map_err(|e| io::Error::other(e.to_string()))?;
        Ok(held
            .and_then(|url| url.to_file_path())
            .map(|path| path.components().collect()))
    }

    pub(super) fn finder() -> impl Fn(&Moved) -> Result<(), Stuck> {
        from_held
    }

    fn folders(home: &Path) -> Vec<PathBuf> {
        let user = home.metadata().map(|m| m.uid().to_string());
        let drives = crate::disk::drives().into_iter().filter(|d| !d.system);
        std::iter::once(home.join(".Trash"))
            .chain(
                user.into_iter()
                    .flat_map(|user| {
                        drives
                            .clone()
                            .map(move |d| d.mount.join(".Trashes").join(&user))
                    })
                    .filter(|folder| fs::read_dir(folder).is_ok()),
            )
            .collect()
    }

    pub(super) fn look(home: &Path) -> Option<Contents> {
        look_in(&folders(home))
    }

    pub(super) fn empty(home: &Path) {
        empty_folders(&folders(home));
    }
}

#[cfg(not(target_os = "macos"))]
mod system {
    use trash::TrashItem;
    use trash::os_limited::{list, restore_all};

    use super::*;

    pub(super) fn put(path: &Path) -> io::Result<Option<PathBuf>> {
        trash::delete(path)
            .map(|()| None)
            .map_err(|e| io::Error::other(e.to_string()))
    }

    fn same(a: &Path, b: &Path) -> bool {
        if cfg!(windows) {
            a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
        } else {
            a == b
        }
    }

    pub(super) fn finder() -> impl Fn(&Moved) -> Result<(), Stuck> {
        let held = list().unwrap_or_default();
        move |item| {
            let newest: &TrashItem = held
                .iter()
                .filter(|t| same(&t.original_path(), &item.from))
                .max_by_key(|t| t.time_deleted)
                .ok_or(Stuck::Failed)?;
            restore_all([newest.clone()]).map_err(|_| Stuck::Failed)
        }
    }

    pub(super) fn look(_home: &Path) -> Option<Contents> {
        crate::platform::recycle_bin().map(|bin| Contents {
            items: bin.items,
            bytes: bin.bytes,
        })
    }

    pub(super) fn empty(_home: &Path) {
        let _ = crate::platform::empty_recycle_bin();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moved(from: &Path, held: &Path) -> Moved {
        Moved {
            from: from.to_path_buf(),
            held: Some(held.to_path_buf()),
            bytes: 1,
            files: 1,
        }
    }

    #[test]
    fn puts_things_back_without_replacing_anything() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        let home = dir.path().join("home");
        fs::create_dir_all(bin.join("cache")).unwrap();
        fs::create_dir_all(&home).unwrap();
        for name in ["a", "b", "cache/in", "gone-folder-file"] {
            fs::write(bin.join(name), name).unwrap();
        }
        fs::write(home.join("b"), "new b").unwrap();
        fs::create_dir(home.join("cache")).unwrap();

        let result = take_back_held(&[
            moved(&home.join("a"), &bin.join("a")),
            moved(&home.join("b"), &bin.join("b")),
            moved(&home.join("cache"), &bin.join("cache")),
            moved(&home.join("old/deep/c"), &bin.join("gone-folder-file")),
            moved(&home.join("empty/d"), &bin.join("not-there")),
        ]);

        assert_eq!(result.back.len(), 3);
        assert_eq!(result.left.len(), 2);
        assert_eq!(result.taken, 1);
        assert_eq!(fs::read_to_string(home.join("a")).unwrap(), "a");
        assert_eq!(fs::read_to_string(home.join("b")).unwrap(), "new b");
        assert_eq!(fs::read_to_string(bin.join("b")).unwrap(), "b");
        assert!(home.join("cache/in").exists());
        assert!(home.join("old/deep/c").exists());
        assert!(!home.join("empty").exists());
    }

    #[test]
    fn looks_into_and_empties_trash_folders() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join(".Trash");
        fs::create_dir_all(bin.join("folder")).unwrap();
        fs::write(bin.join("folder/one"), vec![1u8; 9_000]).unwrap();
        fs::write(bin.join("two"), vec![1u8; 9_000]).unwrap();
        fs::write(bin.join(".DS_Store"), "x").unwrap();
        let folders = [bin.clone(), dir.path().join("missing")];

        let before = look_in(&folders).unwrap();
        assert_eq!(before.items, 2);
        assert!(before.bytes >= 18_000);
        empty_folders(&folders);
        assert_eq!(look_in(&folders), Some(Contents::default()));
        assert!(bin.exists());
    }

    #[test]
    fn erasing_only_touches_what_was_moved() {
        let dir = tempfile::tempdir().unwrap();
        let mine = dir.path().join("mine");
        let other = dir.path().join("other");
        fs::create_dir(&mine).unwrap();
        fs::write(mine.join("x"), "x").unwrap();
        fs::write(&other, "y").unwrap();
        assert_eq!(erase(&[moved(Path::new("/x"), &mine)]), 0);
        assert!(!mine.exists());
        assert!(other.exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_locked_trash_cannot_be_read() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join(".Trash");
        fs::create_dir(&bin).unwrap();
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o000)).unwrap();
        assert_eq!(look_in(std::slice::from_ref(&bin)), None);
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    #[ignore = "uses the real Trash with its own test files"]
    fn real_trash_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("purged trash test é.txt");
        let folder = dir.path().join("purged-trash-test");
        fs::write(&file, "back").unwrap();
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("in"), "in").unwrap();
        let bin = Bin::system();
        let put = |path: &Path| Moved {
            from: path.to_path_buf(),
            held: (bin.put)(path).unwrap(),
            bytes: 1,
            files: 1,
        };
        let items = [put(&file), put(&folder)];
        assert!(!file.exists() && !folder.exists());
        let result = (bin.take_back)(&items);
        assert_eq!(result.back.len(), 2);
        assert_eq!(fs::read_to_string(&file).unwrap(), "back");
        assert!(folder.join("in").exists());
        if cfg!(target_os = "macos") {
            let again = [put(&file), put(&folder)];
            assert_eq!(erase(&again), 0);
            assert!(again.iter().all(|m| !m.held.as_ref().unwrap().exists()));
        }
    }
}
