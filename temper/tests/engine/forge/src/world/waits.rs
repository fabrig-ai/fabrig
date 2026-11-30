//! Kept procedure reports (temper/docs/design/testing/engine-checks.md, 3.2).
use super::{List, Wall, World, top};
use jig_domain_core::{AtBound, Bound, Figures, ReportRefusal, Reported, Wait, check_report, reported_wait};
use jig_inspect::{Taking, check_outcomes, check_records};
use skein_world::inspect::{Inspection, Moment};
use temper_engine_domain_forge_change::State;
use temper_engine_domain_forge_landing::Phase;

pub(super) struct KeptReport {
    waits: Box<[Reported]>,
    // Projection uses the world's fixed wait figures and changes only on replacement.
    records: Result<Box<[Wait]>, ReportRefusal>,
    latest_since: Wall,
    inverted_bound: bool,
    next_outcome: Option<Wall>,
}

impl KeptReport {
    fn new(task: u64, waits: Box<[Reported]>, figures: Figures) -> Self {
        let records: Result<Box<[Wait]>, _> = check_report(&waits, figures)
            .map(|()| waits.iter().map(|wait| reported_wait(task, wait, wait.since, figures, None)).collect());
        let mut latest_since = Wall::EPOCH;
        let mut inverted_bound = false;
        let mut next_outcome = None;
        if let Ok(records) = &records {
            for record in records {
                latest_since = latest_since.max(record.since);
                if let Bound::At { at, then } = record.bound {
                    inverted_bound |= at < record.since;
                    if then != AtBound::Overdue {
                        next_outcome = Some(next_outcome.map_or(at, |prior: Wall| prior.min(at)));
                    }
                }
            }
        }
        Self { waits, records, latest_since, inverted_bound, next_outcome }
    }

    fn check(&self, task: u64, taking: Taking, moment: Moment, wall: Wall) -> Result<(), String> {
        let records = self.records.as_deref().map_err(|why| {
            Inspection::new("engine", temper_engine_inspect::KINDS).finding(
                moment,
                &format!("task {task}"),
                &format!("wait report refused: {why:?}"),
            )
        })?;
        // With no adapter waits or core floor, only an inverted bound or a future
        // since can fail the record check. Use the full judge to name the first one.
        if self.inverted_bound || self.latest_since > wall {
            check_records(task, &[], records, false, moment, wall, |_| None)?;
        }
        if self.next_outcome.is_some_and(|bound| bound < wall) {
            check_outcomes(task, records, wall, taking, moment)?;
        }
        Ok(())
    }
}

impl World {
    /// The last nonempty report for this task, independently of `observe_waits`.
    #[must_use]
    pub fn wait_report(&self, task: u64) -> &[Reported] {
        self.wait_reports.get(&task).map_or(&[], |report| &report.waits)
    }

    /// Start of the outage the connector has recorded for the fixture's forge.
    #[must_use]
    pub fn outage_since(&self) -> Option<Wall> {
        self.top.inspection_outage(super::REPO.forge)
    }

    pub(super) fn keep_wait_report(&mut self, task: u64, waits: List<Reported>) {
        if waits.is_empty() || procedure(&self.top, task).is_none() {
            self.wait_reports.remove(&task);
        } else {
            let report = KeptReport::new(task, waits.into_boxed(), self.env.limits.waits);
            self.wait_reports.insert(task, report);
        }
    }

    pub(super) fn drop_retired_follow_report(&mut self, key: &top::Key, live: Option<u64>) {
        if let top::Key::Follow { .. } = key
            && let Some(top::Stored::Follow(prior)) = self.stored.get(key)
            && let Some(task) = prior.task
            && Some(task) != live
        {
            self.wait_reports.remove(&task);
        }
    }

    pub(super) fn drop_ended_wait_report(&mut self, key: &top::Key) {
        let task = match key {
            top::Key::Change(task)
            | top::Key::ChangeCold(task)
            | top::Key::ChangeHot(task)
            | top::Key::Landing(task)
            | top::Key::Closer(task) => *task,
            top::Key::Tier { .. } => {
                let Some(top::Stored::Tier(row)) = self.stored.get(key) else { return };
                let Some(task) = row.task else { return };
                task
            }
            _ => return,
        };
        if self.wait_reports.contains_key(&task) && procedure(&self.top, task).is_none() {
            self.wait_reports.remove(&task);
        }
    }

    pub(super) fn check_wait_reports(&self, moment: Moment) -> Result<(), String> {
        let wall = self.wall();
        for (&task, report) in &self.wait_reports {
            let taking = if self.wait_outcomes_withheld {
                Taking::Withheld
            } else if self.owed.contains(&task) && self.top.follow_task(task).is_none() {
                // The forge has handed the next act (including taking a due hold) to the script.
                Taking::Held
            } else {
                procedure(&self.top, task).expect("kept report belongs to a live procedure")
            };
            report.check(task, taking, moment, wall)?;
        }
        Ok(())
    }
}

fn procedure(top: &top::Domain, task: u64) -> Option<Taking> {
    let held = if let Some(row) = top.change(task) {
        if row.ending.is_some() || matches!(row.change.state, State::Ended) {
            return None;
        }
        matches!(row.change.state, State::Held { .. })
    } else if let Some(row) = top.landing(task) {
        if matches!(row.landing.phase, Phase::Landed | Phase::Cancelled) {
            return None;
        }
        matches!(row.landing.phase, Phase::Held { .. })
    } else if let Some(row) = top.follow_task(task) {
        if row.stopped.is_some() {
            return None;
        }
        top.inspection_follow_held(task)
    } else if let Some(row) = top.tier_task(task) {
        row.held.is_some()
    } else {
        let row = top.closer(task)?;
        if row.done {
            return None;
        }
        row.closer.hold.is_some() || top.closer_stall_words(task).is_some()
    };
    Some(if held { Taking::Held } else { Taking::Now })
}

/// Exercise the same judge as `World::check` on a scripted snapshot.
#[doc(hidden)]
pub fn check_wait_report(
    task: u64,
    waits: &[Reported],
    figures: Figures,
    taking: Taking,
    moment: Moment,
    wall: Wall,
) -> Result<(), String> {
    KeptReport::new(task, waits.into(), figures).check(task, taking, moment, wall)
}
