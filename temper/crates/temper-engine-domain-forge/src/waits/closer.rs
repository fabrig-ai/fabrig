//! The waits of a closer (temper/docs/design/domain/forge/waits.md, 6).
use crate::{Domain, Limits, closer, closer::Wait, domain::outage};
use jig_domain_core_vocabulary::waits::{AtBound, Reported, ReportedBound, Thing, Unbounded, WaitKind, WaitObject};
use skein_lib::{Env, List};
use temper_client_protocol_wire::waits::{CLOSER_CLOSING, CLOSER_LANDING, CLOSER_MAKING, CLOSER_REPORTING, THING_PULL};
use temper_engine_domain_forge_closer::{Step, relay::Stands};

pub(super) fn waits(d: &Domain, env: &Env<Limits>, task: u64) -> List<Reported> {
    let mut waits = List::with_capacity(2);
    let Some(row) = d.closer(task) else { return waits };
    if row.done {
        return waits;
    }
    // Only the standing question can have an answer; queued questions are not yet asked.
    if row.closer.hold.is_none()
        && let Some(open) = &row.relay.open
        && let Stands::Asked { question, answer: Some(_), held: Some(held) } = open.stands
    {
        let step = match open.step {
            Step::Land => CLOSER_LANDING,
            Step::Close | Step::CatchUp => CLOSER_CLOSING,
        };
        waits.push(super::held_answer(step, task, question, None, held.since)).expect("one standing held answer");
    }
    if let Some(progress) = d.closing.progress.get(&task)
        && let Some(wait) = &progress.wait
    {
        let mut things = List::with_capacity(1);
        let step = match wait {
            Wait::Landing { .. } | Wait::OperatorHold => CLOSER_LANDING,
            Wait::Reporting { read, .. } => {
                if let closer::ReportRead::Pull(number) = read {
                    things.push(Thing { what: THING_PULL, number: *number, owner: None }).expect("one pull read");
                }
                CLOSER_REPORTING
            }
            Wait::Making { .. } => CLOSER_MAKING,
        };
        let bound = if let Some(forge) = wait.forge() {
            if let Some(wait) = outage::behind(d, forge, step, progress.since) {
                waits.push(wait).expect("one closer step");
                return waits;
            }
            let figure = env.limits.waits.step;
            let at = closer::bound(d, progress, figure).expect("bounded closer wait outside an outage");
            if at == super::step_bound(progress.since, figure) {
                ReportedBound::Figure(AtBound::Hold)
            } else {
                ReportedBound::At { at, then: AtBound::Hold }
            }
        } else {
            ReportedBound::None(Unbounded::OperatorHold)
        };
        waits
            .push(Reported {
                kind: WaitKind::Step,
                object: WaitObject::Procedure { step, things },
                since: progress.since,
                bound,
            })
            .expect("one closer step");
    }
    waits
}
