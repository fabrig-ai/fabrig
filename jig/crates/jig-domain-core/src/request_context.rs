//! Task facts named at a request's admission (jig/docs/design/domain/engine/peers.md, 5.2).

use crate::{Core, Limits};
use alloc::boxed::Box;
use jig_domain_contract::requests::NamedTask;
use skein_lib::{List, usize_of};

pub(crate) fn fits(limits: &Limits, named: &[u64]) -> bool {
    named.len() <= usize_of(limits.tasks.references)
}

/// Only for admitted requests. No party visibility check applies to connector facts.
pub(crate) fn read(core: &Core, named: &[u64]) -> Box<[NamedTask]> {
    let mut tasks = List::with_capacity(u32::try_from(named.len()).expect("bounded named tasks"));
    for &task in named {
        let context = core.tasks.task_context(task);
        tasks.push(NamedTask { task, context }).expect("one entry per named task number");
    }
    tasks.into_boxed()
}
