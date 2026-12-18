mod scale;

pub use scale::{font, space, weight};

use cleaner_core::settings::{Accent, Settings};
use gpui::{
    App, Background, BoxShadow, Global, Hsla, Pixels, SharedString, WindowAppearance,
    WindowBackgroundAppearance, hsla, linear_color_stop, linear_gradient, point, px,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Light,
    Dark,
}

impl Mode {
    pub fn from_appearance(appearance: WindowAppearance) -> Self {
        match appearance {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Self::Dark,
            _ => Self::Light,
        }
    }

    pub fn toggled(self) -> Self {
        match self {
            Self::Light => Self::Dark,
            Self::Dark => Self::Light,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    MacOs,
    Windows,
}

impl Platform {
    pub fn current() -> Self {
        match std::env::var("CLEANER_PLATFORM").as_deref() {
            Ok("windows") => return Self::Windows,
            Ok("macos") => return Self::MacOs,
            _ => {}
        }
        if cfg!(target_os = "windows") {
            Self::Windows
        } else {
            Self::MacOs
        }
    }

    pub fn backdrop(self) -> WindowBackgroundAppearance {
        match self {
            Self::MacOs => WindowBackgroundAppearance::Blurred,
            Self::Windows => WindowBackgroundAppearance::MicaBackdrop,
        }
    }

    pub fn device_noun(self) -> &'static str {
        match self {
            Self::MacOs => "Mac",
            Self::Windows => "PC",
        }
    }
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub tint_from: Hsla,
    pub tint_to: Hsla,
    pub panel: Hsla,
    pub canvas: Hsla,
    pub panel_border: Hsla,
    pub surface_from: Hsla,
    pub surface_to: Hsla,
    pub surface_border: Hsla,
    pub highlight: Hsla,
    pub control: Hsla,
    pub control_hover: Hsla,
    pub selection: Hsla,
    pub divider: Hsla,
    pub text: Hsla,
    pub heading: Hsla,
    pub text_muted: Hsla,
    pub text_faint: Hsla,
    pub accent: Hsla,
    pub accent_soft: Hsla,
    pub on_accent: Hsla,
    pub success: Hsla,
    pub shadow: Hsla,
}

#[derive(Clone, Copy)]
pub struct Metrics {
    pub radius_panel: Pixels,
    pub radius_card: Pixels,
    pub radius_control: Pixels,
    pub sidebar_width: Pixels,
    pub inset: Pixels,
    pub titlebar_inset: Pixels,
    pub content_padding: Pixels,
    pub gap: Pixels,
}

#[derive(Clone)]
pub struct Theme {
    pub mode: Mode,
    pub platform: Platform,
    pub palette: Palette,
    pub metrics: Metrics,
    pub font_family: SharedString,
    pub animations: bool,
}

impl Global for Theme {}

const fn deg(h: f32, s: f32, l: f32, a: f32) -> Hsla {
    hsla(h / 360.0, s, l, a)
}

fn hex(rgb: u32) -> Hsla {
    gpui::rgb(rgb).into()
}

const fn white(a: f32) -> Hsla {
    hsla(0.0, 0.0, 1.0, a)
}

impl Theme {
    pub fn new(platform: Platform, mode: Mode) -> Self {
        Self {
            mode,
            platform,
            palette: match mode {
                Mode::Light => Self::light(),
                Mode::Dark => Self::dark(),
            },
            metrics: Metrics {
                radius_panel: px(16.0),
                radius_card: px(16.0),
                radius_control: px(10.0),
                sidebar_width: px(268.0),
                inset: px(16.0),
                titlebar_inset: match platform {
                    Platform::MacOs => px(50.0),
                    Platform::Windows => px(36.0),
                },
                content_padding: px(30.0),
                gap: px(12.0),
            },
            font_family: match platform {
                Platform::MacOs => ".SystemUIFont".into(),
                Platform::Windows => "Segoe UI Variable Text".into(),
            },
            animations: true,
        }
    }

    fn light() -> Palette {
        let ink = hex(0x19182D);
        let line = hex(0xDEDAEA);
        Palette {
            tint_from: hex(0xF1F0FA).opacity(0.96),
            tint_to: hex(0xEDE8F8).opacity(0.96),
            panel: white(0.4),
            canvas: white(0.0),
            panel_border: white(0.7),
            surface_from: white(0.61),
            surface_to: hsla(250.0 / 360.0, 0.8, 0.97, 0.46),
            surface_border: white(0.78),
            highlight: white(0.95),
            control: hex(0xF4F2FA).opacity(0.9),
            control_hover: hex(0xEAE6F5),
            selection: white(0.96),
            divider: line.opacity(0.8),
            text: ink,
            heading: hex(0x3A3570),
            text_muted: hex(0x68677D),
            text_faint: hex(0x9896AB),
            accent: hex(0xE66BAF),
            accent_soft: hex(0xF4D8EC),
            on_accent: ink,
            success: hex(0x42B98B),
            shadow: deg(252.0, 0.45, 0.42, 0.14),
        }
    }

    fn dark() -> Palette {
        let ink = hex(0xF5F4FF);
        Palette {
            tint_from: hex(0x111326).opacity(0.96),
            tint_to: hex(0x151630).opacity(0.96),
            panel: hex(0x1A1B31).opacity(0.85),
            canvas: white(0.0),
            panel_border: white(0.1),
            surface_from: hex(0x24253F).opacity(0.94),
            surface_to: hex(0x202139).opacity(0.9),
            surface_border: white(0.12),
            highlight: white(0.08),
            control: white(0.06),
            control_hover: white(0.11),
            selection: white(0.1),
            divider: white(0.08),
            text: ink,
            heading: hex(0xE9E7FF),
            text_muted: hex(0xAAA9C0),
            text_faint: hex(0x77768E),
            accent: hex(0xE879B7),
            accent_soft: hex(0x4A2E48),
            on_accent: ink,
            success: hex(0x42B98B),
            shadow: deg(245.0, 0.5, 0.03, 0.55),
        }
    }

    pub fn backdrop(&self) -> &'static str {
        match self.mode {
            Mode::Light => "art/backdrop-light.svg",
            Mode::Dark => "art/backdrop-dark.svg",
        }
    }

    pub fn backdrop_base(&self) -> Background {
        let (angle, from, to) = match self.mode {
            Mode::Light => (180.0, hex(0xDFE3FF), hex(0xE4D6F8)),
            Mode::Dark => (135.0, hex(0x0F1124), hex(0x16132E)),
        };
        linear_gradient(
            angle,
            linear_color_stop(from, 0.0),
            linear_color_stop(to, 1.0),
        )
    }

    pub fn styled(platform: Platform, mode: Mode, settings: &Settings) -> Self {
        let mut theme = Self::new(platform, mode);
        theme.animations = settings.animations;
        let p = &mut theme.palette;
        p.accent = accent_color(settings.accent, mode);
        if settings.glass {
            let t = f32::from(settings.transparency.min(100)) / 100.0;
            let (from, to, panel) = match mode {
                Mode::Light => (0.9 - 0.58 * t, 0.74 - 0.56 * t, 0.62 - 0.46 * t),
                Mode::Dark => (1.14 - 0.4 * t, 1.1 - 0.4 * t, 1.05 - 0.4 * t),
            };
            p.surface_from.a = from.clamp(0.2, 0.99);
            p.surface_to.a = to.clamp(0.12, 0.99);
            p.panel.a = panel.clamp(0.1, 0.99);
        } else {
            let (from, to, panel) = match mode {
                Mode::Light => (white(1.0), white(0.98), white(0.9)),
                Mode::Dark => (hex(0x24253F), hex(0x202139), hex(0x1A1B31)),
            };
            p.surface_from = from;
            p.surface_to = to;
            p.panel = panel;
        }
        theme
    }

    pub fn link(&self) -> Hsla {
        let mut color = self.palette.accent;
        if self.mode == Mode::Light {
            color.l = (color.l - 0.16).max(0.3);
        }
        color
    }

    pub fn outline_fill(&self) -> Hsla {
        gpui::white().opacity(0.0)
    }

    pub fn outline_hover(&self) -> Hsla {
        self.palette.control_hover
    }

    pub fn warning(&self) -> Hsla {
        let mut color = self.palette.accent;
        match self.mode {
            Mode::Light => color.l = (color.l - 0.16).max(0.3),
            Mode::Dark => color.l = (color.l + 0.08).min(0.82),
        }
        color
    }

    pub fn outline_border(&self) -> Hsla {
        match self.mode {
            Mode::Light => hex(0xD5D0E4),
            Mode::Dark => gpui::white().opacity(0.16),
        }
    }

    pub fn solid(&self) -> Hsla {
        match self.mode {
            Mode::Light => hsla(0.0, 0.0, 1.0, 0.95),
            Mode::Dark => hsla(250.0 / 360.0, 0.22, 0.15, 0.97),
        }
    }

    pub fn animate(&self, cx: &App) -> bool {
        self.animations && !cx.reduce_motion()
    }

    pub fn elevation(&self) -> Vec<BoxShadow> {
        vec![
            BoxShadow {
                color: self.palette.shadow,
                offset: point(px(0.0), px(16.0)),
                blur_radius: px(40.0),
                spread_radius: px(-14.0),
                inset: false,
            },
            BoxShadow {
                color: self.palette.highlight,
                offset: point(px(0.0), px(1.0)),
                blur_radius: px(0.0),
                spread_radius: px(0.0),
                inset: true,
            },
        ]
    }
}

pub fn accent_color(accent: Accent, mode: Mode) -> Hsla {
    let mut color = match accent {
        Accent::Lavender => hex(0x7565DF),
        Accent::Blue => hex(0x53A9E8),
        Accent::Pink => match mode {
            Mode::Light => hex(0xE66BAF),
            Mode::Dark => hex(0xE879B7),
        },
        Accent::Teal => hex(0x42B98B),
        Accent::Orange => hex(0xEE8A3C),
    };
    if mode == Mode::Dark && accent != Accent::Pink {
        color.l = (color.l + 0.08).min(0.78);
    }
    color
}

pub fn tabular() -> gpui::FontFeatures {
    gpui::FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)]))
}

pub trait ActiveTheme {
    fn theme(&self) -> &Theme;
}

impl ActiveTheme for App {
    fn theme(&self) -> &Theme {
        self.global::<Theme>()
    }
}
