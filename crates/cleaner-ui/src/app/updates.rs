use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use cleaner_core::update::{self, Fault, Live, Release, Version};
use gpui::{Context, SharedString, Task};

use super::{CleanerApp, Sheet};

const TICK: Duration = Duration::from_millis(100);

pub(crate) enum Updating {
    Idle,
    Checking,
    Current,
    Found(Release),
    Downloading { release: Release, live: Arc<Live> },
    Installing(Release),
    Ready(Release),
    Kept(PathBuf),
    Failed(Fault),
}

pub(crate) struct Updates {
    pub(crate) source: update::Source,
    pub(crate) place: Option<PathBuf>,
    pub(crate) work: PathBuf,
    pub(crate) state: Updating,
    pub(crate) _task: Option<Task<()>>,
}

impl Updates {
    pub(crate) fn new(source: update::Source, place: Option<PathBuf>, work: PathBuf) -> Self {
        Self {
            source,
            place,
            work,
            state: Updating::Idle,
            _task: None,
        }
    }

    pub(crate) fn button_label(&self) -> SharedString {
        match &self.state {
            Updating::Checking => "Checking…".into(),
            Updating::Found(release) => format!("Update to {}", release.version).into(),
            Updating::Downloading { .. } | Updating::Installing(_) => "Updating…".into(),
            Updating::Ready(_) => "Restart to Update".into(),
            _ => "Check for Updates".into(),
        }
    }
}

impl CleanerApp {
    pub(crate) fn show_updates(&mut self, cx: &mut Context<Self>) {
        if self.cleaning.is_some() {
            return;
        }
        self.sheet = Some(Sheet::Update);
        if matches!(
            self.updates.state,
            Updating::Idle | Updating::Current | Updating::Kept(_) | Updating::Failed(_)
        ) {
            self.look_for_updates(cx);
        }
        cx.notify();
    }

    pub(crate) fn look_for_updates(&mut self, cx: &mut Context<Self>) {
        let source = self.updates.source.clone();
        self.updates.state = Updating::Checking;
        self.updates._task = Some(self.spawn_job(
            cx,
            move || update::check(&source, Version::current()),
            |this, found, cx| {
                let watching = matches!(this.sheet, Some(Sheet::Update));
                this.updates.state = match found {
                    Ok(Some(release)) => {
                        this.raise_updates();
                        Updating::Found(release)
                    }
                    Ok(None) if watching => Updating::Current,
                    Err(fault) if watching => Updating::Failed(fault),
                    _ => Updating::Idle,
                };
                cx.notify();
            },
        ));
    }

    fn raise_updates(&mut self) {
        if self.sheet.is_none() && self.cleaning.is_none() {
            self.sheet = Some(Sheet::Update);
        }
    }

    pub(crate) fn start_update(&mut self, cx: &mut Context<Self>) {
        let Updating::Found(release) = &self.updates.state else {
            return;
        };
        let release = release.clone();
        let live = Arc::new(Live::default());
        self.updates.state = Updating::Downloading {
            release: release.clone(),
            live: live.clone(),
        };
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                let keep = this.update(cx, |this, cx| {
                    cx.notify();
                    matches!(this.updates.state, Updating::Downloading { .. })
                });
                if !keep.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
        let source = self.updates.source.clone();
        let wanted = release.clone();
        let work = self.updates.work.clone();
        self.updates._task = Some(self.spawn_job(
            cx,
            move || update::download(&source, &wanted, &work, &live),
            move |this, file, cx| {
                match file {
                    Ok(file) => this.install_update(release, file, cx),
                    Err(Fault::Cancelled) => this.updates.state = Updating::Found(release),
                    Err(fault) => {
                        this.updates.state = Updating::Failed(fault);
                        this.raise_updates();
                    }
                }
                cx.notify();
            },
        ));
        cx.notify();
    }

    fn install_update(&mut self, release: Release, file: PathBuf, cx: &mut Context<Self>) {
        let place = self.updates.place.clone();
        let downloads = self.locations.as_ref().map(|l| l.downloads.clone());
        let version = release.version;
        let work = self.updates.work.clone();
        self.updates.state = Updating::Installing(release.clone());
        self.updates._task = Some(self.spawn_job(
            cx,
            move || {
                let installed = match &place {
                    Some(place) => update::install(&file, place, version),
                    None => Err(Fault::Blocked),
                };
                let kept = match (installed, downloads) {
                    (Ok(()), _) => Ok(None),
                    (Err(Fault::Blocked), Some(dir)) => {
                        update::keep_download(&file, &dir).map(Some)
                    }
                    (Err(fault), _) => Err(fault),
                };
                let _ = std::fs::remove_dir_all(&work);
                kept
            },
            move |this, done, cx| {
                this.updates.state = match done {
                    Ok(None) => Updating::Ready(release),
                    Ok(Some(path)) => Updating::Kept(path),
                    Err(fault) => Updating::Failed(fault),
                };
                this.raise_updates();
                cx.notify();
            },
        ));
    }

    pub(crate) fn cancel_update(&mut self, cx: &mut Context<Self>) {
        if let Updating::Downloading { live, .. } = &self.updates.state {
            live.cancel();
        }
        self.close_sheet(cx);
    }

    pub(crate) fn can_restart(&self) -> bool {
        !self.is_trashing()
            && self.app_removing.is_none()
            && self.maint_running.is_none()
            && self.startup_busy.is_empty()
    }

    pub(crate) fn restart_updated(&mut self, cx: &mut Context<Self>) {
        if !self.can_restart() {
            return;
        }
        if let Some(place) = self.updates.place.clone() {
            cx.set_restart_path(place);
            cx.restart();
        }
    }
}
