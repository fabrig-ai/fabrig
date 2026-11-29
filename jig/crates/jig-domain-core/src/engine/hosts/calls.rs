//! Decoded calls and answers (jig/docs/design/domain/engine/decoding.md, 2–3).

use crate::engine::{
    Engine, Out, Peer, core_event,
    host::{Call, Channel, Decoded, Down},
};
use crate::reads::Reader;
use crate::{CallKey, Core, CoreRecord, Event, Limits, Now, Record, Request, SettledAnswer, SettledCall, Write};
use alloc::boxed::Box;
use jig_domain_contract::{Ask, requests};
use jig_domain_fleet::{self as fleet, CallRefused};
use skein_lib::{Env, Queue, ReplyTo, Token, Wall, bytes::copy_of};

pub(in crate::engine) fn call(
    engine: &mut Engine,
    env: &Env<Limits>,
    channel: Channel,
    call: Call,
    out: &mut Queue<Out>,
) {
    engine.core.start_input();
    let Call { run, attempt, name, tool, writes, deadline, decoded } = call;
    let open = !engine.core.stopping && engine.core.start_failure().is_none();
    let to = match fleet::admit_call(
        &mut engine.core.fleet,
        &env.limits.fleet,
        channel.0,
        (run, attempt),
        &name,
        writes,
        open,
    ) {
        Ok(to) => to,
        Err(why) => {
            let answer = match why {
                CallRefused::Unavailable => Some(SettledCall {
                    serial: 0,
                    tool,
                    answer: SettledAnswer::Host { error: true, body: copy_of(b"unavailable") },
                }),
                CallRefused::Busy => None,
            };
            out.push(Out::Now(Peer::Host(channel, Down::Relayed { run, attempt, call: name, answer })));
            match decoded {
                Decoded::Staged { connector, owner, .. } => {
                    out.push(Out::Ask(connector, Ask::Requests(requests::Ask::Drop { owner })));
                }
                Decoded::Action { .. } | Decoded::Read { .. } | Decoded::Delegate { .. } | Decoded::Answered(_) => {}
            }
            return;
        }
    };
    match decoded {
        Decoded::Action { completion, position, action } => {
            core_event(
                engine,
                env,
                Event::NamedAction { to, key: key(run, attempt, completion, position), action },
                out,
            );
        }
        Decoded::Read { completion, position, standing, read } => {
            let reader = Reader::Run { to, key: key(run, attempt, completion, position), standing };
            core_event(engine, env, Event::Read { reader, read }, out);
        }
        Decoded::Delegate { completion, position, batch } => {
            core_event(engine, env, Event::Delegate { to, key: key(run, attempt, completion, position), batch }, out);
        }
        Decoded::Staged { completion, position, connector, owner } => {
            let deadline = Wall::from_nanos(env.wall.as_nanos().saturating_add(deadline.as_nanos()));
            let key = key(run, attempt, completion, position);
            out.push(Out::Ask(connector, Ask::Requests(requests::Ask::Call { owner, to, key, deadline })));
        }
        Decoded::Answered(answer) => {
            answered(&mut engine.core, to, Some(SettledCall { serial: 0, tool, answer }), out);
        }
    }
}

fn key(run: Token, attempt: Token, completion: u32, position: u32) -> CallKey {
    CallKey { task: run.raw(), attempt: attempt.raw(), completion, position }
}

pub(in crate::engine) fn rendered(
    core: &mut Core,
    limits: &Limits,
    to: ReplyTo,
    key: CallKey,
    call: SettledCall,
    out: &mut Queue<Out>,
) {
    core.start_input();
    if core.start_failure().is_some() {
        return;
    }
    if core.stopping {
        answered(core, to, None, out);
        return;
    }
    match crate::runs::conversation::settle(core, limits, key, call) {
        Ok((call, record)) => {
            if let Some(record) = record {
                out.push(Out::Write(Write::Save(Record::Core(CoreRecord::Call(record)))));
            }
            // Even a replay can name a row whose commit has not reached the store yet.
            core.hosting.port.hold_answer(to, call, out);
        }
        Err(tool) => {
            let token = to.into_token();
            let name = copy_of(fleet::pending_call_name(&core.fleet, token).expect("rendered call is pending"));
            out.push(Out::Core(Request::Now(Box::new(Now::SettledCallRefused {
                to: ReplyTo::new(token),
                key,
                name,
                tool,
            }))));
        }
    }
}

pub(in crate::engine) fn answered(core: &mut Core, to: ReplyTo, answer: Option<SettledCall>, out: &mut Queue<Out>) {
    if let Some(fleet::CallRoute { channel, run, attempt, name, writes }) = fleet::answer_call(&mut core.fleet, to) {
        let peer = Peer::Host(Channel(channel), Down::Relayed { run, attempt, call: name, answer });
        out.push(if writes { Out::Held(peer) } else { Out::Now(peer) });
    }
}
