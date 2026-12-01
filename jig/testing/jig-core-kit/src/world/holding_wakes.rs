//! Wake causality across holdings and restores (jig/docs/design/domain/tasks/deferrals.md, 4 and 5).
use super::{World, core, root, tasks};
use skein_lib::Time;
use skein_world::faults::{FaultLedger, Struck};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Holding {
    question: u64,
    holder: u64,
    /// The first question's number or the current offer's relay number.
    delivery: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Cause {
    Delivery,
    Reminder,
    Met,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Wake {
    message: u64,
    after_attempt: u64,
    cause: Cause,
    commit: u64,
    at: Time,
    before_condition: bool,
}

#[derive(Debug, Default)]
pub(super) struct Ledger {
    messages: BTreeMap<(u64, u64), (Holding, Cause)>,
    wakes: BTreeMap<Holding, Vec<Wake>>,
    activated: BTreeSet<(u64, u64, u64)>,
    findings: BTreeSet<Holding>,
    reminders: Vec<Holding>,
    report_reminders: bool,
}

impl World {
    pub(crate) fn enable_holding_wake_check(&mut self, report_reminders: bool) {
        self.holding_wakes = Some(Ledger { report_reminders, ..Ledger::default() });
    }
}

impl Ledger {
    // A durable Due row carries the activation's cause. An offered reminder
    // in someone else's activation is not a wake. Prepare, claim and restore
    // can retain the same cause; a Due for the same entry *after another run*
    // is a new wake, even if the entry number hasn't changed.
    pub(super) fn committed(&mut self, store: &crate::Store, at: Time) {
        let mut waiting = BTreeSet::new();
        let mut batch = Vec::new();
        for (holding, state) in holdings(store) {
            self.messages.insert((holding.holder, holding.delivery), (holding, Cause::Delivery));
            let Some(state) = state else { continue };
            if let Some(message) = state.reminder
                && self.messages.insert((holding.holder, message), (holding, Cause::Reminder)).is_none()
            {
                batch.push((holding, message));
            }
            if let Some(deferred) = &state.deferral {
                if let Some(message) = deferred.met {
                    self.messages.insert((holding.holder, message), (holding, Cause::Met));
                } else {
                    waiting.insert(holding);
                }
            }
        }
        for row in live(store) {
            let tasks::Why::Message { message } = row.due_reason else { continue };
            if row.phase != tasks::Phase::Active(tasks::Active::Due) {
                continue;
            }
            let Some(&(holding, cause)) = self.messages.get(&(row.number, message)) else { continue };
            let wake = Wake {
                message,
                after_attempt: row.attempt,
                cause,
                commit: store.applied,
                at,
                before_condition: waiting.contains(&holding),
            };
            self.woke(holding, wake);
            // A batch of new reminders shares the first entry's activation.
            if cause == Cause::Reminder {
                for &(other, entry) in &batch {
                    if other.holder == row.number && entry != message {
                        self.woke(other, Wake { message: entry, before_condition: waiting.contains(&other), ..wake });
                    }
                }
            }
        }
    }

    fn woke(&mut self, holding: Holding, wake: Wake) {
        if !self.activated.insert((holding.holder, wake.after_attempt, wake.message)) {
            return;
        }
        let wakes = self.wakes.entry(holding).or_default();
        let soon = wake.cause == Cause::Reminder
            && wakes.iter().rev().find(|earlier| earlier.cause == Cause::Reminder).is_some_and(|earlier| {
                wake.at.as_nanos().saturating_sub(earlier.at.as_nanos()) < tasks::HOLDING_PACE.as_nanos()
            });
        wakes.push(wake);
        if soon || wake.before_condition {
            self.findings.insert(holding);
        }
        if wake.cause == Cause::Reminder && self.report_reminders {
            self.reminders.push(holding);
        }
    }

    fn check_recorded_wakes(&self, seed: u64) -> Result<(), String> {
        if let Some(&holding) = self.findings.first() {
            let wakes = &self.wakes[&holding];
            let why = if wakes.iter().any(|wake| wake.before_condition) {
                "woke the holder before its deferral condition met or died"
            } else {
                "woke the holder by reminder again within one pace"
            };
            return Err(self.finding(seed, holding, why));
        }
        Ok(())
    }

    pub(super) fn check(&self, store: &crate::Store, core: &core::Core, seed: u64) -> Result<(), String> {
        self.check_recorded_wakes(seed)?;
        for (holding, state) in holdings(store) {
            let Some(message) = state.and_then(|state| state.deferral.as_ref()?.met) else { continue };
            let phase = core.tasks.task(holding.holder).map(|row| &row.phase);
            if !matches!(
                phase,
                Some(tasks::Phase::Active(
                    tasks::Active::Due
                        | tasks::Active::Preparing
                        | tasks::Active::Claimed { .. }
                        | tasks::Active::Running { .. }
                ))
            ) {
                return Err(self.finding(
                    seed,
                    holding,
                    &format!("met entry {message} still waits for its fence but the holder is {phase:?}"),
                ));
            }
        }
        Ok(())
    }

    pub(super) fn report(&mut self, faults: &mut FaultLedger, now: Time) -> Result<(), String> {
        for holding in self.reminders.drain(..) {
            let entry = faults.inject(
                crate::parks::REMINDER,
                now,
                Struck {
                    request: Some(format!("question {} at task {}", holding.question, holding.holder)),
                    ..Struck::default()
                },
            );
            faults.stop(entry, now)?;
        }
        Ok(())
    }

    fn finding(&self, seed: u64, holding: Holding, why: &str) -> String {
        let wakes = self.wakes.get(&holding).map_or(&[][..], Vec::as_slice);
        format!(
            "seed {seed}: question {}, holding at task {} (delivery {}): {why}; wakes {wakes:?}",
            holding.question, holding.holder, holding.delivery
        )
    }
}

fn live(store: &crate::Store) -> impl Iterator<Item = &tasks::TaskRecord> {
    let key = |number| root::Key::Core(core::Key::Tasks(tasks::Key::Live(number)));
    store.rows.range(key(0)..=key(u64::MAX)).filter_map(|(_, record)| match record {
        root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row))) => Some(row.as_ref()),
        _ => None,
    })
}

fn holdings(store: &crate::Store) -> impl Iterator<Item = (Holding, Option<&tasks::HoldingState>)> {
    live(store).flat_map(|asker| &asker.questions).filter_map(|credit| {
        let question = credit.number;
        if let Some(offer) = &credit.offer {
            let tasks::EscalationHolder::Task(holder) = offer.holder else { return None };
            let delivery = offer.relay.as_ref()?.entry;
            Some((Holding { question, holder, delivery }, offer.holding.as_ref()))
        } else {
            let tasks::Party::Task(holder) = credit.answerer else { return None };
            let state =
                store.rows.get(&root::Key::Core(core::Key::Tasks(tasks::Key::Live(holder)))).and_then(|record| {
                    match record {
                        root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row))) => {
                            row.question_lines.iter().find(|line| line.message == question)?.holding.as_ref()
                        }
                        _ => None,
                    }
                });
            Some((Holding { question, holder, delivery: question }, state))
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reminder_counts_distinguish_replayed_causes_from_new_wakes_and_holdings() {
        let first = Holding { question: 8, holder: 6, delivery: 8 };
        let passed = Holding { question: 8, holder: 4, delivery: 15 };
        let mut ledger = Ledger::default();
        // holdings.md, 6: one wake is admitted again after a full 30 minutes.
        let pace = skein_lib::Duration::from_secs(30 * 60);
        let first_wake = Wake {
            message: 12,
            after_attempt: 3,
            cause: Cause::Reminder,
            commit: 22,
            at: Time::from_nanos(0),
            before_condition: false,
        };
        ledger.woke(first, first_wake);
        // The same due cause and predecessor after restore are not a new wake.
        ledger.woke(first, Wake { commit: 31, ..first_wake });
        ledger.woke(passed, Wake { message: 19, after_attempt: 5, commit: 33, ..first_wake });
        // Even the same entry could wake again, after a new attempt has ended.
        let second = Wake { after_attempt: 8, commit: 34, at: first_wake.at.saturating_add(pace), ..first_wake };
        ledger.woke(first, second);
        ledger.check_recorded_wakes(11).expect("independent holdings and a full pace are allowed");
        ledger.woke(first, Wake { after_attempt: 9, commit: 35, ..second });
        let finding = ledger.check_recorded_wakes(11).expect_err("a repeat wake within one pace");
        for identifying in
            ["question 8", "holding at task 6 (delivery 8)", "after_attempt: 3", "after_attempt: 8", "within one pace"]
        {
            assert!(finding.contains(identifying), "{finding}");
        }
    }
}
