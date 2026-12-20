use std::sync::Arc;
use std::time::Duration;

use cleaner_core::scan::{Cancelled, Progress};
use cleaner_core::{DiskUsage, ScanSummary};
use futures::channel::oneshot;
use gpui::{Context, Task};

use super::CleanerApp;

const PROGRESS_TICK: Duration = Duration::from_millis(150);

pub(crate) enum ScanState {
    Idle,
    Scanning {
        progress: Arc<Progress>,
        _task: Task<()>,
    },
}

impl ScanState {
    pub(crate) fn progress(&self) -> Option<&Progress> {
        match self {
            Self::Scanning { progress, .. } => Some(progress),
            Self::Idle => None,
        }
    }
}

impl CleanerApp {
    pub(crate) fn is_scanning(&self) -> bool {
        matches!(self.scan_state, ScanState::Scanning { .. })
    }

    pub(crate) fn start_scan(&mut self, cx: &mut Context<Self>) {
        if self.is_scanning() {
            return;
        }
        let Some(locations) = self.locations.clone() else {
            return;
        };

        let progress = Arc::new(Progress::default());
        let (sender, mut receiver) = oneshot::channel();
        let worker_progress = Arc::clone(&progress);
        let spawned = std::thread::Builder::new()
            .name("cleaner-scan".into())
            .spawn(move || {
                let _ = sender.send(locations.scan(&worker_progress));
            });
        if spawned.is_err() {
            return;
        }

        let task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(PROGRESS_TICK).await;
                let result = match receiver.try_recv() {
                    Ok(None) => {
                        if this.update(cx, |_, cx| cx.notify()).is_err() {
                            return;
                        }
                        continue;
                    }
                    Ok(Some(result)) => result,
                    Err(_) => Err(Cancelled),
                };
                let _ = this.update(cx, |this, cx| this.finish_scan(result, cx));
                return;
            }
        });

        self.scan_state = ScanState::Scanning {
            progress,
            _task: task,
        };
        cx.notify();
    }

    pub(crate) fn cancel_scan(&mut self, cx: &mut Context<Self>) {
        if let Some(progress) = self.scan_state.progress() {
            progress.cancel();
            cx.notify();
        }
    }

    fn finish_scan(&mut self, result: Result<ScanSummary, Cancelled>, cx: &mut Context<Self>) {
        self.scan_state = ScanState::Idle;
        if let Ok(summary) = result {
            let keep =
                self.snapshot.scan.is_some() && summary.category(self.selected_category).is_some();
            if !keep && let Some(kind) = summary.default_category() {
                self.selected_category = kind;
            }
            self.snapshot.scan = Some(summary);
            self.apply_exclusions();
            if let Some(disk) = DiskUsage::system() {
                self.snapshot.disk = disk;
            }
            self.drives = cleaner_core::disk::drives();
        }
        cx.notify();
    }
}

impl Drop for CleanerApp {
    fn drop(&mut self) {
        if let Some(progress) = self.scan_state.progress() {
            progress.cancel();
        }
    }
}
