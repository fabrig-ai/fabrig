//! Durable copy holdings (temper/docs/design/domain/copies/holdings.md, 2–8).
use super::{Domain, Request, Stored, copy_branch};
use crate::findings::{HOLDING_RAISE_AFTER, holding_next_due};
use crate::{CopyHolding, CopyHoldingKind as Kind, CopyLanding, CopyRecord, Documents, FindingHolding, HoldingState};
use alloc::boxed::Box;
use jig_domain_contract::{
    Up,
    topics::{self, HoldingNews},
};
use skein_lib::{Queue, Wall, bytes};

use crate::findings::backstop::{copy_key, replace};

fn repair(row: &CopyRecord, change: u64) -> Option<&CopyHolding> {
    if row.change?.task != change {
        return None;
    }
    row.repair_holding.as_ref()
}

fn get(d: &Domain, task: u64, kind: Kind) -> Option<&CopyHolding> {
    match kind {
        Kind::Repair(change) => repair(d.copy(task)?, change),
        Kind::Documents => d.documents(task)?.unsaved_holding.as_ref(),
        Kind::SentFile(number) => d.waiting_files.get(&(task, number))?.holding.as_ref(),
    }
}

fn keep(d: &mut Domain, task: u64, kind: Kind, record: CopyHolding, out: &mut Queue<Request>) {
    let previous = copy_key(task, kind, get(d, task, kind));
    let next = copy_key(task, kind, Some(&record));
    match kind {
        Kind::Repair(change) => {
            let row = d.copies.get_mut(&task).expect("holding's copy exists");
            assert!(
                if let Some(link) = row.change { link.task == change } else { false },
                "holding names the linked change"
            );
            row.repair_holding = Some(record);
            copy_branch::save(row, out);
        }
        Kind::Documents => {
            let row = d.documents.get_mut(&task).expect("holding's documents exist");
            row.unsaved_holding = Some(record);
            out.push(Request::Save { record: Stored::Documents(row.clone()), read_afresh: None, release: None });
        }
        Kind::SentFile(number) => {
            let row = d.waiting_files.get_mut(&(task, number)).expect("the holding's sent file exists");
            row.holding = Some(record);
            out.push(Request::Save { record: Stored::WaitingFile(row.clone()), read_afresh: None, release: None });
        }
    }
    replace(d, previous, next);
}

fn offer(task: u64, kind: Kind, record: &CopyHolding, out: &mut Queue<Request>) {
    out.push(Request::Up(Up::Topics(topics::Up::Hold {
        task,
        subject: kind.subject(),
        generation: record.holding.generation,
        line: record.line.clone(),
        wakes: true,
    })));
}

pub(super) fn start(d: &mut Domain, task: u64, kind: Kind, since: Wall, words: &[u8], out: &mut Queue<Request>) {
    let generation = match get(d, task, kind) {
        Some(record) => record.holding.generation.checked_add(1).expect("holding generation room"),
        None => 1,
    };
    settle(d, task, kind, out);
    let line = line(words);
    let record = CopyHolding { holding: FindingHolding::started(generation, task, since), line };
    offer(task, kind, &record, out);
    keep(d, task, kind, record, out);
}

fn line(words: &[u8]) -> Box<[u8]> {
    let mut end = words.len();
    for breaker in [b"\n".as_slice(), b"\r", b"\x0b", b"\x0c", b"\xc2\x85", b"\xe2\x80\xa8", b"\xe2\x80\xa9"] {
        if let Some(at) = bytes::find(words, breaker) {
            end = end.min(at);
        }
    }
    let line = bytes::utf8_replaced(words.get(..end).expect("first line"));
    crate::text::fit(&line, 256, b"")
}

pub(super) fn retire(task: u64, kind: Kind, record: &mut CopyHolding, out: &mut Queue<Request>) -> bool {
    let Some((held, generation)) = record.holding.settle() else { return false };
    assert_eq!(task, held, "holding's record names its holder");
    out.push(Request::Up(Up::Topics(topics::Up::Settle { task, subject: kind.subject(), generation })));
    true
}

pub(super) fn settle(d: &mut Domain, task: u64, kind: Kind, out: &mut Queue<Request>) {
    let Some(mut record) = get(d, task, kind).cloned() else { return };
    if retire(task, kind, &mut record, out) {
        keep(d, task, kind, record, out);
    }
}

pub(super) fn closing_chat(d: &mut Domain, task: u64, out: &mut Queue<Request>) {
    if let Some(row) = d.copy(task)
        && let Some(link) = row.change
    {
        settle(d, task, Kind::Repair(link.task), out);
    }
}

impl Domain {
    /// A repair is no longer the chat's responsibility when either work starts closing.
    pub fn close_copy_holdings(&mut self, task: u64, out: &mut Queue<Request>) {
        closing_chat(self, task, out);
        if let Some(row) = self.change(task)
            && let Some(holder) = super::handed_holder(self, row)
        {
            settle(self, holder, Kind::Repair(task), out);
        }
    }
}

fn repair_key(row: &CopyRecord) -> Option<(Wall, crate::HoldingOwner)> {
    copy_key(row.task, Kind::Repair(row.change?.task), row.repair_holding.as_ref())
}

pub(super) fn restore_copy(d: &mut Domain, task: u64, previous: Option<&CopyRecord>) {
    let previous = if let Some(row) = previous { repair_key(row) } else { None };
    let next = repair_key(d.copy(task).expect("restored copy"));
    replace(d, previous, next);
}

pub(super) fn restore_documents(d: &mut Domain, task: u64, previous: Option<&Documents>) {
    let previous =
        if let Some(row) = previous { copy_key(task, Kind::Documents, row.unsaved_holding.as_ref()) } else { None };
    let next = copy_key(task, Kind::Documents, d.documents(task).expect("restored documents").unsaved_holding.as_ref());
    replace(d, previous, next);
}

impl Domain {
    /// A due copy holding retries its original offer or joins the holder's signal.
    pub fn copy_holding_due(&mut self, task: u64, kind: Kind, now: Wall, out: &mut Queue<Request>) -> Option<Wall> {
        let mut record = get(self, task, kind)?.clone();
        let due = record.holding.due?;
        if due > now {
            return None;
        }
        let mut signal = None;
        if now.as_nanos().saturating_sub(record.holding.since.as_nanos()) >= HOLDING_RAISE_AFTER {
            record.holding.due = None;
            record.holding.raised = true;
        } else {
            match record.holding.state {
                HoldingState::Blocked => {
                    record.holding.state = HoldingState::Delivered;
                    offer(task, kind, &record, out);
                }
                HoldingState::Delivered => signal = Some(record.holding.since),
                HoldingState::Heard { .. } | HoldingState::Deferred { .. } | HoldingState::Settled => return None,
            }
            record.holding.due = Some(holding_next_due(now));
        }
        keep(self, task, kind, record, out);
        signal
    }

    /// The task's end has no connector notice for a refused offer.
    pub fn copy_holder_ended(&mut self, task: u64, out: &mut Queue<Request>) {
        closing_chat(self, task, out);
        settle(self, task, Kind::Documents, out);
    }

    /// A late notice names only its kept holder and generation, never a successor.
    pub fn copy_holding_notice(
        &mut self,
        task: u64,
        kind: Kind,
        generation: u64,
        news: HoldingNews,
        out: &mut Queue<Request>,
    ) {
        let Some(mut record) = get(self, task, kind).cloned() else { return };
        let holding = &mut record.holding;
        if holding.holder != Some(task) || holding.generation != generation || holding.state == HoldingState::Settled {
            return;
        }
        if news == HoldingNews::Ended {
            let _retired = holding.settle();
        } else if !holding.notice(news) {
            return;
        }
        if kind == Kind::Documents
            && holding.was_heard()
            && let Some(save) = &self.documents(task).expect("kept documents holding").saved
            && save.outcome == CopyLanding::Moved
        {
            retire(task, kind, &mut record, out);
        }
        keep(self, task, kind, record, out);
    }
}
