//! Temper-owned loads of durable rows outside the working set (temper/docs/design/domain/root.md, 7).

use crate::boundary::{Read, Request, TaskFactsRead, Work};
use crate::domain::Domain;
use crate::store_route::request_load;
use crate::{CoreRange, Decision, Delivery, Key, Limits, Range, Record, domain::emit, loads};
use alloc::boxed::Box;
use jig_domain_contract::{Up, requests};
use jig_domain_tasks as tasks;
use skein_lib::{Env, Id, List, Queue, ReplyTo, Token};

/// What a live load waiter reads, if it still reads anything.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Waiting {
    ChangeDelegate,
    LandHolder,
    History,
    TaskFacts,
    GoalWords,
    SettingsNote,
    Document,
    CloserReport,
    Remember,
    Parts,
}

pub(crate) fn waiting(domain: &Domain, waiter: Token) -> Option<Waiting> {
    match domain.archive_reads.get(Id::from_token(waiter))? {
        Some(Read::ChangeDelegate { .. }) => Some(Waiting::ChangeDelegate),
        Some(Read::LandHolder(_)) => Some(Waiting::LandHolder),
        Some(Read::History { .. }) => Some(Waiting::History),
        Some(Read::TaskFacts(_)) => Some(Waiting::TaskFacts),
        Some(Read::GoalWords(_)) => Some(Waiting::GoalWords),
        Some(Read::SettingsNote { .. }) => Some(Waiting::SettingsNote),
        Some(Read::Document(_)) => Some(Waiting::Document),
        Some(Read::CloserReport(_)) => Some(Waiting::CloserReport),
        Some(Read::Parts(_)) => Some(Waiting::Parts),
        Some(Read::Remember(_)) => Some(Waiting::Remember),
        None => None,
    }
}

/// Free a reserved read slot the core no longer needs.
pub(crate) fn retire_read(domain: &mut Domain, waiter: Token) {
    if take_read(domain, waiter).is_some() {
        domain.archive_reads.retire(Id::from_token(waiter));
    }
}

pub(crate) fn note_failed(domain: &mut Domain, waiter: Token) {
    if waiting(domain, waiter) == Some(Waiting::CloserReport) {
        crate::route::forge_route::goal_report::failed(domain, waiter);
        return;
    }
    if waiting(domain, waiter) == Some(Waiting::Remember) {
        crate::route::remember::failed(domain, waiter);
        return;
    }
    if let Some(Some(Read::SettingsNote { to, .. })) = domain.archive_reads.get(Id::from_token(waiter)) {
        let to = *to;
        retire_read(domain, waiter);
        crate::route::host_route::note_refused(domain, ReplyTo::new(to), b"settings note could not be loaded");
    }
}

pub(crate) fn settings_note_loaded(
    domain: &mut Domain,
    env: &Env<Limits>,
    waiter: Token,
    rows: Box<[Record]>,
    next: Option<Key>,
    cut: Option<loads::Cut>,
) {
    let Some(Read::SettingsNote { to, call }) = take_read(domain, waiter) else { unreachable!("settings note waiter") };
    domain.archive_reads.retire(Id::from_token(waiter));
    crate::route::host_route::settings_note_loaded(
        domain,
        env,
        ReplyTo::new(to),
        *call,
        rows,
        next.is_some() || cut.is_some(),
    );
}

/// Coalesce archive reads by task across changes and decided documents.
pub(crate) fn task_facts(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    task: u64,
    decided: Option<Token>,
) {
    let mut pending = None;
    for (id, read) in &domain.archive_reads {
        if let Some(Read::TaskFacts(read)) = read
            && read.task == task
        {
            pending = Some(id);
            break;
        }
    }
    if let Some(id) = pending {
        let Some(Some(Read::TaskFacts(read))) = domain.archive_reads.get_mut(id) else {
            unreachable!("known task facts waiter")
        };
        wait_for_facts(read, decided);
        return;
    }
    let mut read = TaskFactsRead { task, changes: false, decided: List::with_capacity(domain.limits.people.projects) };
    wait_for_facts(&mut read, decided);
    match domain.archive_reads.insert(Some(Read::TaskFacts(read))) {
        Ok(waiter) => emit(
            decision,
            &env.limits,
            Delivery::Load { waiter: waiter.token(), range: Range::Core(CoreRange::TaskResult { task }), after: None },
        ),
        Err(refused) => {
            let Some(Read::TaskFacts(read)) = refused else { unreachable!("refused task facts waiter") };
            domain.work.push(Work::TaskFactsLoaded { read, row: None });
        }
    }
}

fn wait_for_facts(read: &mut TaskFactsRead, decided: Option<Token>) {
    if let Some(subject) = decided {
        if !read.decided.as_slice().contains(&subject) {
            read.decided.push(subject).expect("one decided subject per project");
        }
    } else {
        read.changes = true;
    }
}

pub(crate) fn task_facts_loaded(domain: &mut Domain, waiter: Token, rows: Option<Box<[Record]>>) {
    let Some(Read::TaskFacts(read)) = take_read(domain, waiter) else { return };
    domain.archive_reads.retire(Id::from_token(waiter));
    let mut row = None;
    if let Some(rows) = rows
        && rows.len() == 1
        && let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(ended)))) = rows.into_iter().next()
    {
        row = Some(ended);
    }
    domain.work.push(Work::TaskFactsLoaded { read, row });
}

pub(crate) fn task_facts_ready(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    read: TaskFactsRead,
    row: Option<Box<tasks::TaskRecord>>,
) {
    if !read.decided.is_empty() {
        domain.decided.loaded(&crate::core_limits(&domain.limits), read.task, row.as_deref());
        crate::route::forge_up(domain, Up::Requests(requests::Up::Marked { subjects: read.decided }));
    }
    if read.changes {
        crate::changes_from::loaded(domain, env, decision, read.task, row);
    }
}

pub(crate) fn take_read(domain: &mut Domain, waiter: Token) -> Option<Read> {
    let entry = domain.archive_reads.get_mut(Id::from_token(waiter))?;
    entry.take()
}

pub(crate) fn goal_failed(domain: &mut Domain, waiter: Token) {
    let Some(Read::GoalWords(read)) = take_read(domain, waiter) else { return };
    domain.archive_reads.retire(Id::from_token(waiter));
    domain.work.push(Work::Engine(jig_domain_core::Event::Hosting(jig_domain_core::engine::host::Hosting::Decided {
        to: ReplyTo::new(read.to),
        key: read.key,
        part: jig_domain_core::CallPart::DelegationRefused(tasks::Problem::new(None, tasks::Refusal::Read)),
    })));
}

pub(crate) fn goal_loaded(domain: &mut Domain, waiter: Token, rows: Box<[Record]>, out: &mut Queue<Request>) {
    let Some(Some(Read::GoalWords(read))) = domain.archive_reads.get_mut(Id::from_token(waiter)) else { return };
    if rows.len() != 1 {
        goal_failed(domain, waiter);
        return;
    }
    let row = rows.into_iter().next().expect("one requested activity line");
    let Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Activity(line))) = row else {
        goal_failed(domain, waiter);
        return;
    };
    let mut found = false;
    match line.line {
        tasks::Line::Words { by, words, .. } => {
            if by == tasks::Party::Person(read.person) {
                read.person_words = words;
                found = true;
            }
        }
        tasks::Line::Heard(_)
        | tasks::Line::Notified { .. }
        | tasks::Line::RunBegan { .. }
        | tasks::Line::RunEnded { .. }
        | tasks::Line::Turn { .. }
        | tasks::Line::Decided { .. }
        | tasks::Line::Milestone { .. }
        | tasks::Line::NowWritten { .. }
        | tasks::Line::Stood { .. }
        | tasks::Line::TalkOpened { .. }
        | tasks::Line::TalkEnded { .. }
        | tasks::Line::SessionEnded { .. }
        | tasks::Line::Kept { .. } => {}
    }
    read.position = read.position.checked_sub(1).expect("positive requested activity position");
    if found || read.position == 0 {
        let Some(Read::GoalWords(read)) = take_read(domain, waiter) else { unreachable!("completed goal words") };
        domain.archive_reads.retire(Id::from_token(waiter));
        domain.work.push(Work::AgreedGoal(read));
    } else {
        let range = Range::Core(CoreRange::RequesterWord { task: read.key.task, position: read.position });
        request_load(domain, waiter, range, None, out);
    }
}

pub(crate) fn history_failed(domain: &mut Domain, waiter: Token) {
    let Some(Read::History { load, .. }) = take_read(domain, waiter) else { return };
    domain.archive_reads.retire(Id::from_token(waiter));
    domain.work.push(Work::Forge(temper_engine_domain_forge::Event::HistoryUnloaded { load }));
}

pub(crate) fn history_loaded(
    domain: &mut Domain,
    waiter: Token,
    rows: Box<[Record]>,
    next: Option<Key>,
    cut: Option<loads::Cut>,
) {
    if cut.is_some() {
        history_failed(domain, waiter);
        return;
    }
    let mut stored = List::with_capacity(u32::try_from(rows.len()).expect("bounded history page"));
    for row in rows {
        let Record::Forge { row: record } = row else {
            history_failed(domain, waiter);
            return;
        };
        stored.push(*record).expect("one stored row per page row");
    }
    let next = match next {
        Some(Key::Forge(key)) => Some(key),
        Some(Key::Core(_) | Key::Wires | Key::Opening(_)) => {
            history_failed(domain, waiter);
            return;
        }
        None => None,
    };
    let Some(Read::History { load, .. }) = take_read(domain, waiter) else { return };
    domain.archive_reads.retire(Id::from_token(waiter));
    domain.work.push(Work::Forge(temper_engine_domain_forge::Event::HistoryLoaded {
        load,
        rows: stored.into_boxed(),
        next,
    }));
}
