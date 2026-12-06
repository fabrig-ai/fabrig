//! Route the arrival's reads, brief refresh and completion.
use super::{Domain, Env, Limits, Work, arrived, arriving, core, prelude};
use alloc::boxed::Box;
use jig_domain_core::reads::{Answer, ApplicationFacts, Cursor};
use skein_lib::Token;
pub(crate) use temper_engine_domain_settings::playground::arrival::Flight;
use temper_engine_domain_settings::playground::arrival::{Advance, Mark, Seen};

pub(super) fn advance(domain: &mut Domain, env: &Env<Limits>) -> bool {
    let Some(attempt) = arriving(domain) else { return false };
    // The caller has no writes in its open decision. The header also fences
    // changes sealed by earlier decisions but not yet confirmed by the store.
    let commit = domain.commit_position();
    if domain.playground_arrival_read.is_some() || domain.deployment().commits != commit {
        return false;
    }
    let (request, project) = (attempt.request, attempt.project);
    let history = domain.playground_history.as_mut().expect("arriving history");
    match history.observe(&domain.forge, env.wall, &env.limits.forge, commit) {
        Advance::Wait => false,
        Advance::Refresh => {
            prelude::refresh(domain, project);
            true
        }
        Advance::Arrived => {
            arrived(domain, request);
            true
        }
        Advance::Check(mark) => {
            if let Some(mark) = mark {
                issue(domain, mark, None);
            } else {
                need(domain);
            }
            true
        }
    }
}

fn issue(domain: &mut Domain, mark: Mark, from: Option<Cursor>) {
    let reply = domain.fresh_part();
    let attempt = arriving(domain).expect("an arrival read belongs to a live attempt");
    let (flight, reader, read) = Flight::issue(attempt, reply, domain.commit_position(), mark, from);
    domain.playground_arrival_read = Some(flight);
    domain.work.push(Work::Engine(core::Event::Party(core::engine::party::In::Read { reader, read })));
}

fn need(domain: &mut Domain) {
    let attempt = arriving(domain).expect("arrival is live");
    let marks = &domain.forge.playground_config().expect("arrival has a story").story.arrival;
    if let Some(name) = &marks.question {
        if let Some(goal) = attempt.task(name) {
            issue(domain, Mark::Need { goal }, None);
        }
    } else {
        ready(domain);
    }
}

fn ready(domain: &mut Domain) {
    let commit = domain.commit_position();
    domain.playground_history.as_mut().expect("arriving history").ready(commit);
}

pub(crate) fn waiting(domain: &Domain, reply: Token) -> bool {
    if let Some(read) = &domain.playground_arrival_read { read.waiting(reply) } else { false }
}

pub(crate) fn answered(domain: &mut Domain, answer: Answer, facts: Option<Box<ApplicationFacts>>) {
    let flight = domain.playground_arrival_read.take().expect("the reply names the pending read");
    let Some(attempt) = arriving(domain) else { return };
    match flight.answered(
        attempt,
        domain.commit_position(),
        domain.deployment().commits,
        answer,
        facts.as_deref(),
        &domain.forge,
    ) {
        Seen::Wait => {}
        Seen::Now => need(domain),
        Seen::Need => ready(domain),
        Seen::ReadNext { mark, from } => issue(domain, mark, Some(from)),
    }
}
