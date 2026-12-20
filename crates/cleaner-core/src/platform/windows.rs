use std::fs::Metadata;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_MORE_DATA, ERROR_SUCCESS, WAIT_TIMEOUT};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, GetCompressedFileSizeW, GetFileInformationByHandle,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE, KEY_WOW64_64KEY,
    REG_BINARY, REG_DWORD, REG_EXPAND_SZ, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey,
    RegCreateKeyExW, RegEnumKeyExW, RegEnumValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
use windows_sys::Win32::UI::Shell::{
    SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, SHERB_NOCONFIRMATION,
    SHERB_NOPROGRESSUI, SHERB_NOSOUND, SHEmptyRecycleBinW, SHQUERYRBINFO, SHQueryRecycleBinW,
    ShellExecuteExW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNORMAL};

use super::RecycleBin;

use crate::fsize::{Placement, placement};

const INVALID_FILE_SIZE: u32 = u32::MAX;

pub(crate) fn device(_meta: &Metadata) -> Option<u64> {
    None
}

pub(crate) fn allocated_size(meta: &Metadata, path: impl FnOnce() -> PathBuf) -> u64 {
    match placement(meta.file_attributes(), meta.len()) {
        Placement::Online => 0,
        Placement::Packed => packed_size(&path()).unwrap_or(meta.len()),
        Placement::Plain(bytes) => bytes,
    }
}

pub(crate) fn hard_link_id(_meta: &Metadata) -> Option<(u64, u64)> {
    None
}

pub(crate) fn file_link_id(_meta: &Metadata, path: &Path) -> Option<(u64, u64)> {
    let file = std::fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .open(path)
        .ok()?;
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return None;
    }
    (info.nNumberOfLinks > 1).then(|| {
        (
            u64::from(info.dwVolumeSerialNumber),
            (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
        )
    })
}

fn packed_size(path: &std::path::Path) -> Option<u64> {
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    if path.as_os_str().len() >= 248 && !path.starts_with(r"\\?\") {
        let mut long: Vec<u16> = r"\\?\".encode_utf16().collect();
        long.append(&mut wide);
        wide = long;
    }
    wide.push(0);
    let mut high = 0u32;
    let low = unsafe { GetCompressedFileSizeW(wide.as_ptr(), &mut high) };
    if low == INVALID_FILE_SIZE && std::io::Error::last_os_error().raw_os_error() != Some(0) {
        return None;
    }
    Some((u64::from(high) << 32) | u64::from(low))
}

pub(crate) fn recycle_bin() -> Option<RecycleBin> {
    let mut info = SHQUERYRBINFO {
        cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32,
        i64Size: 0,
        i64NumItems: 0,
    };
    let result = unsafe { SHQueryRecycleBinW(std::ptr::null(), &mut info) };
    (result >= 0).then(|| RecycleBin {
        bytes: info.i64Size.max(0) as u64,
        items: info.i64NumItems.max(0) as u64,
    })
}

pub(crate) fn empty_recycle_bin() -> std::io::Result<()> {
    let flags = SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND;
    let result = unsafe { SHEmptyRecycleBinW(std::ptr::null_mut(), std::ptr::null(), flags) };
    if result >= 0 || recycle_bin().is_some_and(|bin| bin.items == 0) {
        Ok(())
    } else {
        Err(std::io::Error::from_raw_os_error(result))
    }
}

type Values = Vec<(String, String)>;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            RegCloseKey(self.0);
        }
    }
}

fn root_of(path: &str) -> Option<(HKEY, &str)> {
    if let Some(rest) = path.strip_prefix("HKLM\\") {
        Some((HKEY_LOCAL_MACHINE, rest))
    } else {
        path.strip_prefix("HKCU\\")
            .map(|rest| (HKEY_CURRENT_USER, rest))
    }
}

fn open_key(path: &str) -> Option<Key> {
    let (root, sub) = root_of(path)?;
    let sub = wide(sub);
    let mut key: HKEY = std::ptr::null_mut();
    let status =
        unsafe { RegOpenKeyExW(root, sub.as_ptr(), 0, KEY_READ | KEY_WOW64_64KEY, &mut key) };
    (status == ERROR_SUCCESS).then_some(Key(key))
}

fn subkeys(key: &Key) -> Vec<String> {
    let mut names = Vec::new();
    let mut buf = vec![0u16; 512];
    for index in 0.. {
        let mut len = buf.len() as u32;
        let status = unsafe {
            RegEnumKeyExW(
                key.0,
                index,
                buf.as_mut_ptr(),
                &mut len,
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if status != ERROR_SUCCESS {
            break;
        }
        names.push(String::from_utf16_lossy(&buf[..len as usize]));
    }
    names
}

fn text_of(data: &[u8]) -> String {
    let units: Vec<u16> = data
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .take_while(|&u| u != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

fn raw_values(key: &Key) -> Vec<(String, u32, Vec<u8>)> {
    let mut found = Vec::new();
    let mut name = vec![0u16; 16_384];
    let mut data = vec![0u8; 4_096];
    let mut index = 0;
    loop {
        let mut name_len = name.len() as u32;
        let mut data_len = data.len() as u32;
        let mut kind = 0u32;
        let status = unsafe {
            RegEnumValueW(
                key.0,
                index,
                name.as_mut_ptr(),
                &mut name_len,
                std::ptr::null(),
                &mut kind,
                data.as_mut_ptr(),
                &mut data_len,
            )
        };
        if status == ERROR_MORE_DATA && data_len as usize > data.len() {
            data.resize(data_len as usize, 0);
            continue;
        }
        if status != ERROR_SUCCESS {
            break;
        }
        found.push((
            String::from_utf16_lossy(&name[..name_len as usize]),
            kind,
            data[..data_len as usize].to_vec(),
        ));
        index += 1;
    }
    found
}

fn values(key: &Key) -> Values {
    raw_values(key)
        .into_iter()
        .filter_map(|(name, kind, bytes)| {
            let value = match kind {
                REG_SZ | REG_EXPAND_SZ => text_of(&bytes),
                REG_DWORD => format!(
                    "0x{:x}",
                    u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?)
                ),
                _ => return None,
            };
            Some((name, value))
        })
        .collect()
}

pub(crate) fn registry_subkeys(path: &str) -> Vec<String> {
    open_key(path)
        .map(|key| subkeys(&key))
        .unwrap_or_default()
        .into_iter()
        .map(|name| format!("{path}\\{name}"))
        .collect()
}

pub(crate) fn registry_binaries(path: &str) -> Vec<(String, Vec<u8>)> {
    open_key(path)
        .map(|key| raw_values(&key))
        .unwrap_or_default()
        .into_iter()
        .filter(|(_, kind, _)| *kind == REG_BINARY)
        .map(|(name, _, data)| (name, data))
        .collect()
}

pub(crate) fn registry_entries(path: &str) -> Vec<(String, Values)> {
    let Some(parent) = open_key(path) else {
        return Vec::new();
    };
    subkeys(&parent)
        .into_iter()
        .filter_map(|name| {
            let full = format!("{path}\\{name}");
            let key = open_key(&full)?;
            Some((full, values(&key)))
        })
        .collect()
}

pub(crate) fn registry_key_exists(path: &str) -> bool {
    open_key(path).is_some()
}

pub(crate) fn run_and_wait(file: &str, params: &str, cancel: &AtomicBool) -> io::Result<()> {
    let verb = wide("open");
    let file = wide(file);
    let params = wide(params);
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
    info.lpVerb = verb.as_ptr();
    info.lpFile = file.as_ptr();
    info.lpParameters = params.as_ptr();
    info.nShow = SW_SHOWNORMAL;
    if unsafe { ShellExecuteExW(&mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let process = info.hProcess;
    if process.is_null() {
        return Ok(());
    }
    while !cancel.load(Ordering::Relaxed) {
        if unsafe { WaitForSingleObject(process, 500) } != WAIT_TIMEOUT {
            break;
        }
    }
    unsafe {
        CloseHandle(process);
    }
    Ok(())
}

pub(crate) fn run_elevated(file: &str, params: &str) -> io::Result<()> {
    let verb = wide("runas");
    let file = wide(file);
    let params = wide(params);
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
    info.lpVerb = verb.as_ptr();
    info.lpFile = file.as_ptr();
    info.lpParameters = params.as_ptr();
    info.nShow = SW_HIDE;
    if unsafe { ShellExecuteExW(&mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let process = info.hProcess;
    if process.is_null() {
        return Ok(());
    }
    let mut code = 0u32;
    unsafe {
        WaitForSingleObject(process, INFINITE);
        GetExitCodeProcess(process, &mut code);
        CloseHandle(process);
    }
    if code == 0 {
        Ok(())
    } else {
        Err(io::Error::other(format!("maintenance exited with {code}")))
    }
}

pub(crate) fn registry_values(path: &str) -> Values {
    open_key(path).map(|key| values(&key)).unwrap_or_default()
}

pub(crate) fn registry_binary(path: &str, name: &str) -> Option<Vec<u8>> {
    let key = open_key(path)?;
    let name = wide(name);
    let mut kind = 0u32;
    let mut data = vec![0u8; 64];
    let mut len = data.len() as u32;
    let status = unsafe {
        RegQueryValueExW(
            key.0,
            name.as_ptr(),
            std::ptr::null(),
            &mut kind,
            data.as_mut_ptr(),
            &mut len,
        )
    };
    (status == ERROR_SUCCESS && kind == REG_BINARY).then(|| {
        data.truncate(len as usize);
        data
    })
}

pub(crate) fn registry_set_binary(path: &str, name: &str, data: &[u8]) -> io::Result<()> {
    let (root, sub) = root_of(path).ok_or(io::ErrorKind::InvalidInput)?;
    let sub = wide(sub);
    let mut key: HKEY = std::ptr::null_mut();
    let status = unsafe {
        RegCreateKeyExW(
            root,
            sub.as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE | KEY_WOW64_64KEY,
            std::ptr::null(),
            &mut key,
            std::ptr::null_mut(),
        )
    };
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    let key = Key(key);
    let name = wide(name);
    let status = unsafe {
        RegSetValueExW(
            key.0,
            name.as_ptr(),
            0,
            REG_BINARY,
            data.as_ptr(),
            data.len() as u32,
        )
    };
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(status as i32))
    }
}
