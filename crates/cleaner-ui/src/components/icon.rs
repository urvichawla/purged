use gpui::{Styled, Svg, svg};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Alert,
    Apps,
    ArrowRight,
    Check,
    ChevronDown,
    ChevronLeft,
    ChevronRight,
    Clock,
    Close,
    Copy,
    Download,
    Drive,
    Ellipsis,
    Eye,
    File,
    Folder,
    GitHub,
    Globe,
    Home,
    Image,
    Info,
    Layers,
    Map,
    Maximize,
    Minimize,
    Monitor,
    Play,
    Recycle,
    Refresh,
    Reset,
    Restore,
    Reveal,
    Scan,
    Search,
    Settings,
    Shield,
    Sun,
    Trash,
    Video,
    Wrench,
    Zap,
}

impl Icon {
    #[cfg(test)]
    pub const ALL: [Self; 41] = [
        Self::Apps,
        Self::ArrowRight,
        Self::Check,
        Self::ChevronDown,
        Self::ChevronRight,
        Self::Clock,
        Self::Copy,
        Self::Download,
        Self::Ellipsis,
        Self::File,
        Self::Folder,
        Self::GitHub,
        Self::Home,
        Self::Layers,
        Self::Map,
        Self::Play,
        Self::Refresh,
        Self::Reveal,
        Self::Scan,
        Self::Search,
        Self::Settings,
        Self::Shield,
        Self::Sun,
        Self::Trash,
        Self::Alert,
        Self::Close,
        Self::Eye,
        Self::Image,
        Self::Info,
        Self::Reset,
        Self::Video,
        Self::Zap,
        Self::Drive,
        Self::Maximize,
        Self::Minimize,
        Self::Restore,
        Self::Globe,
        Self::Monitor,
        Self::Recycle,
        Self::ChevronLeft,
        Self::Wrench,
    ];

    pub const fn path(self) -> &'static str {
        match self {
            Self::Apps => "icons/apps.svg",
            Self::Alert => "icons/alert.svg",
            Self::Close => "icons/close.svg",
            Self::Eye => "icons/eye.svg",
            Self::Image => "icons/image.svg",
            Self::Info => "icons/info.svg",
            Self::Reset => "icons/reset.svg",
            Self::Video => "icons/video.svg",
            Self::Drive => "icons/drive.svg",
            Self::Maximize => "icons/maximize.svg",
            Self::Minimize => "icons/minimize.svg",
            Self::Restore => "icons/restore.svg",
            Self::Globe => "icons/globe.svg",
            Self::Monitor => "icons/monitor.svg",
            Self::Recycle => "icons/recycle.svg",
            Self::ChevronLeft => "icons/chevron-left.svg",
            Self::ArrowRight => "icons/arrow-right.svg",
            Self::Check => "icons/check.svg",
            Self::ChevronDown => "icons/chevron-down.svg",
            Self::ChevronRight => "icons/chevron-right.svg",
            Self::Clock => "icons/clock.svg",
            Self::Copy => "icons/copy.svg",
            Self::Download => "icons/download.svg",
            Self::Ellipsis => "icons/ellipsis.svg",
            Self::File => "icons/file.svg",
            Self::Folder => "icons/folder.svg",
            Self::GitHub => "icons/github.svg",
            Self::Home => "icons/home.svg",
            Self::Layers => "icons/layers.svg",
            Self::Map => "icons/map.svg",
            Self::Play => "icons/play.svg",
            Self::Refresh => "icons/refresh.svg",
            Self::Reveal => "icons/reveal.svg",
            Self::Scan => "icons/scan.svg",
            Self::Search => "icons/search.svg",
            Self::Settings => "icons/settings.svg",
            Self::Shield => "icons/shield.svg",
            Self::Sun => "icons/sun.svg",
            Self::Trash => "icons/trash.svg",
            Self::Zap => "icons/zap.svg",
            Self::Wrench => "icons/wrench.svg",
        }
    }
}

pub fn icon(icon: Icon) -> Svg {
    svg().path(icon.path()).flex_none()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Assets;

    #[test]
    fn every_icon_is_embedded() {
        for icon in Icon::ALL {
            assert!(Assets::contains(icon.path()), "missing {}", icon.path());
        }
    }
}
