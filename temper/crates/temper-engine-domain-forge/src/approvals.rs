//! Changes waiting on a person's approval (domain/forge/change/questions.md, 2).
use alloc::boxed::Box;
use skein_lib::{List, Map, Wall};
use temper_engine_domain_forge_change::State;
pub use temper_engine_domain_forge_vocabulary::approvals::*;

use crate::{Domain, Limits, PanelApproval};

impl Domain {
    /// Kept facts at this head show an enforcing approval short and none refused
    /// (domain/forge/queues.md, Out of the queue while a sign-off waits).
    pub(crate) fn short_approvals(&self, row: &crate::ChangeRow) -> Box<[PanelApproval]> {
        let mut short = List::uncapped();
        for approval in self.panel_approvals(row) {
            if approval.refused {
                return Box::new([]);
            }
            if let Some(remaining) = approval.remaining
                && remaining > 0
            {
                short.push(approval).expect("admitted approvals");
            }
        }
        short.into_boxed()
    }

    pub(crate) fn approval_short(&self, row: &crate::ChangeRow) -> bool {
        self.temper_dir_owner_short(row) || !self.short_approvals(row).is_empty()
    }

    /// A way's turn member with an unread or short sign-off does not take a place.
    /// A request for changes still goes to the merge judge, which can refuse it.
    pub(crate) fn turn_approval_wait(&self, row: &crate::ChangeRow) -> bool {
        if !row.direct && row.way_policy.is_none() {
            return false;
        }
        let mut wait = false;
        for approval in self.panel_approvals(row) {
            if approval.refused {
                return false;
            }
            wait |= approval.read != crate::ReviewRead::Complete || approval.remaining != Some(0);
        }
        wait
    }

    /// Every live change in state `Queued`, `First` or `Landing`, with a pull request, whose review facts
    /// are at its last head, with an approval still short and none refused; oldest `since`
    /// first, then by task. Allocates; changes nothing.
    #[must_use]
    pub fn approval_waits(&self, _now: Wall, limits: &Limits) -> Box<[ApprovalWait]> {
        let mut waits = Map::with_capacity(limits.changes);
        for (task, row) in &self.changes {
            if row.direct || row.terminal() {
                continue;
            }
            match row.change.state {
                State::Queued { .. } | State::First { .. } | State::Landing { .. } => {}
                State::Ready { .. }
                    if row.change.way == temper_engine_domain_forge_change::Way::Turn && row.way_policy.is_some() => {}
                State::Taking { .. }
                | State::Producing { .. }
                | State::Opening { .. }
                | State::Recreating { .. }
                | State::Reopening { .. }
                | State::Checking { .. }
                | State::Judging { .. }
                | State::Gating { .. }
                | State::Ready { .. }
                | State::Preparing { .. }
                | State::CancellingGates { .. }
                | State::Updating { .. }
                | State::WaitingProducer { .. }
                | State::Resolving { .. }
                | State::WaitingCopy { .. }
                | State::Repairing { .. }
                | State::Landed { .. }
                | State::NoChange { .. }
                | State::Ended
                | State::Held { .. }
                | State::Red { .. }
                | State::Cleared { .. }
                | State::Uncleared { .. } => continue,
            }
            let Some(pull) = row.pull else { continue };
            let Some(repository) = self.repositories.get(&row.repository) else { continue };
            let Some(facts) = self.review_facts.get(task) else { continue };
            if facts.head != row.change.last_head {
                continue;
            }
            let short = self.short_approvals(row);
            if short.is_empty() {
                continue;
            }
            let since = self.review_since(*task).expect("kept review facts have their first time");
            let mut approvals = List::uncapped();
            let rules = self.landing_rules(repository.project);
            let touched = self.touched_at(row);
            for approval in short {
                let mut sets = 0;
                for held in &rules {
                    if held.scope == approval.scope && held.number == approval.rule {
                        for number in &held.rule.sets {
                            sets |= crate::gates::set_bit(*number) & touched.sets;
                        }
                    }
                }
                approvals
                    .push(ShortApproval {
                        scope: approval.scope,
                        rule: approval.rule,
                        role: approval.role,
                        required: approval.required,
                        counted: approval.counted,
                        sets,
                    })
                    .expect("admitted approvals");
            }
            waits
                .insert(
                    (since, *task),
                    ApprovalWait {
                        task: *task,
                        project: repository.project,
                        forge: row.repository.forge,
                        owner: repository.owner.clone(),
                        name: repository.name.clone(),
                        pull,
                        title: crate::text::fit(&row.title, crate::LOGGED_TITLE_BYTES, "…".as_bytes()),
                        since,
                        whole: facts.reviews_complete,
                        size: facts.size,
                        short: approvals.into_boxed(),
                    },
                )
                .expect("one wait per bounded change");
        }
        let mut rows = List::with_capacity(limits.changes);
        for (_, wait) in &waits {
            rows.push(wait.clone()).expect("one wait per bounded change");
        }
        rows.into_boxed()
    }
}

impl Domain {
    /// Counted reviewer numbers in approval panel order.
    #[must_use]
    pub fn approval_signers(&self) -> Map<u32, List<u64>> {
        let mut ordered = Map::with_capacity(self.changes.capacity());
        for (task, row) in &self.changes {
            if let Some(since) = self.review_since(*task) {
                ordered.insert((since, *task), row).expect("one position per reviewed change");
            }
        }
        let mut projects = Map::<u32, List<u64>>::uncapped();
        for (_, row) in &ordered {
            let Some(repository) = self.repositories.get(&row.repository) else { continue };
            for approval in self.panel_approvals(row) {
                if approval.counted.is_empty() {
                    continue;
                }
                if !projects.contains_key(&repository.project) {
                    projects
                        .insert(repository.project, List::uncapped())
                        .expect("one set per project's reviewed changes");
                }
                let people = projects.get_mut(&repository.project).expect("the project's signers");
                for review in &approval.counted {
                    if !people.as_slice().contains(&review.person) {
                        people.push(review.person).expect("bounded counted people");
                    }
                }
            }
        }
        projects
    }
}
