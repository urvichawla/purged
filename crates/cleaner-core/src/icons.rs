use std::path::{Path, PathBuf};

use crate::model::ScanSummary;

#[cfg(target_os = "macos")]
mod mac {
    use std::hash::{DefaultHasher, Hash, Hasher};
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};

    const SIZE: &str = "64";
    const CORE_TYPES: &str = "/System/Library/CoreServices/CoreTypes.bundle/Contents/Resources";

    pub fn cache_dir() -> Option<PathBuf> {
        let home = PathBuf::from(std::env::var_os("HOME")?);
        Some(
            home.join("Library/Caches")
                .join(crate::APP_ID)
                .join("icons"),
        )
    }

    pub fn source_for(path: &Path) -> PathBuf {
        if path.extension().is_some_and(|e| e == "app") {
            if let Some(icon) = bundle_icon(path) {
                return icon;
            }
            return Path::new(CORE_TYPES).join("GenericApplicationIcon.icns");
        }
        let generic = if path.is_dir() {
            "GenericFolderIcon.icns"
        } else {
            "GenericDocumentIcon.icns"
        };
        Path::new(CORE_TYPES).join(generic)
    }

    fn bundle_icon(app: &Path) -> Option<PathBuf> {
        let plist = app.join("Contents/Info.plist");
        let output = Command::new("/usr/bin/plutil")
            .args(["-extract", "CFBundleIconFile", "raw", "-o", "-"])
            .arg(&plist)
            .stderr(Stdio::null())
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let name = String::from_utf8(output.stdout).ok()?;
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        let resources = app.join("Contents/Resources");
        [resources.join(name), resources.join(format!("{name}.icns"))]
            .into_iter()
            .find(|p| p.is_file())
    }

    pub fn render(source: &Path, dir: &Path) -> Option<PathBuf> {
        let mut hasher = DefaultHasher::new();
        source.hash(&mut hasher);
        let target = dir.join(format!("{:016x}.png", hasher.finish()));
        if target.is_file() {
            return Some(target);
        }
        std::fs::create_dir_all(dir).ok()?;
        let status = Command::new("/usr/bin/sips")
            .args(["-s", "format", "png", "-Z", SIZE])
            .arg(source)
            .arg("--out")
            .arg(&target)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .ok()?;
        (status.success() && target.is_file()).then_some(target)
    }
}

#[cfg(target_os = "macos")]
pub fn icon_for(path: &Path) -> Option<PathBuf> {
    mac::render(&mac::source_for(path), &mac::cache_dir()?)
}

#[cfg(not(target_os = "macos"))]
pub fn icon_for(_path: &Path) -> Option<PathBuf> {
    None
}

pub fn attach(summary: &mut ScanSummary) {
    for item in summary
        .categories
        .iter_mut()
        .flat_map(|c| c.items.iter_mut())
    {
        item.icon = item.path.as_deref().and_then(icon_for);
    }
}
