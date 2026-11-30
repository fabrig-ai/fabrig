//! Route archive reads and marks for Changes provenance
//! (temper/docs/design/client/forge/records.md, Where each row came from).
use crate::{Decision, Domain, Limits, archive};
use alloc::boxed::Box;
use jig_domain_contract::{Up, requests};
use jig_domain_tasks as tasks;
use skein_lib::{Env, Queue};
use temper_engine_domain_forge as forge;
use temper_engine_domain_views::changes_from::{self as view, Bounds};

fn request(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, mut reads: Queue<u64>) {
    for _ in 0..reads.len() {
        let task = reads.pop().expect("provenance read intent");
        archive::task_facts(domain, env, decision, task, None);
    }
}

pub(crate) fn loaded(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    task: u64,
    row: Option<Box<tasks::TaskRecord>>,
) {
    let view::Loaded { reads, subjects } = view::loaded(
        &mut domain.changes_from,
        domain.engine.core(),
        env.limits.tasks.depth,
        domain.limits.documents.text_bytes,
        task,
        row,
    );
    request(domain, env, decision, reads);
    if !subjects.is_empty() {
        crate::route::forge_up(domain, Up::Requests(requests::Up::Marked { subjects }));
    }
}

pub(crate) fn fill(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    party: u64,
    view: &mut forge::ChangesView,
) {
    let bounds = Bounds {
        live_depth: domain.limits.tasks.depth,
        read_depth: env.limits.tasks.depth,
        text_bytes: domain.limits.documents.text_bytes,
    };
    let reads = view::fill(&mut domain.changes_from, domain.engine.core(), bounds, party, view);
    request(domain, env, decision, reads);
}
