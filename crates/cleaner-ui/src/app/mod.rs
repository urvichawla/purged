pub(crate) mod after;
mod apps;
mod browse;
mod caption;
pub(crate) mod cleaning;
mod cleanup;
mod drives;
mod duplicates;
#[cfg(test)]
mod flow_tests;
mod jobs;
mod large;
mod maintenance;
pub(crate) mod purge;
mod scanning;
mod settings;
mod sheet;
mod sidebar;
mod staging;
mod startup;
pub(crate) mod updates;

use gpui::prelude::FluentBuilder;

use std::time::Duration;

use std::collections::HashSet;
use std::path::PathBuf;

use std::sync::Arc;

use cleaner_core::access::{self, Access};
use cleaner_core::apps::InstalledApp;
use cleaner_core::bin::{Bin, Contents};
use cleaner_core::duplicates::DuplicateGroup;
use cleaner_core::junk::{JunkGroup, JunkKind};
use cleaner_core::scan::Locations;
use cleaner_core::scan::Progress;
use cleaner_core::settings::{Appearance, Settings};
use cleaner_core::startup::StartupItem;
use cleaner_core::{CategoryKind, DiskUsage, Snapshot, demo};

pub(crate) use apps::AppSort;
pub(crate) use browse::ItemPick;
pub(crate) use duplicates::DupeSort;
use gpui::{
    Animation, AnimationExt, AnyElement, Context, ElementId, FocusHandle, InteractiveElement,
    IntoElement, ObjectFit, ParentElement, Render, SharedString, StatefulInteractiveElement,
    Styled, StyledImage, Subscription, Task, Window, WindowControlArea, div, ease_out_quint, img,
    px,
};
pub(crate) use jobs::Load;
pub(crate) use large::LargeSort;
pub(crate) use scanning::ScanState;
pub(crate) use sheet::{Sheet, all_permanent, mixed_fate};
pub(crate) use startup::StartupSort;

use crate::components::Icon;
use crate::theme::{ActiveTheme, Mode, Platform, Theme};

pub(crate) use cleaner_core::update::REPOSITORY;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Overview,
    SmartCleanup,
    StorageMap,
    Duplicates,
    LargeFiles,
    Applications,
    Startup,
    Maintenance,
    Settings,
    CleanupComplete,
}

impl Screen {
    pub fn navigation(platform: Platform) -> &'static [Screen] {
        use Screen::*;
        match platform {
            Platform::MacOs => &[
                Overview,
                SmartCleanup,
                StorageMap,
                Duplicates,
                LargeFiles,
                Applications,
                Startup,
                Settings,
            ],
            Platform::Windows => &[
                Overview,
                SmartCleanup,
                StorageMap,
                Duplicates,
                LargeFiles,
                Applications,
                Startup,
                Maintenance,
                Settings,
            ],
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::SmartCleanup => "Smart Cleanup",
            Self::StorageMap => "Storage Map",
            Self::Duplicates => "Duplicates",
            Self::LargeFiles => "Large Files",
            Self::Applications => "Applications",
            Self::Startup => "Startup Apps",
            Self::Maintenance => "Maintenance",
            Self::Settings => "Settings",
            Self::CleanupComplete => "Cleanup Complete",
        }
    }

    fn from_slug(slug: &str) -> Option<Self> {
        Some(match slug {
            "overview" => Self::Overview,
            "smart-cleanup" => Self::SmartCleanup,
            "storage-map" => Self::StorageMap,
            "duplicates" => Self::Duplicates,
            "large-files" => Self::LargeFiles,
            "applications" => Self::Applications,
            "startup" => Self::Startup,
            "maintenance" => Self::Maintenance,
            "settings" => Self::Settings,
            "cleanup-complete" => Self::CleanupComplete,
            _ => return None,
        })
    }

    pub fn icon(self) -> Icon {
        match self {
            Self::Overview => Icon::Home,
            Self::SmartCleanup => Icon::Zap,
            Self::StorageMap => Icon::Map,
            Self::Duplicates => Icon::Copy,
            Self::LargeFiles => Icon::Folder,
            Self::Applications => Icon::Apps,
            Self::Startup => Icon::Play,
            Self::Maintenance => Icon::Wrench,
            Self::Settings => Icon::Settings,
            Self::CleanupComplete => Icon::Check,
        }
    }
}

pub(crate) struct Setup {
    pub locations: Option<Locations>,
    pub demo: bool,
    pub screen: Screen,
    pub settings_path: Option<PathBuf>,
    pub forced_mode: Option<Mode>,
    pub bin: Bin,
    pub updates: updates::Updates,
}

impl Setup {
    fn from_env() -> Self {
        Self {
            locations: Locations::current(),
            demo: std::env::var_os("CLEANER_DEMO").is_some(),
            screen: std::env::var("CLEANER_SCREEN")
                .ok()
                .and_then(|slug| Screen::from_slug(&slug))
                .unwrap_or(Screen::Overview),
            settings_path: Settings::default_path(),
            forced_mode: match std::env::var("CLEANER_THEME").as_deref() {
                Ok("light") => Some(Mode::Light),
                Ok("dark") => Some(Mode::Dark),
                _ => None,
            },
            bin: Bin::system(),
            updates: updates::Updates::new(
                cleaner_core::update::Source::current(),
                cleaner_core::update::installed_at(),
                cleaner_core::update::work_dir(),
            ),
        }
    }
}

pub struct CleanerApp {
    pub(crate) screen: Screen,
    pub(crate) snapshot: Snapshot,
    pub(crate) selected_category: CategoryKind,
    pub(crate) browser: Option<browse::Browser>,
    pub(crate) app_removing: Option<apps::Removing>,
    pub(crate) startup_busy: HashSet<PathBuf>,
    pub(crate) maintenance: Load<Vec<cleaner_core::maintenance::Measured>>,
    pub(crate) maint_picked: std::collections::BTreeSet<cleaner_core::maintenance::Chore>,
    pub(crate) maint_running: Option<maintenance::Maintaining>,
    pub(crate) scan_state: ScanState,
    pub(crate) locations: Option<Locations>,
    pub(crate) demo: bool,
    pub(crate) junk: Load<Vec<JunkGroup>>,
    pub(crate) junk_off: HashSet<JunkKind>,
    pub(crate) junk_open: HashSet<JunkKind>,
    pub(crate) junk_skip: HashSet<std::path::PathBuf>,
    pub(crate) large_selected: HashSet<PathBuf>,
    pub(crate) large_filter: Option<cleaner_core::duplicates::FileType>,
    pub(crate) large_sort: LargeSort,
    pub(crate) large_place: Option<usize>,
    pub(crate) large_drive: Load<(PathBuf, Vec<cleaner_core::scan::LargeFile>)>,
    pub(crate) dupes: Load<Vec<DuplicateGroup>>,
    pub(crate) dupe_picked: HashSet<PathBuf>,
    pub(crate) dupe_progress: Option<Arc<Progress>>,
    pub(crate) dupe_filter: Option<cleaner_core::duplicates::FileType>,
    pub(crate) dupe_sort: DupeSort,
    pub(crate) dupe_thumbs: std::collections::HashMap<PathBuf, PathBuf>,
    pub(crate) _thumb_task: Option<gpui::Task<()>>,
    pub(crate) apps: Load<Vec<InstalledApp>>,
    pub(crate) app_selected: Option<PathBuf>,
    pub(crate) app_ticked: HashSet<PathBuf>,
    pub(crate) app_query: String,
    pub(crate) app_sort: AppSort,
    pub(crate) app_unused: bool,
    pub(crate) search_focus: FocusHandle,
    pub(crate) startup_focus: FocusHandle,
    pub(crate) startup_query: String,
    pub(crate) startup_filter: Option<bool>,
    pub(crate) startup_sort: StartupSort,
    pub(crate) menu_open: Option<&'static str>,
    pub(crate) item_menu: Option<browse::ItemMenu>,
    pub(crate) startup: Load<Vec<StartupItem>>,
    pub(crate) quiet_trash: bool,
    pub(crate) bin: Bin,
    pub(crate) bin_contents: Load<Option<Contents>>,
    pub(crate) undo: Option<after::Undo>,
    pub(crate) returned: Option<after::Returned>,
    pub(crate) settling: Option<after::Settling>,
    pub(crate) trashing: Option<Task<()>>,
    pub(crate) purge: Option<purge::Purge>,
    pub(crate) cleaning: Option<cleaning::Cleaning>,
    pub(crate) viewport: gpui::Size<gpui::Pixels>,
    pub(crate) content_scroll: gpui::ScrollHandle,
    pub(crate) came_from: Screen,
    pub(crate) notice: Option<SharedString>,
    pub(crate) settings: Settings,
    pub(crate) login_on: bool,
    pub(crate) drives: Vec<cleaner_core::Drive>,
    pub(crate) shown_drive: Option<PathBuf>,
    settings_path: Option<PathBuf>,
    pub(crate) history: Vec<cleaner_core::history::Entry>,
    pub(crate) usage: Vec<cleaner_core::usage::Sample>,
    pub(crate) sheet: Option<Sheet>,
    pub(crate) updates: updates::Updates,
    pub(crate) quick_pending: bool,
    follow_system: bool,
    _appearance: Subscription,
    _activation: Subscription,
    pub(crate) disk_access: Access,
}

impl CleanerApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::with_setup(window, cx, Setup::from_env())
    }

    pub(crate) fn with_setup(window: &mut Window, cx: &mut Context<Self>, setup: Setup) -> Self {
        let forced_mode = setup.forced_mode;
        let settings_path = setup.settings_path;
        let settings = settings_path
            .as_deref()
            .map(Settings::load_from)
            .unwrap_or_default();
        let saved_mode = match settings.appearance {
            Appearance::System => None,
            Appearance::Light => Some(Mode::Light),
            Appearance::Dark => Some(Mode::Dark),
        };
        let mode = forced_mode
            .or(saved_mode)
            .unwrap_or_else(|| Mode::from_appearance(window.appearance()));
        cx.set_global(Theme::styled(Platform::current(), mode, &settings));
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.refresh_access(cx);
            } else {
                this.release_purge(false, cx);
            }
            cx.notify();
        });
        let disk_access = if setup.demo {
            Access::Granted
        } else {
            setup
                .locations
                .as_ref()
                .map_or(Access::Unknown, |l| access::full_disk_access(&l.home))
        };
        let appearance = cx.observe_window_appearance(window, |this, window, cx| {
            if this.follow_system {
                this.apply_mode(Mode::from_appearance(window.appearance()), cx);
            }
        });
        let disk = DiskUsage::system();
        let demo_mode = setup.demo;
        let snapshot = if demo_mode {
            demo::snapshot(disk)
        } else {
            Snapshot {
                disk: disk.unwrap_or(DiskUsage {
                    total: 0,
                    available: 0,
                }),
                scan: None,
                last_cleanup: None,
            }
        };
        let usage = if demo_mode {
            demo::usage(snapshot.disk.used())
        } else {
            let mut samples = Vec::new();
            if let (Some(path), Some(disk)) = (settings_path.as_deref(), disk) {
                let path = path.with_file_name("usage.txt");
                samples = cleaner_core::usage::load_from(&path);
                let sample = cleaner_core::usage::Sample {
                    at: std::time::SystemTime::now(),
                    used: disk.used(),
                };
                let _ = cleaner_core::usage::record(&path, &mut samples, sample);
            }
            samples
        };
        let drives = if demo_mode {
            demo::drives(snapshot.disk)
        } else {
            cleaner_core::disk::drives()
        };
        let login_on = !demo_mode
            && setup
                .locations
                .as_ref()
                .is_some_and(|l| cleaner_core::login::is_on(&l.home));
        let mut app = Self {
            login_on,
            drives,
            shown_drive: None,
            usage,
            screen: setup.screen,
            browser: None,
            app_removing: None,
            startup_busy: HashSet::new(),
            maintenance: Load::Idle,
            maint_picked: cleaner_core::maintenance::Chore::ALL
                .into_iter()
                .filter(|c| c.picked_by_default())
                .collect(),
            maint_running: None,
            selected_category: snapshot
                .scan
                .as_ref()
                .and_then(|s| s.default_category())
                .unwrap_or(CategoryKind::Applications),
            snapshot,
            scan_state: ScanState::Idle,
            locations: setup.locations.map(|mut l| {
                l.large_file_threshold = settings.large_file_threshold;
                l
            }),
            demo: demo_mode,
            junk: Load::Idle,
            junk_off: HashSet::from([JunkKind::OldProjects]),
            junk_open: HashSet::new(),
            junk_skip: HashSet::new(),
            large_selected: HashSet::new(),
            large_filter: None,
            large_sort: LargeSort::Size,
            large_place: None,
            large_drive: Load::Idle,
            dupes: Load::Idle,
            dupe_picked: HashSet::new(),
            dupe_progress: None,
            dupe_filter: None,
            dupe_sort: DupeSort::Size,
            dupe_thumbs: std::collections::HashMap::new(),
            _thumb_task: None,
            apps: Load::Idle,
            app_selected: None,
            app_ticked: HashSet::new(),
            app_query: String::new(),
            app_sort: AppSort::Size,
            app_unused: false,
            search_focus: cx.focus_handle(),
            startup_focus: cx.focus_handle(),
            startup_query: String::new(),
            startup_filter: None,
            startup_sort: StartupSort::Name,
            menu_open: None,
            item_menu: None,
            startup: Load::Idle,
            quiet_trash: false,
            bin: setup.bin,
            bin_contents: Load::Idle,
            undo: (demo_mode && setup.screen == Screen::CleanupComplete).then(|| after::Undo {
                items: demo::trashed(),
                before: after::Before::default(),
            }),
            returned: None,
            settling: None,
            trashing: None,
            purge: None,
            cleaning: None,
            viewport: gpui::size(px(1240.0), px(765.0)),
            content_scroll: gpui::ScrollHandle::new(),
            came_from: Screen::Overview,
            notice: None,
            follow_system: forced_mode.is_none() && saved_mode.is_none(),
            sheet: None,
            updates: setup.updates,
            quick_pending: false,
            history: if demo_mode {
                demo::history()
            } else {
                settings_path
                    .as_deref()
                    .map(|p| cleaner_core::history::load_from(&p.with_file_name("history.txt")))
                    .unwrap_or_default()
            },
            settings,
            settings_path,
            _appearance: appearance,
            _activation: activation,
            disk_access,
        };
        if !demo_mode {
            app.start_scan(cx);
        }
        app.prepare(app.screen, cx);
        if let Some(place) = app.updates.place.clone() {
            cx.background_executor()
                .spawn(async move { cleaner_core::update::sweep(&place) })
                .detach();
        }
        if app.settings.auto_update {
            app.look_for_updates(cx);
        }
        if let Some(path) = std::env::var_os("CLEANER_BROWSE") {
            app.browse(path.into(), cx);
        }
        app
    }

    pub(crate) fn refresh_access(&mut self, cx: &mut Context<Self>) {
        if self.demo {
            return;
        }
        let now = self
            .locations
            .as_ref()
            .map_or(Access::Unknown, |l| access::full_disk_access(&l.home));
        if now != self.disk_access {
            self.disk_access = now;
            cx.notify();
        }
    }

    pub(crate) fn return_target(&self) -> Screen {
        match self.came_from {
            Screen::Overview | Screen::SmartCleanup | Screen::CleanupComplete => Screen::Overview,
            other => other,
        }
    }

    pub(crate) fn open_settings(&mut self, cx: &mut Context<Self>) {
        if self.cleaning.is_some() {
            return;
        }
        self.sheet = None;
        self.menu_open = None;
        self.navigate(Screen::Settings, cx);
        cx.notify();
    }

    pub(crate) fn navigate(&mut self, screen: Screen, cx: &mut Context<Self>) {
        if self.screen != screen {
            self.screen = screen;
            self.item_menu = None;
            self.content_scroll.set_offset(gpui::Point::default());
            self.prepare(screen, cx);
            cx.notify();
        }
    }

    pub(crate) fn select_category(&mut self, kind: CategoryKind, cx: &mut Context<Self>) {
        if self.selected_category != kind || self.browser.is_some() {
            self.selected_category = kind;
            self.browser = None;
            cx.notify();
        }
    }

    pub(crate) fn toggle_menu(&mut self, menu: &'static str, cx: &mut Context<Self>) {
        self.menu_open = if self.menu_open == Some(menu) {
            None
        } else {
            Some(menu)
        };
        cx.notify();
    }

    pub(crate) fn close_menu(&mut self, cx: &mut Context<Self>) {
        if self.menu_open.take().is_some() {
            cx.notify();
        }
    }

    pub(crate) fn apply_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        if cx.theme().mode != mode {
            let platform = cx.theme().platform;
            cx.set_global(Theme::styled(platform, mode, &self.settings));
            cx.notify();
        }
    }

    fn screen_content(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        match self.screen {
            Screen::Overview => self.overview(theme, cx).into_any_element(),
            Screen::StorageMap => self.storage_map(theme, cx).into_any_element(),
            Screen::SmartCleanup => self.smart_cleanup(theme, cx).into_any_element(),
            Screen::LargeFiles => self.large_files(theme, cx).into_any_element(),
            Screen::Duplicates => self.duplicates(theme, cx).into_any_element(),
            Screen::Applications => self.applications(theme, cx).into_any_element(),
            Screen::Settings => self.settings_screen(theme, cx).into_any_element(),
            Screen::Startup => self.startup_screen(theme, cx).into_any_element(),
            Screen::Maintenance => self.maintenance_screen(theme, cx).into_any_element(),
            Screen::CleanupComplete => self.cleanup_complete(theme, cx).into_any_element(),
        }
    }

    pub(crate) fn scale(&self) -> f32 {
        let w = f32::from(self.viewport.width) / 1240.0;
        let h = f32::from(self.viewport.height) / 765.0;
        w.min(h).clamp(1.0, 1.5)
    }

    fn enter_transition(&self, content: AnyElement, cx: &Context<Self>) -> AnyElement {
        let body = if matches!(self.screen, Screen::Applications | Screen::CleanupComplete) {
            div().size_full()
        } else {
            div().w_full().min_h_full().flex().flex_col()
        }
        .child(content);
        if !cx.theme().animate(cx) {
            return body.into_any_element();
        }
        body.with_animation(
            ElementId::named_usize("screen", self.screen as usize),
            Animation::new(Duration::from_millis(220)).with_easing(ease_out_quint()),
            |el, t| el.opacity(t).mt(px(12.0 * (1.0 - t))),
        )
        .into_any_element()
    }
}

impl Render for CleanerApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.viewport = window.viewport_size();
        let theme = cx.theme().clone();
        let p = theme.palette;
        let m = theme.metrics;
        let content = if self.cleaning.is_some() {
            self.cleaning_view(&theme, cx).into_any_element()
        } else {
            let content = self.screen_content(&theme, cx);
            self.enter_transition(content, cx)
        };

        let body = if self.cleaning.is_some() || self.screen == Screen::CleanupComplete {
            div().size_full().child(content)
        } else {
            div()
                .size_full()
                .flex()
                .child(self.sidebar(&theme, cx))
                .child(
                    div()
                        .id("content")
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .overflow_y_scroll()
                        .track_scroll(&self.content_scroll)
                        .bg(p.canvas)
                        .pl(m.content_padding)
                        .pr(px(38.0))
                        .pt(px(24.0))
                        .pb(px(28.0))
                        .child(content),
                )
        };

        let backdrop = theme.backdrop();
        let ready = window
            .use_asset::<gpui::ImgResourceLoader>(&gpui::Resource::Embedded(backdrop.into()), cx)
            .is_some_and(|art| art.is_ok());
        let art = img(backdrop)
            .absolute()
            .inset_0()
            .size_full()
            .object_fit(ObjectFit::Cover);
        let art = if theme.animate(cx) {
            art.with_animation(
                ElementId::Name(backdrop.into()),
                Animation::new(Duration::from_millis(220)).with_easing(ease_out_quint()),
                |el, t| el.opacity(t),
            )
            .into_any_element()
        } else {
            art.into_any_element()
        };
        let root = div()
            .relative()
            .size_full()
            .bg(theme.backdrop_base())
            .font_family(theme.font_family.clone())
            .font_features(crate::theme::tabular())
            .text_color(p.text)
            .when(ready, |root| root.child(art));

        let sheet = self.sheet_view(&theme, cx);
        root.child(body)
            .children(sheet)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(30.0))
                    .window_control_area(WindowControlArea::Drag),
            )
            .when(theme.platform == Platform::Windows, |root| {
                root.child(caption::caption_buttons(&theme, window))
            })
    }
}
