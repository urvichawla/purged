use std::fs;
use std::path::{Path, PathBuf};

use cleaner_core::scan::{Progress, ScanPlan, ScanRoot, scan};
use tempfile::TempDir;

fn write(path: &Path, bytes: usize) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, vec![7u8; bytes]).unwrap();
}

fn plan(root: &Path) -> ScanPlan {
    ScanPlan {
        roots: vec![ScanRoot {
            path: root.to_path_buf(),
            collect_large: true,
        }],
        watched: Vec::new(),
        record_depth: 2,
        large_file_threshold: 64 * 1024,
        large_file_limit: 10,
    }
}

fn tree() -> (TempDir, PathBuf) {
    let dir = TempDir::new().unwrap();
    let root = dir.path().join("home");
    write(&root.join("Documents/a.txt"), 10_000);
    write(&root.join("Documents/deep/nested/b.bin"), 20_000);
    write(&root.join("Downloads/big.dmg"), 100_000);
    write(&root.join("note.md"), 100);
    (dir, root)
}

#[test]
fn totals_roll_up_and_record_two_levels() {
    let (_dir, root) = tree();
    let out = scan(&plan(&root), &Progress::default()).unwrap();

    let docs = out.size_of(&root.join("Documents"));
    let downloads = out.size_of(&root.join("Downloads"));
    assert!(docs >= 30_000);
    assert!(downloads >= 100_000);
    assert_eq!(
        out.size_of(&root),
        docs + downloads + out.size_of(&root.join("note.md"))
    );
    assert!(out.size_of(&root.join("Documents/deep")) >= 20_000);
    assert_eq!(
        out.size_of(&root.join("Documents/deep/nested")),
        0,
        "depth 3 is not recorded"
    );
    assert_eq!(out.files, 4);
    assert_eq!(out.children_of(&root)[0].0, root.join("Downloads"));
}

#[test]
fn large_files_are_collected() {
    let (_dir, root) = tree();
    let out = scan(&plan(&root), &Progress::default()).unwrap();
    assert_eq!(out.large_files.len(), 1);
    assert_eq!(out.large_files[0].path, root.join("Downloads/big.dmg"));
    assert!(out.large_files[0].bytes >= 100_000);
}

#[cfg(unix)]
#[test]
fn sparse_files_count_only_allocated_space() {
    let (_dir, root) = tree();
    let sparse = fs::File::create(root.join("Downloads/disk.raw")).unwrap();
    sparse.set_len(50_000_000_000).unwrap();
    drop(sparse);

    let out = scan(&plan(&root), &Progress::default()).unwrap();
    assert!(out.size_of(&root) < 1_000_000);
    assert!(
        out.large_files
            .iter()
            .all(|f| !f.path.ends_with("disk.raw"))
    );
}

#[test]
fn missing_root_is_empty_not_an_error() {
    let dir = TempDir::new().unwrap();
    let out = scan(&plan(&dir.path().join("nope")), &Progress::default()).unwrap();
    assert!(out.sizes.is_empty());
    assert_eq!(out.files, 0);
}

#[test]
fn cancelled_scan_returns_cancelled() {
    let (_dir, root) = tree();
    let progress = Progress::default();
    progress.cancel();
    assert!(scan(&plan(&root), &progress).is_err());
}

#[cfg(unix)]
#[test]
fn symlinks_are_never_followed() {
    let (dir, root) = tree();
    let outside = dir.path().join("outside");
    write(&outside.join("huge.bin"), 500_000);
    std::os::unix::fs::symlink(&outside, root.join("Documents/link")).unwrap();
    std::os::unix::fs::symlink(outside.join("huge.bin"), root.join("huge-link")).unwrap();

    let out = scan(&plan(&root), &Progress::default()).unwrap();
    assert!(out.size_of(&root) < 500_000);
    assert_eq!(out.files, 4);
    assert!(
        out.large_files
            .iter()
            .all(|f| f.path.starts_with(root.join("Downloads")))
    );
}

#[cfg(unix)]
#[test]
fn hard_links_are_counted_once() {
    let (_dir, root) = tree();
    let before = scan(&plan(&root), &Progress::default())
        .unwrap()
        .size_of(&root);
    fs::hard_link(
        root.join("Downloads/big.dmg"),
        root.join("Documents/big-again.dmg"),
    )
    .unwrap();
    let after = scan(&plan(&root), &Progress::default())
        .unwrap()
        .size_of(&root);
    assert_eq!(before, after);
}

#[cfg(unix)]
#[test]
fn unreadable_folders_are_skipped_and_counted() {
    use std::os::unix::fs::PermissionsExt;
    let (_dir, root) = tree();
    let locked = root.join("Locked");
    write(&locked.join("secret.bin"), 50_000);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();

    let out = scan(&plan(&root), &Progress::default());
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    let out = out.unwrap();
    assert_eq!(out.skipped, 1);
    assert_eq!(out.size_of(&locked), 0);
    assert!(out.size_of(&root.join("Downloads")) >= 100_000);
}

#[test]
fn scanning_does_not_modify_anything() {
    let (_dir, root) = tree();
    let snapshot = |p: &Path| {
        let meta = fs::metadata(p).unwrap();
        (meta.len(), meta.modified().unwrap())
    };
    let file = root.join("Documents/a.txt");
    let before = snapshot(&file);
    scan(&plan(&root), &Progress::default()).unwrap();
    assert_eq!(before, snapshot(&file));
    assert_eq!(fs::read(&file).unwrap().len(), 10_000);
}
