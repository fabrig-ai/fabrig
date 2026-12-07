//! Independent conservation from durable task allocations, ended transitions
//! and admitted priced inputs (domain/tasks/README.md, 2 and domain/tasks/lifecycle.md).
use jig_domain_tasks::{
    Accepted, Active, Escalation, EscalationHolder, Executor, Funder, Key, MessageKind, Party, Phase, ProposalHolder,
    ProposalState, Request, RetryNotice, Stored, TaskRecord, Was,
};
use std::collections::BTreeMap;

#[derive(Default, Debug)]
pub struct Accounting {
    before: BTreeMap<Key, Stored>,
    charged: Option<(u64, u64)>,
    procedure: Option<(u64, u64, Option<u64>)>,
    moves: BTreeMap<u64, (u64, u64)>,
    amendments: BTreeMap<u64, (Funder, u64)>,
}

fn live(rows: &BTreeMap<Key, Stored>, task: u64) -> Option<&TaskRecord> {
    match rows.get(&Key::Live(task)) {
        Some(Stored::Live(row)) => Some(row),
        _ => None,
    }
}

fn current(rows: &BTreeMap<Key, Stored>, task: u64) -> Option<&TaskRecord> {
    live(rows, task).or_else(|| match rows.get(&Key::Ended(task)) {
        Some(Stored::Ended(row)) => Some(row),
        _ => None,
    })
}

fn funding(rows: &BTreeMap<Key, Stored>, funder: Funder) -> Option<&jig_domain_tasks::FundingRecord> {
    match rows.get(&Key::Ledger(funder)).or_else(|| rows.get(&Key::ClosedLedger(funder))) {
        Some(Stored::Ledger(row) | Stored::ClosedLedger(row)) => Some(row),
        _ => None,
    }
}

fn standing_reset(
    before: &TaskRecord,
    after: &TaskRecord,
    rows: &BTreeMap<Key, Stored>,
    charge: u64,
) -> Option<Funder> {
    let old_period = match before.funder {
        Funder::Period { project, period } | Funder::Pool { project, period, .. } => Funder::Period { project, period },
        Funder::Task(_) | Funder::Recurring { .. } => return None,
    };
    let Funder::Period { project, period } = old_period else { unreachable!() };
    let Funder::Period { project: fresh_project, period: fresh_period } = after.funder else { return None };
    let ended = before.last_answer() != after.last_answer() && after.last_answer() == Some(before.attempt);
    let standing = match before.executor() {
        Executor::Agent { .. } => before.flags.ended_by == jig_domain_tasks::EndedBy::Standing,
        Executor::Procedure { .. } => !before.subscriptions.is_empty(),
        Executor::Person(_) | Executor::Job { .. } => false,
    };
    if project != fresh_project
        || fresh_period <= period
        || before.project != project
        || before.number != before.root
        || before.recurring().is_some()
        || !standing
        || (before.run_reserved() != 0 && !ended)
        || before.numbers.budget != after.numbers.budget
        || after.numbers.spent != 0
        || after.numbers.spent_below != 0
        || after.numbers.reserved != 0
        || after.made != 1
    {
        return None;
    }
    let archived = Funder::Recurring { project, task: before.number, period };
    let ledger = funding(rows, archived)?;
    if ledger.parent != Some(old_period)
        || ledger.numbers.budget != before.numbers.budget
        || ledger.numbers.spent_below != before.numbers.spent + before.numbers.spent_below + charge
        || Some(ledger.numbers.reserved)
            != before.numbers.reserved.checked_sub(if ended { before.run_reserved() } else { 0 })
        || ledger.made != before.made
    {
        return None;
    }
    Some(archived)
}

fn merged_hint(before: &MessageKind, after: &MessageKind) -> bool {
    match (before, after) {
        (MessageKind::Notice { subscription: old, .. }, MessageKind::Notice { subscription: new, .. })
        | (MessageKind::Timer { subscription: old }, MessageKind::Timer { subscription: new })
        | (MessageKind::News { subscription: old, .. }, MessageKind::News { subscription: new, .. }) => old == new,
        (MessageKind::Cadence { turn: old }, MessageKind::Cadence { turn: new }) => new > old,
        (MessageKind::Amendment { .. }, MessageKind::Amendment { .. })
        | (MessageKind::Met { .. }, MessageKind::Met { .. })
        | (MessageKind::QuestionOwed, MessageKind::QuestionOwed)
        | (MessageKind::NothingAwaited, MessageKind::NothingAwaited) => true,
        _ => false,
    }
}

impl Accounting {
    pub fn moving(&mut self, task: u64, person: u64, period: u64) {
        self.moves.insert(task, (person, period));
    }

    pub fn amending(&mut self, task: u64, funder: Funder, budget: u64) {
        self.amendments.insert(task, (funder, budget));
    }

    fn refunded(&self, before: &TaskRecord, after: &TaskRecord) -> bool {
        let Some((funder, budget)) = self.amendments.get(&before.number) else { return false };
        *funder != before.funder
            && *funder == after.funder
            && before.requester == after.requester
            && before.root == after.root
            && before.depth == after.depth
            && before.delegates == after.delegates
            && before.numbers.reserved == after.numbers.reserved
            && budget.checked_sub(before.numbers.spent).and_then(|left| left.checked_sub(before.numbers.spent_below))
                == Some(after.numbers.budget)
            && after.numbers.spent == 0
            && after.numbers.spent_below == 0
    }

    fn resized(&self, before: &TaskRecord, after: &TaskRecord, rows: &BTreeMap<Key, Stored>) -> bool {
        if before.funder != after.funder {
            return false;
        }
        if self.amendments.get(&before.number) == Some(&(before.funder, after.numbers.budget)) {
            return true;
        }
        // A closer yields on its task's claim and takes its idle task's available budget (domain/tasks/lifecycle-endings.md, 3).
        let Funder::Task(parent) = after.funder else { return false };
        let (Some(old), Some(parent)) = (live(&self.before, parent), live(rows, parent)) else { return false };
        if old.closer != Some(before.number) || parent.closer != Some(after.number) {
            return false;
        }
        if parent.attempt > old.attempt {
            return after.numbers.budget == after.numbers.spent + after.numbers.spent_below + after.numbers.reserved;
        }
        matches!(parent.phase, Phase::Waiting | Phase::Active(Active::Idle))
            && after.numbers.budget >= before.numbers.budget
            && parent.numbers.budget == parent.numbers.spent + parent.numbers.spent_below + parent.numbers.reserved
    }

    fn moved(&self, before: &TaskRecord, after: &TaskRecord) -> bool {
        let Some((person, period)) = self.moves.get(&before.number) else { return false };
        after.requester == jig_domain_tasks::Party::Person(*person)
            && after.funder == Funder::Pool { project: before.project, person: *person, period: *period }
            && before.funder != after.funder
            && before
                .numbers
                .budget
                .checked_sub(before.numbers.spent)
                .and_then(|left| left.checked_sub(before.numbers.spent_below))
                == Some(after.numbers.budget)
            && after.numbers.spent == 0
            && after.numbers.spent_below == 0
    }

    fn moved_spend(&self, rows: &BTreeMap<Key, Stored>, funder: Funder) -> u64 {
        self.before
            .values()
            .filter_map(|row| {
                let Stored::Live(before) = row else { return None };
                let after = current(rows, before.number)?;
                (before.funder == funder && (self.moved(before, after) || self.refunded(before, after)))
                    .then_some(before.numbers.spent + before.numbers.spent_below)
            })
            .sum()
    }

    fn messages_and_holders(&self, rows: &BTreeMap<Key, Stored>, requests: &[Request]) -> Result<(), &'static str> {
        for old in self.before.values() {
            let Stored::Live(old) = old else { continue };
            let Some(after) = live(rows, old.number) else { continue };
            if old.recurring().is_some() && old.funder != after.funder {
                continue;
            }
            let taken = requests.iter().any(|request| {
                matches!(request, Request::TurnAcknowledged { task, accepted: Accepted::New, .. } if *task == old.number)
            });
            if taken {
                continue;
            }
            let read = match self.procedure {
                Some((task, step, read)) if task == old.number && after.attempt == step && old.attempt < step => read,
                Some(_) | None => None,
            };
            for word in &old.inbox {
                let held = word.kind == MessageKind::Words
                    && (matches!(old.executor(), Executor::Person(_))
                        || (matches!(old.requester, Party::Person(_))
                            && word.passed.is_some_and(|passed| passed.requester)));
                if !held && read.is_some_and(|fence| word.number <= fence) {
                    if after.inbox.iter().any(|new| new.number == word.number) {
                        return Err("procedure step kept its consumed inbox prefix");
                    }
                    continue;
                }
                let kept = after.inbox.iter().any(|new| {
                    new.number == word.number || (new.number > word.number && merged_hint(&word.kind, &new.kind))
                });
                if !kept {
                    return Err("committed message disappeared without a turn, procedure step or merge");
                }
            }
        }
        for request in requests {
            if let Request::Sent { task, word, .. } = request {
                let Some(row) = live(rows, *task) else { return Err("committed message lost its task") };
                let kept = row.inbox.iter().any(|after| {
                    (after.number == word.number
                        && after.from == word.from
                        && after.kind == word.kind
                        && after.words == word.words)
                        || (after.number > word.number && merged_hint(&word.kind, &after.kind))
                });
                if !kept || row.last_message < word.number {
                    return Err("accepted message missing from durable inbox");
                }
            }
        }
        for row in rows.values() {
            let Stored::Live(task) = row else { continue };
            if !valid_runtime(task) || !valid_positions(task, u32::MAX) {
                return Err("writer lifecycle observations or positions disagree");
            }
            if let Phase::Closing(closing) = &task.phase
                && closing.stage == jig_domain_tasks::Stage::Settled
            {
                return Err("writer kept a settled task live");
            }
            if let Some(proposal) = &task.proposal
                && let ProposalState::Pending { holder, .. } = proposal.state
            {
                let reachable = match holder {
                    ProposalHolder::Task(number) => live(rows, number).is_some_and(|holder| {
                        holder.project == task.project && !matches!(holder.executor(), Executor::Procedure { .. })
                    }),
                    ProposalHolder::Person(number) => number != 0,
                    ProposalHolder::Policy { project, .. } => project == task.project,
                };
                if !reachable {
                    return Err("proposal has no deciding holder");
                }
            }
            if let Escalation::Waiting { holder, .. } = task.escalation {
                let reachable = match holder {
                    EscalationHolder::Task(number) => live(rows, number).is_some_and(|holder| {
                        holder.project == task.project
                            && (!matches!(holder.executor(), Executor::Procedure { .. })
                                || matches!(task.executor(), Executor::Job { .. })
                                    && task.requester == jig_domain_tasks::Party::Task(holder.number))
                    }),
                    EscalationHolder::Person(number) => number != 0,
                    EscalationHolder::Role { project, role } => project == task.project && role != 0,
                };
                if !reachable {
                    return Err("escalation has no deciding holder");
                }
            }
        }
        Ok(())
    }

    fn newly_retired_pools(&self, rows: &BTreeMap<Key, Stored>, period: Funder) -> u64 {
        rows.values()
            .filter_map(|row| {
                let Stored::ClosedLedger(new) = row else { return None };
                if new.parent != Some(period) || !new.closed {
                    return None;
                }
                if self.before.contains_key(&Key::ClosedLedger(new.funder)) {
                    return None;
                }
                new.numbers.spent.checked_add(new.numbers.spent_below)
            })
            .sum()
    }

    fn newly_settled(&self, rows: &BTreeMap<Key, Stored>, funder: Funder) -> u64 {
        self.before
            .values()
            .filter_map(|row| {
                let Stored::Live(old) = row else { return None };
                if old.funder != funder {
                    return None;
                }
                let Some(Stored::Ended(ended)) = rows.get(&Key::Ended(old.number)) else { return None };
                ended.numbers.spent.checked_add(ended.numbers.spent_below)
            })
            .sum()
    }

    /// Accepted cumulative input supplied by the scripted parent, independently
    /// of production counters (domain/tasks/lifecycle.md).
    pub fn charged(&mut self, task: u64, cumulative: u64) {
        let old = live(&self.before, task).expect("priced input names a live allocation");
        self.charged = Some((task, cumulative.checked_sub(old.run_spent()).expect("admitted cumulative grows")));
    }

    /// Procedure input observed before its committed attempt and inbox changes.
    pub fn procedure(&mut self, task: u64, step: u64, read: Option<u64>) {
        self.procedure = Some((task, step, read));
    }

    fn delta(&self, task: u64) -> u64 {
        self.charged.filter(|(number, _)| *number == task).map_or(0, |(_, delta)| delta)
    }

    /// # Errors
    /// Rejects changed identities, missing postings, lost reservations or
    /// invented expense at the durable boundary (domain/tasks/README.md, 2).
    #[expect(clippy::too_many_lines, reason = "accounting referee checks all durable row forms")]
    pub fn committed(&mut self, rows: &BTreeMap<Key, Stored>, requests: &[Request]) -> Result<(), &'static str> {
        self.messages_and_holders(rows, requests)?;
        ended_party_indexes(rows, requests)?;
        for (key, old) in &self.before {
            if matches!(
                old,
                Stored::Ended(_)
                    | Stored::Activity(_)
                    | Stored::History(_)
                    | Stored::Hold(_)
                    | Stored::ClosedLedger(_)
                    | Stored::DecidedProposal(_)
            ) && rows.get(key) != Some(old)
            {
                return Err("immutable accounting row changed");
            }
            if let Stored::Ledger(ledger) = old
                && funding(rows, ledger.funder).is_none()
            {
                return Err("funding source vanished");
            }
        }
        for old in self.before.values() {
            let Stored::Live(old) = old else {
                continue;
            };
            let task = current(rows, old.number).ok_or("live allocation vanished")?;
            let recurring_reset = match old.funder {
                Funder::Period { project: before, period: old_period } => match task.funder {
                    Funder::Period { project: after, period: new_period } => {
                        old.recurring().is_some()
                            && before == after
                            && new_period > old_period
                            && old.numbers.budget == 0
                    }
                    Funder::Task(_) | Funder::Pool { .. } | Funder::Recurring { .. } => false,
                },
                Funder::Task(_) | Funder::Pool { .. } | Funder::Recurring { .. } => false,
            };
            let renewed = standing_reset(old, task, rows, self.delta(old.number)).is_some();
            let standing_delegate = match (old.funder, task.funder) {
                (Funder::Task(parent), Funder::Recurring { task: renewed, .. }) if parent == renewed => {
                    match (live(&self.before, parent), live(rows, parent)) {
                        (Some(before), Some(after)) => {
                            standing_reset(before, after, rows, self.delta(before.number)) == Some(task.funder)
                        }
                        _ => false,
                    }
                }
                _ => false,
            };
            let moved = self.moved(old, task) || self.refunded(old, task);
            if !moved
                && ((old.funder != task.funder && !recurring_reset && !renewed && !standing_delegate)
                    || old.numbers.budget != task.numbers.budget && !self.resized(old, task, rows))
            {
                return Err("allocation identity or promise changed");
            }
            let posted =
                self.newly_settled(rows, Funder::Task(old.number)) + self.moved_spend(rows, Funder::Task(old.number));
            if !renewed
                && !moved
                && (task.numbers.spent != old.numbers.spent + self.delta(old.number)
                    || task.numbers.spent_below != old.numbers.spent_below + posted)
            {
                return Err("task expense or descendant posting differs");
            }
            if task.attempt == old.attempt && task.run_spent() != old.run_spent() + self.delta(old.number) {
                return Err("cumulative attempt expense differs");
            }
        }
        for (key, row) in rows {
            match row {
                Stored::Live(task) => {
                    let reserved: u64 = rows
                        .values()
                        .filter_map(|row| match row {
                            Stored::Live(child) if child.funder == Funder::Task(task.number) => {
                                Some(child.numbers.budget)
                            }
                            Stored::Live(_)
                            | Stored::Writer(_)
                            | Stored::Result(_)
                            | Stored::EndedByParty(_)
                            | Stored::EndedByProject(_)
                            | Stored::EndedWorkByProject(_)
                            | Stored::EndedTrackedByProject(_)
                            | Stored::EndedDelegate(_)
                            | Stored::Delegate(_)
                            | Stored::Update(_)
                            | Stored::Pool(_)
                            | Stored::ClosedLedger(_)
                            | Stored::DecidedProposal(_)
                            | Stored::Ended(_)
                            | Stored::Summary(_)
                            | Stored::Retention(_)
                            | Stored::Work(_)
                            | Stored::LiveCold { .. }
                            | Stored::Stub(_)
                            | Stored::Ledger(_)
                            | Stored::Activity(_)
                            | Stored::Attempt(_)
                            | Stored::Hold(_)
                            | Stored::History(_)
                            | Stored::Timeline(_)
                            | Stored::PlacedHold(_)
                            | Stored::PersonProposal(_) => None,
                        })
                        .sum();
                    if reserved.checked_add(task.run_reserved()) != Some(task.numbers.reserved) {
                        return Err("task reservation differs from funding links");
                    }
                    if task
                        .numbers
                        .spent
                        .checked_add(task.numbers.spent_below)
                        .and_then(|spent| spent.checked_add(task.numbers.reserved))
                        .is_none_or(|used| used > task.numbers.budget)
                    {
                        return Err("recorded expense exceeds allotment");
                    }
                    if !self.before.contains_key(key)
                        && (task.numbers.spent != 0 || task.numbers.spent_below != 0 || task.run_spent() != 0)
                    {
                        return Err("new allocation carries invented expense");
                    }
                }
                Stored::Ledger(ledger) | Stored::ClosedLedger(ledger) => {
                    if ledger.closed != matches!(row, Stored::ClosedLedger(_))
                        || (rows.contains_key(&Key::Ledger(ledger.funder))
                            && rows.contains_key(&Key::ClosedLedger(ledger.funder)))
                    {
                        return Err("funding source is in the wrong history family");
                    }
                    let reserved: u64 = rows
                        .values()
                        .filter_map(|row| match row {
                            Stored::Live(task) if task.funder == ledger.funder => Some(task.numbers.budget),
                            Stored::Ledger(pool) if pool.parent == Some(ledger.funder) && !pool.closed => {
                                Some(pool.numbers.budget)
                            }
                            Stored::Live(_)
                            | Stored::Writer(_)
                            | Stored::Result(_)
                            | Stored::EndedByParty(_)
                            | Stored::EndedByProject(_)
                            | Stored::EndedWorkByProject(_)
                            | Stored::EndedTrackedByProject(_)
                            | Stored::EndedDelegate(_)
                            | Stored::Delegate(_)
                            | Stored::Update(_)
                            | Stored::Pool(_)
                            | Stored::ClosedLedger(_)
                            | Stored::DecidedProposal(_)
                            | Stored::Ended(_)
                            | Stored::Summary(_)
                            | Stored::Retention(_)
                            | Stored::Work(_)
                            | Stored::LiveCold { .. }
                            | Stored::Stub(_)
                            | Stored::Ledger(_)
                            | Stored::Activity(_)
                            | Stored::Attempt(_)
                            | Stored::Hold(_)
                            | Stored::History(_)
                            | Stored::Timeline(_)
                            | Stored::PlacedHold(_)
                            | Stored::PersonProposal(_) => None,
                        })
                        .sum();
                    let posted = self.newly_settled(rows, ledger.funder) + self.moved_spend(rows, ledger.funder);
                    let before_posted = match funding(&self.before, ledger.funder) {
                        Some(old) => old.numbers.spent_below,
                        _ => 0,
                    };
                    let retired = self.newly_retired_pools(rows, ledger.funder);
                    let transferred = match ledger.funder {
                        Funder::Recurring { task, .. } if funding(&self.before, ledger.funder).is_none() => {
                            match (live(&self.before, task), live(rows, task)) {
                                (Some(before), Some(after))
                                    if standing_reset(before, after, rows, self.delta(before.number))
                                        == Some(ledger.funder) =>
                                {
                                    before.numbers.spent + before.numbers.spent_below + self.delta(before.number)
                                }
                                _ => 0,
                            }
                        }
                        Funder::Task(_) | Funder::Pool { .. } | Funder::Period { .. } | Funder::Recurring { .. } => 0,
                    };
                    if ledger.numbers.reserved != reserved
                        || ledger.numbers.spent != 0
                        || ledger.numbers.spent_below != before_posted + posted + retired + transferred
                    {
                        return Err("external reservation or settlement posting differs");
                    }
                    if let Some(old) = funding(&self.before, ledger.funder)
                        && (ledger.funder != old.funder
                            || ledger.parent != old.parent
                            || {
                                let carved: u64 = match ledger.funder {
                                    Funder::Pool { .. } => self
                                        .before
                                        .values()
                                        .filter_map(|row| {
                                            let Stored::Live(task) = row else { return None };
                                            if task.funder != ledger.funder {
                                                return None;
                                            }
                                            let after = live(rows, task.number)?;
                                            standing_reset(task, after, rows, self.delta(task.number))
                                                .map(|_| task.numbers.budget)
                                        })
                                        .sum(),
                                    Funder::Task(_) | Funder::Period { .. } | Funder::Recurring { .. } => 0,
                                };
                                old.numbers.budget.checked_sub(carved) != Some(ledger.numbers.budget)
                            }
                            || (old.closed && !ledger.closed)
                            || (ledger.closed && ledger.numbers.reserved != 0))
                    {
                        return Err("original source identity changed");
                    }
                }
                Stored::Ended(_)
                | Stored::Writer(_)
                | Stored::Result(_)
                | Stored::EndedByParty(_)
                | Stored::EndedByProject(_)
                | Stored::EndedWorkByProject(_)
                | Stored::EndedTrackedByProject(_)
                | Stored::EndedDelegate(_)
                | Stored::Delegate(_)
                | Stored::Update(_)
                | Stored::Pool(_)
                | Stored::DecidedProposal(_)
                | Stored::Summary(_)
                | Stored::Retention(_)
                | Stored::Work(_)
                | Stored::LiveCold { .. }
                | Stored::Stub(_)
                | Stored::Activity(_)
                | Stored::Attempt(_)
                | Stored::Hold(_)
                | Stored::History(_)
                | Stored::Timeline(_)
                | Stored::PlacedHold(_)
                | Stored::PersonProposal(_) => {}
            }
        }
        self.amendments.clear();
        self.before = rows.clone();
        self.moves.clear();
        self.charged = None;
        self.procedure = None;
        Ok(())
    }

    pub fn reset(&mut self, rows: &BTreeMap<Key, Stored>) {
        self.before = rows.clone();
        self.charged = None;
        self.procedure = None;
    }
}

fn ended_party_indexes(rows: &BTreeMap<Key, Stored>, requests: &[Request]) -> Result<(), &'static str> {
    for request in requests {
        let Request::Save { record: Stored::Ended(task) } = request else { continue };
        let ended_at = task.ended_at.ok_or("ending has no time")?;
        let work = jig_domain_tasks::EndedWorkByProject { project: task.project, ended_at, task: task.number };
        let expected = Stored::EndedWorkByProject(work);
        let stored = rows.get(&work.key());
        let emitted = requests.iter().any(|request| matches!(request, Request::Save { record } if record == &expected));
        if task.work == task.number {
            if stored != Some(&expected) || !emitted {
                return Err("ended work root missing its project index row in the ending decision");
            }
        } else if stored.is_some() || emitted {
            return Err("ended task indexed as work but is not its root");
        }
        let tracked = jig_domain_tasks::EndedTrackedByProject { project: task.project, ended_at, task: task.number };
        let expected = Stored::EndedTrackedByProject(tracked);
        let stored = rows.get(&tracked.key());
        let emitted = requests.iter().any(|request| matches!(request, Request::Save { record } if record == &expected));
        if task.tracked.is_some() {
            if stored != Some(&expected) || !emitted {
                return Err("ended tracked task missing its project index row in the ending decision");
            }
        } else if stored.is_some() || emitted {
            return Err("ended untracked task indexed as tracked");
        }
        if task.flags.listed {
            let row = jig_domain_tasks::EndedByProject {
                project: task.project,
                label: task.label,
                ended_at,
                task: task.number,
            };
            let expected = Stored::EndedByProject(row);
            if rows.get(&row.key()) != Some(&expected)
                || !requests.iter().any(|request| matches!(request, Request::Save { record } if record == &expected))
            {
                return Err("ended task missing its project index row");
            }
        }
        let jig_domain_tasks::Party::Person(party) = task.requester else { continue };
        let row = jig_domain_tasks::EndedByParty { party, label: task.label, ended_at, task: task.number };
        let expected = Stored::EndedByParty(row);
        if rows.get(&row.key()) != Some(&expected)
            || !requests.iter().any(|request| matches!(request, Request::Save { record } if record == &expected))
        {
            return Err("ended task missing its party index row");
        }
    }
    Ok(())
}

fn valid_runtime(task: &TaskRecord) -> bool {
    if task.run_since().is_some() && task.attempt == 0 {
        return false;
    }
    let notice_valid = match task.retry_notice() {
        Some(RetryNotice::Failed { count, allowance, reason, .. }) => {
            (task.attempt != 0 || reason.is_some()) && *count != 0 && *allowance != u32::MAX
        }
        Some(RetryNotice::Refused { count, .. }) => *count != 0,
        None => true,
    };
    if !notice_valid {
        return false;
    }
    match task.phase {
        Phase::Active(Active::Claimed { .. }) | Phase::Held { was: Was::Active(Active::Claimed { .. }), .. } => {
            task.run_since().is_none()
        }
        Phase::Active(Active::Running { .. }) | Phase::Held { was: Was::Active(Active::Running { .. }), .. } => {
            task.run_since().is_some()
        }
        Phase::Active(Active::BackingOff { .. }) | Phase::Held { was: Was::Active(Active::BackingOff { .. }), .. } => {
            match task.retry_notice() {
                Some(RetryNotice::Failed { class, count, allowance, .. }) => {
                    *count == task.tries().of(*class) && count <= allowance
                }
                Some(RetryNotice::Refused { count, .. }) => task.run().is_some_and(|run| *count == run.refusals),
                None => false,
            }
        }
        Phase::Waiting | Phase::Active(_) | Phase::Closing(_) | Phase::Held { .. } | Phase::Ended(_) => true,
    }
}

fn valid_positions(task: &TaskRecord, bound: u32) -> bool {
    let bound = skein_lib::length::usize_of(bound);
    if task.hold > task.milestone || task.question_lines.len() > bound || task.proposal_rows.len() > bound {
        return false;
    }
    for (index, line) in task.question_lines.iter().enumerate() {
        if line.message == 0 || line.message > task.last_message || line.line == 0 || line.line > task.activity {
            return false;
        }
        if let Some(answer) = line.answer
            && (answer.task == 0
                || answer.position == 0
                || (answer.task == task.number && (answer.position <= line.line || answer.position > task.activity)))
        {
            return false;
        }
        // Answered positions interleave in activity order.
        // Each group stays newest first, with no position or message repeated.
        for old in task.question_lines.iter().take(index) {
            if old.message == line.message
                || old.line == line.line
                || (old.answer.is_some() == line.answer.is_some() && old.line < line.line)
            {
                return false;
            }
        }
    }
    let mut previous = u64::MAX;
    for (index, row) in task.proposal_rows.iter().enumerate() {
        if row.proposal == 0
            || row.revision == 0
            || row.revision > task.revision
            || (index != 0 && row.revision >= previous)
        {
            return false;
        }
        for old in task.proposal_rows.iter().take(index) {
            if old.proposal == row.proposal {
                return false;
            }
        }
        previous = row.revision;
    }
    true
}
