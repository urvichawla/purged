use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use cleaner_core::trash::Target;
use gpui::{Context, Task};

use super::{CleanerApp, Screen};
use crate::theme::ActiveTheme;

const FRAME: Duration = Duration::from_millis(16);
pub(crate) const HOLD: Duration = Duration::from_millis(850);
const TAP: Duration = Duration::from_millis(220);
const DRAIN: Duration = Duration::from_millis(260);
const BURST: Duration = Duration::from_millis(750);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pile {
    Large,
    Dupes,
}

impl Pile {
    fn screen(self) -> Screen {
        match self {
            Self::Large => Screen::LargeFiles,
            Self::Dupes => Screen::Duplicates,
        }
    }
}

enum Stage {
    Holding(Instant),
    Draining { from: f32, since: Instant },
    Bursting(Instant),
}

pub(crate) struct Purge {
    pile: Pile,
    stage: Stage,
    targets: Vec<Target>,
    paths: HashSet<PathBuf>,
    _ticker: Task<()>,
}

fn share(since: Instant, now: Instant, of: Duration) -> f32 {
    (now.saturating_duration_since(since).as_secs_f32() / of.as_secs_f32()).min(1.0)
}

impl CleanerApp {
    pub(crate) fn can_hold(&self) -> bool {
        self.settings.confirm_delete && !self.skips_bin()
    }

    pub(crate) fn is_bursting(&self) -> bool {
        self.purge
            .as_ref()
            .is_some_and(|p| matches!(p.stage, Stage::Bursting(_)))
    }

    pub(crate) fn hold_fill(&self, pile: Pile, now: Instant) -> f32 {
        match self.purge.as_ref().filter(|p| p.pile == pile) {
            Some(purge) => match purge.stage {
                Stage::Holding(since) => share(since, now, HOLD),
                Stage::Draining { from, since } => {
                    let left = 1.0 - share(since, now, DRAIN);
                    from * left * left
                }
                Stage::Bursting(_) => 1.0,
            },
            None => 0.0,
        }
    }

    pub(crate) fn burst_share(&self, path: &Path, now: Instant) -> Option<f32> {
        let purge = self.purge.as_ref()?;
        match purge.stage {
            Stage::Bursting(since) if purge.paths.contains(path) => Some(share(since, now, BURST)),
            _ => None,
        }
    }

    fn pile_targets(&self, pile: Pile) -> Vec<Target> {
        match pile {
            Pile::Large => self.large_targets(),
            Pile::Dupes => self.dupe_targets(),
        }
    }

    pub(crate) fn press_purge(&mut self, pile: Pile, cx: &mut Context<Self>) {
        if self.is_trashing() || !self.can_hold() || self.pile_targets(pile).is_empty() {
            return;
        }
        let ticker = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(FRAME).await;
                let keep = this.update(cx, |this, cx| this.tick_purge(cx));
                if !keep.unwrap_or(false) {
                    break;
                }
            }
        });
        self.purge = Some(Purge {
            pile,
            stage: Stage::Holding(cx.background_executor().now()),
            targets: Vec::new(),
            paths: HashSet::new(),
            _ticker: ticker,
        });
        cx.notify();
    }

    pub(crate) fn release_purge(&mut self, inside: bool, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let Some(purge) = self.purge.as_mut() else {
            return;
        };
        let Stage::Holding(since) = purge.stage else {
            return;
        };
        let pile = purge.pile;
        let held = now.saturating_duration_since(since);
        purge.stage = Stage::Draining {
            from: share(since, now, HOLD),
            since: now,
        };
        if inside && held < TAP {
            match pile {
                Pile::Large => self.trash_large(cx),
                Pile::Dupes => self.trash_dupes(cx),
            }
        }
        cx.notify();
    }

    fn tick_purge(&mut self, cx: &mut Context<Self>) -> bool {
        let now = cx.background_executor().now();
        let animated = cx.theme().animate(cx);
        let Some(purge) = self.purge.as_mut() else {
            return false;
        };
        cx.notify();
        match purge.stage {
            Stage::Holding(since) => {
                let pile = purge.pile;
                if self.screen != pile.screen() || self.sheet.is_some() {
                    self.release_purge(false, cx);
                } else if share(since, now, HOLD) >= 1.0 {
                    let targets = self.pile_targets(pile);
                    if targets.is_empty() || self.is_trashing() {
                        self.purge = None;
                        return false;
                    }
                    if !animated {
                        self.purge = None;
                        self.trash_now(targets, cx);
                        return false;
                    }
                    if let Some(purge) = self.purge.as_mut() {
                        purge.paths = targets.iter().map(|t| t.path.clone()).collect();
                        purge.targets = targets;
                        purge.stage = Stage::Bursting(now);
                    }
                }
                true
            }
            Stage::Draining { since, .. } => {
                let done = share(since, now, DRAIN) >= 1.0;
                if done {
                    self.purge = None;
                }
                !done
            }
            Stage::Bursting(since) => {
                let done = share(since, now, BURST) >= 1.0;
                if done && let Some(purge) = self.purge.take() {
                    self.trash_now(purge.targets, cx);
                }
                !done
            }
        }
    }
}
