use std::fs;
use std::path::Path;

use rayon::prelude::*;

use crate::platform::allocated_size;

pub fn size_of(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return 0;
    };
    let kind = meta.file_type();
    if kind.is_file() {
        return allocated_size(&meta, || path.to_path_buf());
    }
    if !kind.is_dir() {
        return 0;
    }
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    let children: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    children.par_iter().map(|c| size_of(c)).sum()
}

pub fn count_files(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return 0;
    };
    if !meta.is_dir() {
        return 1;
    }
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    let children: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    children.par_iter().map(|c| count_files(c)).sum()
}

#[cfg(any(windows, test))]
const CLUSTER: u64 = 4096;

#[cfg(any(windows, test))]
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Placement {
    Online,
    Packed,
    Plain(u64),
}

#[cfg(any(windows, test))]
pub(crate) fn placement(attributes: u32, len: u64) -> Placement {
    const SPARSE: u32 = 0x200;
    const COMPRESSED: u32 = 0x800;
    const OFFLINE: u32 = 0x1000;
    const RECALL_ON_OPEN: u32 = 0x4_0000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;
    if attributes & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0 {
        Placement::Online
    } else if attributes & (SPARSE | COMPRESSED) != 0 {
        Placement::Packed
    } else {
        Placement::Plain(len.div_ceil(CLUSTER) * CLUSTER)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_nested_files_and_skips_links() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("a/b")).unwrap();
        fs::write(root.join("a/one"), vec![0u8; 10_000]).unwrap();
        fs::write(root.join("a/b/two"), vec![0u8; 20_000]).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join("a"), root.join("link")).unwrap();
        let total = size_of(root);
        assert!(total >= 30_000);
        assert_eq!(size_of(&root.join("link")), 0);
        assert_eq!(size_of(&root.join("missing")), 0);
        assert_eq!(count_files(&root.join("a")), 2);
    }

    #[test]
    fn cloud_and_compressed_files_are_measured_by_what_is_on_disk() {
        assert_eq!(placement(0x20, 0), Placement::Plain(0));
        assert_eq!(placement(0x20, 1), Placement::Plain(4096));
        assert_eq!(placement(0x20, 8192), Placement::Plain(8192));
        assert_eq!(placement(0x40_0020, 5_000_000), Placement::Online);
        assert_eq!(placement(0x4_0000, 5_000_000), Placement::Online);
        assert_eq!(placement(0x1000, 5_000_000), Placement::Online);
        assert_eq!(placement(0x820, 5_000_000), Placement::Packed);
        assert_eq!(placement(0x220, 5_000_000), Placement::Packed);
    }
}
