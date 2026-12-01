//! Decoded calls and answers (jig/docs/design/domain/engine/decoding.md, 2–3).

mod admission;

use crate::engine::host::Assemble;
use crate::engine::{
    Engine, Peer, Request, core_event,
    host::{Call, Channel, Decoded, Down, LoadedNote, RelaySource},
};
use crate::reads::Reader;
use crate::{CallKey, CallPart, Core, CoreEvent, CoreRecord, Limits, Record, SettledAnswer, SettledCall, Write};
use alloc::boxed::Box;
use jig_domain_contract::{Ask, Connector, requests};
use jig_domain_fleet::{self as fleet, CallRefused};
use jig_domain_notes as notes;
use skein_lib::{Env, Queue, ReplyTo, Token, Wall, bytes::copy_of};

#[expect(clippy::too_many_lines, reason = "each decoded route shares one fleet, proof and record fence")]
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
            drop_staged(decoded, out);
            return;
        }
    };
    let core = &mut engine.core;
    let decoded = if let Decoded::Answered(answer) = decoded {
        answered(core, to, Some(SettledCall { serial: 0, tool, answer }), out);
        return;
    } else {
        decoded
    };
    let (key, recorded) = match &decoded {
        Decoded::Act { completion, position, .. } => (key(run, attempt, *completion, *position), true),
        Decoded::Read { completion, position, read, .. } => {
            (key(run, attempt, *completion, *position), recorded_read(read))
        }
        Decoded::Staged { completion, position, recorded, .. } => {
            (key(run, attempt, *completion, *position), *recorded)
        }
        Decoded::Answered(_) => unreachable!("answered at decode"),
    };
    if key.completion == 0 || !core.current_proof(key.task, key.attempt) {
        let answer = SettledAnswer::Host { error: true, body: copy_of(b"invalid call") };
        answered(core, to, Some(SettledCall { serial: 0, tool, answer }), out);
        drop_staged(decoded, out);
        return;
    }
    if recorded {
        if let Some(call) = core.call_settled.get(&key).cloned() {
            // A concurrent arrival can see the record before its write is durable.
            core.hosting.port.hold_answer(to, call, out);
            drop_staged(decoded, out);
            return;
        }
        if !core.call_room(key) {
            out.push(Request::Now(Peer::Hosting(Assemble::CallRoomRefused { key, tool })));
            answered(core, to, None, out);
            drop_staged(decoded, out);
            return;
        }
    }
    match decoded {
        Decoded::Act { op, carrying, .. } => {
            if let Some(act) = core.run_act(key, to, *op, carrying) {
                core_event(core, env, CoreEvent::Hosting(act), out);
            }
        }
        Decoded::Read { standing, read, .. } => {
            let reader = Reader::Run { to, key, standing };
            core_event(core, env, CoreEvent::Read { reader, read }, out);
        }
        Decoded::Staged { connector, owner, checks, named_tasks, answers, .. } => {
            if !crate::request_context::fits(&env.limits, &named_tasks) {
                drop_owner(connector, owner, out);
                let answer = SettledAnswer::Host { error: true, body: copy_of(b"too many named tasks") };
                answered(core, to, Some(SettledCall { serial: 0, tool, answer }), out);
                return;
            }
            let Some(caller) = caller(core, &env.limits, key.task) else {
                drop_owner(connector, owner, out);
                let answer = SettledAnswer::Host { error: true, body: copy_of(b"invalid call") };
                answered(core, to, Some(SettledCall { serial: 0, tool, answer }), out);
                return;
            };
            let part = if recorded { core.call_parts.get(&key) } else { None };
            let disposition = disposition(part);
            if disposition == requests::Disposition::Fresh {
                if core.settling && !recorded {
                    drop_owner(connector, owner, out);
                    answered(core, to, None, out);
                    return;
                }
                if let Some(admission) = admission::judge(core, env, key, &caller, checks) {
                    drop_owner(connector, owner, out);
                    out.push(Request::Now(Peer::Hosting(Assemble::Refused {
                        to,
                        key,
                        name,
                        tool,
                        admission: Some(admission),
                    })));
                    return;
                }
            }
            let deadline = Wall::from_nanos(env.wall.as_nanos().saturating_add(deadline.as_nanos()));
            let named_tasks = crate::request_context::read(core, &named_tasks);
            let answering = if let Some(question) = answers {
                Some(requests::Answering { question, asker: question_asker(core, key.task, question) })
            } else {
                None
            };
            let ask = requests::Ask::Call { owner, to, key, deadline, caller, disposition, named_tasks, answering };
            out.push(match disposition {
                requests::Disposition::Decided => {
                    let part = core.call_parts.get(&key).expect("decided call has a retained part");
                    Request::AskDecided(connector, ask, Box::new(part.clone()))
                }
                requests::Disposition::Fresh | requests::Disposition::Effect { .. } => {
                    Request::Ask(connector, Ask::Requests(ask))
                }
            });
        }
        Decoded::Answered(_) => unreachable!("an answer given at decode returned at the fleet fence"),
    }
}

pub(super) fn caller(core: &Core, limits: &Limits, task: u64) -> Option<Box<requests::Caller>> {
    use jig_domain_contract::ops::Party;

    let delegation = core.tasks.delegation(task)?;
    let context = core.tasks.run_context(task)?;
    let project = delegation.project;
    let tools = core.call_tools(context.executor);
    let tool_families = core.settings.tools;
    let creating_offer = match delegation.requester {
        Party::Person(person) => Some(Box::new(core.creating_offer(project, person, limits.tasks.tree_tasks))),
        Party::Task(_) | Party::Deployment { .. } => None,
    };
    let roster = crate::settings::facts::roster(core, project);
    let tail_priority = core.tasks.tail_priority(project);
    Some(Box::new(requests::Caller {
        context,
        delegation,
        project_open: core.open_project(project),
        tools,
        tool_families,
        creating_offer,
        roster,
        tail_priority,
    }))
}

fn question_asker(core: &Core, chat: u64, question: u64) -> Option<Box<jig_domain_contract::ops::RunContext>> {
    let row = core.tasks.task(chat)?;
    let person = core.conversation_requester(row)?;
    let ticket = core.tasks.question_ticket(chat, question)?;
    if ticket.asked == chat && ticket.by.is_none() && core.people.question_person(chat, question) == Some(person) {
        core.tasks.task_context(ticket.asker)
    } else {
        None
    }
}

fn drop_staged(decoded: Decoded, out: &mut Queue<Request>) {
    match decoded {
        Decoded::Staged { connector, owner, .. } => drop_owner(connector, owner, out),
        Decoded::Act { .. } | Decoded::Read { .. } | Decoded::Answered(_) => {}
    }
}

fn drop_owner(connector: Connector, owner: Token, out: &mut Queue<Request>) {
    out.push(Request::Ask(connector, Ask::Requests(requests::Ask::Drop { owner })));
}

fn disposition(part: Option<&CallPart>) -> requests::Disposition {
    let Some(part) = part else { return requests::Disposition::Fresh };
    if let CallPart::Effect { connector, entry, deadline, outcome } = part {
        return requests::Disposition::Effect {
            connector: *connector,
            entry: *entry,
            deadline: *deadline,
            outcome: *outcome,
        };
    }
    requests::Disposition::Decided
}

fn recorded_read(read: &crate::reads::Read) -> bool {
    if let crate::reads::Read::Recall { .. } = read {
        return true;
    }
    false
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
            out.push(Request::Now(Peer::Hosting(Assemble::Refused {
                to: ReplyTo::new(token),
                key,
                name,
                tool,
                admission: None,
            })));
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

pub(in crate::engine) fn recall_loaded_note(
    core: &Core,
    limits: &Limits,
    (task, attempt): (u64, u64),
    name: u64,
    revision: u32,
    entry: Option<Box<notes::Entry>>,
) -> LoadedNote {
    if !core.current_proof(task, attempt) {
        return LoadedNote::Inaccessible;
    }
    let Some(entry) = entry else { return LoadedNote::Missing };
    if entry.name != name || !notes::valid_entry(&entry, &limits.notes) || !core.note_readable(task, &entry.scope) {
        return LoadedNote::Inaccessible;
    }
    if entry.revision != revision {
        return LoadedNote::Moved { revision: entry.revision };
    }
    LoadedNote::Entry(entry)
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
