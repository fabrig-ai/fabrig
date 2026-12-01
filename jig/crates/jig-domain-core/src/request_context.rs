//! Task facts named at a request's admission (jig/docs/design/domain/engine/peers.md, 5.2).

use crate::{Core, Limits};
use alloc::boxed::Box;
use jig_domain_contract::{Connector, requests::NamedTask};
use skein_lib::{List, usize_of};

pub(crate) fn fits(limits: &Limits, named: &[u64]) -> bool {
    named.len() <= usize_of(limits.tasks.references)
}

/// Only for admitted requests. No party visibility check applies to connector facts.
pub(crate) fn read(core: &Core, named: &[u64]) -> Box<[NamedTask]> {
    read_scoped(core, named, true)
}

pub(crate) fn for_connector(core: &Core, limits: &Limits, connector: Connector, named: &[u64]) -> Box<[NamedTask]> {
    let restoring = crate::start::port::restoring(core, connector);
    let bound = if restoring { limits.tasks.references.max(1) } else { limits.tasks.references };
    if named.len() > usize_of(bound) {
        return Box::new([]);
    }
    read_scoped(core, named, restoring)
}

fn read_scoped(core: &Core, named: &[u64], include_context: bool) -> Box<[NamedTask]> {
    let mut tasks = List::with_capacity(u32::try_from(named.len()).expect("bounded named tasks"));
    for &task in named {
        let context = if include_context { core.tasks.task_context(task) } else { None };
        let handed_down = if context.is_some() { core.handed_down(task) } else { None };
        let live_conversation_requester = match &context {
            Some(row) if row.flags.conversation && core.open_project(row.project) => {
                match (row.requester, &row.phase) {
                    (
                        crate::tasks::Party::Person(person),
                        crate::tasks::Phase::Waiting
                        | crate::tasks::Phase::Active(_)
                        | crate::tasks::Phase::Held { .. },
                    ) => Some(person),
                    (_, _) => None,
                }
            }
            Some(_) | None => None,
        };
        tasks
            .push(NamedTask { task, context, handed_down, live_conversation_requester })
            .expect("one entry per named task number");
    }
    tasks.into_boxed()
}
