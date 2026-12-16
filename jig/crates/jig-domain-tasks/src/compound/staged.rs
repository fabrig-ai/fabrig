//! Borrow unchanged fields and project only what admitted operations change.
use super::{Plan, Staged};
use crate::{
    Active, Executor, Funder, Grace, MessageFamily, Numbers, Party, Phase, Revisions, Settings, Spoken, TaskRecord,
    Tracking,
};
use alloc::boxed::Box;
use core::ops::Deref;

#[derive(Debug)]
pub struct CompoundTask<'a> {
    /// Original record for fields unchanged by the admitted operations.
    pub base: &'a TaskRecord,
    pub placed: Option<u64>,
    pub phase: Phase,
    pub revision: u64,
    pub revisions: Revisions,
    pub tracked: Option<u32>,
    pub name: Option<&'a [u8]>,
    pub executor: Executor,
    pub taken_by: Option<u64>,
    pub person_offered: bool,
    pub requester: Party,
    pub funder: Funder,
    pub numbers: Numbers,
    pub root: u64,
    pub depth: u32,
    pub last_message: u64,
    pub proposal: Option<&'a crate::Proposal>,
    pub inbox: &'a [crate::Word],
    pub instructions: Option<&'a [u8]>,
    pub spec: &'a crate::Spec,
    pub wake: crate::WakePolicy,
    pub wake_mark: bool,
    pub dependencies: &'a [u64],
    pub waiting_on: &'a [u64],
    pub added: &'a [crate::Added],
    pub authority: &'a crate::Authority,
    pub llm: Option<&'a crate::LlmChoice>,
    pub effort_names: Option<&'a [crate::SavedEffort]>,
    pub kept_account: Option<u32>,
    pub grace: Option<Grace>,
    pub cadence: Option<crate::CadenceState>,
    pub question: Option<u64>,
}

impl Deref for CompoundTask<'_> {
    type Target = TaskRecord;
    fn deref(&self) -> &TaskRecord {
        self.base
    }
}

impl CompoundTask<'_> {
    /// Remaining lifetime delegation allowance under the projected authority.
    #[must_use]
    pub fn tasks_left(&self) -> Option<u32> {
        Some(self.authority.delegation.tasks.saturating_sub(self.made.checked_sub(1)?))
    }
    /// Reservation a new requester must fund, excluding spend already charged.
    #[must_use]
    pub fn takeover_budget(&self) -> Option<u64> {
        crate::funders::remaining(self.numbers)
    }
    /// Whether a different requester may take over the projected mutable task.
    #[must_use]
    pub fn takeover_state(&self, person: u64) -> bool {
        person != 0 && self.requester != Party::Person(person) && crate::moving::mutable(&self.phase)
    }

    pub(crate) fn settings(&self) -> Settings {
        Settings {
            tracked: self.tracked,
            addressed: match self.executor {
                Executor::Person(address) => Some(address),
                Executor::Agent { .. } | Executor::Procedure { .. } | Executor::Job { .. } => None,
            },
            taken_by: self.taken_by,
            instructions: match self.instructions {
                Some(words) => Some(Box::from(words)),
                None => None,
            },
            spec: self.spec.clone(),
            wake: self.wake,
            wake_mark: self.wake_mark,
            dependencies: self.dependencies.into(),
            authority: self.authority.clone(),
            llm: self.llm.cloned(),
            effort_names: match self.effort_names {
                Some(names) => Some(Box::from(names)),
                None => None,
            },
            name: match self.name {
                Some(name) => Some(Box::from(name)),
                None => None,
            },
        }
    }
    fn wake(&mut self, word: &crate::Word) {
        if crate::inbox::silent(self.executor, self.requester, word) {
            return;
        }
        let wakes = match self.executor {
            Executor::Person(_) | Executor::Job { .. } => false,
            Executor::Procedure { .. } | Executor::Agent { .. } => match crate::message_family(&word.kind) {
                MessageFamily::Spoken(Spoken::Answer { .. }) => self.wake.answers,
                MessageFamily::Spoken(Spoken::Question) => self.wake.questions,
                MessageFamily::Spoken(Spoken::Words)
                | MessageFamily::Hint(_)
                | MessageFamily::Slot(_)
                | MessageFamily::Separate(_)
                | MessageFamily::Result
                | MessageFamily::Virtual => true,
            },
        };
        let blocked = !crate::run::ends::pending(self.waiting_on, self.flags)
            .with_question(self.question)
            .may_be_due(self.executor);
        if wakes && !blocked && self.phase == Phase::Active(Active::Idle) {
            self.phase = Phase::Active(Active::Due);
        }
    }
}

impl Staged {
    /// A request changes each task's placed hold at most once. Scan retained
    /// plans rather than allocating another live-task table.
    pub(crate) fn check_placed_change(&self, plan: &Plan) -> Result<(), Box<crate::Problem>> {
        if let Some(placement) = plan.placement() {
            for number in &placement.tasks {
                self.placed_change_once(*number)?;
            }
        }
        if let Some(change) = plan.placed_change() {
            for (number, _) in &change.tasks {
                self.placed_change_once(*number)?;
            }
        }
        Ok(())
    }

    pub(crate) fn placed_change_once(&self, number: u64) -> Result<(), Box<crate::Problem>> {
        for earlier in &self.plans {
            let hold = if let Some(placement) = earlier.placement()
                && super::has(&placement.tasks, number)
            {
                Some(placement.hold.number)
            } else if let Some(change) = earlier.placed_change() {
                let mut changed = false;
                for (task, _) in &change.tasks {
                    changed |= *task == number;
                }
                if changed { Some(change.hold.number) } else { None }
            } else {
                None
            };
            if let Some(hold) = hold {
                return Err(Box::new(crate::Problem::new(Some(number), crate::Refusal::Placed { hold })));
            }
        }
        Ok(())
    }

    /// Answers admitted earlier in this compound close their question positions.
    pub(crate) fn answered_question(&self, task: u64, question: u64) -> bool {
        for plan in &self.plans {
            if let Plan::Message(plan) = plan
                && plan.number == task
                && plan.prepared.word.kind == (crate::MessageKind::Answer { question })
            {
                return true;
            }
        }
        false
    }

    pub(crate) fn delegate_credit(&self, domain: &crate::Domain, number: u64) -> bool {
        if let Some(row) = self.base(domain, number) {
            return crate::person::credit(row);
        }
        for (member, executor) in &self.batch_members {
            if *member == number {
                return match executor {
                    Executor::Person(_) => true,
                    Executor::Agent { .. } | Executor::Procedure { .. } | Executor::Job { .. } => false,
                };
            }
        }
        unreachable!("delegate is live or in the admitted batch")
    }

    fn row_mut(&mut self, domain: &crate::Domain, number: u64) -> &mut TaskRecord {
        let mut at = None;
        for (index, row) in self.rows.as_slice().iter().enumerate() {
            if row.number == number {
                at = Some(u32::try_from(index).expect("bounded touched rows"));
                break;
            }
        }
        let at = match at {
            Some(at) => at,
            None => {
                let at = self.rows.len();
                self.rows
                    .push(crate::domain::record(domain, number).expect("admitted task").clone())
                    .expect("live task bound");
                at
            }
        };
        self.rows.get_mut(at).expect("touched row retained")
    }

    pub(crate) fn release_notice(
        &mut self,
        domain: &crate::Domain,
        limits: &crate::Limits,
        release: &crate::notice_room::Release,
    ) {
        let row = self.row_mut(domain, release.target);
        crate::notice_room::update(row, limits, crate::notice_room::Change::Spend(release.credit));
    }

    pub(crate) fn message_credits(
        &mut self,
        domain: &crate::Domain,
        limits: &crate::Limits,
        plan: &crate::inbox::MessagePlan,
    ) {
        let row = self.row_mut(domain, plan.number);
        if let Some(change) = plan.notice {
            crate::notice_room::update(row, limits, change);
        }
        crate::positions::message(row, &plan.prepared.word, limits.inbox_messages);
        if let Some(crate::inbox::Answering { question, .. }) = plan.answer {
            let mut credits = skein_lib::List::with_capacity(limits.inbox_messages);
            for credit in &row.questions {
                if credit.number != question {
                    credits.push(credit.clone()).expect("credit subset");
                }
            }
            row.questions = credits.into_boxed();
        }
        if let Some(source) = plan.asked_by {
            let credit =
                crate::inbox::question_credit(domain, source, plan.number, &plan.prepared.word, plan.answering_person);
            let requester = self.record(domain, source).expect("admitted sender").requester;
            let row = self.row_mut(domain, source);
            let addressed = if let Some(passed) = credit.passed { passed.task } else { plan.number };
            row.asked_requester |= requester == Party::Task(addressed);
            let mut credits = skein_lib::List::with_capacity(limits.inbox_messages);
            for credit in &row.questions {
                credits.push(credit.clone()).expect("bounded credits");
            }
            credits.push(credit).expect("question checked");
            row.questions = credits.into_boxed();
        }
    }

    fn base<'a>(&'a self, domain: &'a crate::Domain, number: u64) -> Option<&'a TaskRecord> {
        for row in &self.rows {
            if row.number == number {
                return Some(row);
            }
        }
        crate::domain::record(domain, number)
    }

    pub(crate) fn record<'a>(&'a self, domain: &'a crate::Domain, number: u64) -> Option<CompoundTask<'a>> {
        let base = self.base(domain, number)?;
        let mut row = borrowed(base, crate::run::ends::own_question(base));
        for (at, plan) in self.plans.as_slice().iter().enumerate() {
            if let Plan::Cancel(cancel) = plan
                && let Some(selected) = cancel.closing()
                && crate::batch::contains(selected, number)
            {
                row.phase = Phase::Closing(crate::closing::cancelled(&row.phase, cancel.by, cancel.at, &cancel.reason));
                row.revision = row.revision.checked_add(1).expect("admission checked");
            }
            project_placed(&mut row, plan);
            match plan {
                Plan::Move { plan, .. } => {
                    if super::has(&plan.subtree, number) {
                        row.root = plan.number;
                        row.depth = row.depth.checked_sub(plan.previous_depth).expect("subtree depth checked");
                        row.revision = row.revision.checked_add(1).expect("admission checked");
                    }
                    if plan.number == number {
                        row.requester = Party::Person(plan.person);
                        row.question = None;
                        for credit in &row.base.questions {
                            row.question = Some(match row.question {
                                Some(old) => old.min(credit.number),
                                None => credit.number,
                            });
                        }
                        if plan.source != plan.destination {
                            row.funder = plan.destination;
                            row.numbers =
                                Numbers { budget: plan.left, spent: 0, spent_below: 0, reserved: row.numbers.reserved };
                        }
                    }
                }
                Plan::Amend(plan) if plan.number == number => {
                    project_amend(&mut row, plan);
                    if plan.release.is_some() {
                        project_dependency_hold(domain, &mut row);
                    }
                }
                Plan::Release(plan) if plan.number == number => {
                    row.phase = crate::run::ends::pending(row.waiting_on, row.flags)
                        .with_question(row.question)
                        .amended(row.executor, plan.next.clone());
                    if let Some(hold) = row.placed {
                        row.phase = Phase::Held {
                            was: crate::run::was(row.phase.clone()),
                            why: crate::Hold::Placed { hold },
                            source: None,
                        };
                    }
                    row.revision = row.revision.checked_add(1).expect("admission checked");
                    project_dependency_hold(domain, &mut row);
                    if let Some(notice) = &plan.notice {
                        row.last_message = notice.word.number;
                        row.inbox = &notice.inbox;
                    }
                }
                Plan::Message(plan) if plan.number == number => {
                    row.last_message = plan.prepared.word.number;
                    row.inbox = &plan.prepared.inbox;
                    row.wake(&plan.prepared.word);
                }
                Plan::Cancel(plan) if plan.number == number => project_cancel(&mut row, plan),
                Plan::Proposal(proposal) if proposal.proposer == number => {
                    row.proposal = Some(proposal);
                    row.revision = row.revision.checked_add(1).expect("proposal checked");
                }
                Plan::Proposal(_)
                | Plan::Amend(_)
                | Plan::ForceResult(_)
                | Plan::Release(_)
                | Plan::Message(_)
                | Plan::Stop(_)
                | Plan::Cancel(_) => {}
            }
            if let Some(Some((changed, circle))) = self.circles.get(u32::try_from(at).expect("bounded operations"))
                && *changed == number
            {
                row.phase = Phase::Held {
                    was: crate::run::was(row.phase.clone()),
                    why: crate::Hold::Circle,
                    source: Some(Box::new(crate::HoldSource::Circle(circle.clone()))),
                };
            }
        }
        if let Some(numbers) = self.funding_numbers(Funder::Task(number)) {
            row.numbers = numbers;
        }
        Some(row)
    }

    /// An amendment can return a waiter to its queue as well as release a hold (6.2 and 6.7).
    pub(crate) fn amended_phase(
        &self,
        domain: &crate::Domain,
        limits: &crate::Limits,
        plan: &crate::control::AmendPlan,
    ) -> Phase {
        let mut row = self.record(domain, plan.number).expect("admitted amendment");
        project_amend(&mut row, plan);
        if plan.release.is_some() || (row.phase == Phase::Waiting && row.waiting_on.is_empty() && !row.holds_taken) {
            crate::control::returned_phase(
                domain,
                self,
                limits,
                plan.number,
                row.phase,
                row.dependencies,
                row.waiting_on,
            )
        } else {
            row.phase
        }
    }

    pub(crate) fn returned_circle(
        &self,
        domain: &crate::Domain,
        limits: &crate::Limits,
        plan: &Plan,
    ) -> Option<(u64, crate::Circle)> {
        match plan {
            Plan::Amend(plan) => returned_circle(plan.number, self.amended_phase(domain, limits, plan)),
            Plan::Release(plan) => {
                let row = self.record(domain, plan.number).expect("admitted release");
                let phase = crate::run::ends::pending(row.waiting_on, row.flags)
                    .with_question(row.question)
                    .amended(row.executor, plan.next.clone());
                returned_circle(
                    plan.number,
                    crate::control::returned_phase(
                        domain,
                        self,
                        limits,
                        plan.number,
                        phase,
                        row.dependencies,
                        row.waiting_on,
                    ),
                )
            }
            Plan::Proposal(_)
            | Plan::Cancel(_)
            | Plan::Move { .. }
            | Plan::Message(_)
            | Plan::Stop(_)
            | Plan::ForceResult(_) => None,
        }
    }

    pub(crate) fn funding_numbers(&self, funder: Funder) -> Option<Numbers> {
        for (key, numbers) in self.funding.iter().rev() {
            if *key == funder {
                return Some(*numbers);
            }
        }
        None
    }
    pub(crate) fn numbers(&self, domain: &crate::Domain, funder: Funder) -> Option<Numbers> {
        if let Some(numbers) = self.funding_numbers(funder) {
            return Some(numbers);
        }
        match funder {
            Funder::Task(task) => Some(self.record(domain, task)?.numbers),
            Funder::Pool { .. } | Funder::Period { .. } | Funder::Recurring { .. } => {
                Some(domain.funding.get(&funder)?.numbers)
            }
        }
    }
    pub(crate) fn descendant(&self, domain: &crate::Domain, number: u64, ancestor: u64, bound: u32) -> bool {
        let mut at = Some(number);
        for _ in 0..bound {
            let Some(number) = at else { return false };
            if number == ancestor {
                return true;
            }
            at = match self.record(domain, number) {
                Some(row) => match row.requester {
                    Party::Task(parent) => Some(parent),
                    Party::Person(_) | Party::Deployment { .. } => None,
                },
                None => None,
            };
        }
        false
    }
    pub(crate) fn detached(&self, number: u64) -> bool {
        super::has(&self.moved, number)
    }
    pub(crate) fn reference(&self, domain: &crate::Domain, number: u64, target: u64) -> bool {
        if let Some(row) = crate::domain::record(domain, number)
            && row.references.contains(&target)
        {
            return true;
        }
        for plan in &self.plans {
            if let Plan::Move { plan, .. } = plan
                && let Some(parent) = plan.old_parent
                && ((number == parent && target == plan.number) || (number == plan.number && target == parent))
            {
                return true;
            }
        }
        false
    }
    pub(crate) fn references(&self, domain: &crate::Domain, number: u64) -> usize {
        let mut count = crate::domain::record(domain, number).expect("live reference owner").references.len();
        for plan in &self.plans {
            if let Plan::Move { plan, .. } = plan
                && let Some(parent) = plan.old_parent
            {
                let target = if number == parent {
                    Some(plan.number)
                } else if number == plan.number {
                    Some(parent)
                } else {
                    None
                };
                if let Some(target) = target
                    && !crate::domain::record(domain, number).expect("live owner").references.contains(&target)
                {
                    count = count.checked_add(1).expect("admission checked");
                }
            }
        }
        count
    }
}

impl Staged {
    pub(crate) fn goals(
        &self,
        domain: &crate::Domain,
        project: u32,
        limits: &crate::Limits,
    ) -> Result<(), crate::Refusal> {
        let mut goals = self.batch_goals;
        for (number, _) in &domain.names {
            let row = self.record(domain, *number).expect("live task");
            if row.project == project && row.tracked.is_some() {
                goals = goals.checked_add(1).expect("admission checked");
            }
        }
        if goals < limits.project_goals { Ok(()) } else { Err(crate::Refusal::Goals) }
    }
    pub(crate) fn address(
        row: &CompoundTask<'_>,
        addressed: Option<&crate::AddressChange>,
    ) -> Result<(), crate::Refusal> {
        if let Some(change) = addressed {
            if !match row.executor {
                Executor::Person(_) => true,
                Executor::Agent { .. } | Executor::Procedure { .. } | Executor::Job { .. } => false,
            } || !crate::control::valid_address(change.address)
            {
                return Err(crate::Refusal::Executor);
            }
            if change.revision != row.revisions.person {
                return Err(crate::Refusal::PersonRevision { revision: row.revisions.person });
            }
        }
        Ok(())
    }
    pub(crate) fn can_resize(&self, domain: &crate::Domain, number: u64, budget: u64) -> bool {
        let Some(row) = self.record(domain, number) else { return false };
        let mut numbers = row.numbers;
        numbers.budget = budget;
        if !crate::funders::fits(domain, numbers) {
            return false;
        }
        let Some(mut source) = self.numbers(domain, row.funder) else { return false };
        let Some(reserved) = source.reserved.checked_sub(row.numbers.budget) else { return false };
        let Some(reserved) = reserved.checked_add(budget) else { return false };
        source.reserved = reserved;
        crate::funders::fits(domain, source)
    }
}

fn project_cancel<'a>(row: &mut CompoundTask<'a>, plan: &'a crate::control::CancelPlan) {
    match &plan.finish {
        Some(crate::grace::FinishPlan::Word { finish, reason, prepared }) => {
            row.grace =
                Some(Grace { by: finish.by, until: finish.until, reason: reason.clone(), message: finish.message });
            row.last_message = finish.message;
            row.inbox = &prepared.inbox;
            row.revision = row.revision.checked_add(1).expect("admission checked");
            row.wake(&prepared.word);
        }
        Some(crate::grace::FinishPlan::Sooner { finish, reason }) => {
            let grace = row.grace.as_mut().expect("earlier grace");
            grace.by = finish.by;
            grace.until = finish.until;
            grace.reason.clone_from(reason);
        }
        Some(crate::grace::FinishPlan::Cancel { .. } | crate::grace::FinishPlan::Unchanged) | None => {}
    }
}

fn project_amend<'a>(row: &mut CompoundTask<'a>, plan: &'a crate::control::AmendPlan) {
    let amendment = &plan.amendment;
    if amendment.wake_mark_only() {
        row.wake_mark = amendment.wake_mark.expect("mark-only amendment");
        row.revision = row.revision.checked_add(1).expect("admission checked");
        return;
    }
    if plan.cadence.is_some() {
        row.cadence = plan.cadence;
    }
    if let Some(name) = &amendment.name {
        row.name = Some(name);
    }
    if let Some(tracked) = amendment.tracked {
        row.tracked = match tracked {
            Tracking::Tracked { priority } => Some(priority),
            Tracking::Untracked => None,
        };
    }
    if let Some(address) = amendment.addressed {
        row.executor = Executor::Person(address.address);
        row.taken_by = None;
        row.person_offered = false;
    }
    if amendment.instructions.is_some() {
        row.instructions = amendment.instructions.as_deref();
    }
    if let Some(choice) = &amendment.llm {
        if crate::llm::replaces_account(row.kept_account, choice) {
            row.kept_account = None;
        }
        match &plan.llm_edit {
            crate::control::LlmEdit::Keep => {}
            crate::control::LlmEdit::Clear => {
                row.llm = None;
                row.effort_names = None;
            }
            crate::control::LlmEdit::Set(names) => {
                row.llm = Some(choice);
                row.effort_names = Some(names);
            }
        }
    }
    if let Some(value) = &amendment.spec {
        row.spec = value;
    }
    if let Some(value) = amendment.wake {
        row.wake = value;
    }
    if let Some(value) = amendment.wake_mark {
        row.wake_mark = value;
    }
    if let Some(value) = &amendment.dependencies {
        row.dependencies = value;
        row.waiting_on = &plan.waiting_on;
        row.added = &plan.added;
    }
    if let Some(value) = &amendment.authority {
        row.authority = value;
    }
    if let Some((destination, _)) = plan.funding {
        row.funder = destination;
    }
    row.revision = row.revision.checked_add(1).expect("admission checked");
    row.revisions.spec = row.revisions.spec.checked_add(u64::from(plan.changed)).expect("admission checked");
    row.revisions.person = row.revisions.person.checked_add(u64::from(plan.person_changed)).expect("admission checked");
    row.phase = crate::run::ends::pending(row.waiting_on, row.flags)
        .with_question(row.question)
        .amended(row.executor, row.phase.clone());
    row.last_message = plan.message;
    if let Some(prepared) = &plan.prepared {
        row.inbox = &prepared.inbox;
        if plan.attempt.is_none() {
            row.wake(&prepared.word);
        }
    }
    if let Some(release) = &plan.release {
        row.phase = crate::run::ends::pending(row.waiting_on, row.flags)
            .with_question(row.question)
            .amended(row.executor, release.next.clone());
        row.revision = row.revision.checked_add(1).expect("admission checked");
    }
}

// Stubs do not change during admission; project the hold and its fresh revision
// without caching another collection alongside the circle judgements.
fn project_dependency_hold(domain: &crate::Domain, row: &mut CompoundTask<'_>) {
    if let Some(task) = crate::control::failed_dependency(domain, &row.phase, row.dependencies) {
        row.phase =
            Phase::Held { was: crate::run::was(row.phase.clone()), why: crate::Hold::Dependency(task), source: None };
        row.revisions.hold = row.revisions.hold.checked_add(1).expect("admission checked");
    }
}

fn returned_circle(number: u64, phase: Phase) -> Option<(u64, crate::Circle)> {
    match phase {
        Phase::Held { why: crate::Hold::Circle, source: Some(source), .. } => match *source {
            crate::HoldSource::Circle(circle) => Some((number, circle)),
            crate::HoldSource::Preparation { .. }
            | crate::HoldSource::Wait { .. }
            | crate::HoldSource::Resource(_)
            | crate::HoldSource::Effect { .. }
            | crate::HoldSource::Account { .. } => {
                unreachable!("circle source")
            }
        },
        Phase::Waiting | Phase::Active(_) | Phase::Closing(_) | Phase::Held { .. } | Phase::Ended(_) => None,
    }
}

fn borrowed(base: &TaskRecord, question: Option<u64>) -> CompoundTask<'_> {
    CompoundTask {
        base,
        phase: base.phase.clone(),
        placed: base.placed,
        revision: base.revision,
        revisions: base.revisions,
        tracked: base.tracked,
        name: base.name.as_deref(),
        executor: base.executor(),
        taken_by: base.taken_by(),
        person_offered: match base.person_wait() {
            Some(wait) => wait.offer.is_some(),
            None => false,
        },
        requester: base.requester,
        funder: base.funder,
        numbers: base.numbers,
        root: base.root,
        depth: base.depth,
        last_message: base.last_message,
        proposal: base.proposal.as_deref(),
        inbox: &base.inbox,
        instructions: base.instructions(),
        spec: &base.spec,
        wake: base.wake,
        wake_mark: base.wake_mark,
        dependencies: &base.dependencies,
        waiting_on: &base.waiting_on,
        added: &base.added,
        authority: &base.authority,
        llm: base.llm(),
        effort_names: base.effort_names(),
        kept_account: base.kept_account(),
        grace: base.grace.clone(),
        cadence: base.cadence(),
        question,
    }
}

fn project_placed(row: &mut CompoundTask<'_>, plan: &Plan) {
    if let Some(changes) = plan.placed_change() {
        for (target, placed) in &changes.tasks {
            if *target == row.number {
                row.placed = *placed;
                match &row.phase {
                    Phase::Held { was, why, .. } if why.placed().is_some() => {
                        row.phase = crate::placed::resumed(was);
                        if let Some(hold) = placed {
                            row.phase = Phase::Held {
                                was: crate::run::was(row.phase.clone()),
                                why: crate::Hold::Placed { hold: *hold },
                                source: None,
                            };
                        }
                    }
                    Phase::Waiting | Phase::Active(_) | Phase::Closing(_) | Phase::Held { .. } | Phase::Ended(_) => {}
                }
            }
        }
    }
    if let Some(plan) = plan.placement()
        && super::has(&plan.tasks, row.number)
        && row.placed.is_none()
    {
        row.placed = Some(plan.hold.number);
        if crate::placed::reason(&row.phase).is_none() {
            row.phase = Phase::Held {
                was: crate::run::was(row.phase.clone()),
                why: crate::Hold::Placed { hold: plan.hold.number },
                source: None,
            };
            row.revisions.hold = row.revisions.hold.checked_add(1).expect("admission checked");
        }
    }
}
