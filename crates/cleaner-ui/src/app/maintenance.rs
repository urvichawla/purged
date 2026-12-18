use cleaner_core::DiskUsage;
use cleaner_core::demo;
use cleaner_core::maintenance::{self, Chore, Measured, Places};
use cleaner_core::units::format_bytes;
use gpui::{Context, Task};

use super::{CleanerApp, Load, Sheet};

pub(crate) struct Maintaining {
    pub(crate) _task: Task<()>,
}

enum Finished {
    Done { freed: u64, failed: Vec<Chore> },
    Declined,
}

impl CleanerApp {
    pub(crate) fn find_maintenance(&mut self, cx: &mut Context<Self>) {
        if self.demo {
            if !matches!(self.maintenance, Load::Ready(_)) {
                self.maintenance = Load::Ready(demo::maintenance());
            }
            return;
        }
        let task = self.spawn_job(
            cx,
            || {
                let places = Places::current();
                Chore::ALL
                    .into_iter()
                    .map(|chore| maintenance::measure(chore, &places))
                    .collect::<Vec<_>>()
            },
            |this, rows, cx| {
                this.maintenance = Load::Ready(rows);
                cx.notify();
            },
        );
        self.maintenance = Load::Loading { _task: task };
    }

    pub(crate) fn shown_chores(&self) -> Vec<Measured> {
        self.maintenance
            .ready()
            .map(|rows| rows.iter().copied().filter(|m| m.present).collect())
            .unwrap_or_default()
    }

    pub(crate) fn picked_chores(&self) -> Vec<Chore> {
        self.shown_chores()
            .into_iter()
            .map(|m| m.chore)
            .filter(|c| self.maint_picked.contains(c))
            .collect()
    }

    pub(crate) fn toggle_chore(&mut self, chore: Chore, cx: &mut Context<Self>) {
        if self.maint_running.is_some() {
            return;
        }
        if !self.maint_picked.remove(&chore) {
            self.maint_picked.insert(chore);
        }
        cx.notify();
    }

    pub(crate) fn ask_maintenance(&mut self, cx: &mut Context<Self>) {
        let chosen = self.picked_chores();
        if chosen.is_empty() || self.maint_running.is_some() {
            return;
        }
        let risky: Vec<&str> = chosen.iter().filter_map(|c| c.warning()).collect();
        if risky.is_empty() {
            self.start_maintenance(cx);
            return;
        }
        self.sheet = Some(Sheet::Maintenance {
            title: "This can't be undone".into(),
            detail: risky.join(" ").into(),
        });
        cx.notify();
    }

    pub(crate) fn start_maintenance(&mut self, cx: &mut Context<Self>) {
        let chosen = self.picked_chores();
        if chosen.is_empty() || self.maint_running.is_some() {
            return;
        }
        self.notice = None;
        if self.demo {
            let freed = self
                .shown_chores()
                .iter()
                .filter(|m| chosen.contains(&m.chore))
                .filter_map(|m| m.bytes)
                .sum();
            if let Some(rows) = self.maintenance.ready_mut() {
                for row in rows.iter_mut().filter(|m| chosen.contains(&m.chore)) {
                    row.bytes = row.bytes.map(|_| 0);
                    row.present = row.chore != Chore::OldWindows;
                }
            }
            self.finish_maintenance(
                Finished::Done {
                    freed,
                    failed: Vec::new(),
                },
                cx,
            );
            return;
        }
        let task = self.spawn_job(
            cx,
            move || {
                let free = || DiskUsage::system().map_or(0, |d| d.available);
                let before = free();
                let mut failed = Vec::new();
                if chosen.contains(&Chore::DnsCache)
                    && maintenance::run(Chore::DnsCache, &Places::current()).is_err()
                {
                    failed.push(Chore::DnsCache);
                }
                let admin: Vec<Chore> =
                    chosen.iter().copied().filter(|c| c.needs_admin()).collect();
                if !admin.is_empty() {
                    match maintenance::run_as_admin(&admin) {
                        Ok(results) => failed.extend(
                            results
                                .into_iter()
                                .filter(|(_, bytes)| bytes.is_none())
                                .map(|(chore, _)| chore),
                        ),
                        Err(error) if maintenance::declined(&error) => return Finished::Declined,
                        Err(_) => failed.extend(admin),
                    }
                }
                Finished::Done {
                    freed: free().saturating_sub(before),
                    failed,
                }
            },
            |this, finished, cx| {
                this.maint_running = None;
                this.finish_maintenance(finished, cx);
                this.find_maintenance(cx);
            },
        );
        self.maint_running = Some(Maintaining { _task: task });
        cx.notify();
    }

    fn finish_maintenance(&mut self, finished: Finished, cx: &mut Context<Self>) {
        let message = match finished {
            Finished::Declined => {
                "Nothing changed. Windows didn't get permission to run these.".to_string()
            }
            Finished::Done { freed, failed } => {
                let mut message = if freed >= 1_000_000 {
                    format!("Done. Freed {}.", format_bytes(freed))
                } else {
                    "Done.".to_string()
                };
                if !failed.is_empty() {
                    let names: Vec<&str> = failed.iter().map(|c| c.title()).collect();
                    message.push_str(&format!(" Couldn't finish: {}.", names.join(", ")));
                }
                message
            }
        };
        self.notice = Some(message.into());
        cx.notify();
    }
}
