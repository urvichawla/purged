use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cleaner_core::bin::Moved;
use cleaner_core::trash::{Progress, Report, Target};
use gpui::{Context, Task};

use super::CleanerApp;
use crate::theme::ActiveTheme;

const MIN_SHOWN: Duration = Duration::from_millis(2400);
const HOLD: Duration = Duration::from_millis(450);
const DEMO_STEP: Duration = Duration::from_millis(420);
const FRAME: Duration = Duration::from_millis(33);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Done,
    Active,
    Waiting,
}

pub(crate) struct Cleaning {
    items: Vec<(&'static str, u64)>,
    pub(crate) total: u64,
    pub(crate) permanent: bool,
    started: Instant,
    paced: bool,
    live: Arc<Mutex<Progress>>,
    report: Option<Report>,
    _ticker: Task<()>,
}

impl Cleaning {
    fn live(&self) -> Progress {
        self.live.lock().map(|p| *p).unwrap_or_default()
    }

    fn real(&self) -> f32 {
        if self.report.is_some() {
            return 1.0;
        }
        let live = self.live();
        if self.total == 0 {
            live.done as f32 / self.items.len().max(1) as f32
        } else {
            live.bytes as f32 / self.total as f32
        }
    }

    pub(crate) fn shown(&self, now: Instant) -> f32 {
        let real = self.real();
        if !self.paced {
            return real;
        }
        let t = (now.saturating_duration_since(self.started).as_secs_f32()
            / MIN_SHOWN.as_secs_f32())
        .min(1.0);
        real.min(1.0 - (1.0 - t).powi(2))
    }

    pub(crate) fn bytes(&self, now: Instant) -> u64 {
        (self.total as f64 * self.shown(now) as f64) as u64
    }

    pub(crate) fn files(&self, now: Instant) -> u64 {
        let real = self.real().max(0.001);
        let files = self
            .report
            .as_ref()
            .map_or_else(|| self.live().files, |r| r.files);
        (files as f32 * (self.shown(now) / real).min(1.0)).round() as u64
    }

    pub(crate) fn groups(&self, now: Instant) -> Vec<(&'static str, u64, Step)> {
        let reached = self.shown(now) as f64 * self.total.max(1) as f64;
        let done_all = self.shown(now) >= 1.0;
        let mut groups: Vec<(&'static str, u64, u64)> = Vec::new();
        let mut start = 0u64;
        for &(group, bytes) in &self.items {
            match groups.iter_mut().find(|(g, _, _)| *g == group) {
                Some(entry) => {
                    entry.1 += bytes;
                    entry.2 = start + bytes;
                }
                None => groups.push((group, bytes, start + bytes)),
            }
            start += bytes;
        }
        let mut begin = 0u64;
        groups
            .into_iter()
            .map(|(group, bytes, end)| {
                let step = if done_all || (end as f64) <= reached {
                    Step::Done
                } else if (begin as f64) <= reached {
                    Step::Active
                } else {
                    Step::Waiting
                };
                begin = end;
                (group, bytes, step)
            })
            .collect()
    }

    pub(crate) fn current(&self, now: Instant) -> Option<&'static str> {
        self.groups(now)
            .into_iter()
            .find(|(_, _, step)| *step == Step::Active)
            .map(|(group, _, _)| group)
    }

    fn finished(&self, now: Instant) -> bool {
        self.report.is_some()
            && (!self.paced || now.saturating_duration_since(self.started) >= MIN_SHOWN + HOLD)
    }
}

pub(crate) fn demo_trash(targets: &[Target], mut on_progress: impl FnMut(Progress)) -> Report {
    let mut report = Report::default();
    for (i, target) in targets.iter().enumerate() {
        std::thread::sleep(DEMO_STEP);
        let files = (target.bytes / 700_000).max(1);
        report.add(target, files);
        if !target.removal.is_permanent() {
            report.trashed.push(Moved {
                from: target.path.clone(),
                held: None,
                bytes: target.bytes,
                files,
            });
        }
        on_progress(Progress {
            done: i + 1,
            bytes: report.bytes,
            files: report.files,
        });
    }
    report
        .groups
        .sort_by_key(|(_, bytes)| std::cmp::Reverse(*bytes));
    report
}

impl CleanerApp {
    pub(crate) fn begin_cleaning(
        &mut self,
        targets: &[Target],
        live: Arc<Mutex<Progress>>,
        cx: &mut Context<Self>,
    ) {
        let ticker = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(FRAME).await;
                let keep = this
                    .update(cx, |this, cx| this.tick_cleaning(cx))
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
        });
        self.cleaning = Some(Cleaning {
            items: targets.iter().map(|t| (t.group, t.bytes)).collect(),
            total: targets.iter().map(|t| t.bytes).sum(),
            permanent: super::sheet::all_permanent(targets),
            started: cx.background_executor().now(),
            paced: cx.theme().animate(cx),
            live,
            report: None,
            _ticker: ticker,
        });
    }

    pub(crate) fn cleaning_done(&mut self, report: Report, cx: &mut Context<Self>) {
        match self.cleaning.as_mut() {
            Some(cleaning) => {
                cleaning.report = Some(report);
                self.tick_cleaning(cx);
            }
            None => self.finish_trash(report, cx),
        }
    }

    fn tick_cleaning(&mut self, cx: &mut Context<Self>) -> bool {
        let now = cx.background_executor().now();
        let Some(cleaning) = self.cleaning.as_ref() else {
            return false;
        };
        if cleaning.finished(now) {
            let report = self.cleaning.take().and_then(|c| c.report);
            if let Some(report) = report {
                self.finish_trash(report, cx);
            }
            return false;
        }
        cx.notify();
        true
    }
}
