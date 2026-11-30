//! Route row-part loads and deliveries (temper/docs/design/client/forge/parts.md, 4).
use super::{Decision, Delivery, Domain, Env, Limits, Work, core, emit};
use crate::{Key, Record, boundary::Read, loads};
use alloc::boxed::Box;
use jig_domain_contract::{Connector, Up, parts};
use jig_domain_core::{PartFailure, engine::store::Answer};
use skein_lib::{Id, List, Token};
use temper_engine_domain_views::parts::{self as view, Flight, Full, Next};

pub(super) use view::note_projects;

pub(super) fn ask(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    connector: u16,
    ask: core::PartsAsk,
) {
    let full = pools_full(domain);
    let next = view::ask(
        &mut domain.parts,
        domain.engine.core(),
        &domain.forge,
        &crate::core_limits(&env.limits),
        domain.config.forge_connector,
        connector,
        ask,
        full,
    );
    route(domain, env, decision, None, next);
}

fn pools_full(domain: &Domain) -> Full {
    Full { archive: domain.archive_reads.is_full(), loads: !domain.loads.has_room() }
}

pub(crate) fn reclaimed(domain: &mut Domain) {
    let full = pools_full(domain);
    if domain.parts.reclaimed(full) {
        super::forge_up(domain, Up::Parts(parts::Up::Freed));
    }
}

fn hold(domain: &mut Domain, waiter: Option<Token>, flight: Box<Flight>) -> Token {
    let id = match waiter {
        Some(token) => Id::from_token(token),
        None => domain.archive_reads.insert(None).expect("admitted part read"),
    };
    *domain.archive_reads.get_mut(id).expect("part read slot") = Some(Read::Parts(flight));
    id.token()
}

fn route(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, waiter: Option<Token>, next: Next) {
    match next {
        Next::Load { flight, range } => {
            let waiter = hold(domain, waiter, flight);
            emit(decision, &env.limits, Delivery::Load { waiter, range, after: None });
        }
        Next::Joined { flight, range } => {
            let waiter = hold(domain, waiter, flight);
            emit(decision, &env.limits, Delivery::PartLoad { waiter, range });
        }
        Next::Lines { connector, token, parts } => {
            if let Some(waiter) = waiter {
                domain.archive_reads.retire(Id::from_token(waiter));
            }
            domain.work.push(Work::Connector(Connector(connector), Up::Parts(parts::Up::Lines { token, parts })));
        }
    }
}

pub(crate) fn failed(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, waiter: Token, why: PartFailure) {
    let Some(Read::Parts(flight)) = crate::archive::take_read(domain, waiter) else { return };
    let next = view::failed(
        &mut domain.parts,
        domain.engine.core(),
        &domain.forge,
        &crate::core_limits(&env.limits),
        domain.config.forge_connector,
        flight,
        why,
    );
    route(domain, env, decision, Some(waiter), next);
}

pub(crate) fn joined(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, waiter: Token, answer: Answer) {
    let Some(Read::Parts(flight)) = crate::archive::take_read(domain, waiter) else { return };
    let next = view::joined(
        &mut domain.parts,
        domain.engine.core(),
        &domain.forge,
        &crate::core_limits(&env.limits),
        domain.config.forge_connector,
        flight,
        answer,
    );
    route(domain, env, decision, Some(waiter), next);
}

pub(crate) fn loaded(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    waiter: Token,
    rows: Box<[Record]>,
    next: Option<Key>,
    cut: Option<loads::Cut>,
) {
    let Some(Read::Parts(flight)) = crate::archive::take_read(domain, waiter) else { return };
    let next = view::loaded(
        &mut domain.parts,
        domain.engine.core(),
        &domain.forge,
        &crate::core_limits(&env.limits),
        domain.config.forge_connector,
        &domain.limits.notes,
        flight,
        rows,
        next,
        cut,
    );
    route(domain, env, decision, Some(waiter), next);
}

pub(super) fn marked(domain: &mut Domain, task: u64) {
    let mut tasks = List::with_capacity(1);
    tasks.push(task).expect("one row mark");
    marked_tasks(domain, tasks);
}

pub(super) fn marked_tasks(domain: &mut Domain, tasks: List<u64>) {
    super::forge_up(domain, Up::Parts(parts::Up::Marked { tasks }));
}
