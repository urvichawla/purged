use std::collections::HashMap;
use std::path::{Path, PathBuf};

use cleaner_core::browse::{self, Folder};
use cleaner_core::demo;
use cleaner_core::trash::{self, Removal, Target};
use gpui::{ClipboardItem, Context, Pixels, Point};

use super::{CleanerApp, Load};

pub(crate) struct Browser {
    pub(crate) trail: Vec<PathBuf>,
    pub(crate) folder: Load<Folder>,
    pub(crate) hidden: bool,
    cache: HashMap<PathBuf, Folder>,
    scroll: HashMap<PathBuf, Point<Pixels>>,
    entry_scroll: Point<Pixels>,
}

const KEPT_FOLDERS: &[&str] = &[
    "Applications",
    "Desktop",
    "Documents",
    "Downloads",
    "Library",
    "Movies",
    "Music",
    "Pictures",
    "Public",
    "AppData",
    "OneDrive",
    "Videos",
];

pub(crate) const STORAGE_GROUP: &str = "Storage Map";

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum ItemPick {
    Inside,
    Open,
    Reveal,
    CopyPath,
    Trash,
}

pub(crate) struct ItemMenu {
    pub(crate) path: PathBuf,
    pub(crate) bytes: u64,
    pub(crate) inside: bool,
    pub(crate) locked: bool,
    pub(crate) at: Point<Pixels>,
}

impl Browser {
    pub(crate) fn current(&self) -> Option<&Path> {
        self.trail.last().map(PathBuf::as_path)
    }
}

impl CleanerApp {
    pub(crate) fn browse(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.remember_scroll();
        let offset = self.content_scroll.offset();
        let browser = self.browser.get_or_insert_with(|| Browser {
            trail: Vec::new(),
            folder: Load::Idle,
            hidden: false,
            cache: HashMap::new(),
            scroll: HashMap::new(),
            entry_scroll: offset,
        });
        match browser.trail.iter().position(|p| p == &path) {
            Some(i) => browser.trail.truncate(i + 1),
            None if browser.current().is_some_and(|c| path.parent() == Some(c)) => {
                browser.trail.push(path.clone())
            }
            None => {}
        }
        if self
            .browser
            .as_ref()
            .is_some_and(|b| b.current() != Some(path.as_path()))
        {
            let trail = self.trail_to(&path);
            if let Some(browser) = self.browser.as_mut() {
                browser.trail = trail;
            }
        }
        if let Some(browser) = self.browser.as_mut() {
            let trail = &browser.trail;
            browser
                .scroll
                .retain(|p, _| trail.contains(p) && p != &path);
        }
        self.load_folder(path, cx);
    }

    fn remember_scroll(&mut self) {
        let offset = self.content_scroll.offset();
        if let Some(browser) = self.browser.as_mut()
            && let Some(current) = browser.current().map(Path::to_path_buf)
        {
            browser.scroll.insert(current, offset);
        }
    }

    fn restore_scroll(&self) {
        let offset = self
            .browser
            .as_ref()
            .and_then(|b| b.current().and_then(|c| b.scroll.get(c)))
            .copied()
            .unwrap_or_default();
        self.content_scroll.set_offset(offset);
    }

    pub(crate) fn browse_home(&self) -> Option<PathBuf> {
        if self.demo {
            return Some(demo::home());
        }
        self.locations.as_ref().map(|l| l.home.clone())
    }

    fn trail_to(&self, path: &Path) -> Vec<PathBuf> {
        let mut bases: Vec<PathBuf> = self.drives.iter().map(|d| d.mount.clone()).collect();
        bases.extend(self.browse_home());
        let base = bases
            .into_iter()
            .filter(|b| path.starts_with(b))
            .max_by_key(|b| b.components().count());
        let mut trail: Vec<PathBuf> = path
            .ancestors()
            .take_while(|a| base.as_ref().is_none_or(|b| a.starts_with(b)))
            .map(Path::to_path_buf)
            .collect();
        trail.reverse();
        trail
    }

    pub(crate) fn place_name(&self, path: &Path) -> String {
        if self.browse_home().as_deref() == Some(path) {
            return "Home".into();
        }
        if let Some(drive) = self.drives.iter().find(|d| d.mount == path) {
            return drive.name.clone();
        }
        path.file_name().map_or_else(
            || path.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        )
    }

    pub(crate) fn browse_back(&mut self, cx: &mut Context<Self>) {
        let Some(browser) = self.browser.as_mut() else {
            return;
        };
        if let Some(left) = browser.trail.pop() {
            browser.scroll.remove(&left);
        }
        match browser.current().map(Path::to_path_buf) {
            Some(path) => self.load_folder(path, cx),
            None => self.close_browser(cx),
        }
    }

    pub(crate) fn close_browser(&mut self, cx: &mut Context<Self>) {
        if let Some(browser) = self.browser.take() {
            self.content_scroll.set_offset(browser.entry_scroll);
        }
        cx.notify();
    }

    pub(crate) fn open_item_menu(
        &mut self,
        path: PathBuf,
        bytes: u64,
        inside: bool,
        at: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let locked = self.keeps(&path);
        self.menu_open = None;
        self.item_menu = Some(ItemMenu {
            path,
            bytes,
            inside,
            locked,
            at,
        });
        cx.notify();
    }

    pub(crate) fn close_item_menu(&mut self, cx: &mut Context<Self>) {
        if self.item_menu.take().is_some() {
            cx.notify();
        }
    }

    fn keeps(&self, path: &Path) -> bool {
        let home = self.browse_home();
        let kept_folder = path.parent().is_some_and(|parent| {
            home.as_deref() == Some(parent)
                && path
                    .file_name()
                    .is_some_and(|n| KEPT_FOLDERS.iter().any(|k| n == *k))
        });
        cleaner_core::safety::is_protected(path)
            || !path.is_absolute()
            || path.components().count() <= 2
            || home.as_deref().is_some_and(|h| h.starts_with(path))
            || self.drives.iter().any(|d| d.mount == path)
            || kept_folder
    }

    pub(crate) fn item_menu_pick(&mut self, pick: ItemPick, cx: &mut Context<Self>) {
        let Some(menu) = self.item_menu.take() else {
            return;
        };
        match pick {
            ItemPick::Inside => self.browse(menu.path, cx),
            ItemPick::Open => cx.open_with_system(&menu.path),
            ItemPick::Reveal => cx.reveal_path(&menu.path),
            ItemPick::CopyPath => {
                cx.write_to_clipboard(ClipboardItem::new_string(menu.path.display().to_string()))
            }
            ItemPick::Trash if !menu.locked => self.ask_trash_item(menu, cx),
            ItemPick::Trash => {}
        }
        cx.notify();
    }

    fn ask_trash_item(&mut self, menu: ItemMenu, cx: &mut Context<Self>) {
        let name = self.place_name(&menu.path);
        let mut targets = vec![Target {
            path: menu.path,
            bytes: menu.bytes,
            group: STORAGE_GROUP,
            removal: Removal::Trash,
        }];
        let (title, detail) = if self.skips_bin() {
            trash::skip_bin(&mut targets);
            (
                format!("Delete {name}?"),
                "Deleted for good. You can't get it back.".to_string(),
            )
        } else {
            (
                crate::words::local_string(format!("Move {name} to the Trash?")),
                crate::words::local("You can put it back from the Trash.").to_string(),
            )
        };
        self.ask_trash(targets, title, detail, cx);
    }

    pub(crate) fn toggle_hidden(&mut self, cx: &mut Context<Self>) {
        if let Some(browser) = self.browser.as_mut() {
            browser.hidden = !browser.hidden;
            cx.notify();
        }
    }

    pub(crate) fn forget_folders(&mut self) {
        if let Some(browser) = self.browser.as_mut() {
            browser.cache.clear();
        }
    }

    fn load_folder(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let demo_mode = self.demo;
        let Some(browser) = self.browser.as_mut() else {
            return;
        };
        if let Some(folder) = browser.cache.get(&path) {
            browser.folder = Load::Ready(folder.clone());
            self.restore_scroll();
            cx.notify();
            return;
        }
        if demo_mode {
            let folder = demo::folder(&path);
            browser.cache.insert(path, folder.clone());
            browser.folder = Load::Ready(folder);
            self.restore_scroll();
            cx.notify();
            return;
        }
        let wanted = path.clone();
        let task = self.spawn_job(
            cx,
            move || browse::list(&path),
            move |this, result, cx| {
                let Some(browser) = this.browser.as_mut() else {
                    return;
                };
                if browser.current() != Some(wanted.as_path()) {
                    return;
                }
                match result {
                    Ok(folder) => {
                        browser.cache.insert(wanted, folder.clone());
                        browser.folder = Load::Ready(folder);
                        this.restore_scroll();
                    }
                    Err(_) => {
                        this.notice = Some("Purged can't open that folder.".into());
                        this.browse_back(cx);
                    }
                }
                cx.notify();
            },
        );
        if let Some(browser) = self.browser.as_mut() {
            browser.folder = Load::Loading { _task: task };
        }
        self.restore_scroll();
        cx.notify();
    }
}
