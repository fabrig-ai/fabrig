//! Task output reads (`jig/docs/design/client/domain/contract/output.md`, 3 and 4).
//! A retained owner and its output share a read slot, but each load has its own reply name.
use super::{
    Answer, Cursor, Destination, OutputFrom, OutputPage, Pending, ProcessPage, Range, Read, ReadTo, Scope, Why,
    admission, terminal,
};
use crate::{
    Core, Key, Limits, Output, OutputRecord, Record,
    engine::store::{self, OutputAnswer, OutputRead},
    loads,
};
use alloc::boxed::Box;
use jig_domain_link::OutputPart;
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Queue, Token};

pub(super) struct Ask {
    pub(super) original: Read,
    pub(super) read: Result<OutputRead, Why>,
}

pub(super) fn processes(task: u64, cursor: Option<&Cursor>) -> Result<OutputRead, Why> {
    let after = match cursor {
        None => None,
        Some(Cursor::Processes { task: owner, attempt, process }) if *owner == task => Some((*attempt, *process)),
        Some(
            Cursor::Processes { .. }
            | Cursor::Output { .. }
            | Cursor::Live { .. }
            | Cursor::Store { .. }
            | Cursor::Waits { .. },
        ) => return Err(Why::Malformed),
    };
    Ok(OutputRead::Processes { task, after })
}

pub(super) fn page(task: u64, attempt: u64, process: u32, from: &OutputFrom) -> Result<OutputRead, Why> {
    let (backwards, cursor) = match from {
        OutputFrom::Start => (false, None),
        OutputFrom::End => (true, None),
        OutputFrom::After(cursor) => (false, Some(cursor)),
        OutputFrom::Before(cursor) => (true, Some(cursor)),
    };
    let after = match cursor {
        None => None,
        Some(Cursor::Output { task: owner, attempt: run, process: number, at })
            if *owner == task && *run == attempt && *number == process =>
        {
            Some(*at)
        }
        Some(
            Cursor::Output { .. }
            | Cursor::Processes { .. }
            | Cursor::Live { .. }
            | Cursor::Store { .. }
            | Cursor::Waits { .. },
        ) => return Err(Why::Malformed),
    };
    Ok(OutputRead::Page { task, attempt, process, backwards, after })
}

pub(super) fn start(
    core: &mut Core,
    env: &Env<Limits>,
    reply: ReadTo,
    sign_in: u64,
    party: u64,
    ask: Ask,
    admission: admission::Admission,
) -> Queue<Output> {
    let read = match ask.read {
        Ok(read) => read,
        Err(why) => return terminal(reply, Answer::None(why)),
    };
    let task = read.task();
    let project = match core.tasks.task(task) {
        Some(row) if !visible(core, party, row.project) => return terminal(reply, Answer::None(Why::Unknown)),
        Some(row) => match row.phase {
            tasks::Phase::Ended(_) => None,
            tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Closing(_) | tasks::Phase::Held { .. } => {
                Some(row.project)
            }
        },
        None => None,
    };
    let Some(slot) = admission.slot(core) else {
        return admission::wait_for(core, Destination::Read(reply), sign_in, party, ask.original);
    };
    let rows = env.limits.documents.rows;
    let bytes = env.limits.load_bytes;
    let load = slot.insert(
        core,
        Pending {
            destination: Destination::Output { reply, read, project },
            sign_in,
            party,
            range: Range { party, scope: Scope::Task { task }, after: None, backwards: false, rows, bytes },
            tasks: None,
            parts: None,
            timeline: None,
        },
    );
    let range = match project {
        Some(_) => store::Range::Output { read, rows, bytes },
        None => store::Range::Record(Key::Tasks(tasks::Key::Ended(task))),
    };
    demand(load, range)
}

fn visible(core: &Core, party: u64, project: u32) -> bool {
    core.open_project(project) && core.people.role(party, project).is_some()
}

fn demand(load: Token, range: store::Range) -> Queue<Output> {
    let mut out = Queue::uncapped();
    out.push(loads::held(load, range));
    out
}

pub(super) fn loaded(
    core: &mut Core,
    load: Token,
    read: OutputRead,
    project: Option<u32>,
    refusal: Option<Why>,
    result: store::Answer,
) -> Queue<Output> {
    let pending = core.loads.read(load).expect("output read owns its load");
    let answer = if let Some(why) = refusal {
        Answer::None(why)
    } else if let Some(project) = project {
        if visible(core, pending.party, project) { from_store(read, result) } else { Answer::None(Why::Unknown) }
    } else {
        let rows = pending.range.rows;
        let bytes = pending.range.bytes;
        match retained_project(core, pending.party, read.task(), bytes, result) {
            Ok(project) => {
                let pending = core.loads.read_mut(load).expect("output read owns its owner load");
                match &mut pending.destination {
                    Destination::Output { project: checked, .. } => *checked = Some(project),
                    Destination::Read(_)
                    | Destination::Person { .. }
                    | Destination::RevisionMetadata { .. }
                    | Destination::ProjectProposal { .. }
                    | Destination::Watch(_)
                    | Destination::Erase
                    | Destination::Restore
                    | Destination::Settings { .. }
                    | Destination::Proposal { .. }
                    | Destination::RunTask { .. }
                    | Destination::Done => unreachable!("continuing output read"),
                }
                return demand(core.loads.continue_read(load), store::Range::Output { read, rows, bytes });
            }
            Err(why) => Answer::None(why),
        }
    };
    let reply = core.loads.read_mut(load).expect("output read owns its terminal").take_reply();
    core.loads.retire(load);
    terminal(reply, answer)
}

fn retained_project(core: &Core, party: u64, task: u64, bytes: u64, result: store::Answer) -> Result<u32, Why> {
    let records = match result {
        store::Answer::Rows(store::Rows::Records { records, more: false }) => records,
        store::Answer::Failed(store::Failure::Busy) => return Err(Why::Busy),
        store::Answer::Rows(_) | store::Answer::Cut { .. } | store::Answer::Output(_) | store::Answer::Failed(_) => {
            return Err(Why::Unknown);
        }
    };
    let [Record::Tasks(tasks::Stored::Ended(owner))] = records.as_ref() else { return Err(Why::Unknown) };
    if owner.number != task || !visible(core, party, owner.project) {
        return Err(Why::Unknown);
    }
    let size = tasks::task_bytes(owner).ok_or(Why::Busy)?;
    if size > bytes {
        return Err(Why::Busy);
    }
    Ok(owner.project)
}

fn from_store(read: OutputRead, result: store::Answer) -> Answer {
    let output = match result {
        store::Answer::Output(output) => *output,
        store::Answer::Failed(store::Failure::Gone) => return Answer::None(Why::Gone),
        store::Answer::Failed(store::Failure::Unread) => return Answer::None(Why::Malformed),
        store::Answer::Failed(_) | store::Answer::Rows(_) | store::Answer::Cut { .. } => {
            return Answer::None(Why::Busy);
        }
    };
    match output {
        OutputAnswer::Processes { processes, next, gone } => {
            let task = match read {
                OutputRead::Processes { task, .. } => task,
                OutputRead::Page { .. } => return Answer::None(Why::Malformed),
            };
            let after = match next {
                Some((attempt, process)) => Some(Cursor::Processes { task, attempt, process }),
                None => None,
            };
            Answer::Processes(Box::new(ProcessPage { processes: List::from_boxed(processes), after, gone }))
        }
        OutputAnswer::Records { mut records, span, process, next: _ } => {
            let (task, attempt, number, backwards) = match read {
                OutputRead::Page { task, attempt, process, backwards, .. } => (task, attempt, process, backwards),
                OutputRead::Processes { .. } => return Answer::None(Why::Malformed),
            };
            if process.attempt != attempt || process.process != number {
                return Answer::None(Why::Malformed);
            }
            if backwards {
                records.reverse();
            }
            let before = match records.first() {
                Some(OutputRecord { part: OutputPart::Begin(_), .. }) => None,
                Some(OutputRecord { part: OutputPart::Chunk(_) | OutputPart::Gap(_) | OutputPart::End(_), .. })
                | None => Some(Cursor::Output { task, attempt, process: number, at: span.0 }),
            };
            let after = Cursor::Output { task, attempt, process: number, at: span.1 };
            Answer::Output(Box::new(OutputPage { process, records: List::from_boxed(records), before, after }))
        }
        OutputAnswer::Gone => Answer::None(Why::Gone),
        OutputAnswer::Missing => Answer::None(Why::Unknown),
        OutputAnswer::Unread => Answer::None(Why::Malformed),
    }
}
