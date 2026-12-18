use std::path::{Path, PathBuf};

use sysinfo::Disks;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiskUsage {
    pub total: u64,
    pub available: u64,
}

impl DiskUsage {
    pub fn used(&self) -> u64 {
        self.total.saturating_sub(self.available)
    }

    pub fn used_fraction(&self) -> f32 {
        if self.total == 0 {
            return 0.0;
        }
        (self.used() as f64 / self.total as f64) as f32
    }

    pub fn system() -> Option<Self> {
        let drives = drives();
        drives
            .iter()
            .find(|d| d.system)
            .or_else(|| drives.iter().max_by_key(|d| d.usage.total))
            .map(|d| d.usage)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drive {
    pub name: String,
    pub mount: PathBuf,
    pub usage: DiskUsage,
    pub removable: bool,
    pub system: bool,
}

#[derive(Clone, Debug)]
pub struct Volume {
    pub name: String,
    pub mount: PathBuf,
    pub total: u64,
    pub available: u64,
    pub removable: bool,
    pub read_only: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Mac,
    Windows,
    Other,
}

impl Os {
    pub const fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::Mac
        } else if cfg!(target_os = "windows") {
            Self::Windows
        } else {
            Self::Other
        }
    }

    pub fn system_mount(self) -> PathBuf {
        match self {
            Self::Windows => {
                let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
                PathBuf::from(format!("{}\\", drive.trim_end_matches('\\')))
            }
            _ => PathBuf::from("/"),
        }
    }
}

pub fn drives() -> Vec<Drive> {
    let Ok(disks) = Disks::new_with_refreshed_list() else {
        return Vec::new();
    };
    let list: &[sysinfo::Disk] = &disks;
    let volumes = list
        .iter()
        .map(|d| Volume {
            name: d.name().to_string_lossy().into_owned(),
            mount: d.mount_point().to_path_buf(),
            total: d.total_space(),
            available: d.available_space(),
            removable: d.is_removable(),
            read_only: d.is_read_only(),
        })
        .collect();
    let os = Os::current();
    pick(volumes, os, &os.system_mount())
}

pub fn pick(volumes: Vec<Volume>, os: Os, system: &Path) -> Vec<Drive> {
    let same = |a: &Path, b: &Path| match os {
        Os::Windows => a
            .to_string_lossy()
            .eq_ignore_ascii_case(&b.to_string_lossy()),
        _ => a == b,
    };
    let mut drives: Vec<Drive> = Vec::new();
    for v in volumes {
        let is_system = same(&v.mount, system);
        let shown = v.total > 0
            && match os {
                Os::Mac => is_system || (v.mount.starts_with("/Volumes") && !v.read_only),
                Os::Windows => true,
                Os::Other => {
                    is_system
                        || ["/media", "/mnt", "/run/media"]
                            .iter()
                            .any(|root| v.mount.starts_with(root))
                }
            };
        if !shown || drives.iter().any(|d| same(&d.mount, &v.mount)) {
            continue;
        }
        drives.push(Drive {
            name: display_name(&v, os),
            usage: DiskUsage {
                total: v.total,
                available: v.available,
            },
            removable: v.removable,
            system: is_system,
            mount: v.mount,
        });
    }
    drives.sort_by(|a, b| b.system.cmp(&a.system).then_with(|| a.mount.cmp(&b.mount)));
    drives
}

fn display_name(volume: &Volume, os: Os) -> String {
    match os {
        Os::Windows => {
            let letter = volume
                .mount
                .to_string_lossy()
                .trim_end_matches('\\')
                .to_string();
            let label = if volume.name.trim().is_empty() {
                if volume.removable {
                    "USB Drive"
                } else {
                    "Local Disk"
                }
            } else {
                volume.name.trim()
            };
            format!("{label} ({letter})")
        }
        _ if !volume.name.trim().is_empty() => volume.name.trim().to_string(),
        _ => volume
            .mount
            .file_name()
            .map_or_else(|| "Disk".to_string(), |n| n.to_string_lossy().into_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn used_never_underflows() {
        let d = DiskUsage {
            total: 10,
            available: 20,
        };
        assert_eq!(d.used(), 0);
        assert_eq!(
            DiskUsage {
                total: 0,
                available: 0
            }
            .used_fraction(),
            0.0
        );
    }

    fn volume(name: &str, mount: &str, total: u64) -> Volume {
        Volume {
            name: name.into(),
            mount: mount.into(),
            total,
            available: total / 2,
            removable: false,
            read_only: false,
        }
    }

    #[test]
    fn mac_shows_the_startup_disk_and_external_disks_only() {
        let mut installer = volume("Figma", "/Volumes/Figma", 300);
        installer.read_only = true;
        let mut root = volume("Macintosh HD", "/", 500);
        root.read_only = true;
        let drives = pick(
            vec![
                volume("Backup", "/Volumes/Backup", 1000),
                volume("Data", "/System/Volumes/Data", 500),
                root,
                installer,
                volume("Empty", "/Volumes/Card", 0),
            ],
            Os::Mac,
            Path::new("/"),
        );
        let names: Vec<&str> = drives.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["Macintosh HD", "Backup"]);
        assert!(drives[0].system);
    }

    #[test]
    fn windows_lists_every_drive_with_its_letter() {
        let mut usb = volume("", "E:\\", 64);
        usb.removable = true;
        let drives = pick(
            vec![volume("Data", "D:\\", 2000), usb, volume("", "C:\\", 500)],
            Os::Windows,
            Path::new("c:\\"),
        );
        let names: Vec<&str> = drives.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["Local Disk (C:)", "Data (D:)", "USB Drive (E:)"]);
        assert!(drives[0].system && !drives[1].system);
    }

    #[test]
    fn fraction_is_used_over_total() {
        let d = DiskUsage {
            total: 200,
            available: 50,
        };
        assert!((d.used_fraction() - 0.75).abs() < f32::EPSILON);
    }
}
