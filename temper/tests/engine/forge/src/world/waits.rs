//! Kept procedure reports (temper/docs/design/testing/engine-checks.md, 3.2).
use super::{List, Wall, World, top};
use jig_domain_core::{Figures, Reported, check_report, reported_wait};
use jig_inspect::{Taking, check_outcomes, check_records};
use skein_world::inspect::{Inspection, Moment};
use temper_engine_domain_forge_change::State;
use temper_engine_domain_forge_landing::Phase;

impl World {
    /// The last nonempty report for this task, independently of `observe_waits`.
    #[must_use]
    pub fn wait_report(&self, task: u64) -> &[Reported] {
        self.wait_reports.get(&task).map_or(&[], Box::as_ref)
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
            self.wait_reports.insert(task, waits.into_boxed());
        }
    }

    pub(super) fn drop_ended_wait_report(&mut self, key: &top::Key) {
        let task = match key {
            top::Key::Change(task)
            | top::Key::ChangeCold(task)
            | top::Key::ChangeHot(task)
            | top::Key::Landing(task)
            | top::Key::Closer(task) => *task,
            _ => return,
        };
        if self.wait_reports.contains_key(&task) && procedure(&self.top, task).is_none() {
            self.wait_reports.remove(&task);
        }
    }

    pub(super) fn check_wait_reports(&self, moment: Moment) -> Result<(), String> {
        for (&task, waits) in &self.wait_reports {
            let taking = if self.wait_outcomes_withheld {
                Taking::Withheld
            } else if self.owed.contains(&task) {
                // The forge has handed the next act (including taking a due hold) to the script.
                Taking::Held
            } else {
                procedure(&self.top, task).expect("kept report belongs to a live procedure")
            };
            check_wait_report(task, waits, self.env.limits.waits, taking, moment, self.wall())?;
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
    check_report(waits, figures).map_err(|why| {
        Inspection::new("engine", temper_engine_inspect::KINDS).finding(
            moment,
            &format!("task {task}"),
            &format!("wait report refused: {why:?}"),
        )
    })?;
    let records: Vec<_> = waits.iter().map(|wait| reported_wait(task, wait, wait.since, figures, None)).collect();
    check_records(task, &[], &records, false, moment, wall, |_| None)?;
    check_outcomes(task, &records, wall, taking, moment)
}
