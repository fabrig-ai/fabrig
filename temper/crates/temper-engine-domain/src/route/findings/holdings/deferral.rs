//! A finding's named deferral and jig's answer (temper/docs/design/domain/finding-holdings.md, 6).
use super::{Decision, Domain, Env, FindingHeard, Holder, HoldingState, Limits, forge_route, holding_subject};
use crate::route::{CallKey, route_engine_requests};
use alloc::boxed::Box;
use jig_domain_contract::{
    Ask, Connector, Up,
    ops::{DeferUntil, DeferralRefusal},
    topics::{self, HoldingNews},
};
use skein_lib::{Decimal, Queue, bytes};
use temper_engine_domain_forge::{FindingDone, FindingRefusal};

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
    let row = domain.forge.finding(project, number).expect("admitted finding");
    let mut holding = row.holding.clone().expect("admitted finding holding");
    if let HoldingState::Heard { attempt, at } = holding.state {
        holding.heard = Some(FindingHeard { attempt, at });
    }
    holding.state = HoldingState::Deferred { until, words: words.clone() };
    holding.due = None;
    holding.raised = false;
    let mut out = Queue::uncapped();
    domain.forge.keep_finding_holding(&env.limits.forge, project, number, holding, &mut out);
    forge_route::outputs(domain, env, decision, &mut out);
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
                    continue;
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

fn refusal_words(subject: &[u8], why: DeferralRefusal) -> Box<[u8]> {
    const REFUSED: &[u8] = b"Refused: ";
    match why {
        DeferralRefusal::NotOpen { .. } => bytes::concat(&[REFUSED, subject, b" is not open"]),
        DeferralRefusal::NotHeld { .. } | DeferralRefusal::HoldingNotHeld => {
            bytes::concat(&[REFUSED, subject, b" is not held by this task; only its current holder defers it"])
        }
        DeferralRefusal::Words => bytes::concat(&[REFUSED, b"a deferral's words are 1 to 200 bytes on one line"]),
        DeferralRefusal::Answer { question } => {
            let q = Decimal::of(question);
            bytes::concat(&[
                REFUSED,
                b"until answer ",
                q.as_bytes(),
                b": ",
                q.as_bytes(),
                b" is no open question of this task's",
            ])
        }
        DeferralRefusal::Task { task } => bytes::concat(&[
            REFUSED,
            b"until task ",
            Decimal::of(task).as_bytes(),
            b": its end cannot be watched from here",
        ]),
        DeferralRefusal::AtPast => bytes::concat(&[REFUSED, b"until at: the time is not after now"]),
        DeferralRefusal::AtHorizon { horizon } => bytes::concat(&[
            REFUSED,
            b"until at: the time is more than six hours ahead, past ",
            Decimal::of(horizon).as_bytes(),
        ]),
        DeferralRefusal::Circle { .. } => {
            bytes::concat(&[REFUSED, b"deferring ", subject, b" so would close a circle of deferrals"])
        }
        DeferralRefusal::ConditionRoom => bytes::concat(&[REFUSED, b"no room for the deferral's watch or timer"]),
        DeferralRefusal::NoBound { .. } | DeferralRefusal::AtBound { .. } => {
            unreachable!("connector holdings have no question bound")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{DeferralRefusal, refusal_words};

    #[test]
    fn condition_refusals_do_not_claim_missing_watch_details() {
        let subject = b"finding 2/1";
        assert_eq!(
            refusal_words(subject, DeferralRefusal::Task { task: 3 }).as_ref(),
            b"Refused: until task 3: its end cannot be watched from here"
        );
        assert_eq!(
            refusal_words(subject, DeferralRefusal::ConditionRoom).as_ref(),
            b"Refused: no room for the deferral's watch or timer"
        );
    }
}
