use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use std::time::{Duration, Instant};

use crate::duplicates::FileType;

const THUMB_TIMEOUT: Duration = Duration::from_secs(4);
const DRAW_LIMIT: u64 = 40_000_000;

pub fn open(path: &Path) -> io::Result<()> {
    let mut command = if cfg!(target_os = "macos") {
        let mut c = Command::new("qlmanage");
        c.arg("-p").arg(path);
        c
    } else if cfg!(target_os = "windows") {
        let mut c = Command::new("explorer");
        c.arg(path);
        c
    } else {
        let mut c = Command::new("xdg-open");
        c.arg(path);
        c
    };
    command
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
}

pub fn drawable(path: &Path) -> bool {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    matches!(
        ext.as_str(),
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "tif" | "tiff"
    )
}

pub fn thumbnail(path: &Path, cache: &Path, size: u32) -> Option<PathBuf> {
    let kind = FileType::of(path);
    if !matches!(kind, FileType::Image | FileType::Video) || !path.is_file() {
        return None;
    }
    if !cfg!(target_os = "macos") {
        let small = path.metadata().is_ok_and(|m| m.len() <= DRAW_LIMIT);
        return (drawable(path) && small).then(|| path.to_path_buf());
    }
    let mut hasher = DefaultHasher::new();
    path.hash(&mut hasher);
    let dir = cache.join(format!("{:016x}", hasher.finish()));
    let name = format!("{}.png", path.file_name()?.to_string_lossy());
    let out = dir.join(name);
    if out.is_file() {
        return Some(out);
    }
    std::fs::create_dir_all(&dir).ok()?;
    let mut child = Command::new("qlmanage")
        .arg("-t")
        .arg("-s")
        .arg(size.to_string())
        .arg("-o")
        .arg(&dir)
        .arg(path)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return (status.success() && out.is_file()).then_some(out),
            Ok(None) if started.elapsed() < THUMB_TIMEOUT => {
                std::thread::sleep(Duration::from_millis(50))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_formats_the_app_can_draw_count_as_drawable() {
        assert!(super::drawable(std::path::Path::new("a/photo.JPG")));
        assert!(super::drawable(std::path::Path::new("scan.tiff")));
        assert!(!super::drawable(std::path::Path::new("IMG_1.heic")));
        assert!(!super::drawable(std::path::Path::new("clip.mp4")));
    }

    use super::*;

    #[test]
    fn only_images_and_videos_get_thumbnails() {
        let dir = tempfile::tempdir().unwrap();
        let doc = dir.path().join("notes.pdf");
        std::fs::write(&doc, b"x").unwrap();
        assert_eq!(thumbnail(&doc, dir.path(), 64), None);
        assert_eq!(
            thumbnail(&dir.path().join("gone.png"), dir.path(), 64),
            None
        );
    }
}
