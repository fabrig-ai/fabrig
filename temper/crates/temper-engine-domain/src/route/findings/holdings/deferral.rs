//! A finding's named deferral and jig's answer (temper/docs/design/domain/finding-holdings.md, 6).
use super::{Decision, Domain, Env, Holder, HoldingState, Limits, holding_subject};
use crate::route::{CallKey, route_engine_requests};
use alloc::boxed::Box;
use jig_domain_contract::{
    Ask, Connector, Up,
    ops::{DeferUntil, DeferralRefusal},
    topics::{self, HoldingNews},
};
use skein_lib::{Queue, bytes};
use temper_engine_domain_forge::{FindingDone, FindingRefusal};
use temper_engine_domain_reporting::findings::deferral::refusal_words;

pub(in crate::route) fn defer(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    key: CallKey,
    (project, number): (u32, u32),
    until: DeferUntil,
    words: Box<[u8]>,
) -> Result<FindingDone, FindingRefusal> {
    let row = domain.forge.finding(project, number).ok_or(FindingRefusal::NoFinding)?;
    let subject = holding_subject(project, number);
    let Some(holding) = &row.holding else { return Err(unheld(&subject)) };
    let Some(task) = holding.holder else { return Err(unheld(&subject)) };
    if holding.state == HoldingState::Settled {
        return Err(unheld(&subject));
    }
    if key.task != task {
        return Err(FindingRefusal::NotYours(Holder::Task(task)));
    }
    let generation = holding.generation;
    let up = topics::Up::Defer {
        task,
        subject: subject.clone(),
        generation,
        attempt: u32::try_from(key.attempt).expect("run attempt fits a holding receipt"),
        until,
        words: words.clone(),
    };
    if let Err(why) = exchange(domain, env, decision, (task, &subject, generation), up) {
        return Err(FindingRefusal::Words(refusal_words(&subject, why)));
    }
    Ok(FindingDone::Deferred { until, words })
}

fn unheld(subject: &[u8]) -> FindingRefusal {
    FindingRefusal::Words(bytes::concat(&[subject, b" is held by no task"]))
}

/// Unlike numbering a topic, admission also emits jig's writes and projections.
fn exchange(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    (task, subject, generation): (u64, &[u8], u64),
    up: topics::Up,
) -> Result<(), DeferralRefusal> {
    use jig_domain_core::{Event, Request};
    let connector = Connector(domain.config.forge_connector);
    let mut outputs = crate::engine::step(&mut domain.engine, env, Event::Connector(connector, Up::Topics(up)));
    let mut routed = Queue::uncapped();
    let mut answer = None;
    while let Some(output) = outputs.pop() {
        if let Request::Ask(
            source,
            Ask::Topics(topics::Ask::Holding { holder, subject: held, generation: current, news }),
        ) = &output
            && *source == connector
            && *holder == task
            && held.as_ref() == subject
            && *current == generation
        {
            match news {
                HoldingNews::Deferred { .. } => {
                    assert!(answer.replace(Ok(())).is_none(), "one deferral answer");
                    // The notice owns the write, just as when the holder calls message.
                }
                HoldingNews::DeferRefused { refusal } => {
                    assert!(answer.replace(Err(*refusal)).is_none(), "one deferral answer");
                    continue;
                }
                HoldingNews::Heard { .. }
                | HoldingNews::Refused
                | HoldingNews::Ended
                | HoldingNews::DeferralEnded { .. } => {}
            }
        }
        routed.push(output);
    }
    route_engine_requests(domain, env, decision, routed);
    answer.expect("jig answers a connector deferral in its decision")
}
