//! Admission and settlement of a work's full documents ref
//! (temper/docs/design/domain/documents/README.md, 4).
use super::super::copy_holdings;
use super::{Domain, Limits, Name, Operation, Request, Sender, Stored, What, WriteState, Written, save};
use crate::{
    Class, CopyHoldingKind, CopyLanding, CopyPushReason, CopySave, Documents, DocumentsChange, DocumentsEnding,
    DocumentsSavePhase, Key, News, PendingDocumentsChange, Topic, commit_text,
};
use alloc::boxed::Box;
use skein_forge::api::{Commit, Repository};
use skein_lib::{Decimal, List, Queue, Wall, bytes};

pub const NO_PUSH: &[u8] = b"no documents push awaits its end";
pub const WAITING: &[u8] = b"its documents' save hasn't said how it ended";

pub(super) fn is_ref(name: &Name) -> bool {
    if let What::Branch(parts) = &name.what
        && let [refs, temper, ..] = parts.as_ref()
    {
        refs.as_ref() == b"refs" && temper.as_ref() == b"temper"
    } else {
        false
    }
}

fn reference(name: &Name) -> Option<(Repository, Box<[u8]>)> {
    if !is_ref(name) {
        return None;
    }
    Some((Repository { forge: name.forge, repository: name.repository }, crate::items::branch_bytes(name)?))
}

/// In the decision that creates the work, the chat's ref still pins the offer's commit.
pub(in crate::domain) fn start(
    d: &mut Domain,
    task: u64,
    source: u64,
    commit: Commit,
    bound: u32,
    out: &mut Queue<Request>,
) {
    let Some((repository, reference)) = d.start_documents_ref(task, source, bound) else { return };
    let row = Documents {
        work: task,
        repository,
        reference,
        head: Some(commit),
        saved: None,
        source: Some(source),
        unsaved_holding: None,
        ending: None,
    };
    d.documents.insert(task, row.clone()).expect("one documents record per work");
    out.push(Request::Save { record: Stored::Documents(row), read_afresh: None, release: None });
}

impl Domain {
    /// Preflight an offer's documents in the decision creating its new work.
    #[must_use]
    pub fn can_start_documents(&self, task: u64, source: u64, bound: u32) -> bool {
        self.start_documents_ref(task, source, bound).is_some()
    }

    fn start_documents_ref(&self, task: u64, source: u64, bound: u32) -> Option<(Repository, Box<[u8]>)> {
        if self.documents.contains_key(&task) || self.documents.len() == self.documents.capacity() {
            return None;
        }
        let chat = self.documents.get(&source)?;
        if chat.head.is_none() || chat.source.is_some() {
            return None;
        }
        let reference = crate::routing::documents_sibling(&chat.reference, source, task, bound)?;
        Some((chat.repository, reference))
    }

    /// The record of the work's documents, if it has saved or tried to save them.
    #[must_use]
    pub fn documents(&self, work: u64) -> Option<&Documents> {
        self.documents.get(&work)
    }

    /// An exact lease of the writable item, after the root has fenced the attempt.
    #[expect(clippy::too_many_arguments, reason = "a documents write records the edits beside its lease")]
    pub fn admit_documents_push(
        &mut self,
        limits: &Limits,
        name: &Name,
        expected: Option<Commit>,
        source_head: Option<Commit>,
        commit: Commit,
        sender: Sender,
        change: DocumentsChange,
        out: &mut Queue<Request>,
    ) -> Result<(), Box<[u8]>> {
        let Sender::Attempt { task, .. } = sender else { return Err(NO_PUSH.into()) };
        let Some((repository, reference)) = reference(name) else { return Err(NO_PUSH.into()) };
        let (head, inherited) = if let Some(row) = self.documents.get(&task) {
            if row.repository != repository || row.reference != reference {
                return Err(b"this reference is not the work's documents ref".as_slice().into());
            }
            (row.head, row.source.is_some())
        } else {
            if self.documents.len() == self.documents.capacity() {
                return Err(b"there is no room for the work's documents record".as_slice().into());
            }
            (None, false)
        };
        if self.documents_push_waiting(name, sender) {
            return Err(WAITING.into());
        }
        let lease = if inherited { None } else { head };
        let parent = if inherited { head } else { None };
        if expected != lease || source_head != parent {
            return Err(b"the expected head is not the documents' lease".as_slice().into());
        }
        if inherited && super::known_head(self, name).is_some() {
            return Err(b"the new work's documents ref is not absent".as_slice().into());
        }
        if head == Some(commit) {
            return Err(b"the commit is already the documents' head".as_slice().into());
        }
        let operation = Operation::Push { before: expected, after: commit };
        let Ok(order) = self.admit_with_head(name, operation, sender, lease, None, Wall::EPOCH, out) else {
            return Err(super::room_account(self, limits, name));
        };
        if head.is_some() {
            self.pending_documents_changes
                .insert((task, order), change.clone())
                .expect("one change per admitted write");
            out.push(Request::Save {
                record: Stored::PendingDocumentsChange(PendingDocumentsChange { work: task, order, change }),
                read_afresh: None,
                release: None,
            });
        }
        Ok(())
    }

    /// This attempt must tell how its most recent admission ended before asking another push.
    #[must_use]
    pub fn documents_push_waiting(&self, name: &Name, sender: Sender) -> bool {
        if let Some(entry) = self.documents_write(name, sender) { entry.state == WriteState::Admitted } else { false }
    }

    fn documents_write(&self, name: &Name, sender: Sender) -> Option<&Written> {
        if !is_ref(name) {
            return None;
        }
        for entry in self.writes.get(name)?.entries.iter().rev() {
            if entry.sender == sender
                && let Operation::Push { .. } = entry.operation
            {
                return Some(entry);
            }
        }
        None
    }

    /// A duplicate outcome belongs only to the same attempt and its last admission.
    fn documents_were_told(&self, name: &Name, sender: Sender, outcome: &CopyLanding, repeated_ask: bool) -> bool {
        let Sender::Attempt { task, .. } = sender else { return false };
        let Some(entry) = self.documents_write(name, sender) else { return false };
        let Operation::Push { after, .. } = entry.operation else { return false };
        match (&entry.state, outcome) {
            (WriteState::Confirmed, CopyLanding::Landed { commit }) => after == *commit,
            (WriteState::Refused, CopyLanding::Moved) if repeated_ask => true,
            (WriteState::Refused, CopyLanding::Moved)
            | (
                WriteState::Sent | WriteState::Refused | WriteState::Confirmed,
                CopyLanding::Explained(_) | CopyLanding::Failed,
            ) => {
                if let Some(row) = self.documents.get(&task)
                    && let Some(saved) = &row.saved
                {
                    if repeated_ask
                        && entry.state == WriteState::Confirmed
                        && let CopyLanding::Landed { commit } = saved.outcome
                    {
                        // A fresh read can supersede the failure in the save record.
                        return commit == after;
                    }
                    &saved.outcome == outcome
                } else {
                    false
                }
            }
            _ => false,
        }
    }

    fn ending_save(&self, task: u64, attempt: u64) -> Option<&DocumentsEnding> {
        let ending = self.documents(task)?.ending.as_ref()?;
        if ending.attempt == attempt { Some(ending) } else { None }
    }

    fn documents_head(&self, task: u64) -> Option<Commit> {
        self.documents.get(&task)?.head
    }

    /// The ref is absent while the head still belongs to the source.
    fn documents_lease(&self, task: u64) -> Option<Commit> {
        let row = self.documents.get(&task)?;
        if row.source.is_some() { None } else { row.head }
    }

    /// Confirm a reported push or delivery no-op, or schedule a full-ref readback.
    pub fn tell_documents_push(
        &mut self,
        at: Wall,
        name: &Name,
        sender: Sender,
        outcome: CopyLanding,
        phase: Option<DocumentsSavePhase>,
        out: &mut Queue<Request>,
    ) -> Result<(), &'static [u8]> {
        let Sender::Attempt { task, attempt } = sender else { return Err(NO_PUSH) };
        if phase == Some(DocumentsSavePhase::Delivery) && outcome == CopyLanding::Unchanged {
            if self.documents_push_waiting(name, sender) {
                return Err(WAITING);
            }
            // No ref or save row is needed when there is nothing at all to save.
            if self.documents(task).is_some() {
                keep_save(self, name, task, at, outcome, None, out);
            }
            return Ok(());
        }
        let Some(entry) = self.documents_write(name, sender) else { return Err(NO_PUSH) };
        let Operation::Push { before, after } = entry.operation else { unreachable!("the documents entry is a push") };
        if entry.state != WriteState::Admitted {
            let repeated_end = phase == Some(DocumentsSavePhase::RunEnd)
                && if let Some(ending) = self.ending_save(task, attempt) {
                    ending.save.outcome == outcome
                        || entry.state == WriteState::Confirmed
                            && matches_reported_failure(&outcome)
                            && ending.save.outcome == (CopyLanding::Landed { commit: after })
                } else {
                    false
                };
            return if repeated_end || self.documents_were_told(name, sender, &outcome, true) {
                Ok(())
            } else {
                Err(NO_PUSH)
            };
        }
        let previous = self.documents_head(task);
        let (state, head) = match &outcome {
            CopyLanding::Landed { commit } if *commit == after && before == self.documents_lease(task) => {
                (WriteState::Confirmed, Some(after))
            }
            CopyLanding::Landed { .. } => return Err(b"the landed commit is not the admitted documents push"),
            CopyLanding::Moved => (WriteState::Refused, None),
            CopyLanding::Explained(_) | CopyLanding::Failed => (WriteState::Sent, None),
            CopyLanding::Unchanged | CopyLanding::Conflicted { .. } | CopyLanding::Refused => return Err(NO_PUSH),
        };
        let order = entry.order;
        let kept = if phase == Some(DocumentsSavePhase::RunEnd) {
            keep_ending(self, name, task, DocumentsEnding { attempt, save: CopySave { at, outcome } }, head, out)
        } else {
            keep_save(self, name, task, at, outcome, head, out)
        };
        if !kept {
            return Err(b"there is no room for the work's documents record");
        }
        let row = self.writes.get_mut(name).expect("told write record");
        for entry in &mut row.entries {
            if entry.order == order {
                entry.state = state;
                break;
            }
        }
        if let Some(commit) = head {
            row.head = Some(commit);
        }
        save(row, out);
        if !state.unsettled() {
            settle_change(self, task, order, previous, head, out);
        }
        if state == WriteState::Sent {
            super::readback::finished(self, name, order, false);
        }
        Ok(())
    }

    /// A fenced run's final save changes the outcome, never the commit on its own.
    pub fn documents_answered(
        &mut self,
        at: Wall,
        name: &Name,
        sender: Sender,
        outcome: CopyLanding,
        out: &mut Queue<Request>,
    ) {
        let Sender::Attempt { task, attempt } = sender else { return };
        let qualifies = match self.documents(task) {
            Some(Documents { saved: Some(save), .. }) => failure_words(&save.outcome).is_none(),
            Some(_) | None => true,
        };
        let ending = self.ending_save(task, attempt).cloned();
        let reported = match ending {
            Some(ending) if successful(&ending.save.outcome) => ending.save.outcome,
            Some(_) | None => outcome,
        };
        let has_own_record = match self.documents(task) {
            Some(row) => row.source.is_none(),
            None => false,
        };
        let nothing_saved = reported == CopyLanding::Unchanged && !has_own_record;
        let pending = if let Some(row) = self.documents.get_mut(&task)
            && let Some(ending) = &row.ending
            && ending.attempt <= attempt
        {
            row.ending = None;
            true
        } else {
            false
        };
        let kept = if pending || !(nothing_saved || self.documents_were_told(name, sender, &reported, false)) {
            keep_save(self, name, task, at, reported.clone(), None, out)
        } else {
            self.documents(task).is_some()
        };
        let Some(why) = failure_words(&reported) else { return };
        let stay = match self.documents_head(task) {
            Some(commit) => {
                let digits = commit_text(&commit);
                bytes::concat(&[b"They stay at ", digits.get(..12).expect("commit has at least 12 digits")])
            }
            None => Box::from(b"They stay empty".as_slice()),
        };
        let words = bytes::concat(&[
            b"Your documents weren't saved as run ",
            Decimal::of(task).as_bytes(),
            b" ended: ",
            why,
            b". ",
            &stay,
            b"; the edits since weren't kept.",
        ]);
        if kept && qualifies && !self.releases.contains_key(&task) {
            copy_holdings::start(self, task, CopyHoldingKind::Documents, at, &words, out);
        }
        super::super::copy_repair::news(self, task, Class::Kept, &words, out);
    }
}

/// Consume the pending payload even on refusal; publish only a new confirmed head.
fn settle_change(
    d: &mut Domain,
    goal: u64,
    order: u64,
    before: Option<Commit>,
    after: Option<Commit>,
    out: &mut Queue<Request>,
) {
    let Some(change) = d.pending_documents_changes.remove(&(goal, order)) else { return };
    out.push(Request::Erase { key: Key::PendingDocumentsChange { work: goal, order } });
    if let (Some(before), Some(after)) = (before, after)
        && before != after
    {
        let change = Box::new(change);
        super::super::publish(d, Topic::Documents { goal }, News::Documents { before, after, change }, out);
    }
}

pub(super) fn settle_readback(
    d: &mut Domain,
    name: &Name,
    order: u64,
    at: Wall,
    state: WriteState,
    out: &mut Queue<Request>,
) -> bool {
    let Some(written) = d.write_entry(name, order) else { return false };
    let Sender::Attempt { task, attempt } = written.sender else { return false };
    let Operation::Push { before, after } = written.operation else {
        return false;
    };
    // A later save at the same lease can already have moved the record.
    // A late readback confirms this entry but cannot move the head back.
    let previous = d.documents_head(task);
    let head = if state == WriteState::Confirmed && d.documents_lease(task) == before {
        let landed = CopyLanding::Landed { commit: after };
        let kept = if d.ending_save(task, attempt).is_some()
            && let Some(latest) = d.documents_write(name, written.sender)
            && latest.order == order
        {
            keep_ending(
                d,
                name,
                task,
                DocumentsEnding { attempt, save: CopySave { at, outcome: landed } },
                Some(after),
                out,
            )
        } else {
            keep_save(d, name, task, at, landed, Some(after), out)
        };
        if !kept {
            return false;
        }
        Some(after)
    } else {
        None
    };
    let row = d.writes.get_mut(name).expect("documents readback found its record");
    for entry in &mut row.entries {
        if entry.order == order {
            // Keep the end for the attempt's repeated ask, as for a told end.
            entry.state = state;
            break;
        }
    }
    if let Some(head) = head {
        row.head = Some(head);
    }
    save(row, out);
    settle_change(d, task, order, previous, head, out);
    true
}

fn keep_save(
    d: &mut Domain,
    name: &Name,
    work: u64,
    at: Wall,
    outcome: CopyLanding,
    confirmed: Option<Commit>,
    out: &mut Queue<Request>,
) -> bool {
    let Some(row) = document_row(d, name, work, confirmed) else { return false };
    row.saved = Some(CopySave { at, outcome: outcome.clone() });
    save_documents(row, out);
    if (successful(&outcome) || outcome == CopyLanding::Moved)
        && let Some(record) = &row.unsaved_holding
        && record.holding.was_heard()
    {
        copy_holdings::settle(d, work, CopyHoldingKind::Documents, out);
    }
    true
}

fn keep_ending(
    d: &mut Domain,
    name: &Name,
    work: u64,
    ending: DocumentsEnding,
    confirmed: Option<Commit>,
    out: &mut Queue<Request>,
) -> bool {
    let Some(row) = document_row(d, name, work, confirmed) else { return false };
    row.ending = Some(ending);
    save_documents(row, out);
    true
}

fn document_row<'a>(d: &'a mut Domain, name: &Name, work: u64, confirmed: Option<Commit>) -> Option<&'a mut Documents> {
    let (repository, reference) = reference(name)?;
    if !d.documents.contains_key(&work)
        && d.documents
            .insert(
                work,
                Documents {
                    work,
                    repository,
                    reference: reference.clone(),
                    head: None,
                    saved: None,
                    source: None,
                    unsaved_holding: None,
                    ending: None,
                },
            )
            .is_err()
    {
        return None;
    }
    let row = d.documents.get_mut(&work).expect("kept documents record");
    if row.repository != repository || row.reference != reference {
        return None;
    }
    if let Some(commit) = confirmed {
        row.head = Some(commit);
        row.source = None;
    }
    Some(row)
}

fn save_documents(row: &Documents, out: &mut Queue<Request>) {
    out.push(Request::Save { record: Stored::Documents(row.clone()), read_afresh: None, release: None });
}

fn matches_reported_failure(outcome: &CopyLanding) -> bool {
    match outcome {
        CopyLanding::Failed | CopyLanding::Explained(_) => true,
        CopyLanding::Conflicted { .. }
        | CopyLanding::Landed { .. }
        | CopyLanding::Moved
        | CopyLanding::Refused
        | CopyLanding::Unchanged => false,
    }
}

fn successful(outcome: &CopyLanding) -> bool {
    match outcome {
        CopyLanding::Landed { .. } | CopyLanding::Unchanged => true,
        CopyLanding::Conflicted { .. }
        | CopyLanding::Moved
        | CopyLanding::Failed
        | CopyLanding::Explained(_)
        | CopyLanding::Refused => false,
    }
}

fn failure_words(outcome: &CopyLanding) -> Option<&[u8]> {
    match outcome {
        CopyLanding::Moved => Some(b"their ref moved outside temper"),
        CopyLanding::Failed => Some(b"the push failed"),
        CopyLanding::Explained(failure) if !failure.diagnostic.output.is_empty() => Some(&failure.diagnostic.output),
        CopyLanding::Explained(failure) => Some(match failure.reason {
            CopyPushReason::MissingRepository => b"the repository is missing",
            CopyPushReason::MissingBranch => b"the ref is missing",
            CopyPushReason::MissingCommit => b"the commit is missing",
            CopyPushReason::Refused => b"the push was refused",
            CopyPushReason::Unreachable => b"the forge is unreachable",
            CopyPushReason::Broken => b"the git operation failed",
            CopyPushReason::TimedOut => b"the push timed out",
            CopyPushReason::Cancelled => b"the push was cancelled",
            CopyPushReason::Unavailable => b"the forge is unavailable",
            CopyPushReason::Busy => b"the forge is busy",
            CopyPushReason::TooLarge => b"the push is too large",
            CopyPushReason::Nothing => b"there was nothing to push",
            CopyPushReason::Unknown => b"the push failed",
        }),
        CopyLanding::Refused => Some(b"the save was refused"),
        CopyLanding::Landed { .. } | CopyLanding::Unchanged | CopyLanding::Conflicted { .. } => None,
    }
}

pub(in crate::domain) fn erase(d: &mut Domain, work: u64, out: &mut Queue<Request>) -> bool {
    copy_holdings::settle(d, work, CopyHoldingKind::Documents, out);
    let Some(row) = d.documents.remove(&work) else { return false };
    super::remove(d, &crate::tiers::name(row.repository, &row.reference), out);
    out.push(Request::Erase { key: Key::Documents { work } });
    true
}

pub(in crate::domain) fn erase_repository(d: &mut Domain, repository: Repository, out: &mut Queue<Request>) {
    let mut works = List::with_capacity(d.documents.len());
    for (&work, row) in &d.documents {
        if row.repository == repository {
            works.push(work).expect("one erasure per matching work");
        }
    }
    for work in works.into_boxed() {
        erase(d, work, out);
    }
}
