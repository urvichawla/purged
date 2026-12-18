use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::hash::{DefaultHasher, Hasher};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rayon::prelude::*;

use crate::scan::{Cancelled, Progress};
use crate::trash::Target;

const HEAD_BYTES: usize = 64 * 1024;
const CHUNK: usize = 256 * 1024;
const PACKAGES: &[&str] = &[
    "app",
    "photoslibrary",
    "musiclibrary",
    "tvlibrary",
    "imovielibrary",
    "fcpbundle",
    "framework",
    "bundle",
    "xcodeproj",
    "xcworkspace",
    "plugin",
    "kext",
];
const SKIPPED_DIRS: &[&str] = &["node_modules", "target", "Library"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Copy {
    pub path: PathBuf,
    pub modified: Option<SystemTime>,
}

#[derive(Clone, Debug)]
pub struct DuplicateGroup {
    pub bytes: u64,
    pub copies: Vec<Copy>,
}

impl DuplicateGroup {
    pub fn wasted(&self) -> u64 {
        self.bytes * self.copies.len().saturating_sub(1) as u64
    }

    pub fn extras(&self) -> impl Iterator<Item = &Copy> {
        self.copies.iter().skip(1)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FileType {
    Image,
    Video,
    Document,
    Archive,
    Other,
}

impl FileType {
    pub const ALL: [Self; 5] = [
        Self::Image,
        Self::Video,
        Self::Document,
        Self::Archive,
        Self::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Image => "Images",
            Self::Video => "Videos",
            Self::Document => "Documents",
            Self::Archive => "Archives",
            Self::Other => "Other",
        }
    }

    pub fn of(path: &Path) -> Self {
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        match ext.as_str() {
            "jpg" | "jpeg" | "png" | "heic" | "heif" | "gif" | "webp" | "tiff" | "tif" | "bmp"
            | "raw" | "dng" | "cr2" | "nef" | "arw" | "svg" | "psd" => Self::Image,
            "mp4" | "mov" | "m4v" | "avi" | "mkv" | "webm" | "wmv" | "flv" | "3gp" => Self::Video,
            "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "pages" | "numbers"
            | "key" | "txt" | "rtf" | "md" | "csv" | "odt" | "ods" | "epub" => Self::Document,
            "zip" | "xip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "dmg" | "iso"
            | "pkg" | "exe" | "msi" | "msix" | "appx" | "img" | "vhd" | "vhdx" | "cab" => {
                Self::Archive
            }
            _ => Self::Other,
        }
    }
}

impl DuplicateGroup {
    pub fn file_type(&self) -> FileType {
        self.copies
            .first()
            .map_or(FileType::Other, |c| FileType::of(&c.path))
    }

    pub fn oldest(&self) -> Option<&Path> {
        self.copies
            .iter()
            .min_by_key(|c| c.modified.unwrap_or(SystemTime::UNIX_EPOCH))
            .map(|c| c.path.as_path())
    }

    pub fn newest_change(&self) -> Option<SystemTime> {
        self.copies.iter().filter_map(|c| c.modified).max()
    }

    pub fn keep(&mut self, path: &Path) -> Option<PathBuf> {
        let at = self.copies.iter().position(|c| c.path == path)?;
        if at == 0 {
            return None;
        }
        let previous = self.copies[0].path.clone();
        let chosen = self.copies.remove(at);
        self.copies.insert(0, chosen);
        Some(previous)
    }
}

pub fn targets<'a>(
    groups: &'a [DuplicateGroup],
    picked: &'a HashSet<PathBuf>,
) -> impl Iterator<Item = Target> + 'a {
    groups.iter().flat_map(move |g| {
        g.extras()
            .filter(|c| picked.contains(&c.path))
            .map(move |c| Target {
                path: c.path.clone(),
                bytes: g.bytes,
                group: "Duplicates",
                removal: crate::trash::Removal::Trash,
            })
    })
}

pub fn is_kept(groups: &[DuplicateGroup], path: &Path) -> bool {
    groups
        .iter()
        .any(|g| g.copies.first().is_some_and(|c| c.path == path))
}

pub fn find(
    roots: &[PathBuf],
    min_bytes: u64,
    progress: &Progress,
) -> Result<Vec<DuplicateGroup>, Cancelled> {
    let mut files = Vec::new();
    let mut seen_links = HashSet::new();
    for root in roots {
        collect(root, min_bytes, progress, &mut files, &mut seen_links);
    }
    if progress.is_cancelled() {
        return Err(Cancelled);
    }

    let mut by_size: HashMap<u64, Vec<Copy>> = HashMap::new();
    for (copy, len) in files {
        by_size.entry(len).or_default().push(copy);
    }
    let candidates: Vec<(u64, Vec<Copy>)> =
        by_size.into_iter().filter(|(_, v)| v.len() > 1).collect();

    let mut groups: Vec<DuplicateGroup> = candidates
        .into_par_iter()
        .flat_map_iter(|(len, copies)| {
            if progress.is_cancelled() {
                return Vec::new();
            }
            split(copies, head_hash)
                .into_iter()
                .flat_map(|g| split(g, full_hash))
                .flat_map(confirm)
                .map(|mut copies| {
                    copies.sort_by(|a, b| {
                        a.modified
                            .cmp(&b.modified)
                            .then_with(|| a.path.as_os_str().len().cmp(&b.path.as_os_str().len()))
                            .then_with(|| a.path.cmp(&b.path))
                    });
                    DuplicateGroup { bytes: len, copies }
                })
                .collect()
        })
        .collect();
    if progress.is_cancelled() {
        return Err(Cancelled);
    }
    groups.sort_by(|a, b| {
        b.wasted()
            .cmp(&a.wasted())
            .then_with(|| a.copies[0].path.cmp(&b.copies[0].path))
    });
    Ok(groups)
}

fn collect(
    dir: &Path,
    min_bytes: u64,
    progress: &Progress,
    out: &mut Vec<(Copy, u64)>,
    seen_links: &mut HashSet<(u64, u64)>,
) {
    if progress.is_cancelled() {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let kind = meta.file_type();
        if kind.is_symlink() {
            continue;
        }
        let path = entry.path();
        if kind.is_dir() {
            let package = path
                .extension()
                .is_some_and(|e| PACKAGES.contains(&e.to_string_lossy().to_lowercase().as_str()));
            if !package && !SKIPPED_DIRS.contains(&name.as_ref()) {
                collect(&path, min_bytes, progress, out, seen_links);
            }
            continue;
        }
        if !kind.is_file() || meta.len() < min_bytes {
            continue;
        }
        if let Some(id) = crate::platform::file_link_id(&meta, &path)
            && !seen_links.insert(id)
        {
            continue;
        }
        progress.add_file(meta.len());
        out.push((
            Copy {
                path,
                modified: meta.modified().ok(),
            },
            meta.len(),
        ));
    }
}

fn split(copies: Vec<Copy>, key: impl Fn(&Path) -> io::Result<u64>) -> Vec<Vec<Copy>> {
    let mut buckets: HashMap<u64, Vec<Copy>> = HashMap::new();
    for copy in copies {
        if let Ok(k) = key(&copy.path) {
            buckets.entry(k).or_default().push(copy);
        }
    }
    buckets.into_values().filter(|b| b.len() > 1).collect()
}

fn confirm(copies: Vec<Copy>) -> Vec<Vec<Copy>> {
    let mut groups: Vec<Vec<Copy>> = Vec::new();
    for copy in copies {
        match groups
            .iter_mut()
            .find(|g| same_bytes(&g[0].path, &copy.path).unwrap_or(false))
        {
            Some(group) => group.push(copy),
            None => groups.push(vec![copy]),
        }
    }
    groups.into_iter().filter(|g| g.len() > 1).collect()
}

fn head_hash(path: &Path) -> io::Result<u64> {
    let mut file = File::open(path)?;
    let len = file.metadata()?.len();
    let mut hasher = DefaultHasher::new();
    let mut buf = vec![0u8; HEAD_BYTES];
    let n = read_full(&mut file, &mut buf)?;
    hasher.write(&buf[..n]);
    if len > (HEAD_BYTES * 2) as u64 {
        file.seek(SeekFrom::End(-(HEAD_BYTES as i64)))?;
        let n = read_full(&mut file, &mut buf)?;
        hasher.write(&buf[..n]);
    }
    Ok(hasher.finish())
}

fn full_hash(path: &Path) -> io::Result<u64> {
    let mut file = File::open(path)?;
    let mut hasher = DefaultHasher::new();
    let mut buf = vec![0u8; CHUNK];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            return Ok(hasher.finish());
        }
        hasher.write(&buf[..n]);
    }
}

fn same_bytes(a: &Path, b: &Path) -> io::Result<bool> {
    let (mut fa, mut fb) = (File::open(a)?, File::open(b)?);
    let (mut ba, mut bb) = (vec![0u8; CHUNK], vec![0u8; CHUNK]);
    loop {
        let na = read_full(&mut fa, &mut ba)?;
        let nb = read_full(&mut fb, &mut bb)?;
        if na != nb || ba[..na] != bb[..nb] {
            return Ok(false);
        }
        if na == 0 {
            return Ok(true);
        }
    }
}

fn read_full(file: &mut File, buf: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        match file.read(&mut buf[filled..])? {
            0 => break,
            n => filled += n,
        }
    }
    Ok(filled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeping_another_copy_moves_it_first() {
        let copy = |p: &str, secs: u64| Copy {
            path: p.into(),
            modified: Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(secs)),
        };
        let mut group = DuplicateGroup {
            bytes: 10,
            copies: vec![copy("/a/x.jpg", 1), copy("/b/x.jpg", 5)],
        };
        assert_eq!(group.file_type(), FileType::Image);
        assert_eq!(
            group.keep(Path::new("/b/x.jpg")),
            Some(PathBuf::from("/a/x.jpg"))
        );
        assert_eq!(group.copies[0].path, Path::new("/b/x.jpg"));
        assert_eq!(group.oldest(), Some(Path::new("/a/x.jpg")));
        assert_eq!(group.keep(Path::new("/b/x.jpg")), None);
        assert_eq!(FileType::of(Path::new("clip.MOV")), FileType::Video);
    }

    fn write(path: &Path, bytes: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    #[test]
    fn finds_exact_copies_only() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let photo: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
        let mut near = photo.clone();
        *near.last_mut().unwrap() ^= 1;
        write(&root.join("Pictures/a.jpg"), &photo);
        write(&root.join("Downloads/a copy.jpg"), &photo);
        write(&root.join("Documents/old/a.jpg"), &photo);
        write(&root.join("Documents/near.jpg"), &near);
        write(&root.join("Documents/small.txt"), b"tiny");
        write(&root.join("Documents/small copy.txt"), b"tiny");
        write(&root.join("Pictures/Lib.photoslibrary/a.jpg"), &photo);
        write(&root.join("Pictures/.hidden.jpg"), &photo);

        let groups = find(&[root.to_path_buf()], 1024, &Progress::default()).unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].copies.len(), 3);
        assert_eq!(groups[0].wasted(), 600_000);
        assert!(
            groups[0]
                .copies
                .iter()
                .all(|c| !c.path.to_string_lossy().contains("near"))
        );
    }

    #[test]
    fn oldest_copy_is_never_a_target() {
        let group = DuplicateGroup {
            bytes: 10,
            copies: vec![
                Copy {
                    path: "/oldest".into(),
                    modified: None,
                },
                Copy {
                    path: "/newer".into(),
                    modified: None,
                },
            ],
        };
        let groups = [group];
        let everything: HashSet<PathBuf> = ["/oldest".into(), "/newer".into()].into();
        let targets: Vec<Target> = targets(&groups, &everything).collect();
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].path, PathBuf::from("/newer"));
        assert!(is_kept(&groups, Path::new("/oldest")));
        assert!(!is_kept(&groups, Path::new("/newer")));
    }

    #[test]
    fn hard_links_are_not_duplicates() {
        let dir = tempfile::tempdir().unwrap();
        let data = vec![7u8; 50_000];
        write(&dir.path().join("one.bin"), &data);
        fs::hard_link(dir.path().join("one.bin"), dir.path().join("two.bin")).unwrap();
        let groups = find(&[dir.path().to_path_buf()], 1024, &Progress::default()).unwrap();
        assert!(groups.is_empty());
    }
}
