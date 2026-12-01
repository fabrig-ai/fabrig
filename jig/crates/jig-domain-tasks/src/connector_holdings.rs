//! Connector assignments and their numbered offers (jig/docs/design/domain/tasks/holdings.md, 2–5 and 8).
use crate::domain::{Domain, publish, record, task_mut};
use crate::{
    ConnectorHolding, Executor, Heard, HoldingEntry, HoldingEntryKind, HoldingRef, HoldingState, Limits, MessageKind,
    Party, Request, TaskRecord, Word,
};
use alloc::boxed::Box;
use jig_domain_contract::topics::HoldingNews;
use skein_lib::{Env, List, Queue, Wall, usize_of};

fn generation_for(row: &TaskRecord, connector: u16, subject: &[u8]) -> Option<u64> {
    for holding in &row.connector_holdings {
        if holding.connector == connector && &*holding.subject == subject {
            return Some(holding.generation);
        }
    }
    None
}

fn valid(subject: &[u8], line: &[u8]) -> bool {
    if !(1..=64).contains(&subject.len()) || !(1..=256).contains(&line.len()) {
        return false;
    }
    if !skein_lib::bytes::is_utf8(line) {
        return false;
    }
    for line_break in [b"\n".as_slice(), b"\r", b"\x0b", b"\x0c", b"\xc2\x85", b"\xe2\x80\xa8", b"\xe2\x80\xa9"] {
        if skein_lib::bytes::find(line, line_break).is_some() {
            return false;
        }
    }
    true
}

#[expect(clippy::too_many_arguments, reason = "the connector and the task name the holding on the port")]
pub(crate) fn start(
    domain: &mut Domain,
    env: &Env<Limits>,
    holder: u64,
    connector: u16,
    subject: Box<[u8]>,
    generation: u64,
    line: Box<[u8]>,
    out: &mut Queue<Request>,
) {
    let recipient = if domain.ready() { record(domain, holder) } else { None };
    if let Some(row) = recipient
        && let Executor::Agent { .. } = row.executor
    {
        let current = generation_for(row, connector, &subject);
        if let Some(current) = current
            && generation <= current
        {
            return;
        }
        if (row.connector_holdings.len() < usize_of(env.limits.inbox_messages) || current.is_some())
            && valid(&subject, &line)
        {
            let row = &mut task_mut(domain, holder).expect("admitted holder live").record;
            let mut kept = without(row, connector, &subject);
            let holding = HoldingRef::Connector { connector, subject: subject.clone(), generation };
            kept.push(ConnectorHolding {
                connector,
                subject,
                generation,
                line,
                entry: None,
                state: HoldingState::EMPTY,
            })
            .expect("one generation per subject within holding room");
            row.connector_holdings = kept.into_boxed();
            out.push(Request::HoldingEntriesDue {
                task: holder,
                entries: Box::new([HoldingEntry { holding, kind: HoldingEntryKind::Offer }]),
            });
            return;
        }
    }
    out.push(Request::HoldingNews { connector, holder, subject, generation, news: HoldingNews::Refused });
}

fn without(row: &mut TaskRecord, connector: u16, subject: &[u8]) -> List<ConnectorHolding> {
    let mut kept = List::uncapped();
    for holding in core::mem::replace(&mut row.connector_holdings, Box::new([])) {
        if holding.connector != connector || &*holding.subject != subject {
            kept.push(holding).expect("bounded retained holdings");
        }
    }
    kept
}

pub(crate) fn settle(
    domain: &mut Domain,
    env: &Env<Limits>,
    holder: u64,
    connector: u16,
    subject: &[u8],
    generation: u64,
    out: &mut Queue<Request>,
) {
    if !domain.ready() {
        return;
    }
    let Some(row) = task_mut(domain, holder) else { return };
    if generation_for(&row.record, connector, subject) == Some(generation) {
        row.record.connector_holdings = without(&mut row.record, connector, subject).into_boxed();
        publish(domain, env, holder, out);
    }
}

pub(crate) fn numbered(
    domain: &mut Domain,
    holder: u64,
    connector: u16,
    subject: &[u8],
    generation: u64,
    number: u64,
) -> Option<Word> {
    let row = &mut task_mut(domain, holder)?.record;
    for holding in &mut row.connector_holdings {
        if holding.connector == connector
            && &*holding.subject == subject
            && holding.generation == generation
            && holding.entry.is_none()
            && holding.state.heard.is_none()
        {
            holding.entry = Some(number);
            return Some(entry_word(holder, holding, number));
        }
    }
    None
}

pub(crate) fn project(row: &TaskRecord) -> Box<[Word]> {
    let mut entries = List::with_capacity(u32::try_from(row.connector_holdings.len()).expect("bounded holdings"));
    for holding in &row.connector_holdings {
        if let Some(number) = holding.entry {
            entries.push(entry_word(row.number, holding, number)).expect("at most one offer per holding");
        }
    }
    entries.into_boxed()
}

fn entry_word(holder: u64, holding: &ConnectorHolding, number: u64) -> Word {
    Word {
        number,
        from: Party::Task(holder),
        kind: MessageKind::Holding,
        words: skein_lib::bytes::concat(&[b"You hold ", &holding.subject, b": ", &holding.line]),
        at: Wall::EPOCH,
        hits: 1,
        eligible: true,
        each: false,
        passed: None,
    }
}

pub(crate) fn take(
    row: &mut TaskRecord,
    read: u64,
    outstanding: &[u64],
    attempt: u64,
    at: Wall,
    out: &mut Queue<Request>,
) {
    // As with question receipts, an unrepresentable attempt is unknown.
    let attempt = u32::try_from(attempt).unwrap_or(0);
    for holding in &mut row.connector_holdings {
        if let Some(entry) = holding.entry
            && crate::inbox::fence_takes(entry, read, Some(outstanding), &row.refused)
        {
            holding.entry = None;
            holding.state.heard = Some(Heard { attempt, at });
            holding.state.mark = Some(at);
            out.push(Request::HoldingNews {
                connector: holding.connector,
                holder: row.number,
                subject: holding.subject.clone(),
                generation: holding.generation,
                news: HoldingNews::Heard { attempt, at },
            });
        }
    }
}

pub(crate) fn end(row: &mut TaskRecord, out: &mut Queue<Request>) {
    for holding in core::mem::replace(&mut row.connector_holdings, Box::new([])) {
        out.push(Request::HoldingNews {
            connector: holding.connector,
            holder: row.number,
            subject: holding.subject,
            generation: holding.generation,
            news: HoldingNews::Ended,
        });
    }
}
