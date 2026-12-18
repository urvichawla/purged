use std::collections::HashMap;
use std::path::{Path, PathBuf};

use cleaner_core::browse::{self, Folder};
use cleaner_core::demo;
use gpui::Context;

use super::{CleanerApp, Load};

pub(crate) struct Browser {
    pub(crate) trail: Vec<PathBuf>,
    pub(crate) folder: Load<Folder>,
    pub(crate) hidden: bool,
    cache: HashMap<PathBuf, Folder>,
}

impl Browser {
    pub(crate) fn current(&self) -> Option<&Path> {
        self.trail.last().map(PathBuf::as_path)
    }
}

impl CleanerApp {
    pub(crate) fn browse(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let browser = self.browser.get_or_insert_with(|| Browser {
            trail: Vec::new(),
            folder: Load::Idle,
            hidden: false,
            cache: HashMap::new(),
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
        self.load_folder(path, cx);
    }

    fn browse_home(&self) -> Option<PathBuf> {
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
        browser.trail.pop();
        match browser.current().map(Path::to_path_buf) {
            Some(path) => self.load_folder(path, cx),
            None => self.close_browser(cx),
        }
    }

    pub(crate) fn close_browser(&mut self, cx: &mut Context<Self>) {
        self.browser = None;
        cx.notify();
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
            cx.notify();
            return;
        }
        if demo_mode {
            let folder = demo::folder(&path);
            browser.cache.insert(path, folder.clone());
            browser.folder = Load::Ready(folder);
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
        cx.notify();
    }
}
