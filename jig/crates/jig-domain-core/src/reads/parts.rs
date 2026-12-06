//! Per-answer connector asks and held load slots (jig/docs/design/domain/engine/views.md, 2).
//! A read's Pending owns its page; a watch also waits there, keeping the views child Making.

use super::{Answer, Destination, EndedGroup, Pending, Range, Scope, TaskPage, Why};
use crate::engine::{Request, store};
use crate::{Core, Limits, MadePart, Output, PartAsk, PartFailure, PartsAsk, RowPart, documents};
use alloc::{boxed::Box, vec::IntoIter};
use jig_domain_contract::{self as contract, parts::TaskFacts};
use skein_lib::{Env, List, Map, Queue, Token};

mod delegate_lines;
pub(super) mod facts;
pub(crate) mod goal;
mod history;
pub(crate) mod origin;
pub(crate) mod retry;
#[cfg(test)]
mod tests;

pub(crate) fn assert_kinds(kinds: &[documents::parts::PartKind], connectors: &[u16]) {
    for (index, kind) in kinds.iter().enumerate() {
        assert!(connectors.contains(&kind.connector), "part kinds name configured connectors");
        for previous in kinds.iter().take(index) {
            assert!(
                (kind.owner, kind.kind) != (previous.owner, previous.kind),
                "part kinds have unique owner/kind keys"
            );
        }
    }
}

#[derive(Hash, Debug)]
struct Slot {
    at: u32,
    kind: PartAsk,
    bytes: u32,
}

#[derive(Hash, Debug)]
pub(super) struct Making {
    waiting: Map<u16, List<Slot>>,
    next: Option<documents::Cursor>,
    live_tail: Option<[u8; 32]>,
    inbox: Option<InboxMaking>,
    facts: List<TaskFacts>,
    history: history::Pending,
}

impl Making {
    pub(crate) const fn reading_origin(&self) -> bool {
        self.history.origin.is_some()
    }
}

#[derive(Hash, Debug)]
struct InboxMaking {
    document: Box<documents::Inbox>,
    live_slots: List<u32>,
}

fn prepare(core: &Core, asks: &List<PartAsk>, page: &mut TaskPage) -> Making {
    initialize(&mut page.live, asks.len());
    let has_ended = match &mut page.ended {
        EndedGroup::Rows { rows, .. } => {
            initialize(rows, asks.len());
            !rows.is_empty()
        }
        EndedGroup::None => false,
    };
    let waiting = plan(core, asks, has_ended || !page.live.is_empty());
    Making {
        waiting,
        next: None,
        live_tail: None,
        inbox: None,
        facts: List::with_capacity(0),
        history: history::Pending::new(),
    }
}

fn plan(core: &Core, asks: &List<PartAsk>, has_rows: bool) -> Map<u16, List<Slot>> {
    let mut waiting: Map<u16, List<Slot>> = Map::with_capacity(asks.len());
    if !has_rows {
        return waiting;
    }
    for (at, ask) in asks.iter().enumerate() {
        if let Some(kind) = declared(core, ask) {
            if !waiting.contains_key(&kind.connector) {
                waiting.insert(kind.connector, List::with_capacity(asks.len())).expect("one ask per connector");
            }
            waiting
                .get_mut(&kind.connector)
                .expect("declared connector")
                .push(Slot { at: u32::try_from(at).expect("bounded parts"), kind: *ask, bytes: kind.bytes })
                .expect("query kind slots");
        }
    }
    waiting
}

fn declared(core: &Core, ask: &PartAsk) -> Option<documents::parts::PartKind> {
    for kind in core.config.part_kinds() {
        if (kind.owner, kind.kind) == (ask.owner, ask.kind) {
            return Some(*kind);
        }
    }
    None
}

fn initialize(rows: &mut List<documents::TaskLine>, kinds: u32) {
    for row in rows.iter_mut() {
        row.parts = slots(kinds, RowPart::Unknown);
    }
}

fn slots(kinds: u32, value: RowPart) -> List<RowPart> {
    let mut parts = List::with_capacity(kinds);
    for _ in 0..kinds {
        parts.push(value.clone()).expect("one slot per requested part");
    }
    parts
}

fn emit(core: &Core, name: Token, making: &mut Making) -> Queue<Output> {
    let pending = core.loads.read(name).expect("making answer");
    let page = pending.tasks.as_ref().expect("making page");
    let ended = match &page.ended {
        EndedGroup::Rows { rows, .. } => rows.as_slice(),
        EndedGroup::None => &[],
    };
    let row_count = page
        .live
        .len()
        .checked_add(u32::try_from(ended.len()).expect("bounded ended rows"))
        .expect("two bounded groups");
    let mut out = Queue::uncapped();
    for (connector, slots) in &making.waiting {
        let mut kinds = List::with_capacity(slots.len());
        for slot in slots {
            kinds.push(slot.kind).expect("connector kinds");
        }
        let mut rows = List::with_capacity(row_count);
        for row in page.live.iter().chain(ended.iter()) {
            rows.push(row.clone()).expect("answer rows");
        }
        out.push(Output::Port(Request::Ask(
            contract::Connector(*connector),
            contract::Ask::Parts(contract::parts::Ask::Lines(PartsAsk {
                token: name,
                party: pending.party,
                kinds,
                rows,
                facts: making.facts.clone(),
            })),
        )));
    }
    // Only the asks carry these lines and inbox facts. The making need
    // not keep another copy after handing them to the connectors.
    for facts in making.facts.iter_mut() {
        facts.delegate_lines = List::with_capacity(0);
        facts.question = None;
    }
    out
}

pub(super) fn loaded(
    core: &mut Core,
    env: &Env<Limits>,
    name: Token,
    mut page: Box<TaskPage>,
    retained: Map<u64, TaskFacts>,
) -> Queue<Output> {
    let pending = core.loads.read(name).expect("task read");
    let Scope::Tasks { query } = &pending.range.scope else { unreachable!("task query") };
    let making = prepare(core, &query.parts, &mut page);
    let pending = core.loads.read_mut(name).expect("task read");
    pending.tasks = Some(page);
    pending.parts = Some(making);
    start(core, env, name, retained)
}

fn start(core: &mut Core, env: &Env<Limits>, name: Token, mut retained: Map<u64, TaskFacts>) -> Queue<Output> {
    let pending = core.loads.read(name).expect("part read");
    let making = pending.parts.as_ref().expect("making parts");
    if making.waiting.is_empty() && !pending.application_read() {
        return finish(core, env, name);
    }
    let page = pending.tasks.as_ref().expect("part rows");
    let mut rows = List::uncapped();
    let mut origins = origin::Inputs::with_capacity(page.live.len());
    let mut unread_origins = Map::with_capacity(page.live.len());
    let join_origin = if let Scope::Tasks { query } = &pending.range.scope {
        !making.waiting.is_empty() && query.work_roots
    } else {
        false
    };
    for (at, line) in page.live.iter().enumerate() {
        let task = core.tasks.task(line.chip.number);
        // A loaded page's live group was made in an earlier decision. If that
        // row ended while loading, keep its line rather than looking through it.
        let mut facts = match task {
            Some(task) if task.project == line.project => facts::task(core, &env.limits, task),
            Some(_) | None => facts::from_line(core, &env.limits, line),
        };
        if line.chip.number == line.work
            && facts.root.is_some()
            && let Some(recipes) = core.work(line.work)
            && let Some(origin) = &recipes.origin
            && origin.party == pending.party
        {
            facts.work_origin_title = Some(origin.title.clone());
            if join_origin {
                let source = origin::Source { task: origin.task, project: line.project, party: origin.party };
                match source.title(core, &mut origins) {
                    origin::Title::Known(Some(title)) => facts.work_origin_title = Some(title),
                    origin::Title::Known(None) => {}
                    origin::Title::Read => {
                        let _previous =
                            unread_origins.insert(line.chip.number, source).expect("one origin per live row");
                    }
                }
            }
        }
        if let Some(inbox) = &making.inbox {
            let at = u32::try_from(at).expect("bounded live rows");
            let slot = *inbox.live_slots.get(at).expect("one need slot per live row");
            let need = inbox.document.needs.get(slot).expect("live need slot");
            facts.question = facts::question(core, &env.limits, line, need.object);
        }
        rows.push(facts).expect("bounded live rows");
    }
    if let EndedGroup::Rows { rows: lines, .. } = &page.ended {
        for line in lines {
            let facts = match retained.remove(&line.chip.number) {
                Some(facts) => facts,
                None => facts::from_line(core, &env.limits, line),
            };
            rows.push(facts).expect("bounded ended rows");
        }
    }
    if let Destination::Watch(watcher) = pending.destination {
        let binding = core.flights.watch_binding_mut(watcher).expect("making watch");
        binding.goal_inputs = goal::watch_inputs(&rows);
        binding.work_origins = origins;
    }
    let mut making = core.loads.read_mut(name).expect("part read").parts.take().expect("making parts");
    making.facts = rows;
    making.history.unread_origins = unread_origins;
    history::advance(core, env, name, making, None)
}

impl Making {
    pub(super) fn awaiting_store(&self) -> bool {
        self.history.range.is_some() || self.reading_origin()
    }
}

pub(super) fn history_loaded(core: &mut Core, env: &Env<Limits>, name: Token, result: store::Answer) -> Queue<Output> {
    history::loaded(core, env, name, result)
}

#[expect(clippy::too_many_arguments, reason = "the live page and its original request share one admission")]
pub(super) fn read(
    core: &mut Core,
    env: &Env<Limits>,
    destination: Destination,
    sign_in: u64,
    party: u64,
    read: super::Read,
    mut page: Box<TaskPage>,
    admission: super::Admission,
) -> Queue<Output> {
    let super::Read::Tasks { query, .. } = &read else { unreachable!("task page") };
    let making = prepare(core, &query.parts, &mut page);
    if making.waiting.is_empty() && !destination.application_read() {
        return super::answer(destination, Answer::Tasks(page));
    }
    let Some(slot) = admission.slot(core) else {
        return super::admission::wait_for(core, destination, sign_in, party, read);
    };
    let pending = Pending {
        destination,
        sign_in,
        party,
        range: range(env, party, query.clone()),
        tasks: Some(page),
        parts: Some(making),
        timeline: None,
    };
    let name = slot.insert(core, pending);
    start(core, env, name, Map::uncapped())
}

fn range(env: &Env<Limits>, party: u64, query: documents::TaskQuery) -> Range {
    Range {
        party,
        scope: Scope::Tasks { query },
        after: None,
        backwards: false,
        rows: env.limits.documents.rows,
        bytes: env.limits.load_bytes,
    }
}

pub(crate) fn watch(core: &mut Core, env: &Env<Limits>, watcher: Token, lines: documents::Lines) -> Queue<Output> {
    let documents::Lines { query, lines, next, ended_mark, live_tail } = lines;
    let mut page = Box::new(TaskPage { live: lines, live_next: None, ended: EndedGroup::None, ended_mark });
    let mut making = prepare(core, &query.parts, &mut page);
    making.next = next;
    making.live_tail = live_tail;
    watch_page(core, env, watcher, Scope::Tasks { query }, page, making)
}

pub(crate) fn inbox_rows(core: &Core, limits: &Limits, asks: &List<PartAsk>) -> Option<u32> {
    if asks.len() > 4 {
        return None;
    }
    let mut extra = 0_u64;
    for ask in asks {
        if let Some(kind) = declared(core, ask) {
            extra = extra.checked_add(extra_inbox_bytes(kind.bytes))?;
        }
    }
    documents::inbox_rows_with_parts(limits, extra)
}

pub(crate) fn inbox_fits(limits: &Limits, kinds: &[documents::parts::PartKind]) -> bool {
    let mut largest = 0;
    for kind in kinds {
        largest = largest.max(extra_inbox_bytes(kind.bytes));
    }
    // An ask may name the same kind more than once.
    documents::inbox_rows_with_parts(limits, largest.checked_mul(4).expect("four u32 part bounds fit u64")).is_some()
}

fn extra_inbox_bytes(bytes: u32) -> u64 {
    // RowPart::Value, a family owner, version, and byte length.
    let size = 12_u64.saturating_add(u64::from(bytes));
    size.saturating_sub(documents::INBOX_NOT_SERVED_BYTES)
}

pub(crate) fn inbox(
    core: &mut Core,
    env: &Env<Limits>,
    watcher: Token,
    mut document: documents::Inbox,
) -> Queue<Output> {
    let binding = core.flights.watch_binding(watcher).expect("making inbox watch");
    let subject = core.watches.subject(binding.subject).expect("bound inbox subject");
    let documents::Subject::Inbox { project, parts, .. } = subject else { unreachable!("inbox subject") };
    let filter = super::Filter { project: *project, goal: None };
    let mut live = List::with_capacity(document.needs.len());
    let mut live_slots = List::with_capacity(document.needs.len());
    let mut need_tasks = List::with_capacity(document.needs.len());
    for (index, need) in document.needs.iter_mut().enumerate() {
        let chip = match &need.task {
            documents::TaskLink::Live(chip) => chip,
            documents::TaskLink::Retained { .. } | documents::TaskLink::Stored { .. } => {
                need.parts = slots(parts.len(), RowPart::Nothing);
                continue;
            }
        };
        let task = core.tasks.task(chip.number).expect("live inbox link");
        need_tasks.push(task.number).expect("one task per need");
        if let Ok(mut line) = documents::task_line(core, &env.limits, binding.party, task, None) {
            line.parts = slots(parts.len(), RowPart::Unknown);
            live.push(line).expect("one line per need");
            live_slots.push(u32::try_from(index).expect("bounded inbox needs")).expect("one slot per live line");
        } else {
            need.parts = slots(parts.len(), RowPart::Unknown);
            for (index, ask) in parts.iter().enumerate() {
                if declared(core, ask).is_some() {
                    let index = u32::try_from(index).expect("bounded inbox parts");
                    *need.parts.get_mut(index).expect("one slot per part") = RowPart::Failed(PartFailure::Unreadable);
                }
            }
        }
    }
    let making = Making {
        waiting: plan(core, parts, !live.is_empty()),
        next: None,
        live_tail: None,
        inbox: Some(InboxMaking { document: Box::new(document), live_slots }),
        facts: List::with_capacity(0),
        history: history::Pending::new(),
    };
    core.flights.watch_binding_mut(watcher).expect("making inbox watch").inbox_needs = need_tasks;
    let page = Box::new(TaskPage { live, live_next: None, ended: EndedGroup::None, ended_mark: 0 });
    watch_page(core, env, watcher, Scope::Inbox { group: super::Group::Needs, filter }, page, making)
}

fn watch_page(
    core: &mut Core,
    env: &Env<Limits>,
    watcher: Token,
    scope: Scope,
    mut page: Box<TaskPage>,
    making: Making,
) -> Queue<Output> {
    core.watches.unmark_watch(watcher);
    let binding = core.flights.watch_binding_mut(watcher).expect("making watch");
    binding.parts = retry::Wait::None;
    binding.goal_inputs = Map::uncapped();
    binding.work_origins = Map::uncapped();
    let (party, sign_in) = (binding.party, binding.sign_in);
    if making.waiting.is_empty() || !core.loads.accepts_new_read() {
        if !making.waiting.is_empty() {
            retry::slots(core, watcher);
        }
        for row in page.live.iter_mut() {
            for (_, slots) in &making.waiting {
                for slot in slots {
                    *row.parts.get_mut(slot.at).expect("requested slot") = RowPart::Failed(PartFailure::Busy);
                }
            }
        }
        let document = watch_document(scope, page, making);
        return crate::routing::view::routes::parts_made(core, env, watcher, Ok(document));
    }
    let name = core
        .loads
        .insert_read(Pending {
            destination: Destination::Watch(watcher),
            sign_in,
            party,
            range: Range {
                scope,
                party,
                after: None,
                backwards: false,
                rows: env.limits.documents.rows,
                bytes: env.limits.load_bytes,
            },
            tasks: Some(page),
            parts: Some(making),
            timeline: None,
        })
        .expect("admitted watch part load slot");
    start(core, env, name, Map::uncapped())
}

fn watch_document(scope: Scope, page: Box<TaskPage>, making: Making) -> documents::Document {
    if let Some(mut inbox) = making.inbox {
        for (index, line) in inbox.live_slots.into_boxed().into_iter().zip(page.live.into_boxed()) {
            inbox.document.needs.get_mut(index).expect("live need slot").parts = line.parts;
        }
        return documents::Document::Inbox(*inbox.document);
    }
    let Scope::Tasks { query } = scope else { unreachable!("task query watch") };
    documents::Document::Lines(documents::Lines {
        query,
        lines: page.live,
        next: making.next,
        ended_mark: page.ended_mark,
        live_tail: making.live_tail,
    })
}

pub(crate) fn answered(
    core: &mut Core,
    env: &Env<Limits>,
    connector: u16,
    name: Token,
    parts: List<MadePart>,
) -> Queue<Output> {
    let Some(pending) = core.loads.read_mut(name) else { return Queue::uncapped() };
    let Some(making) = &mut pending.parts else { return Queue::uncapped() };
    if making.awaiting_store() {
        return Queue::uncapped();
    }
    let Some(slots) = making.waiting.remove(&connector) else { return Queue::uncapped() };
    let page = pending.tasks.as_mut().expect("making page");
    let rows = page
        .live
        .len()
        .checked_add(match &page.ended {
            EndedGroup::Rows { rows, .. } => rows.len(),
            EndedGroup::None => 0,
        })
        .expect("bounded groups");
    let valid = rows.checked_mul(slots.len()) == Some(parts.len());
    let busy = valid && part_busy(&parts);
    let watcher = match &pending.destination {
        Destination::Watch(watcher) => Some(*watcher),
        Destination::Read(_)
        | Destination::Output { .. }
        | Destination::Person { .. }
        | Destination::RevisionMetadata { .. }
        | Destination::ProjectProposal { .. }
        | Destination::Erase
        | Destination::Restore
        | Destination::Settings { .. }
        | Destination::Proposal { .. }
        | Destination::RunTask { .. }
        | Destination::Done => None,
    };
    let mut parts = parts.into_boxed().into_iter();
    fill(&mut page.live, &slots, &mut parts, valid);
    if let EndedGroup::Rows { rows, .. } = &mut page.ended {
        fill(rows, &slots, &mut parts, valid);
    }
    let ready = making.waiting.is_empty();
    if busy && let Some(watcher) = watcher {
        retry::connector(core, watcher, connector);
    }
    if ready { finish(core, env, name) } else { Queue::uncapped() }
}

fn part_busy(parts: &List<MadePart>) -> bool {
    for part in parts {
        match part {
            MadePart::Failed(PartFailure::Busy) => return true,
            MadePart::Made(_) | MadePart::Nothing | MadePart::Failed(_) => {}
        }
    }
    false
}

fn fill(rows: &mut List<documents::TaskLine>, slots: &List<Slot>, parts: &mut IntoIter<MadePart>, valid: bool) {
    for row in rows.iter_mut() {
        for slot in slots {
            let value = if valid {
                match parts.next().expect("validated part count") {
                    MadePart::Made(bytes) => {
                        if bytes.len() <= skein_lib::length::usize_of(slot.bytes) {
                            RowPart::Made(bytes)
                        } else {
                            RowPart::Failed(PartFailure::TooLarge)
                        }
                    }
                    MadePart::Failed(why) => RowPart::Failed(why),
                    MadePart::Nothing => RowPart::Nothing,
                }
            } else {
                RowPart::Failed(PartFailure::Unreadable)
            };
            *row.parts.get_mut(slot.at).expect("query slot") = value;
        }
    }
}

fn finish(core: &mut Core, env: &Env<Limits>, name: Token) -> Queue<Output> {
    let pending = core.loads.read_mut(name).expect("completed parts");
    let destination = core::mem::replace(&mut pending.destination, Destination::Done);
    let page = pending.tasks.take().expect("completed page");
    let making = pending.parts.take().expect("completed parts");
    let sign_in = pending.sign_in;
    let party = pending.party;
    let scope = pending.range.scope.clone();
    core.loads.retire(name);
    if let Destination::Watch(watcher) = destination {
        let document = if core.people.person(sign_in, env.now, env.wall) != Some(party) {
            Err(jig_domain_views::End::SignedOut)
        } else if let Some(why) = crate::routing::view::marks::watch_visibility(core, watcher) {
            Err(why)
        } else {
            Ok(watch_document(scope, page, making))
        };
        return crate::routing::view::routes::parts_made(core, env, watcher, document);
    }
    let Scope::Tasks { query } = &scope else { unreachable!("parts of task query reads") };
    let allowed = documents::task_query::admission(core, party, query).is_ok();
    if let Destination::Person { key, .. } = &destination
        && !core.current_proof(key.task, key.attempt)
    {
        return Queue::uncapped();
    }
    let invalid_person = if let Destination::Person { key, project, .. } = &destination {
        !super::person::valid(core, *key, *project, party)
    } else {
        false
    };
    let answer = if let Destination::Read(ref reply) = destination
        && let Some(why) = reply.refusal(core, env, sign_in, party)
    {
        Answer::None(why)
    } else if !allowed || invalid_person {
        Answer::None(Why::Unknown)
    } else {
        Answer::Tasks(page)
    };
    let facts = if destination.application_read()
        && let Answer::Tasks(_) = answer
    {
        Some(super::ApplicationFacts::Tasks(making.facts))
    } else {
        None
    };
    super::answer_with(destination, answer, facts)
}
