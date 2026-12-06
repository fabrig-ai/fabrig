//! Changes provenance and signer names from the watching party's answers
//! (temper/docs/design/client/forge/records.md, 9).
use crate::task_lineage::{TaskRow, fit, next};
use alloc::boxed::Box;
use jig_domain_core::{Template, documents::Member};
use jig_domain_core_vocabulary::people::TemplateExecutor;
use jig_domain_core_vocabulary::tasks;
use skein_lib::{List, Map};
use temper_engine_domain_forge as forge;

#[cfg(test)]
mod tests;

const ATTENDING: u32 = 32;

struct From {
    goal: Option<forge::ChangeFrom>,
    chat: Option<forge::ChangeFrom>,
    milestone: Option<forge::ChangeFrom>,
}

impl From {
    const fn empty() -> Self {
        Self { goal: None, chat: None, milestone: None }
    }
}

fn provenance(rows: &Map<u64, TaskRow>, project: u32, task: u64, chat: Option<u32>, depth: u32) -> From {
    let Some(mut row) = next(rows, project, task) else { return From::empty() };
    let mut from = From::empty();
    let mut milestone = None;
    for _ in 0..=depth {
        if milestone == Some(row.name.task) && tasks::gathering::executor(row.executor) {
            from.milestone = Some(row.name.clone());
        }
        if from.goal.is_none() && row.tracked {
            from.goal = Some(row.name.clone());
            milestone = row.parent();
        }
        let Some(parent) = row.parent() else {
            if let tasks::Executor::Agent { charter } = row.executor
                && chat == Some(charter)
            {
                from.chat = Some(row.name.clone());
            }
            return from;
        };
        let Some(parent) = next(rows, project, parent) else { break };
        row = parent;
    }
    From::empty()
}

// Older landings have no snapshot. Only name a root reached by the same
// bounded, visible requester walk already used for Changes.
fn work_landing(rows: &Map<u64, TaskRow>, project: u32, task: u64, depth: u32) -> Option<forge::WorkLanding> {
    let mut row = next(rows, project, task)?;
    let root = row.work;
    if root == 0 {
        return None;
    }
    let mut work: Option<forge::WorkLanding> = None;
    for _ in 0..=depth {
        if let Some(work) = &mut work {
            if row.piece && row.name.task != root {
                work.inside = Some(row.name.clone());
                break;
            }
        } else if row.name.task == root {
            if !row.piece {
                return None;
            }
            work = Some(forge::WorkLanding { piece: row.name.clone(), inside: None });
        }
        let Some(parent) = row.parent() else { break };
        let Some(parent) = next(rows, project, parent) else { break };
        row = parent;
    }
    work
}

fn chat_charter(templates: &[Template]) -> Option<u32> {
    for template in templates {
        if template.number == 1 {
            return if let TemplateExecutor::Charter(charter) = template.executor { Some(charter) } else { None };
        }
    }
    None
}

#[must_use]
pub fn tasks(view: &forge::ChangesView) -> List<u64> {
    let mut tasks = List::uncapped();
    for queue in &view.queues {
        for row in queue.changes.iter().chain(&queue.batch) {
            tasks.push(row.task).expect("one task per queued row");
        }
        if let Some(row) = &queue.in_flight {
            tasks.push(row.member).expect("one task per in-flight row");
        }
    }
    for history in [&view.landed, &view.landed_default] {
        for row in history {
            tasks.push(row.task).expect("one task per landed row");
        }
    }
    for row in &view.attending {
        tasks.push(row.task).expect("one task per attending row");
    }
    tasks
}

fn member_name(members: &List<Member>, person: u64) -> Option<Box<[u8]>> {
    for member in members {
        if member.party == person {
            let bytes = if member.name.bytes.is_empty() { &member.login.bytes } else { &member.name.bytes };
            return Some(fit(bytes));
        }
    }
    None
}

pub fn fill(
    rows: &Map<u64, TaskRow>,
    templates: &[Template],
    members: &List<Member>,
    depth: u32,
    view: &mut forge::ChangesView,
) {
    let chat = chat_charter(templates);
    for queue in &mut view.queues {
        for row in queue.changes.iter_mut().chain(&mut queue.batch) {
            let from = provenance(rows, view.project, row.task, chat, depth);
            row.goal = from.goal;
            row.chat = from.chat;
            row.milestone = from.milestone;
        }
        if let Some(row) = &mut queue.in_flight {
            let from = provenance(rows, view.project, row.member, chat, depth);
            row.goal = from.goal;
            row.chat = from.chat;
            row.milestone = from.milestone;
        }
    }
    for history in [&mut view.landed, &mut view.landed_default] {
        for row in history.iter_mut() {
            if row.work.is_none() {
                row.work = work_landing(rows, view.project, row.task, depth);
            }
            let from = provenance(rows, view.project, row.task, chat, depth);
            row.goal = from.goal;
            row.chat = from.chat;
            row.milestone = from.milestone;
            for sign in &mut row.signed {
                sign.name = member_name(members, sign.person);
            }
        }
    }
    let mut attending = List::with_capacity(ATTENDING);
    let mut more = 0_u32;
    for row in core::mem::replace(&mut view.attending, Box::new([])) {
        let from = provenance(rows, view.project, row.task, chat, depth);
        if from.goal.is_some() || from.chat.is_some() {
            continue;
        }
        if attending.push(row).is_err() {
            more = more.checked_add(1).expect("attending rows bounded by changes");
        }
    }
    view.attending = attending.into_boxed();
    view.attending_more = more;
}
