//! Decoded calls and answers (jig/docs/design/domain/engine/decoding.md, 2–3).

use crate::engine::host::Assemble;
use crate::engine::{
    Engine, Peer, Request, core_event,
    host::{Call, Channel, Decoded, Down, RelaySource},
};
use crate::reads::Reader;
use crate::{CallKey, Core, CoreEvent, CoreRecord, Limits, Record, SettledAnswer, SettledCall, Write};
use jig_domain_contract::{Ask, requests};
use jig_domain_fleet::{self as fleet, CallRefused};
use skein_lib::{Env, Queue, ReplyTo, Token, Wall, bytes::copy_of};

pub(in crate::engine) fn call(
    engine: &mut Engine,
    env: &Env<Limits>,
    channel: Channel,
    call: Call,
    out: &mut Queue<Request>,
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
            let source = relay_source(&engine.core, channel, run, attempt);
            out.push(Request::Now(Peer::Host(channel, Down::Relayed { run, attempt, call: name, answer, source })));
            match decoded {
                Decoded::Staged { connector, owner, .. } => {
                    out.push(Request::Ask(connector, Ask::Requests(requests::Ask::Drop { owner })));
                }
                Decoded::Act { .. } | Decoded::Read { .. } | Decoded::Answered(_) => {}
            }
            return;
        }
    };
    match decoded {
        Decoded::Act { completion, position, op, carrying } => {
            let key = key(run, attempt, completion, position);
            if let Some(act) = engine.core.run_act(key, to, *op, carrying) {
                core_event(&mut engine.core, env, CoreEvent::Hosting(act), out);
            }
        }
        Decoded::Read { completion, position, standing, read } => {
            let reader = Reader::Run { to, key: key(run, attempt, completion, position), standing };
            core_event(&mut engine.core, env, CoreEvent::Read { reader, read }, out);
        }
        Decoded::Staged { completion, position, connector, owner, read } => {
            if let Some(read) = read {
                if engine.core.settling {
                    out.push(Request::Ask(connector, Ask::Requests(requests::Ask::Drop { owner })));
                    answered(&mut engine.core, to, None, out);
                    return;
                }
                if engine.core.connector_read_admit(run.raw(), read, &mut Queue::uncapped())
                    != jig_domain_authority::Answer::Allow
                {
                    let answer = SettledCall {
                        serial: 0,
                        tool,
                        answer: SettledAnswer::Host { error: true, body: copy_of(b"refused") },
                    };
                    out.push(Request::Ask(connector, Ask::Requests(requests::Ask::Drop { owner })));
                    answered(&mut engine.core, to, Some(answer), out);
                    return;
                }
            }
            let deadline = Wall::from_nanos(env.wall.as_nanos().saturating_add(deadline.as_nanos()));
            let key = key(run, attempt, completion, position);
            out.push(Request::Ask(connector, Ask::Requests(requests::Ask::Call { owner, to, key, deadline })));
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
    out: &mut Queue<Request>,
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
                out.push(Request::Write(Write::Save(Record::Core(CoreRecord::Call(record)))));
            }
            // Even a replay can name a row whose commit has not reached the store yet.
            core.hosting.port.hold_answer(to, call, out);
        }
        Err(tool) => {
            let token = to.into_token();
            let name = copy_of(fleet::pending_call_name(&core.fleet, token).expect("rendered call is pending"));
            out.push(Request::Now(Peer::Hosting(Assemble::Refused { to: ReplyTo::new(token), key, name, tool })));
        }
    }
}

pub(in crate::engine) fn answered(core: &mut Core, to: ReplyTo, answer: Option<SettledCall>, out: &mut Queue<Request>) {
    if let Some(fleet::CallRoute { channel, run, attempt, name, writes }) = fleet::answer_call(&mut core.fleet, to) {
        let channel = Channel(channel);
        let source = relay_source(core, channel, run, attempt);
        let peer = Peer::Host(channel, Down::Relayed { run, attempt, call: name, answer, source });
        out.push(if writes { Request::Held(peer) } else { Request::Now(peer) });
    }
}

fn relay_source(core: &Core, channel: Channel, run: Token, attempt: Token) -> RelaySource {
    if !core.fleet.owns_attempt(channel.0, run, attempt) {
        return RelaySource::Unowned;
    }
    let revision = if jig_domain_views::retained_attempt(&core.views, run) == Some(attempt.raw()) {
        jig_domain_views::revision(&core.views, run)
    } else {
        None
    };
    RelaySource::Owned { revision }
}
