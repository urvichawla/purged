use std::borrow::Cow;

use gpui::{AssetSource, SharedString};

macro_rules! embed {
    ($($path:literal),* $(,)?) => {
        &[$(($path, include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/", $path)))),*]
    };
}

static FILES: &[(&str, &[u8])] = embed!(
    "art/backdrop-dark.svg",
    "art/backdrop-done.svg",
    "art/backdrop-light.svg",
    "art/glass.svg",
    "art/logo.svg",
    "art/orb-back.svg",
    "art/orb-ball.svg",
    "art/orb-shine.svg",
    "art/success.svg",
    "art/tiles/applications.svg",
    "art/tiles/documents.svg",
    "art/tiles/downloads.svg",
    "art/tiles/movies.svg",
    "art/tiles/others.svg",
    "art/tiles/photos.svg",
    "icons/apps.svg",
    "icons/alert.svg",
    "icons/close.svg",
    "icons/eye.svg",
    "icons/image.svg",
    "icons/info.svg",
    "icons/reset.svg",
    "icons/video.svg",
    "icons/drive.svg",
    "icons/maximize.svg",
    "icons/minimize.svg",
    "icons/restore.svg",
    "icons/globe.svg",
    "icons/monitor.svg",
    "icons/recycle.svg",
    "icons/chevron-left.svg",
    "icons/arrow-right.svg",
    "icons/check.svg",
    "icons/chevron-down.svg",
    "icons/chevron-right.svg",
    "icons/github.svg",
    "icons/search.svg",
    "icons/clock.svg",
    "icons/copy.svg",
    "icons/download.svg",
    "icons/ellipsis.svg",
    "icons/file.svg",
    "icons/folder.svg",
    "icons/home.svg",
    "icons/layers.svg",
    "icons/map.svg",
    "icons/play.svg",
    "icons/refresh.svg",
    "icons/reveal.svg",
    "icons/scan.svg",
    "icons/settings.svg",
    "icons/shield.svg",
    "icons/sun.svg",
    "icons/trash.svg",
    "icons/zap.svg",
    "icons/wrench.svg",
);

pub struct Assets;

impl Assets {
    pub fn contains(path: &str) -> bool {
        FILES.iter().any(|(p, _)| *p == path)
    }
}

impl AssetSource for Assets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        Ok(FILES
            .iter()
            .find(|(p, _)| *p == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(FILES
            .iter()
            .filter(|(p, _)| p.starts_with(path))
            .map(|(p, _)| SharedString::from(*p))
            .collect())
    }
}
