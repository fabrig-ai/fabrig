//! Named calls retained by live runs (`jig/docs/design/domain/engine/vocabulary.md`, section 1 and `jig/docs/design/domain/engine/executors.md`).
use crate::{
    CallKey, CallPart, CallRecord, CallReplay, Core, CoreKey, Counters, Family, Key, Limits, Output, PartKey,
    PartRecord, Settled, SettledCall, Write, engine::Request, fresh, start,
};
use alloc::boxed::Box;
use core::ops::Bound::{Excluded, Unbounded};
use jig_domain_link::KeptPart;
use skein_lib::{List, Map, Queue, Set, length::len_u64};

/// The route that continues a pending named call (`jig/docs/design/domain/engine/executors-tools.md`, 1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum CallHolder {
    Routed,
    Application,
    DelegateInput,
    DecidedProposal(u64),
}

/// Named call places, answers and parts retained between turns (`jig/docs/design/domain/engine/state.md`, 2).
#[derive(Hash, Debug)]
pub struct Calls {
    pending: Map<CallKey, CallHolder>,
    /// Durable named-call decisions. Connector payloads are kept by their owner.
    call_parts: Map<CallKey, CallPart>,
    kept_parts: Map<PartKey, PartRecord>,
    /// Settled host answers and opaque delivery evidence under the same retained names.
    call_settled: Map<CallKey, SettledCall>,
}

impl Calls {
    pub(crate) fn new(records: u32) -> Self {
        Self {
            pending: Map::with_capacity(records),
            call_parts: Map::with_capacity(records),
            kept_parts: Map::with_capacity(records),
            call_settled: Map::with_capacity(records),
        }
    }

    pub(crate) fn owner(&self, key: CallKey) -> Option<CallHolder> {
        self.pending.get(&key).copied()
    }

    /// The first pending key, or the next one strictly after `after`.
    pub(crate) fn pending_after(&self, after: Option<CallKey>) -> Option<CallKey> {
        let (&key, _) = match after {
            None => self.pending.first(),
            Some(key) => self.pending.range((Excluded(key), Unbounded)).next(),
        }?;
        Some(key)
    }

    pub(crate) fn pending_empty(&self) -> bool {
        self.pending.is_empty()
    }

    /// The retained decision for this call, without its settled host answer.
    #[must_use]
    pub fn decision(&self, key: CallKey) -> Option<&CallPart> {
        self.call_parts.get(&key)
    }

    /// Retained decisions in call-key order, for the worlds' inspection adapter.
    #[must_use]
    pub const fn decisions(&self) -> &Map<CallKey, CallPart> {
        &self.call_parts
    }

    pub(crate) fn replace_decision(&mut self, key: CallKey, part: CallPart) {
        let Some(retained) = self.call_parts.get_mut(&key) else {
            unreachable!("settled effect call {key:?} still holds its retained place")
        };
        *retained = part;
    }

    pub(crate) fn settled(&self, key: CallKey) -> Option<&SettledCall> {
        self.call_settled.get(&key)
    }

    /// Install the settled answer of a restored named call.
    pub(crate) fn restore_settled(&mut self, key: CallKey, call: SettledCall) {
        assert!(self.call_settled.insert(key, call).is_ok(), "restored settled names share the call bound");
    }

    /// Seed a settled answer in a fixture that cannot give it through an engine port.
    #[doc(hidden)]
    pub fn seed_settled(&mut self, key: CallKey, call: SettledCall) {
        self.restore_settled(key, call);
    }

    pub(crate) const fn parts(&self) -> &Map<PartKey, PartRecord> {
        &self.kept_parts
    }

    pub(crate) fn has_part(&self, key: PartKey) -> bool {
        self.kept_parts.contains_key(&key)
    }

    pub(crate) fn parts_full(&self) -> bool {
        self.kept_parts.len() >= self.kept_parts.capacity()
    }

    pub(crate) fn last_kept_part(&self, task: u64, attempt: u64, mut last: u32) -> u32 {
        for (key, _) in &self.kept_parts {
            if key.task == task && key.attempt == attempt {
                last = last.max(key.number);
            }
        }
        last
    }

    pub(crate) fn count_kept_bytes(&self, mut bytes: u64) -> u64 {
        for (_, part) in &self.kept_parts {
            bytes = bytes.checked_add(len_u64(part.body.len())).expect("retained part bytes fit u64");
        }
        bytes
    }

    #[cfg(test)]
    pub(crate) fn pending_count(&self) -> u32 {
        self.pending.len()
    }

    #[cfg(test)]
    pub(crate) fn decision_count(&self) -> u32 {
        self.call_parts.len()
    }

    #[cfg(test)]
    pub(crate) fn raise_part_room_for_test(&mut self, room: u32) {
        self.kept_parts.raise(room);
    }

    /// Seed a retained decision in a fixture that cannot give it through an engine port.
    #[doc(hidden)]
    pub fn seed_decision(&mut self, key: CallKey, part: CallPart) {
        assert!(self.call_parts.insert(key, part).is_ok(), "fixture call fits its room");
    }

    #[cfg(test)]
    pub(crate) fn reset_decisions_for_test(&mut self, room: u32) {
        self.call_parts = Map::with_capacity(room);
    }

    /// A decided effect must settle before its task resumes.
    pub(crate) fn unsettled_effect(&self, task: u64) -> bool {
        for (key, part) in &self.call_parts {
            if key.task != task {
                continue;
            }
            match part {
                CallPart::Effect { outcome, .. } => match outcome {
                    None
                    | Some(
                        crate::effects::connector::OutboxOutcome::Uncertain
                        | crate::effects::connector::OutboxOutcome::Held { .. },
                    ) => return true,
                    Some(
                        crate::effects::connector::OutboxOutcome::Made
                        | crate::effects::connector::OutboxOutcome::Failed
                        | crate::effects::connector::OutboxOutcome::Withdrawn
                        | crate::effects::connector::OutboxOutcome::NotMade,
                    ) => {}
                },
                CallPart::Connector { .. }
                | CallPart::EffectRefused(_)
                | CallPart::EffectDenied { .. }
                | CallPart::ToolDenied { .. }
                | CallPart::EscalationDecided { .. }
                | CallPart::EscalationRefused(_)
                | CallPart::Proposed { .. }
                | CallPart::ProposalDecided { .. }
                | CallPart::ProposalRefused(_)
                | CallPart::SettingsRefused(_)
                | CallPart::HoldOwner { .. }
                | CallPart::Controlled
                | CallPart::ControlRefused(_)
                | CallPart::ControlDenied { .. }
                | CallPart::Sent { .. }
                | CallPart::Introduced
                | CallPart::MessageRefused(_)
                | CallPart::Carded { .. }
                | CallPart::CardRefused { .. }
                | CallPart::Subscribed { .. }
                | CallPart::Unsubscribed
                | CallPart::SubscriptionRefused(_)
                | CallPart::Delegated(_)
                | CallPart::DelegationDenied { .. }
                | CallPart::DelegationRefused(_)
                | CallPart::NoteWritten { .. }
                | CallPart::NoteRecalled { .. }
                | CallPart::NoteRefused(_)
                | CallPart::NoteDeleted { .. }
                | CallPart::WordsRecorded { .. }
                | CallPart::Revised { .. }
                | CallPart::Moved { .. }
                | CallPart::Again { .. }
                | CallPart::PassedUp { .. }
                | CallPart::Unavailable => {}
            }
        }
        false
    }

    /// Whether a named call holds a pending place.
    #[must_use]
    pub(crate) fn call_pending(&self, key: CallKey) -> bool {
        self.pending.contains_key(&key)
    }

    /// Whether a named call can proceed or replay its retained answer.
    /// Pending calls wait; new calls share the configured record bound with
    /// each other alone, never with kept parts (domain/engine/executors-transcripts.md, 1).
    #[must_use]
    fn call_room(&self, key: CallKey) -> bool {
        !self.pending.contains_key(&key) && (self.call_parts.contains_key(&key) || self.call_places_available())
    }

    fn new_call_room(&self, key: CallKey) -> bool {
        !self.pending.contains_key(&key) && !self.call_parts.contains_key(&key) && self.call_places_available()
    }

    fn call_places_available(&self) -> bool {
        match self.pending.len().checked_add(self.call_parts.len()) {
            Some(held) => held < self.call_parts.capacity(),
            None => false,
        }
    }

    /// Admit a new name, never a replay or a replacement.
    #[must_use]
    pub(crate) fn reserve_call(&mut self, key: CallKey, owner: CallHolder) -> bool {
        if !self.new_call_room(key) {
            return false;
        }
        self.record_pending_call(key, owner);
        true
    }

    fn record_pending_call(&mut self, key: CallKey, owner: CallHolder) {
        assert!(self.new_call_room(key), "named call {key:?} must be new with room to go pending");
        let prior = self.pending.insert(key, owner);
        assert!(prior == Ok(None), "named call {key:?} takes its pending place once");
    }

    /// Continue the same place, without readmitting the name (executors-tools.md, 1).
    pub(crate) fn handoff_call(&mut self, key: CallKey, from: CallHolder, to: CallHolder) {
        let Some(owner) = self.pending.get_mut(&key) else {
            unreachable!("named call {key:?} holds a pending place for handoff from {from:?}")
        };
        assert!(*owner == from, "named call {key:?} handoff belongs to {from:?}, not {owner:?}");
        *owner = to;
    }

    pub(crate) fn release_pending_call(&mut self, key: CallKey) {
        assert!(!self.call_parts.contains_key(&key), "named call {key:?} gives back a pending, not a retained, place");
        let pending = self.pending.remove(&key);
        assert!(pending.is_some(), "named call {key:?} gives back its pending place once");
    }

    fn retain_call(&mut self, key: CallKey, part: CallPart) {
        let prior = self.call_parts.insert(key, part);
        assert!(prior == Ok(None), "named call {key:?} takes its retained place once");
    }

    fn restoring_call_room(&self, key: CallKey) -> (u32, u32) {
        assert!(self.pending.is_empty(), "named call {key:?} loads before any runtime reservation");
        assert!(!self.call_parts.contains_key(&key), "duplicate call {:?}", Key::Core(CoreKey::Call(key)));
        (self.call_parts.len(), self.call_parts.capacity())
    }

    /// Forget named calls whose answer entered a committed later turn. The
    /// application erases these keys in the same decision and drops any
    /// connector-owned answer for them.
    fn calls_to_retire(&self, task: u64, attempt: u64, turn: u32, room: u32) -> Box<[CallKey]> {
        let mut retired = List::with_capacity(self.call_parts.len().min(room));
        for (&key, _) in &self.call_parts {
            if key.task == task && (key.attempt < attempt || (key.attempt == attempt && key.completion < turn)) {
                let added = retired.push(key);
                assert!(added.is_ok(), "retained call {key:?} fits the retirement list");
            }
        }
        retired.into_boxed()
    }

    fn retire_call(&mut self, key: CallKey) -> Option<u64> {
        assert!(!self.pending.contains_key(&key), "retired call {key:?} is retained, not pending");
        let Some(part) = self.call_parts.remove(&key) else {
            unreachable!("retired call {key:?} still holds its enumerated place")
        };
        self.call_settled.remove(&key);
        match part {
            CallPart::Effect { entry, .. } => Some(entry),
            CallPart::Connector { .. }
            | CallPart::EffectRefused(_)
            | CallPart::EffectDenied { .. }
            | CallPart::ToolDenied { .. }
            | CallPart::EscalationDecided { .. }
            | CallPart::EscalationRefused(_)
            | CallPart::Proposed { .. }
            | CallPart::ProposalDecided { .. }
            | CallPart::SettingsRefused(_)
            | CallPart::ProposalRefused(_)
            | CallPart::HoldOwner { .. }
            | CallPart::Controlled
            | CallPart::ControlRefused(_)
            | CallPart::ControlDenied { .. }
            | CallPart::Sent { .. }
            | CallPart::Introduced
            | CallPart::MessageRefused(_)
            | CallPart::Carded { .. }
            | CallPart::CardRefused { .. }
            | CallPart::Subscribed { .. }
            | CallPart::Unsubscribed
            | CallPart::SubscriptionRefused(_)
            | CallPart::Delegated(_)
            | CallPart::DelegationDenied { .. }
            | CallPart::DelegationRefused(_)
            | CallPart::WordsRecorded { .. }
            | CallPart::NoteWritten { .. }
            | CallPart::NoteDeleted { .. }
            | CallPart::NoteRecalled { .. }
            | CallPart::NoteRefused(_)
            | CallPart::Revised { .. }
            | CallPart::Moved { .. }
            | CallPart::Again { .. }
            | CallPart::PassedUp { .. }
            | CallPart::Unavailable => None,
        }
    }

    pub(crate) fn insert_part(&mut self, record: PartRecord) {
        let key = record.key;
        let inserted = self.kept_parts.insert(key, record);
        assert!(inserted == Ok(None), "kept part {key:?} takes a vacant place in the admitted part room");
    }

    pub(crate) fn retire_parts(&mut self, task: u64, through: Option<(u64, u32)>, out: &mut Queue<Output>) {
        let mut retired = List::with_capacity(self.kept_parts.len());
        for (&key, part) in &self.kept_parts {
            let moot = match through {
                Some((attempt, turn)) => key.attempt < attempt || (key.attempt == attempt && part.turn <= turn),
                None => true,
            };
            if key.task == task && moot {
                let found = retired.push(key);
                assert!(found.is_ok(), "enumerated kept part {key:?} fits the retirement list");
            }
        }
        for key in retired.into_boxed() {
            let removed = self.kept_parts.remove(&key).is_some();
            assert!(removed, "enumerated kept part {key:?} still holds its place at retirement");
            out.push(Output::Port(Request::Write(Write::Erase(Key::Core(CoreKey::Part(key))))));
        }
    }

    /// Main's parts first, then whole sub-agent calls in call order while they fit.
    pub(crate) fn resumed_parts(
        &self,
        task: u64,
        attempt: u64,
        window_bytes: u64,
        resume_bytes: u32,
    ) -> Box<[KeptPart]> {
        let mut out = List::with_capacity(self.kept_parts.len());
        let Some(mut room) = u64::from(resume_bytes).checked_sub(window_bytes) else {
            return out.into_boxed();
        };
        let mut main = 0_u64;
        let mut calls = Map::<(u64, u32), u64>::with_capacity(self.kept_parts.len());
        for (key, part) in &self.kept_parts {
            if key.task != task || key.attempt >= attempt {
                continue;
            }
            let size = len_u64(part.body.len());
            if part.thread == 0 {
                main = main.checked_add(size).expect("retained main bytes fit u64");
            } else {
                let group = (key.attempt, part.call);
                let bytes = calls.get(&group).copied().unwrap_or(0).checked_add(size).expect("call bytes fit u64");
                calls.insert(group, bytes).expect("one group per retained part");
            }
        }
        if main > room {
            return out.into_boxed();
        }
        room = room.checked_sub(main).expect("main fits");
        let mut selected = Set::with_capacity(calls.len());
        for (group, size) in &calls {
            if *size > room {
                break;
            }
            room = room.checked_sub(*size).expect("whole call fits");
            selected.insert(*group).expect("one selection per call");
        }
        for (key, part) in &self.kept_parts {
            if key.task == task
                && key.attempt < attempt
                && (part.thread == 0 || selected.contains(&(key.attempt, part.call)))
            {
                out.push(KeptPart {
                    attempt: key.attempt,
                    turn: part.turn,
                    thread: part.thread,
                    call: part.call,
                    kind: part.kind,
                    body: part.body.clone(),
                })
                .expect("selected parts fit retained parts");
            }
        }
        out.into_boxed()
    }
    /// The root wraps this whole core decision, including settled host evidence.
    #[must_use]
    fn call_record(&self, key: CallKey) -> Option<CallRecord> {
        Some(CallRecord {
            key,
            part: self.call_parts.get(&key)?.clone(),
            settled: self.call_settled.get(&key).cloned(),
        })
    }
    /// Settled answers after the last committed turn, in their commit order.
    #[must_use]
    fn settled_calls(&self, task: u64, attempt: u64) -> Box<[Settled]> {
        let mut rows = List::with_capacity(self.call_settled.len());
        let mut after = 0;
        for _ in 0..self.call_settled.len() {
            let mut next: Option<(CallKey, &SettledCall)> = None;
            for (key, call) in &self.call_settled {
                if key.task == task
                    && key.attempt < attempt
                    && call.serial > after
                    && match next {
                        Some((_, old)) => call.serial < old.serial,
                        None => true,
                    }
                {
                    next = Some((*key, call));
                }
            }
            let Some((key, call)) = next else { break };
            after = call.serial;
            rows.push(Settled { key, call: call.clone() }).expect("settled keys bound their answers");
        }
        rows.into_boxed()
    }

    pub(crate) fn settled_parts(&self, settled: &[Settled]) -> Box<[(CallKey, CallPart)]> {
        let mut parts =
            List::with_capacity(u32::try_from(settled.len()).expect("settled calls fit the retained bound"));
        for Settled { key, .. } in settled {
            let part = self.call_parts.get(key).expect("settled call has a decision");
            parts.push((*key, part.clone())).expect("one part per settled call");
        }
        parts.into_boxed()
    }

    /// Decisions kept before the host's rendering of their answer reached the engine.
    pub(crate) fn unrendered_calls(&self, task: u64, attempt: u64) -> Box<[(CallKey, CallPart)]> {
        let mut rows = List::with_capacity(self.call_parts.len());
        for (key, part) in &self.call_parts {
            if key.task == task && key.attempt < attempt && !self.call_settled.contains_key(key) {
                rows.push((*key, part.clone())).expect("retained call bound");
            }
        }
        rows.into_boxed()
    }

    /// Keep the first rendered bytes and return the row only if it changed.
    pub(crate) fn settle(
        &mut self,
        counters: &mut Counters,
        limits: &Limits,
        key: CallKey,
        mut call: SettledCall,
    ) -> Result<(SettledCall, Option<CallRecord>), Box<[u8]>> {
        if !call.valid(limits) || !self.call_parts.contains_key(&key) {
            return Err(call.tool);
        }
        if let Some(old) = self.call_settled.get(&key) {
            return Ok((old.clone(), None));
        }
        let Some(serial) = fresh(counters, Family::Call) else {
            return Err(call.tool);
        };
        call.serial = serial;
        assert!(self.call_settled.insert(key, call.clone()).is_ok(), "settled calls fit their retained names");
        Ok((call, Some(self.call_record(key).expect("settled named call"))))
    }

    /// Find the retained part of a named call without consulting a
    /// connector's separately owned payload.
    #[must_use]
    pub(crate) fn replay_call(&self, key: CallKey) -> Option<CallReplay> {
        match self.call_parts.get(&key) {
            Some(CallPart::Connector { connector }) => Some(CallReplay::Connector { connector: *connector }),
            Some(part) => Some(CallReplay::Core(part.clone())),
            None => None,
        }
    }
}

impl Core {
    /// Whether a named call holds a pending place.
    #[must_use]
    pub fn call_pending(&self, key: CallKey) -> bool {
        self.calls.call_pending(key)
    }

    /// Whether a named call can proceed or replay its retained answer.
    #[must_use]
    pub fn call_room(&self, key: CallKey) -> bool {
        self.calls.call_room(key)
    }

    /// The root wraps this whole core decision, including settled host evidence.
    #[must_use]
    pub fn call_record(&self, key: CallKey) -> Option<CallRecord> {
        self.calls.call_record(key)
    }

    /// Settled answers after the last committed turn, in their commit order.
    #[must_use]
    pub fn settled_calls(&self, task: u64, attempt: u64) -> Box<[Settled]> {
        self.calls.settled_calls(task, attempt)
    }

    /// Move the newly decided call's place from pending to retained. The
    /// application saves the row and holds the answer behind that commit.
    pub fn record_call(&mut self, key: CallKey, part: CallPart) {
        self.start_runtime_input();
        self.calls.release_pending_call(key);
        assert!(self.calls.new_call_room(key), "named call {key:?} must be new with room to be retained");
        if self.tasks.quiet_wake(key.task).is_some() && takes_step(&self.tasks, key.task, &part) {
            self.tasks.break_quiet_wake(key.task, key.attempt);
        }
        self.calls.retain_call(key, part);
    }

    /// Restore a live named call. The connector's separately owned answer is
    /// validated by the application before it asks the core to retain this part.
    pub(crate) fn restore_call(&mut self, key: CallKey, part: CallPart) -> bool {
        self.start_input();
        assert!(self.start_loading(), "named call {key:?} loads before Link");
        let (held, room) = self.calls.restoring_call_room(key);
        if !self.start_room(start::LiveSet::Calls, Key::Core(CoreKey::Call(key)), held, room) {
            return false;
        }
        self.calls.retain_call(key, part);
        true
    }

    /// Forget named calls whose answer entered a committed later turn. The
    /// application erases these keys in the same decision and drops any
    /// connector-owned answer for them.
    pub fn retire_calls(&mut self, task: u64, attempt: u64, turn: u32, room: u32) -> Box<[CallKey]> {
        self.start_runtime_input();
        let retired = self.calls.calls_to_retire(task, attempt, turn, room);
        for &key in &retired {
            if let Some(entry) = self.calls.retire_call(key) {
                self.effects.discard_reply(entry);
            }
        }
        retired
    }
}

// Recorded reads and refusals don't change the task's work. Unsubscribe is
// judged at its terminal, which still knows the removed subscription's kind.
fn takes_step(tasks: &jig_domain_tasks::Domain, task: u64, part: &CallPart) -> bool {
    match part {
        CallPart::Effect { .. }
        | CallPart::Connector { .. }
        | CallPart::Controlled
        | CallPart::PassedUp { .. }
        | CallPart::Revised { .. }
        | CallPart::Proposed { .. }
        | CallPart::Sent { .. }
        | CallPart::Introduced
        | CallPart::Delegated(_)
        | CallPart::Carded { .. }
        | CallPart::NoteWritten { .. }
        | CallPart::NoteDeleted { .. } => true,
        CallPart::WordsRecorded { recorded, .. } => !recorded.is_empty(),
        CallPart::EscalationDecided { outcome, .. } => match outcome {
            jig_domain_tasks::EscalationOutcome::Released
            | jig_domain_tasks::EscalationOutcome::Rejected
            | jig_domain_tasks::EscalationOutcome::Passed { .. } => true,
            jig_domain_tasks::EscalationOutcome::Stale
            | jig_domain_tasks::EscalationOutcome::NoFurther
            | jig_domain_tasks::EscalationOutcome::Limit => false,
        },
        CallPart::ProposalDecided { outcome, .. } => match outcome {
            jig_domain_tasks::ProposalOutcome::Accepted
            | jig_domain_tasks::ProposalOutcome::Rejected
            | jig_domain_tasks::ProposalOutcome::Passed
            | jig_domain_tasks::ProposalOutcome::Withdrawn => true,
            jig_domain_tasks::ProposalOutcome::Stale => false,
        },
        CallPart::Subscribed { subscription } => {
            if let Some(row) = tasks.task(task) {
                for interest in &row.subscriptions {
                    if interest.number == *subscription {
                        return match interest.kind {
                            jig_domain_tasks::SubscriptionKind::Timer { .. } => false,
                            jig_domain_tasks::SubscriptionKind::Task { .. }
                            | jig_domain_tasks::SubscriptionKind::Topic { .. } => true,
                        };
                    }
                }
            }
            true
        }
        CallPart::Unsubscribed
        | CallPart::NoteRecalled { .. }
        | CallPart::Unavailable
        | CallPart::Moved { .. }
        | CallPart::Again { .. }
        | CallPart::HoldOwner { .. }
        | CallPart::SettingsRefused(_)
        | CallPart::EffectRefused(_)
        | CallPart::EffectDenied { .. }
        | CallPart::ToolDenied { .. }
        | CallPart::EscalationRefused(_)
        | CallPart::ProposalRefused(_)
        | CallPart::ControlRefused(_)
        | CallPart::ControlDenied { .. }
        | CallPart::MessageRefused(_)
        | CallPart::CardRefused { .. }
        | CallPart::SubscriptionRefused(_)
        | CallPart::DelegationDenied { .. }
        | CallPart::DelegationRefused(_)
        | CallPart::NoteRefused(_) => false,
    }
}
