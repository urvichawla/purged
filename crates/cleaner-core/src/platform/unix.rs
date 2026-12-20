use std::fs::Metadata;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

pub(crate) fn device(meta: &Metadata) -> Option<u64> {
    Some(meta.dev())
}

pub(crate) fn allocated_size(meta: &Metadata, _path: impl FnOnce() -> PathBuf) -> u64 {
    meta.blocks() * 512
}

pub(crate) fn hard_link_id(meta: &Metadata) -> Option<(u64, u64)> {
    (meta.nlink() > 1).then(|| (meta.dev(), meta.ino()))
}

pub(crate) fn file_link_id(meta: &Metadata, _path: &Path) -> Option<(u64, u64)> {
    hard_link_id(meta)
}

pub(crate) fn recycle_bin() -> Option<super::RecycleBin> {
    None
}

pub(crate) fn empty_recycle_bin() -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

pub(crate) fn registry_entries(_path: &str) -> Vec<(String, Vec<(String, String)>)> {
    Vec::new()
}

pub(crate) fn registry_subkeys(_path: &str) -> Vec<String> {
    Vec::new()
}

pub(crate) fn registry_binaries(_path: &str) -> Vec<(String, Vec<u8>)> {
    Vec::new()
}

pub(crate) fn registry_key_exists(_path: &str) -> bool {
    false
}

pub(crate) fn run_and_wait(
    _file: &str,
    _params: &str,
    _cancel: &std::sync::atomic::AtomicBool,
) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

pub(crate) fn run_elevated(_file: &str, _params: &str) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

pub(crate) fn registry_values(_path: &str) -> Vec<(String, String)> {
    Vec::new()
}

pub(crate) fn registry_binary(_path: &str, _name: &str) -> Option<Vec<u8>> {
    None
}

pub(crate) fn registry_set_binary(_path: &str, _name: &str, _data: &[u8]) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}
