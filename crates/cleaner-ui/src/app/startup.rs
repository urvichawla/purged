use std::path::PathBuf;

use cleaner_core::demo;
use cleaner_core::startup::{self, StartupItem};
use cleaner_core::trash::Target;
use gpui::{Context, KeyDownEvent};

use super::CleanerApp;
use super::apps::edit_query;
use super::jobs::Load;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StartupSort {
    Name,
    App,
    Type,
}

impl StartupSort {
    pub(crate) const ALL: [Self; 3] = [Self::Name, Self::App, Self::Type];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::App => "App",
            Self::Type => "Type",
        }
    }
}

impl CleanerApp {
    pub(crate) fn find_startup(&mut self, cx: &mut Context<Self>) {
        if self.startup.is_loading() {
            return;
        }
        if self.demo {
            self.startup = Load::Ready(
                if crate::theme::Platform::current() == crate::theme::Platform::Windows {
                    demo::startup_items_windows()
                } else {
                    demo::startup_items()
                },
            );
            cx.notify();
            return;
        }
        let Some(home) = self.locations.as_ref().map(|l| l.home.clone()) else {
            return;
        };
        let task = self.spawn_job(
            cx,
            move || startup::find_for(&home),
            |this, items, cx| {
                this.startup = Load::Ready(items);
                cx.notify();
            },
        );
        self.startup = Load::Loading { _task: task };
        cx.notify();
    }

    pub(crate) fn remove_startup(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let Some(item) = self
            .startup
            .ready()
            .and_then(|items| items.iter().find(|i| i.path == path && i.removable))
        else {
            return;
        };
        let target = Target {
            path: item.path.clone(),
            bytes: 0,
            group: "Startup items",
            removal: cleaner_core::trash::Removal::Trash,
        };
        if let Some(warning) = item.caution() {
            let title = format!("Remove {}?", item.name);
            self.ask_trash(
                vec![target],
                title,
                crate::words::local_string(format!(
                    "{warning} It goes to the Trash, so you can put it back."
                )),
                cx,
            );
            return;
        }
        self.stop_startup(&path);
        self.quiet_trash = true;
        self.trash(vec![target], cx);
    }

    pub(crate) fn toggle_startup(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.startup_busy.contains(&path) {
            return;
        }
        let Some(item) = self
            .startup
            .ready()
            .and_then(|items| items.iter().find(|i| i.path == path && i.can_turn_off()))
            .cloned()
        else {
            return;
        };
        let on = item.turned_off;
        if self.demo {
            self.set_turned_off(&path, !on);
            cx.notify();
            return;
        }
        self.startup_busy.insert(path.clone());
        let task = self.spawn_job(
            cx,
            move || startup::set_enabled(&item, on).map(|()| item.name.clone()).map_err(|_| item.name.clone()),
            move |this, result, cx| {
                this.startup_busy.remove(&path);
                match result {
                    Ok(_) => this.set_turned_off(&path, !on),
                    Err(name) => {
                        this.notice = Some(
                            format!("Couldn't change {name}. It's set up for every account, so it needs admin rights.")
                                .into(),
                        );
                    }
                }
                cx.notify();
            },
        );
        task.detach();
        cx.notify();
    }

    fn set_turned_off(&mut self, path: &std::path::Path, off: bool) {
        if let Some(items) = self.startup.ready_mut()
            && let Some(item) = items.iter_mut().find(|i| i.path == path)
        {
            item.turned_off = off;
        }
    }

    pub(crate) fn stop_startup(&self, path: &std::path::Path) {
        if !self.demo {
            startup::stop(path);
        }
    }

    pub(crate) fn type_startup_search(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        if edit_query(&mut self.startup_query, event) {
            cx.stop_propagation();
            cx.notify();
        }
    }

    pub(crate) fn set_startup_filter(&mut self, filter: Option<bool>, cx: &mut Context<Self>) {
        self.startup_filter = filter;
        cx.notify();
    }

    pub(crate) fn set_startup_sort(&mut self, sort: StartupSort, cx: &mut Context<Self>) {
        self.startup_sort = sort;
        cx.notify();
    }

    pub(crate) fn visible_startup<'a>(
        &self,
        items: &'a [StartupItem],
    ) -> Vec<(usize, &'a StartupItem)> {
        let query = self.startup_query.trim().to_lowercase();
        let mut shown: Vec<(usize, &StartupItem)> = items
            .iter()
            .enumerate()
            .filter(|(_, i)| {
                self.startup_filter
                    .is_none_or(|login| i.kind.is_login() == login)
            })
            .filter(|(_, i)| {
                query.is_empty()
                    || i.name.to_lowercase().contains(&query)
                    || i.detail.to_lowercase().contains(&query)
                    || i.owner().is_some_and(|o| o.to_lowercase().contains(&query))
            })
            .collect();
        match self.startup_sort {
            StartupSort::Name => shown.sort_by_key(|(_, i)| i.name.to_lowercase()),
            StartupSort::App => shown.sort_by_key(|(_, i)| {
                (
                    i.owner().unwrap_or_default().to_lowercase(),
                    i.name.to_lowercase(),
                )
            }),
            StartupSort::Type => shown.sort_by_key(|(_, i)| (i.kind, i.name.to_lowercase())),
        }
        shown
    }

    pub(crate) fn retain_startup_paths(&mut self, keep: &dyn Fn(&PathBuf) -> bool) {
        if let Some(items) = self.startup.ready_mut() {
            items.retain(|i: &StartupItem| keep(&i.path));
        }
    }
}
