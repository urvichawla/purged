use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::scan::DEFAULT_LARGE_FILE_THRESHOLD;

pub const THRESHOLDS: [u64; 3] = [100_000_000, 500_000_000, 1_000_000_000];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

impl Appearance {
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Accent {
    #[default]
    Lavender,
    Blue,
    Pink,
    Teal,
    Orange,
}

impl Accent {
    pub const ALL: [Self; 5] = [
        Self::Lavender,
        Self::Blue,
        Self::Pink,
        Self::Teal,
        Self::Orange,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Lavender => "lavender",
            Self::Blue => "blue",
            Self::Pink => "pink",
            Self::Teal => "teal",
            Self::Orange => "orange",
        }
    }
}

pub const DEFAULT_TRANSPARENCY: u8 = 50;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub appearance: Appearance,
    pub large_file_threshold: u64,
    pub accent: Accent,
    pub glass: bool,
    pub transparency: u8,
    pub animations: bool,
    pub confirm_delete: bool,
    pub skip_recycle_bin: bool,
    pub auto_update: bool,
    pub excluded: Vec<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            appearance: Appearance::System,
            large_file_threshold: DEFAULT_LARGE_FILE_THRESHOLD,
            accent: Accent::Pink,
            glass: true,
            transparency: DEFAULT_TRANSPARENCY,
            animations: true,
            confirm_delete: true,
            skip_recycle_bin: false,
            auto_update: false,
            excluded: Vec::new(),
        }
    }
}

fn flag(value: &str) -> Option<bool> {
    match value {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}

fn on_off(value: bool) -> &'static str {
    if value { "on" } else { "off" }
}

impl Settings {
    pub fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            match (key.trim(), value.trim()) {
                ("appearance", v) => {
                    if let Some(a) = Appearance::ALL.into_iter().find(|a| a.key() == v) {
                        settings.appearance = a;
                    }
                }
                ("large_file_threshold", v) => {
                    if let Ok(n) = v.parse::<u64>()
                        && THRESHOLDS.contains(&n)
                    {
                        settings.large_file_threshold = n;
                    }
                }
                ("accent", v) => {
                    if let Some(a) = Accent::ALL.into_iter().find(|a| a.key() == v) {
                        settings.accent = a;
                    }
                }
                ("transparency", v) => {
                    if let Ok(n) = v.parse::<u8>()
                        && n <= 100
                    {
                        settings.transparency = n;
                    }
                }
                ("glass", v) => settings.glass = flag(v).unwrap_or(settings.glass),
                ("animations", v) => settings.animations = flag(v).unwrap_or(settings.animations),
                ("confirm_delete", v) => {
                    settings.confirm_delete = flag(v).unwrap_or(settings.confirm_delete)
                }
                ("skip_recycle_bin", v) => {
                    settings.skip_recycle_bin = flag(v).unwrap_or(settings.skip_recycle_bin)
                }
                ("auto_update", v) => {
                    settings.auto_update = flag(v).unwrap_or(settings.auto_update)
                }
                ("exclude", v) if !v.is_empty() => {
                    let path = PathBuf::from(v);
                    if path.is_absolute() && !settings.excluded.contains(&path) {
                        settings.excluded.push(path);
                    }
                }
                _ => {}
            }
        }
        settings
    }

    pub fn is_excluded(&self, path: &Path) -> bool {
        self.excluded.iter().any(|dir| path.starts_with(dir))
    }

    pub fn to_text(&self) -> String {
        let excluded: String = self
            .excluded
            .iter()
            .map(|p| format!("exclude={}\n", p.display()))
            .collect();
        excluded
            + &format!(
                "appearance={}\nlarge_file_threshold={}\naccent={}\nglass={}\ntransparency={}\nanimations={}\nconfirm_delete={}\nskip_recycle_bin={}\nauto_update={}\n",
                self.appearance.key(),
                self.large_file_threshold,
                self.accent.key(),
                on_off(self.glass),
                self.transparency,
                on_off(self.animations),
                on_off(self.confirm_delete),
                on_off(self.skip_recycle_bin),
                on_off(self.auto_update),
            )
    }

    pub fn load_from(path: &Path) -> Self {
        fs::read_to_string(path)
            .map(|t| Self::parse(&t))
            .unwrap_or_default()
    }

    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(path, self.to_text())
    }

    pub fn default_path() -> Option<PathBuf> {
        let home =
            PathBuf::from(std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?);
        let dir = if cfg!(target_os = "macos") {
            home.join("Library/Application Support").join(crate::APP_ID)
        } else if cfg!(target_os = "windows") {
            std::env::var_os("APPDATA")
                .map_or_else(|| home.join("AppData/Roaming"), PathBuf::from)
                .join(crate::APP_NAME)
        } else {
            home.join(".config/purged")
        };
        Some(dir.join("settings.txt"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_ignores_junk() {
        let (projects, backup, inside, outside) = if cfg!(windows) {
            (
                r"C:\Users\me\Projects",
                r"D:\Backup",
                r"C:\Users\me\Projects\app\big.mov",
                r"C:\Users\me\Projectsx\a",
            )
        } else {
            (
                "/Users/me/Projects",
                "/Volumes/Backup",
                "/Users/me/Projects/app/big.mov",
                "/Users/me/Projectsx/a",
            )
        };
        let s = Settings {
            appearance: Appearance::Dark,
            large_file_threshold: 500_000_000,
            accent: Accent::Teal,
            glass: false,
            transparency: 80,
            animations: false,
            confirm_delete: true,
            skip_recycle_bin: true,
            auto_update: true,
            excluded: vec![projects.into(), backup.into()],
        };
        assert_eq!(Settings::parse(&s.to_text()), s);
        assert!(s.is_excluded(Path::new(inside)));
        assert!(!s.is_excluded(Path::new(outside)));
        let odd = Settings::parse(
            "appearance=purple\nlarge_file_threshold=7\naccent=gold\nglass=maybe\ntransparency=300\nnoise\n",
        );
        assert_eq!(odd, Settings::default());
    }

    #[test]
    fn saves_and_loads_from_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a/b/settings.txt");
        assert_eq!(Settings::load_from(&path), Settings::default());
        let s = Settings {
            appearance: Appearance::Light,
            large_file_threshold: 1_000_000_000,
            ..Settings::default()
        };
        s.save_to(&path).unwrap();
        assert_eq!(Settings::load_from(&path), s);
    }
}
