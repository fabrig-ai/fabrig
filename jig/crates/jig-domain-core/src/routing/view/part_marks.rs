//! Part input commits mark matching queries and inbox needs, never task activity (domain/engine/views.md, 2).

use crate::{Core, documents::Subject, reads::watches::PartInput};
use jig_domain_notes as notes;
use jig_domain_tasks as tasks;
use skein_lib::List;

fn touch(core: &mut Core, task: u64, input: PartInput) {
    let row = core.tasks.task(task);
    let ended = match row {
        Some(row) => match row.phase {
            tasks::Phase::Ended(_) => true,
            tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Closing(_) | tasks::Phase::Held { .. } => {
                false
            }
        },
        None => true,
    };
    if ended {
        for kind in core.config.part_kinds() {
            if input.uses(kind.inputs, kind.connector) {
                core.ended_parts_changed();
                break;
            }
        }
        return;
    }
    let row = row.expect("live input owner");
    core.watches.touch_part_queries(row, core.config.part_kinds(), input);
    for (name, flight) in core.flights.iter() {
        let crate::routing::flight::Flight::Watch { binding, .. } = flight else { continue };
        if !binding.inbox_needs.as_slice().contains(&task) {
            continue;
        }
        let subject = core.watches.subject(binding.subject).expect("bound watched subject");
        let Subject::Inbox { parts, .. } = subject else { continue };
        if input.affects(parts, core.config.part_kinds()) {
            core.watches.mark_watch(name.token());
        }
    }
}

pub(crate) fn records(core: &mut Core, connector: u16, tasks: &List<u64>) {
    for task in tasks {
        touch(core, *task, PartInput::Records(connector));
    }
}

pub(crate) fn note(core: &mut Core, scope: &notes::Scope) {
    if let notes::Scope::Goal { project, goal } = scope {
        let requester = match core.tasks.task(*goal) {
            Some(row) => Some(row.requester),
            None => None,
        };
        touch(core, *goal, PartInput::Notes);
        match requester {
            Some(tasks::Party::Task(parent)) => touch(core, parent, PartInput::DelegateNotes),
            None => {
                touch(core, *goal, PartInput::DelegateNotes);
                // Ended owners retain no requester in the hub. Any live row in this project may be it.
                let mut candidates =
                    List::with_capacity(core.tasks.view_tasks().len().try_into().expect("bounded task views"));
                for task in core.tasks.view_tasks().as_ref() {
                    if core.tasks.task(task.number).expect("live note requester").project == *project {
                        candidates.push(task.number).expect("bounded requester candidates");
                    }
                }
                for task in candidates.into_boxed() {
                    touch(core, task, PartInput::DelegateNotes);
                }
            }
            Some(tasks::Party::Person(_) | tasks::Party::Deployment { .. }) => {}
        }
        return;
    }
    let mut affected = List::with_capacity(core.tasks.view_tasks().len().try_into().expect("bounded task views"));
    for task in core.tasks.view_tasks().as_ref() {
        if core.note_readable(task.number, scope) {
            affected.push(task.number).expect("one input per live task");
        }
    }
    for task in affected.into_boxed() {
        let requester = core.tasks.task(task).expect("live note owner").requester;
        touch(core, task, PartInput::Notes);
        if let tasks::Party::Task(parent) = requester {
            touch(core, parent, PartInput::DelegateNotes);
        }
    }
    // Ended rows are not held in the live task hub. A scope may contain their notes too.
    match scope {
        notes::Scope::Goal { .. } | notes::Scope::Party { .. } => {}
        notes::Scope::Deployment | notes::Scope::Project { .. } | notes::Scope::Resources { .. } => {
            touch(core, 0, PartInput::Notes);
            touch(core, 0, PartInput::DelegateNotes);
        }
    }
}
