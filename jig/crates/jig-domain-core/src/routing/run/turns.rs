//! Turns and their current windows commit together (domain/engine/executors-transcripts.md, 1).
use crate::engine::Request;
use crate::engine::hosts::HostWork;
use crate::{Core, CoreKey, CoreRecord, Key, Limits, Output, Record, Write};
use alloc::boxed::Box;
use jig_domain_tasks as tasks;
use skein_lib::{Env, Queue};

pub(crate) fn route_accepted_turn(
    core: &mut Core,
    env: &Env<Limits>,
    accepted: tasks::Accepted,
    record: crate::TurnRecord,
) -> Queue<Output> {
    let (task, attempt, turn) = (record.task, record.attempt, record.turn);
    let refused = core.tasks.task(task).expect("accepted turn task live").refused();
    let proof = core.runs.proof_mut(task).expect("turn proof reserved before child mutation");
    assert!(proof.attempt == attempt, "turn callback retains its claim");
    let mut out = Queue::uncapped();
    match accepted {
        tasks::Accepted::New => {
            let mut outstanding = skein_lib::List::with_capacity(env.limits.tasks.run_inbox);
            for &number in &proof.outstanding {
                if Some(number) > record.read && !refused.contains(&number) {
                    outstanding.push(number).expect("remaining offers fit");
                }
            }
            proof.outstanding = outstanding.into_boxed();
            proof.holding_offers = Box::new([]);
            proof.turn = Some(crate::TurnProof { turn, cumulative: record.spent, read: record.read });
            if record.opens_window {
                proof.window = Some(crate::CurrentWindow { attempt, turn, closed: false });
            }
            out.push(Output::Port(Request::Write(Write::Save(Record::Core(CoreRecord::RunProof(proof.clone()))))));
            out.push(Output::Port(Request::Write(Write::Save(Record::Core(CoreRecord::Turn(record))))));
            for key in core.retire_calls(task, attempt, turn, env.limits.call_records) {
                out.push(Output::Port(Request::Write(Write::Erase(Key::Core(CoreKey::Call(key))))));
            }

            core.calls.retire_parts(task, Some((attempt, turn)), &mut out);
            crate::routing::view::routes::touch_number(core, &env.limits, task);
        }
        tasks::Accepted::Already => {}
    }
    out.push(Output::Host(HostWork::TaskTurnKept { task, attempt, turn }));
    if let Some(relay) = crate::effects::relays::next(core, task, env.limits.tasks.run_inbox) {
        out.push(Output::Host(relay));
    }
    out
}
