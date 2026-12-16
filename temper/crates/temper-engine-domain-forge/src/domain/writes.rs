//! The connector's own writes, independent of the forge client's kept view
//! (temper/docs/design/domain/forge/writes.md, sections 1–7).
use super::{Domain, Limits, Name, Queue, Request, Stored, What, copy_branch, emit, from_client};
use crate::{CopyPush, CopyWrite, OfferAdmission};
use alloc::boxed::Box;
use skein_forge::api::{Commit, Repository};
use skein_forge_client::{Resource, What as ClientWhat};
use skein_lib::{List, Wall};
use temper_engine_domain_forge_vocabulary::writes::{
    DeliveryFacts, Full, Operation, Sender, WRITES, WriteState, Writes, Written,
};

pub(super) mod documents;
pub(super) mod kept;
pub(crate) mod outbox;

pub(crate) fn branch(limits: &Limits, repository: Repository, branch: &[u8]) -> Option<Name> {
    from_client(&Resource { repository, what: ClientWhat::Branch(Box::from(branch)) }, limits)
}

/// A release must keep the predecessor until a write can be read back.
pub(super) fn release_readback(d: &Domain, limits: &Limits, row: &crate::ChangeRow) -> bool {
    let Some(name) = branch(limits, row.repository, &row.branch) else { return false };
    let Some(writes) = d.writes.get(&name) else { return false };
    for entry in &writes.entries {
        if entry.state == WriteState::Uncertain {
            return true;
        }
    }
    false
}

pub(super) fn known_head(d: &Domain, name: &Name) -> Option<Commit> {
    match d.writes.get(name) {
        Some(row) => row.head,
        None => match d.heads.get(name) {
            Some(row) => Some(row.commit),
            None => None,
        },
    }
}

pub(super) fn record_head(d: &Domain, name: &Name) -> Option<Commit> {
    d.writes.get(name)?.head
}

/// The ending writer's fresh read may confirm its push before the write's
/// own readback, or find it already confirmed by another observation.
pub(super) fn observed_push(
    d: &mut Domain,
    name: &Name,
    sender: Sender,
    commit: Commit,
    wall: Wall,
    out: &mut Queue<Request>,
) -> bool {
    let Some(row) = d.writes.get(name) else { return false };
    let mut order = None;
    for entry in &row.entries {
        if entry.sender == sender
            && let Operation::Push { after, .. } = entry.operation
            && after == commit
        {
            order = Some(entry.order);
        }
    }
    let Some(order) = order else { return false };
    let seen = d.observe(name, Some(commit), Actor::Unknown, wall, out);
    if let Seen::Current | Seen::Explained { .. } = seen
        && let Some(entry) = d.write_entry(name, order)
    {
        // A checked offer can leave the ref unchanged. This fresh read for the
        // ending writer proves the pin even though it explains no movement.
        if seen == Seen::Current
            && entry.state.unsettled()
            && is_offer(entry.copy.as_deref())
            && let Operation::Push { before: Some(before), .. } = entry.operation
            && before == commit
        {
            readback::settle(d, name, order, WriteState::Confirmed, None, None, wall, out);
            true
        } else {
            entry.state == WriteState::Confirmed
        }
    } else {
        false
    }
}

/// At the observed tip, the recorded push itself must belong to this child.
pub(super) fn confirmed_child_push(d: &Domain, name: &Name, child: u64, commit: Commit) -> bool {
    let Some(writes) = d.writes.get(name) else { return false };
    if writes.head != Some(commit) {
        return false;
    }
    for entry in writes.entries.iter().rev() {
        if entry.state == WriteState::Confirmed
            && let Operation::Push { before, after } = entry.operation
            && after == commit
            && before != Some(after)
        {
            return if let Sender::Attempt { task, .. } = entry.sender { task == child } else { false };
        }
    }
    false
}

/// A push report is evidence for its own attempt only. Without a report, the
/// ledger must have confirmed the write at the observed branch tip.
pub(super) fn delivery(d: &Domain, name: &Name, head: Commit, report: Option<(Sender, bool)>) -> Option<DeliveryFacts> {
    let row = d.writes.get(name)?;
    if report.is_none() && row.head != Some(head) {
        return None;
    }
    for entry in row.entries.iter().rev() {
        let eligible = if let Some((sender, checked)) = report {
            entry.sender == sender && (entry.state == WriteState::Confirmed || (checked && entry.state.unsettled()))
        } else {
            entry.state == WriteState::Confirmed
        };
        if eligible && after(&entry.operation) == Tip::Known(Some(head)) {
            if let Operation::Compare { .. } = entry.operation {
                continue;
            }
            return entry.delivery;
        }
    }
    None
}

pub(super) fn nearest_order(d: &Domain, name: &Name) -> Option<u64> {
    Some(d.writes.get(name)?.entries.last()?.order)
}

impl Domain {
    /// The entry named by a deciding change's read (drift.md, 1).
    #[must_use]
    #[expect(clippy::manual_find, reason = "step code searches the bounded record without a closure")]
    pub fn write_entry(&self, name: &Name, order: u64) -> Option<&Written> {
        for entry in &self.writes.get(name)?.entries {
            if entry.order == order {
                return Some(entry);
            }
        }
        None
    }
}

/// Absence is a branch state. A pull-only operation, or an unfilled
/// intent, names no branch state at all.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tip {
    Unknown,
    Known(Option<Commit>),
}

const fn before(op: &Operation) -> Tip {
    match op {
        Operation::Push { before, .. }
        | Operation::Delete { before }
        | Operation::MergedInto { before, .. }
        | Operation::Writer { before } => Tip::Known(*before),
        Operation::Create { .. } => Tip::Known(None),
        Operation::Update { before, .. } => Tip::Known(Some(*before)),
        Operation::Merge { .. }
        | Operation::Open { .. }
        | Operation::Close { .. }
        | Operation::Reopen { .. }
        | Operation::Retarget { .. }
        | Operation::Compare { .. } => Tip::Unknown,
    }
}

const fn after(op: &Operation) -> Tip {
    match op {
        Operation::Push { after, .. } | Operation::Create { after } | Operation::Compare { after } => {
            Tip::Known(Some(*after))
        }
        Operation::Delete { .. } => Tip::Known(None),
        Operation::Update { after, .. } | Operation::MergedInto { after, .. } => match after {
            Some(after) => Tip::Known(Some(*after)),
            None => Tip::Unknown,
        },
        Operation::Merge { .. }
        | Operation::Open { .. }
        | Operation::Close { .. }
        | Operation::Reopen { .. }
        | Operation::Retarget { .. }
        | Operation::Writer { .. } => Tip::Unknown,
    }
}

fn evict(row: &Writes, copy: bool) -> Option<u64> {
    let mut newest = None;
    if copy {
        for entry in row.entries.iter().rev() {
            if entry.state == WriteState::Confirmed && after(&entry.operation) == Tip::Known(row.head) {
                newest = Some(entry.order);
                break;
            }
        }
    }
    for entry in &row.entries {
        if entry.state == WriteState::Confirmed
            && (after(&entry.operation) != Tip::Known(row.head)
                || match newest {
                    Some(kept) => entry.order < kept,
                    None => false,
                })
        {
            return Some(entry.order);
        }
    }
    None
}

pub(crate) fn full(d: &Domain, name: &Name) -> bool {
    if let Some(row) = d.writes.get(name) {
        row.next == u64::MAX || (row.entries.len() >= WRITES && evict(row, copy_branch::is_copy(d, name)).is_none())
    } else {
        false
    }
}

fn senders(row: &Writes) -> Box<[Sender]> {
    let mut senders = List::with_capacity(write_limit());
    for entry in &row.entries {
        if entry.state.unsettled() {
            senders.push(entry.sender).expect("one sender per unsettled entry");
        }
    }
    senders.into_boxed()
}

fn write_limit() -> u32 {
    u32::try_from(WRITES).expect("the stored write bound fits")
}

pub(super) fn save(row: &Writes, out: &mut Queue<Request>) {
    emit(out, Request::Save { read_afresh: None, release: None, record: Stored::Writes(row.clone()) });
}

fn save_changed(
    row: &Writes,
    previous: Option<Commit>,
    changed: &mut skein_lib::Map<Name, Option<Commit>>,
    out: &mut Queue<Request>,
) {
    if previous != row.head && changed.get(&row.name).copied().flatten().is_none() {
        changed.insert(row.name.clone(), previous).expect("uncapped head changes");
    }
    save(row, out);
}

/// An owned branch needs a record even before its first write is admitted.
pub(super) fn seed(d: &mut Domain, name: &Name, commit: Commit, out: &mut Queue<Request>) {
    if !d.writes.contains_key(name) {
        accept_head(d, name, commit, out);
    }
}

/// A person taking a head establishes the new baseline, not an inferred write.
pub(super) fn accept_head(d: &mut Domain, name: &Name, commit: Commit, out: &mut Queue<Request>) {
    if !d.writes.contains_key(name) {
        d.writes
            .insert(name.clone(), Writes { name: name.clone(), head: None, next: 1, entries: Box::new([]) })
            .expect("uncapped branch write records");
    }
    let row = d.writes.get_mut(name).expect("record exists");
    let previous = row.head;
    if previous != Some(commit) {
        row.head = Some(commit);
        save_changed(row, previous, &mut d.write_heads, out);
    }
}

pub(crate) fn remove(d: &mut Domain, name: &Name, out: &mut Queue<Request>) {
    if let Some(row) = d.writes.get(name) {
        for entry in &row.entries {
            if entry.state.unsettled() {
                return;
            }
        }
        let row = d.writes.remove(name).expect("retained record");
        d.write_heads.remove(name);
        d.kept_moves.remove(name);
        for entry in &row.entries {
            readback::forget(d, name, entry.order);
        }
        emit(out, Request::Erase { key: crate::Key::Writes(name.clone()) });
    }
}

fn prune_refused(row: &mut Writes) {
    let mut kept = 0u32;
    for entry in &row.entries {
        if entry.state != WriteState::Refused {
            kept = kept.checked_add(1).expect("bounded write list");
        }
    }
    if skein_lib::usize_of(kept) == row.entries.len() {
        return;
    }
    let mut entries = List::allocated(kept);
    for entry in core::mem::replace(&mut row.entries, Box::new([])) {
        if entry.state != WriteState::Refused {
            entries.push(entry).expect("counted kept writes");
        }
    }
    row.entries = entries.into_boxed();
}

/// Move through the known, settled writes in admission order, without ever
/// placing a late answer in front of the write that built on it.
fn advance(row: &mut Writes) {
    let mut at = 0;
    for entry in &row.entries {
        if entry.state == WriteState::Confirmed && after(&entry.operation) == Tip::Known(row.head) {
            at = entry.order;
        }
    }
    for entry in &row.entries {
        if entry.state == WriteState::Confirmed
            && entry.order > at
            && before(&entry.operation) == Tip::Known(row.head)
            && let Tip::Known(after) = after(&entry.operation)
        {
            row.head = after;
        }
    }
}

impl Domain {
    /// Admit a push to a destination already authorized by the assignment.
    pub fn admit_push(
        &mut self,
        env: &skein_lib::Env<Limits>,
        name: &Name,
        expected: Option<Commit>,
        commit: Commit,
        sender: Sender,
        out: &mut Queue<Request>,
    ) -> Result<(), Box<[u8]>> {
        self.admit_worker_push(env, name, expected, commit, sender, CopyPush::default(), None, out)?;
        Ok(())
    }

    /// Admit the worker's push with its optional copy-only facts.
    #[expect(clippy::too_many_arguments, reason = "a worker's write carries its lease and copy facts")]
    pub fn admit_worker_push(
        &mut self,
        env: &skein_lib::Env<Limits>,
        name: &Name,
        expected: Option<Commit>,
        commit: Commit,
        sender: Sender,
        push: CopyPush,
        delivery: Option<DeliveryFacts>,
        out: &mut Queue<Request>,
    ) -> Result<Option<OfferAdmission>, Box<[u8]>> {
        if documents::is_ref(name) {
            return Err(b"a documents ref needs a documents push".as_slice().into());
        }
        let mut copy = match copy_branch::admission(self, name, expected, sender, push) {
            Ok(copy) => copy,
            Err(words) => return Err(Box::from(words)),
        };
        let operation = Operation::Push { before: expected, after: commit };
        let mut documents = None;
        let mut offer = None;
        if let (Some(CopyWrite::Offer { facts, exit, number, .. }), Sender::Attempt { task, .. }) =
            (copy.as_deref_mut(), sender)
        {
            if let Some(expected) = expected {
                // The worker has read the lease. Recognize any earlier offer
                // it proves before looking for a standing match.
                self.confirm_offer_lease(name, expected, env.wall, out);
                if !self.write_heads.is_empty() {
                    super::drain(self, env, out);
                }
            }
            if let Some(row) = self.documents(task) {
                documents = row.head;
            }
            let row = self.copy(task).expect("the admitted offer's copy");
            let exit = exit.as_ref().expect("an admitted delivery has a named exit");
            let way = Some(exit.way.clone());
            if let Some(standing) = row.newest_for_way(&exit.way)
                && standing.state == crate::CopyOfferState::Standing
                && standing.commit == commit
                && standing.documents == documents
                && standing.wake == facts.wake
            {
                return Ok(Some(OfferAdmission { number: standing.number, way, standing: true }));
            }
            if row.next_offer == u32::MAX {
                return Err(b"the copy has no offer numbers left".as_slice().into());
            }
            *number = Some(row.next_offer);
            offer = Some(OfferAdmission { number: row.next_offer, way, standing: false });
        }
        let admitted = self.admit_with_head(name, operation, sender, None, copy, delivery, env.wall, out);
        if let (Ok(_), Some(offer), Sender::Attempt { task, .. }) = (&admitted, &offer, sender) {
            copy_branch::reserve(self, task, offer.number, out);
        }
        if let (Ok(order), Some(commit)) = (&admitted, documents) {
            self.pending_offer_documents.insert((name.clone(), *order), commit).expect("one commit per admitted offer");
            emit(
                out,
                Request::Save {
                    record: Stored::PendingOfferDocuments(crate::PendingOfferDocuments {
                        name: name.clone(),
                        order: *order,
                        commit,
                    }),
                    read_afresh: None,
                    release: None,
                },
            );
        }
        if !self.write_heads.is_empty() {
            super::drain(self, env, out);
        }
        match admitted {
            Ok(_) => Ok(offer),
            Err(_) => Err(room_account(self, &env.limits, name)),
        }
    }

    fn confirm_offer_lease(&mut self, name: &Name, expected: Commit, wall: Wall, out: &mut Queue<Request>) {
        let Some(row) = self.writes.get_mut(name) else { return };
        let previous = row.head;
        let mut facts = List::uncapped();
        if confirm_lease(row, expected, &mut facts) {
            save_changed(row, previous, &mut self.write_heads, out);
            copy_branch::settled(self, name, facts.into_boxed(), wall, out);
        }
    }

    /// Admit one branch write in the caller's decision, before it can be sent.
    pub fn admit(
        &mut self,
        name: &Name,
        operation: Operation,
        sender: Sender,
        out: &mut Queue<Request>,
    ) -> Result<u64, Full> {
        self.admit_with_head(name, operation, sender, None, None, None, Wall::EPOCH, out)
    }

    #[expect(clippy::too_many_arguments, reason = "a leased worker write can settle a copy offer at this wall")]
    fn admit_with_head(
        &mut self,
        name: &Name,
        operation: Operation,
        sender: Sender,
        initial: Option<Commit>,
        copy: Option<Box<CopyWrite>>,
        delivery: Option<DeliveryFacts>,
        wall: Wall,
        out: &mut Queue<Request>,
    ) -> Result<u64, Full> {
        let What::Branch(_) = &name.what else { unreachable!("a write record is keyed by a branch") };
        let previous = match self.writes.get(name) {
            Some(row) => row.head,
            None => None,
        };
        let head = known_head(self, name).or(initial);
        let copy_ref = copy_branch::is_copy(self, name);
        if !self.writes.contains_key(name) {
            self.writes
                .insert(name.clone(), Writes { name: name.clone(), head, next: 1, entries: Box::new([]) })
                .expect("uncapped branch write records");
        }
        let row = self.writes.get_mut(name).expect("the branch has its record");
        let documents_ref = documents::is_ref(name);
        if documents_ref {
            // Keep a refusal for duplicate end asks, until the next admission.
            prune_refused(row);
        }
        let order = row.next;
        let Some(next) = order.checked_add(1) else {
            return Err(Full { name: name.clone(), senders: senders(row) });
        };
        // Another worker admission vouches for the head it read, including
        // when the record has no settled link to that worker's first lease.
        let mut leased = false;
        let mut facts = List::uncapped();
        if !documents_ref
            && !is_offer(copy.as_deref())
            && let (Sender::Attempt { .. }, Operation::Push { before: Some(expected), .. }) = (sender, &operation)
        {
            leased = confirm_lease(row, *expected, &mut facts);
        }
        let erase = if row.entries.len() < WRITES {
            None
        } else if let Some(evict) = evict(row, copy_ref) {
            Some(evict)
        } else {
            let full = Full { name: name.clone(), senders: senders(row) };
            if leased {
                save_changed(row, previous, &mut self.write_heads, out);
                copy_branch::settled(self, name, facts.into_boxed(), wall, out);
            }
            return Err(full);
        };
        let count = u32::try_from(row.entries.len()).expect("bounded write list");
        let count = if erase.is_some() { count } else { count.checked_add(1).expect("room checked") };
        let mut entries = List::allocated(count);
        for entry in core::mem::replace(&mut row.entries, Box::new([])) {
            if Some(entry.order) != erase {
                entries.push(entry).expect("counted kept writes");
            }
        }
        entries
            .push(Written { order, sender, state: WriteState::Admitted, operation, copy, delivery })
            .expect("room checked");
        row.entries = entries.into_boxed();
        row.next = next;
        save_changed(row, previous, &mut self.write_heads, out);
        if let Some(erase) = erase {
            readback::forget(self, name, erase);
        }
        if leased && copy_ref {
            copy_branch::settled(self, name, facts.into_boxed(), wall, out);
        }
        Ok(order)
    }
}

const fn is_offer(copy: Option<&CopyWrite>) -> bool {
    match copy {
        Some(CopyWrite::Offer { .. }) => true,
        Some(CopyWrite::Rewind { .. }) | None => false,
    }
}

fn confirm_lease(row: &mut Writes, expected: Commit, facts: &mut List<(u64, Commit, CopyWrite)>) -> bool {
    let mut leased = false;
    for prior in &mut row.entries {
        if prior.state.unsettled()
            && let Operation::Push { after, .. } = prior.operation
            && after == expected
        {
            prior.state = WriteState::Confirmed;
            leased = true;
            if let Some(fact) = prior.copy.take() {
                facts.push((prior.order, after, *fact)).expect("one fact per settled write");
            }
        }
    }
    if leased {
        advance(row);
    }
    leased
}

pub(super) fn take_offer_documents(
    d: &mut Domain,
    name: &Name,
    order: u64,
    out: &mut Queue<Request>,
) -> Option<Commit> {
    if d.pending_offer_documents.is_empty() {
        return None;
    }
    let name = name.clone();
    let key = (name, order);
    let commit = d.pending_offer_documents.remove(&key)?;
    emit(out, Request::Erase { key: crate::Key::PendingOfferDocuments { name: key.0, order } });
    Some(commit)
}

/// A full record's bounded hold words, oldest senders first.
pub(crate) fn room_account(d: &Domain, l: &Limits, name: &Name) -> Box<[u8]> {
    use skein_lib::{Decimal, bytes};
    let row = d.writes.get(name).expect("full record");
    let senders = senders(row);
    let resource = super::to_client(name, l).expect("stored branch name fits");
    let ClientWhat::Branch(path) = resource.what else { unreachable!("record belongs to a branch") };
    let bound = skein_lib::usize_of(crate::EFFECT_ACCOUNT_BYTES);
    let mut words = bytes::concat(&[
        b"waiting for room in the write record of ",
        &path,
        b" (",
        Decimal::of(u64::try_from(WRITES).expect("write limit")).as_bytes(),
        b" entries), held by ",
    ]);
    for (at, sender) in senders.iter().enumerate() {
        let sender = match sender {
            Sender::Attempt { task, attempt } => bytes::concat(&[
                b"task ",
                Decimal::of(*task).as_bytes(),
                b" attempt ",
                Decimal::of(*attempt).as_bytes(),
            ]),
            Sender::Entry { task, entry } => {
                bytes::concat(&[b"task ", Decimal::of(*task).as_bytes(), b" entry ", Decimal::of(*entry).as_bytes()])
            }
            Sender::Previous => Box::from(b"the previous build".as_slice()),
        };
        let rest = senders.len().saturating_sub(at);
        let suffix = bytes::concat(&[b"and ", Decimal::of(skein_lib::len_u64(rest)).as_bytes(), b" more"]);
        let separator = if at == 0 { b"".as_slice() } else { b", " };
        // Save space for the omitted count; a sender is either named whole
        // or not named at all.
        if words.len().saturating_add(separator.len()).saturating_add(sender.len()).saturating_add(if rest > 1 {
            suffix.len().saturating_add(2)
        } else {
            0
        }) > bound
        {
            let prefix = words
                .get(..words.len().min(bound.saturating_sub(separator.len().saturating_add(suffix.len()))))
                .expect("bounded prefix");
            return bytes::concat(&[prefix, separator, &suffix]);
        }
        words = bytes::concat(&[&words, separator, &sender]);
    }
    words
}

mod judge;
mod pull;
pub(crate) mod readback;

use skein_forge::api::{Pull, State};
use temper_engine_domain_forge_vocabulary::writes::{Actor, Seen};

pub(super) const fn pull_number(op: &Operation) -> Option<u64> {
    match op {
        Operation::Update { pull, .. }
        | Operation::MergedInto { pull, .. }
        | Operation::Merge { pull, .. }
        | Operation::Close { pull }
        | Operation::Reopen { pull }
        | Operation::Retarget { pull, .. } => Some(*pull),
        Operation::Open { pull, .. } => *pull,
        Operation::Push { .. }
        | Operation::Create { .. }
        | Operation::Delete { .. }
        | Operation::Writer { .. }
        | Operation::Compare { .. } => None,
    }
}

fn matches_pull(op: &Operation, pull: &Pull) -> bool {
    if let Some(number) = pull_number(op)
        && number != pull.number
    {
        return false;
    }
    match op {
        Operation::Merge { head, .. } => pull.merged.is_some() && pull.commit == *head,
        Operation::Close { .. } => pull.state == State::Closed && pull.merged.is_none(),
        Operation::Reopen { .. } => pull.state == State::Open && pull.merged.is_none(),
        Operation::Open { base, head, .. } => {
            pull.state == State::Open && pull.merged.is_none() && pull.base == *base && pull.commit == *head
        }
        Operation::Retarget { to, .. } => pull.base == *to,
        Operation::Update { .. }
        | Operation::MergedInto { .. }
        | Operation::Push { .. }
        | Operation::Create { .. }
        | Operation::Delete { .. }
        | Operation::Writer { .. }
        | Operation::Compare { .. } => false,
    }
}

/// Keep the pull's structural verdict separate from its head. A pull
/// commit cannot be the found head of a change's branch drift.
pub(super) struct PullSeen {
    pub(super) state: Seen,
    pub(super) head: Seen,
    seen: Seen,
}

impl Domain {
    /// For the world's inspection adapter: an unsettled write's scheduled
    /// readback, including one whose read is already out to the forge.
    #[must_use]
    pub fn inspection_write_readback(&self, name: &Name, order: u64) -> bool {
        self.write_reads.owed(name, order)
    }

    /// The last entry in the branch's write record, in admission order.
    #[must_use]
    pub fn nearest_write(&self, name: &Name) -> Option<&Written> {
        self.writes.get(name)?.entries.last()
    }

    /// Judge a branch observation without deciding its caller's policy.
    pub fn observe(
        &mut self,
        name: &Name,
        observed: Option<Commit>,
        actor: Actor,
        wall: Wall,
        out: &mut Queue<Request>,
    ) -> Seen {
        use judge::Judgement;
        if readback::previous::owed(self, name, observed, actor, out) {
            return Seen::Owed;
        }
        let Some(row) = self.writes.get(name) else { return Seen::Current };
        match judge::judge(row, observed, actor) {
            Judgement::Known(seen) => {
                if let Seen::Drift { .. } = seen
                    && actor != Actor::Other
                {
                    for entry in &row.entries {
                        if let Some(commit) =
                            readback::retryable_push(entry.sender, &entry.operation, entry.state, observed)
                        {
                            let order = entry.order;
                            readback::push_read(self, name, order, observed, commit);
                            return Seen::Owed;
                        }
                    }
                }
                seen
            }
            Judgement::Explained { order, path } => {
                let row = self.writes.get_mut(name).expect("judged record");
                let mut finished = List::with_capacity(write_limit());
                let mut facts = List::uncapped();
                for (entry, proved) in row.entries.iter_mut().zip(path) {
                    if proved {
                        entry.state = WriteState::Confirmed;
                        finished.push(entry.order).expect("one order per entry");
                        if let Some(fact) = entry.copy.take()
                            && let Operation::Push { after, .. } = entry.operation
                        {
                            facts.push((entry.order, after, *fact)).expect("one fact per settled write");
                        }
                    }
                }
                let previous = row.head;
                row.head = observed;
                save_changed(row, previous, &mut self.write_heads, out);
                for order in finished.into_boxed() {
                    readback::forget(self, name, order);
                }
                copy_branch::settled(self, name, facts.into_boxed(), wall, out);
                Seen::Explained { order }
            }
            Judgement::Order { order, head, observed } => {
                if readback::checked(self, name, order, Some(head), observed) {
                    Seen::Behind { order }
                } else {
                    readback::order(self, name, order, head, observed);
                    Seen::Owed
                }
            }
            Judgement::Readback { order, observed } => {
                let head = row.head;
                let drift = judge::drift(row);
                if let Some(seen) = readback::previous::first_head(self, name, order, observed, out) {
                    return seen;
                }
                if readback::checked(self, name, order, head, observed) {
                    if actor == Actor::Unknown && readback::preparing_rebase(self, name, order) {
                        Seen::Owed // An unattributed rewrite needs the entry's exact outcome.
                    } else {
                        drift
                    }
                } else {
                    readback::intent(self, name, order, observed, actor);
                    Seen::Owed
                }
            }
        }
    }

    /// Judge the pull's state, target and head, not its view of the base's commit.
    pub fn observe_pull(
        &mut self,
        head_branch: &Name,
        number: u64,
        read: &Pull,
        wall: Wall,
        out: &mut Queue<Request>,
    ) -> Seen {
        self.observe_pull_state(head_branch, number, read, None, wall, out).seen
    }

    pub(super) fn observe_pull_state(
        &mut self,
        head_branch: &Name,
        number: u64,
        read: &Pull,
        target: Option<&[u8]>,
        wall: Wall,
        out: &mut Queue<Request>,
    ) -> PullSeen {
        if read.number != number || !crate::items::branch_matches(head_branch, &read.head) {
            let drift = self.pull_drift(head_branch);
            return PullSeen { state: drift, head: Seen::Current, seen: drift };
        }
        let head = self.observe(head_branch, Some(read.commit), Actor::Unknown, wall, out);
        let state = match self.writes.get(head_branch) {
            Some(row) => pull::judge(row, read, target),
            None if read.state == State::Closed || read.merged.is_some() || pull::target_changed(read, target) => {
                self.pull_drift(head_branch)
            }
            None => Seen::Current,
        };
        let seen = pull::combined(head, state);
        if let Seen::Explained { order } = state
            && let Seen::Current | Seen::Explained { .. } = seen
        {
            readback::settle(self, head_branch, order, WriteState::Confirmed, None, Some(number), wall, out);
        }
        PullSeen { state, head, seen }
    }

    fn pull_drift(&self, name: &Name) -> Seen {
        match self.writes.get(name) {
            Some(row) => judge::drift(row),
            None => Seen::Drift { nearest: None },
        }
    }

    /// A completed attempt cannot still push. A lost one might, so only a
    /// read showing it landed or that its lease can no longer take settles it.
    pub fn finished(&mut self, task: u64, attempt: u64, lost: bool, out: &mut Queue<Request>) {
        super::handed_files::finished(self, task, attempt);
        let sender = Sender::Attempt { task, attempt };
        let mut work = List::uncapped();
        let mut changed = List::uncapped();
        for (name, row) in &self.writes {
            for entry in &row.entries {
                if entry.sender == sender && entry.state.unsettled() {
                    let documents_ref = documents::is_ref(name);
                    work.push((name.clone(), entry.order)).expect("uncapped readbacks");
                    if (lost || documents_ref)
                        && entry.state != WriteState::Uncertain
                        && !(documents_ref && entry.state == WriteState::Sent)
                        && changed.last() != Some(name)
                    {
                        changed.push(name.clone()).expect("one change per record");
                    }
                }
            }
        }
        for name in changed.into_boxed() {
            let row = self.writes.get_mut(&name).expect("selected write record");
            let documents_ref = documents::is_ref(&name);
            for entry in &mut row.entries {
                if entry.sender == sender
                    && entry.state.unsettled()
                    && !(documents_ref && entry.state == WriteState::Sent)
                {
                    entry.state = WriteState::Uncertain;
                }
            }
            save(row, out);
        }
        for (name, order) in work.into_boxed() {
            readback::finished(self, &name, order, lost);
        }
    }
}
