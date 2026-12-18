#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RecycleBin {
    pub bytes: u64,
    pub items: u64,
}

#[cfg(unix)]
pub(crate) use unix::*;
#[cfg(windows)]
pub(crate) use windows::*;
