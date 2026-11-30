//! Complete decided documents and mark changed row facts (temper/docs/design/client/forge/records.md, 6).
use crate::{Decision, Domain, Limits, archive};
use jig_domain_contract::{Up, requests};
use jig_domain_core as core;
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Queue, Set, Token};
use temper_engine_domain_forge as forge;
use temper_engine_domain_views::decided as view;

pub(crate) fn fill(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, view: &mut forge::DecisionsView) {
    let mut reads = view::fill(&mut domain.decided, domain.engine.core(), &crate::core_limits(&domain.limits), view);
    let subject = Token::new(forge::decided_subject(view.project));
    for _ in 0..reads.len() {
        let task = reads.pop().expect("decided task read intent");
        archive::task_facts(domain, env, decision, task, Some(subject));
    }
}

/// The history save identifies amendments; the live save names their project and executor.
pub(crate) fn amended(outputs: &Queue<core::engine::Out>) -> Set<u64> {
    let mut amended = Set::with_capacity(outputs.len());
    for output in outputs {
        if let core::engine::Out::Write(core::Write::Save(core::Record::Tasks(tasks::Stored::History(change)))) = output
            && change.change == tasks::Change::Amended
        {
            amended.insert(change.task).expect("at most one task named per output");
        }
    }
    amended
}

pub(crate) fn saved(domain: &mut Domain, record: &core::Record, amended: &Set<u64>) {
    let (row, ended) = if let core::Record::Tasks(tasks::Stored::Ended(row)) = record {
        (row, true)
    } else if let core::Record::Tasks(tasks::Stored::Live(row)) = record
        && amended.contains(&row.number)
    {
        (row, false)
    } else {
        return;
    };
    // A milestone's decisions may name any of its descendants, even ended ones.
    let task = if tasks::gathering::executor(row.executor) { None } else { Some(row.number) };
    if !domain.forge.has_decided_for(row.project, task) {
        return;
    }
    if ended {
        domain.decided.loaded(&crate::core_limits(&domain.limits), row.number, Some(row));
    }
    let mut subjects = List::with_capacity(1);
    subjects.push(Token::new(forge::decided_subject(row.project))).expect("one project's decided subject");
    crate::route::forge_up(domain, Up::Requests(requests::Up::Marked { subjects }));
}
