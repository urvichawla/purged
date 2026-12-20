use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use cleaner_core::apps::{self, AppKind, InstalledApp, Outcome};
use cleaner_core::demo;
use cleaner_core::units::format_bytes;
use gpui::{Context, KeyDownEvent, Task};

use super::CleanerApp;
use super::sheet::Sheet;

pub(crate) struct Removing {
    pub(crate) name: String,
    cancel: Arc<AtomicBool>,
    _task: Task<()>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AppSort {
    Size,
    Name,
    LastOpened,
}

impl AppSort {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Size => "Size",
            Self::Name => "Name",
            Self::LastOpened => "Last opened",
        }
    }
}
use super::jobs::Load;

impl CleanerApp {
    pub(crate) fn find_apps(&mut self, cx: &mut Context<Self>) {
        if self.apps.is_loading() {
            return;
        }
        if self.demo {
            self.apps = Load::Ready(
                if crate::theme::Platform::current() == crate::theme::Platform::Windows {
                    demo::installed_apps_windows()
                } else {
                    demo::installed_apps()
                },
            );
            cx.notify();
            return;
        }
        let Some(locations) = self.locations.clone() else {
            return;
        };
        let task = self.spawn_job(
            cx,
            move || apps::find(&locations.applications, &locations.library()),
            |this, found, cx| {
                this.apps = Load::Ready(found);
                cx.notify();
            },
        );
        self.apps = Load::Loading { _task: task };
        cx.notify();
    }

    pub(crate) fn select_app(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.app_selected = Some(path);
        cx.notify();
    }

    pub(crate) fn tick_app(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if !self.app_ticked.remove(&path) {
            self.app_ticked.insert(path);
        }
        cx.notify();
    }

    pub(crate) fn set_app_sort(&mut self, sort: AppSort, cx: &mut Context<Self>) {
        self.app_sort = sort;
        self.menu_open = None;
        cx.notify();
    }

    pub(crate) fn type_search(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        if edit_query(&mut self.app_query, event) {
            cx.stop_propagation();
            cx.notify();
        }
    }

    pub(crate) fn visible_apps(&self) -> Vec<&InstalledApp> {
        let query = self.app_query.trim().to_lowercase();
        let now = SystemTime::now();
        let mut shown: Vec<&InstalledApp> = self
            .apps
            .ready()
            .into_iter()
            .flatten()
            .filter(|a| !self.app_unused || a.unused_for(now).is_some())
            .filter(|a| query.is_empty() || a.name.to_lowercase().contains(&query))
            .collect();
        match self.app_sort {
            AppSort::Size => shown.sort_by_key(|a| std::cmp::Reverse(a.total_bytes())),
            AppSort::Name => shown.sort_by_key(|a| a.name.to_lowercase()),
            AppSort::LastOpened => {
                shown.sort_by_key(|a| (a.last_used.is_none(), a.last_used.map(|used| used.at)))
            }
        }
        shown
    }

    pub(crate) fn unused_apps(&self) -> usize {
        let now = SystemTime::now();
        self.apps
            .ready()
            .into_iter()
            .flatten()
            .filter(|a| a.unused_for(now).is_some())
            .count()
    }

    pub(crate) fn show_unused(&mut self, unused: bool, cx: &mut Context<Self>) {
        self.app_unused = unused;
        self.app_selected = None;
        cx.notify();
    }

    pub(crate) fn shown_app(&self) -> Option<&InstalledApp> {
        let shown = self.visible_apps();
        self.app_selected
            .as_ref()
            .and_then(|p| shown.iter().find(|a| &a.path == p).copied())
            .or_else(|| shown.first().copied())
    }

    pub(crate) fn uninstall_shown(&mut self, cx: &mut Context<Self>) {
        let Some(app) = self.shown_app() else {
            return;
        };
        match &app.kind {
            AppKind::Bundle => {}
            AppKind::Program { .. } => {
                let path = app.path.clone();
                self.start_uninstall(path, cx);
                return;
            }
            AppKind::Store { .. } => {
                self.sheet = Some(Sheet::Uninstall {
                    title: format!("Uninstall {}?", app.name).into(),
                    detail: "It's removed the same way Windows Settings removes it. Anything it leaves behind can go to the Recycle Bin after."
                        .into(),
                    app: app.path.clone(),
                });
                cx.notify();
                return;
            }
        }
        let title = format!("Uninstall {}?", app.name);
        let detail = match app.leftovers.len() {
            0 => crate::words::local_string(format!(
                "{} ({}) goes to the Trash. You can put it back from there.",
                app.name,
                format_bytes(app.total_bytes())
            )),
            n => crate::words::local_string(format!(
                "{} and {n} {} from your Library ({}) go to the Trash. You can put them back from there.",
                app.name,
                if n == 1 { "folder" } else { "folders" },
                format_bytes(app.total_bytes())
            )),
        };
        let targets = app.targets();
        self.ask_trash(targets, title, detail, cx);
    }

    pub(crate) fn uninstall_ticked(&mut self, cx: &mut Context<Self>) {
        let picked: Vec<&InstalledApp> = self
            .apps
            .ready()
            .into_iter()
            .flatten()
            .filter(|a| a.kind == AppKind::Bundle && self.app_ticked.contains(&a.path))
            .collect();
        let bytes: u64 = picked.iter().map(|a| a.total_bytes()).sum();
        let title = match picked.as_slice() {
            [one] => format!("Remove {} and its files?", one.name),
            many => format!("Remove {} apps and their files?", many.len()),
        };
        let targets = picked.iter().flat_map(|a| a.targets()).collect();
        self.ask_trash(
            targets,
            title,
            crate::words::local_string(format!(
                "{} goes to the Trash. You can put it back from there.",
                format_bytes(bytes)
            )),
            cx,
        );
    }

    pub(crate) fn start_uninstall(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.app_removing.is_some() {
            return;
        }
        let Some(app) = self
            .apps
            .ready()
            .and_then(|found| found.iter().find(|a| a.path == path))
            .cloned()
        else {
            return;
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let demo = self.demo;
        let job_app = app.clone();
        let task = self.spawn_job(
            cx,
            move || {
                if demo {
                    std::thread::sleep(std::time::Duration::from_millis(1500));
                    return if flag.load(Ordering::Relaxed) {
                        Outcome::Cancelled
                    } else {
                        Outcome::Removed
                    };
                }
                apps::uninstall(&job_app, &flag)
            },
            move |this, outcome, cx| {
                this.app_removing = None;
                this.uninstall_finished(app, outcome, cx);
            },
        );
        self.notice = None;
        self.app_removing = Some(Removing {
            name: app_name(&path, self),
            cancel,
            _task: task,
        });
        cx.notify();
    }

    pub(crate) fn stop_waiting(&mut self, cx: &mut Context<Self>) {
        if let Some(removing) = self.app_removing.take() {
            removing.cancel.store(true, Ordering::Relaxed);
        }
        cx.notify();
    }

    fn uninstall_finished(&mut self, app: InstalledApp, outcome: Outcome, cx: &mut Context<Self>) {
        let name = app.name.clone();
        match outcome {
            Outcome::Removed => {
                if let Some(found) = self.apps.ready_mut() {
                    found.retain(|a| a.path != app.path);
                }
                self.app_ticked.remove(&app.path);
                let targets: Vec<cleaner_core::trash::Target> = if self.demo {
                    app.leftovers
                        .iter()
                        .map(|l| cleaner_core::trash::Target {
                            path: l.path.clone(),
                            bytes: l.bytes,
                            group: "App leftovers",
                            removal: cleaner_core::trash::Removal::Trash,
                        })
                        .collect()
                } else {
                    app.leftover_targets()
                };
                if targets.is_empty() {
                    self.notice = Some(format!("{name} is uninstalled.").into());
                } else {
                    let bytes: u64 = targets.iter().map(|t| t.bytes).sum();
                    let count = targets.len();
                    self.ask_trash(
                        targets,
                        format!("{name} is gone. Clear what it left behind?"),
                        crate::words::local_string(format!(
                            "{count} {} in AppData ({}). They go to the Trash, so you can put them back.",
                            if count == 1 { "folder" } else { "folders" },
                            format_bytes(bytes)
                        )),
                        cx,
                    );
                }
            }
            Outcome::StillInstalled => {
                self.notice = Some(
                    format!("{name} still looks installed. If its uninstaller is open, finish there and press Refresh.")
                        .into(),
                );
            }
            Outcome::Cancelled => {
                self.notice = Some(format!("Stopped. {name} wasn't removed.").into());
            }
            Outcome::Failed => {
                self.notice = Some(format!("Couldn't start {name}'s uninstaller.").into());
            }
        }
        cx.notify();
    }

    pub(crate) fn retain_app_paths(&mut self, keep: &dyn Fn(&PathBuf) -> bool) {
        if let Some(found) = self.apps.ready_mut() {
            found.retain(|a| keep(&a.path));
            self.app_ticked.retain(|p| keep(p));
            for app in found.iter_mut() {
                app.leftovers.retain(|l| keep(&l.path));
            }
        }
    }
}

pub(crate) fn edit_query(query: &mut String, event: &KeyDownEvent) -> bool {
    let keys = &event.keystroke;
    match keys.key.as_str() {
        "backspace" if keys.modifiers.platform || keys.modifiers.alt => query.clear(),
        "backspace" => {
            query.pop();
        }
        "escape" => query.clear(),
        _ if keys.modifiers.platform || keys.modifiers.control => return false,
        _ => match &keys.key_char {
            Some(text) if !text.chars().any(char::is_control) => query.push_str(text),
            _ => return false,
        },
    }
    true
}

fn app_name(path: &std::path::Path, app: &CleanerApp) -> String {
    app.apps
        .ready()
        .and_then(|found| found.iter().find(|a| a.path == path))
        .map_or_else(String::new, |a| a.name.clone())
}
