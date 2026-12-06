//! A task's current proposal and escalation assignments (jig/docs/design/domain/tasks/proposals.md, 7).
use crate::connector_holdings::DeferSubject;
use crate::deferrals::{self, UntilBound, UntilCheck};
use crate::domain::{record, task_mut};
use crate::questions::holdings::{met_cause, pace};
use crate::{
    Deferral, Domain, Escalation, EscalationHolder, Heard, HoldingAdmission, HoldingEntryKind, HoldingState, Limits,
    MessageKind, NumberedEntry, Party, Problem, ProposalHolder, ProposalState, Request, TaskRecord, Word,
};
use alloc::boxed::Box;
use skein_lib::{Decimal, Env, List, Queue, Wall, bytes::concat};

/// The current virtual decision entry. At a new task the assignment starts afresh.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum DecisionRef {
    Proposal { proposer: u64, proposal: u64 },
    Escalation { task: u64, entry: u64 },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Wait {
    pub(crate) decision: DecisionRef,
    holder: u64,
    since: Wall,
}

impl Wait {
    fn proposal(row: &TaskRecord) -> Option<Self> {
        let proposal = row.proposal.as_ref()?;
        if let ProposalState::Pending { holder: ProposalHolder::Task(holder), since, .. } = proposal.state {
            Some(Self {
                decision: DecisionRef::Proposal { proposer: row.number, proposal: proposal.number },
                holder,
                since,
            })
        } else {
            None
        }
    }

    fn escalation(row: &TaskRecord) -> Option<Self> {
        if let Escalation::Waiting { holder: EscalationHolder::Task(holder), since, entry, .. } = row.escalation {
            Some(Self { decision: DecisionRef::Escalation { task: row.number, entry }, holder, since })
        } else {
            None
        }
    }

    pub(crate) fn bound(self, limits: &Limits) -> Wall {
        let stall = match self.decision {
            DecisionRef::Proposal { .. } => limits.proposal_stall,
            DecisionRef::Escalation { .. } => limits.escalation_stall,
        };
        Wall::from_nanos(self.since.as_nanos().saturating_add(stall.as_nanos()))
    }

    pub(crate) fn state(self, domain: &Domain) -> Option<&HoldingState> {
        self.decision.slot(record(domain, self.decision.owner())?)?.as_deref()
    }

    fn state_mut(self, domain: &mut Domain) -> &mut HoldingState {
        let slot = self.decision.slot_mut(domain);
        if slot.is_none() {
            *slot = Some(Box::new(HoldingState::EMPTY));
        }
        slot.as_deref_mut().expect("decision holding allocated")
    }

    fn word(self, domain: &Domain) -> Word {
        let row = record(domain, self.decision.owner()).expect("waiting decision owner live");
        match self.decision {
            DecisionRef::Proposal { .. } => {
                crate::proposals::word(row.proposal.as_deref().expect("waiting proposal kept"), self.since)
            }
            DecisionRef::Escalation { entry, .. } => {
                crate::escalation::word(domain, row, row.escalation.revision(), entry, self.since)
            }
        }
    }

    fn pass(self, domain: &Domain) -> Request {
        match self.decision {
            DecisionRef::Proposal { proposer, proposal } => {
                Request::ProposalStalled { proposer, proposal, holder: ProposalHolder::Task(self.holder) }
            }
            DecisionRef::Escalation { task, .. } => Request::EscalationStalled {
                task,
                revision: record(domain, task).expect("waiting escalation live").escalation.revision(),
                holder: EscalationHolder::Task(self.holder),
            },
        }
    }
}

impl DecisionRef {
    fn owner(self) -> u64 {
        match self {
            Self::Proposal { proposer, .. } => proposer,
            Self::Escalation { task, .. } => task,
        }
    }

    fn offer(self) -> u64 {
        match self {
            Self::Proposal { proposal, .. } => proposal,
            Self::Escalation { entry, .. } => entry,
        }
    }

    fn subject(self) -> Box<[u8]> {
        match self {
            Self::Proposal { proposer, proposal } => concat(&[
                b"proposal ",
                Decimal::of(proposal).as_bytes(),
                b" of task ",
                Decimal::of(proposer).as_bytes(),
            ]),
            Self::Escalation { task, .. } => concat(&[b"escalation of task ", Decimal::of(task).as_bytes()]),
        }
    }

    fn wait(self, domain: &Domain, holder: u64) -> Option<Wait> {
        let row = record(domain, self.owner())?;
        let wait = match self {
            Self::Proposal { .. } => Wait::proposal(row),
            Self::Escalation { .. } => Wait::escalation(row),
        }?;
        if wait.holder == holder && wait.decision == self { Some(wait) } else { None }
    }

    fn slot(self, row: &TaskRecord) -> Option<&Option<Box<HoldingState>>> {
        match self {
            Self::Proposal { .. } => {
                if let ProposalState::Pending { holding, .. } = &row.proposal.as_ref()?.state {
                    Some(holding)
                } else {
                    None
                }
            }
            Self::Escalation { .. } => {
                if let Escalation::Waiting { holding, .. } = &row.escalation {
                    Some(holding)
                } else {
                    None
                }
            }
        }
    }

    fn slot_mut(self, domain: &mut Domain) -> &mut Option<Box<HoldingState>> {
        let row = &mut task_mut(domain, self.owner()).expect("waiting decision owner live").record;
        match self {
            Self::Proposal { .. } => {
                if let ProposalState::Pending { holding, .. } =
                    &mut row.proposal.as_mut().expect("waiting proposal kept").state
                {
                    holding
                } else {
                    unreachable!("waiting proposal pending")
                }
            }
            Self::Escalation { .. } => {
                if let Escalation::Waiting { holding, .. } = &mut row.escalation {
                    holding
                } else {
                    unreachable!("escalation still waiting")
                }
            }
        }
    }

    /// Bounds use the decision's existing pass-up route.
    #[must_use]
    pub fn stall(self, domain: &Domain, limits: &Limits, holder: u64, at: Wall) -> Option<Request> {
        let wait = self.wait(domain, holder)?;
        if at >= wait.bound(limits) { Some(wait.pass(domain)) } else { None }
    }
}

fn first(holder: u64) -> (u64, DecisionRef) {
    (holder, DecisionRef::Proposal { proposer: 0, proposal: 0 })
}
fn last(holder: u64) -> (u64, DecisionRef) {
    (holder, DecisionRef::Escalation { task: u64::MAX, entry: u64::MAX })
}

pub(crate) fn holds(domain: &Domain, holder: u64) -> bool {
    domain.decision_holders.range(first(holder)..=last(holder)).next().is_some()
}

pub(crate) fn for_holder(domain: &Domain, holder: u64) -> List<Wait> {
    let mut waits = List::uncapped();
    for (&(_, decision), ()) in domain.decision_holders.range(first(holder)..=last(holder)) {
        if let Some(wait) = decision.wait(domain, holder) {
            waits.push(wait).expect("two decisions per live source");
        }
    }
    waits
}

pub(crate) fn active_escalation(domain: &Domain, holder: u64) -> bool {
    let first = (holder, DecisionRef::Escalation { task: 0, entry: 0 });
    for (&(_, decision), ()) in domain.decision_holders.range(first..=last(holder)) {
        if let Some(wait) = decision.wait(domain, holder)
            && !deferred(wait.state(domain))
        {
            return true;
        }
    }
    false
}

fn deferred(state: Option<&HoldingState>) -> bool {
    if let Some(state) = state
        && let Some(deferral) = &state.deferral
    {
        return deferral.met.is_none();
    }
    false
}

fn heard(state: Option<&HoldingState>) -> bool {
    if let Some(state) = state { state.heard.is_some() } else { false }
}

pub(crate) fn has_entry(domain: &Domain, holder: u64, number: u64) -> bool {
    for &wait in &for_holder(domain, holder) {
        if wait.decision.offer() == number {
            return true;
        }
        if let Some(state) = wait.state(domain) {
            if state.reminder == Some(number) {
                return true;
            }
            if let Some(deferral) = &state.deferral
                && deferral.met == Some(number)
            {
                return true;
            }
        }
    }
    false
}

pub(crate) fn project(domain: &Domain, holder: u64, unheard_only: bool) -> Box<[Word]> {
    let mut words = List::uncapped();
    for &wait in &for_holder(domain, holder) {
        let state = wait.state(domain);
        if !deferred(state) && (!unheard_only || !heard(state)) {
            words.push(wait.word(domain)).expect("one offer per decision");
        }
        if let Some(state) = state {
            if let Some(number) = state.reminder {
                words
                    .push(entry_word(wait.decision, state, number, HoldingEntryKind::Reminder))
                    .expect("one reminder per decision");
            }
            if let Some(deferral) = &state.deferral
                && let Some(number) = deferral.met
            {
                words
                    .push(entry_word(wait.decision, state, number, HoldingEntryKind::Met))
                    .expect("one met entry per decision");
            }
        }
    }
    words.into_boxed()
}

pub(crate) fn resolve(domain: &Domain, holder: u64, subject: &[u8]) -> Option<DecisionRef> {
    for &wait in &for_holder(domain, holder) {
        if &*wait.decision.subject() == subject {
            return Some(wait.decision);
        }
    }
    None
}

pub(crate) fn defer(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: DecisionRef,
    act: &DeferSubject,
    admission: HoldingAdmission,
) -> Result<(), Box<Problem>> {
    let missing = crate::DeferralRefusal::HoldingNotHeld;
    let Some(row) = record(domain, act.task) else { return Err(deferrals::refusal(act.task, missing)) };
    let Some(wait) = decision.wait(domain, act.task) else { return Err(deferrals::refusal(act.task, missing)) };
    if !domain.ready() || !crate::moving::mutable(&row.phase) {
        return Err(deferrals::refusal(act.task, missing));
    }
    if !deferrals::valid_words(&act.words) {
        return Err(deferrals::refusal(act.task, crate::DeferralRefusal::Words));
    }
    let old = condition(wait.state(domain));
    let new = deferrals::check_until(
        domain,
        &env.limits,
        row,
        UntilCheck {
            until: act.until,
            at: env.wall,
            bound: Some(UntilBound::Stall { at: wait.bound(&env.limits) }),
            subscription: admission.subscription,
            reads_project: admission.reads_project,
            replacing: old,
        },
    )?;
    // The dependency walk reaches only questions, never back to this decision.
    let condition = deferrals::replace_condition(domain, env, act.task, old, new);
    let state = wait.state_mut(domain);
    state.reminder = None;
    state.deferral = Some(Deferral {
        until: act.until,
        words: act.words.clone(),
        since: env.wall,
        attempt: act.attempt,
        condition,
        met: None,
    });
    changed(domain, wait);
    crate::wake::schedule(domain, env, act.task);
    Ok(())
}

fn condition(state: Option<&HoldingState>) -> Option<u64> {
    state?.deferral.as_ref()?.condition
}

fn changed(domain: &mut Domain, wait: Wait) {
    crate::questions::changed(domain, wait.decision.owner());
    pace::changed(domain, wait.holder);
}

/// Only an offer of the current assignment can count, even if a settled entry is still fenceable.
pub(crate) fn take(domain: &mut Domain, holder: u64, read: u64, offered: Option<&[u64]>, attempt: u64, wall: Wall) {
    for &wait in &for_holder(domain, holder) {
        let refused = record(domain, holder).expect("fence holder live").refused();
        let state = wait.state(domain);
        let hearing = !heard(state)
            && (offered.is_some() || !deferred(state))
            && crate::inbox::fence_takes(wait.decision.offer(), read, offered, refused);
        let mut reminder = false;
        let mut met = false;
        if let Some(state) = state {
            if let Some(number) = state.reminder {
                reminder = crate::inbox::fence_takes(number, read, offered, refused);
            }
            if let Some(deferral) = &state.deferral
                && let Some(number) = deferral.met
            {
                met = crate::inbox::fence_takes(number, read, offered, refused);
            }
        }
        if !(hearing || reminder || met) {
            continue;
        }
        let state = wait.state_mut(domain);
        if hearing {
            state.heard = Some(Heard { attempt: u32::try_from(attempt).unwrap_or(0), at: wall });
        }
        if reminder {
            state.reminder = None;
            state.reminded = true;
        }
        if met {
            state.deferral = None;
        }
        state.mark = Some(wall);
        changed(domain, wait);
    }
}

pub(crate) fn numbered(domain: &mut Domain, env: &Env<Limits>, holder: u64, numbered: &NumberedEntry) -> Option<Word> {
    let crate::HoldingRef::Decision { decision } = numbered.entry.holding else { return None };
    let wait = decision.wait(domain, holder)?;
    if env.wall >= wait.bound(&env.limits) {
        return None;
    }
    wait.state(domain)?;
    let state = wait.state_mut(domain);
    let condition = match numbered.entry.kind {
        HoldingEntryKind::Reminder if pace::owed(state) => {
            state.reminder = Some(numbered.number);
            None
        }
        HoldingEntryKind::Met => {
            let deferral = state.deferral.as_mut()?;
            if deferral.met.is_some() {
                return None;
            }
            deferral.met = Some(numbered.number);
            deferral.condition.take()
        }
        HoldingEntryKind::Offer | HoldingEntryKind::Reminder => return None,
    };
    let word = entry_word(decision, state, numbered.number, numbered.entry.kind);
    if let Some(condition) = condition {
        deferrals::disarm(domain, &env.limits, holder, condition);
    }
    changed(domain, wait);
    Some(word)
}

fn entry_word(decision: DecisionRef, state: &HoldingState, number: u64, kind: HoldingEntryKind) -> Word {
    let subject = decision.subject();
    let (kind, words, at) = match kind {
        HoldingEntryKind::Offer => unreachable!("a decision keeps its original offer"),
        HoldingEntryKind::Reminder => (
            MessageKind::HoldingReminder,
            concat(&[b"You heard ", &subject, b" and left it: decide it, or defer it naming what you wait for."]),
            Wall::EPOCH,
        ),
        HoldingEntryKind::Met => {
            let deferral = state.deferral.as_ref().expect("met entry keeps its deferral");
            (
                MessageKind::HoldingMet,
                concat(&[
                    b"Your deferral of ",
                    &subject,
                    b" is met: ",
                    &met_cause(deferral.until),
                    b". You deferred it because ",
                    &deferral.words,
                    b". Decide it, or defer it again.",
                ]),
                deferral.since,
            )
        }
    };
    Word {
        forced: false,
        number,
        from: Party::Task(decision.owner()),
        kind,
        words,
        at,
        hits: 1,
        eligible: true,
        each: false,
        passed: None,
    }
}

pub(crate) fn lose(domain: &mut Domain, env: &Env<Limits>, wait: Wait) {
    let state = wait.state_mut(domain);
    let deferral = state.deferral.take().expect("lost condition still matches");
    if state.heard.is_none() {
        state.heard = Some(Heard { attempt: deferral.attempt, at: deferral.since });
    }
    state.mark = Some(env.wall);
    if let Some(condition) = deferral.condition {
        deferrals::disarm(domain, &env.limits, wait.holder, condition);
    }
    changed(domain, wait);
}

fn index(domain: &mut Domain, wait: Wait) {
    let old = domain.decision_holders.insert((wait.holder, wait.decision), ()).expect("one edge per waiting decision");
    assert!(old.is_none(), "decision indexed once");
}

fn unindex(domain: &mut Domain, env: &Env<Limits>, wait: Wait, condition: Option<u64>) {
    let removed = domain.decision_holders.remove(&(wait.holder, wait.decision));
    assert!(removed.is_some(), "published decision was indexed");
    if let Some(condition) = condition {
        deferrals::disarm(domain, &env.limits, wait.holder, condition);
    }
    pace::changed(domain, wait.holder);
    if let DecisionRef::Escalation { .. } = wait.decision
        && record(domain, wait.holder).is_some()
    {
        crate::wake::schedule(domain, env, wait.holder);
    }
}

/// Entries leave with their assignment; the until condition lives at the holder.
pub(crate) fn published(domain: &mut Domain, env: &Env<Limits>, owner: u64) {
    let task = task_mut(domain, owner).expect("published decision owner live");
    let [proposal, escalation] = [Wait::proposal(&task.record), Wait::escalation(&task.record)];
    let [old_proposal, old_escalation] = match task.published.as_deref() {
        Some(old) => [leaving(Wait::proposal(old), old), leaving(Wait::escalation(old), old)],
        None => [None, None],
    };
    for (before, after) in [(old_proposal, proposal), (old_escalation, escalation)] {
        if let Some((wait, condition)) = before
            && Some(wait) != after
        {
            unindex(domain, env, wait, condition);
        }
        if let Some(wait) = after
            && !domain.decision_holders.contains_key(&(wait.holder, wait.decision))
        {
            index(domain, wait);
        }
    }
}

fn leaving(wait: Option<Wait>, row: &TaskRecord) -> Option<(Wait, Option<u64>)> {
    let wait = wait?;
    Some((wait, condition(wait.decision.slot(row)?.as_deref())))
}

pub(crate) fn owner_ended(domain: &mut Domain, env: &Env<Limits>, row: &TaskRecord) {
    for departure in [leaving(Wait::proposal(row), row), leaving(Wait::escalation(row), row)] {
        let Some((wait, subscription)) = departure else { continue };
        unindex(domain, env, wait, subscription);
    }
}

pub(crate) fn holder_ended(domain: &mut Domain, env: &Env<Limits>, holder: u64) {
    for &wait in &for_holder(domain, holder) {
        if let Some(kept) = wait.decision.slot_mut(domain).take() {
            if let Some(subscription) = condition(Some(&kept)) {
                deferrals::disarm(domain, &env.limits, holder, subscription);
            }
            changed(domain, wait);
        }
    }
}

pub(crate) fn unavailable(domain: &Domain, holder: u64, out: &mut Queue<Request>) {
    for &wait in &for_holder(domain, holder) {
        out.push(wait.pass(domain));
    }
}

pub(crate) fn restore_owner(domain: &mut Domain, owner: u64) {
    let row = record(domain, owner).expect("restored decision owner live");
    for wait in [Wait::proposal(row), Wait::escalation(row)] {
        let Some(wait) = wait else { continue };
        index(domain, wait);
    }
}

pub(crate) fn restored(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    let mut holders = List::uncapped();
    let mut previous = None;
    for (&(holder, _), ()) in &domain.decision_holders {
        if previous != Some(holder) {
            holders.push(holder).expect("bounded restored decision holders");
            previous = Some(holder);
        }
    }
    for &holder in &holders {
        if record(domain, holder).is_none() {
            unavailable(domain, holder, out);
            continue;
        }
        pace::changed(domain, holder);
        for word in project(domain, holder, true) {
            crate::wake::after_message(domain, env, holder, None, word, out);
        }
    }
}
