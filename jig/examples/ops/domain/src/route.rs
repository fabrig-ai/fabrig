//! Route a marked output within its decision; route a released output by
//! its peer (jig/docs/design/domain/root.md, 3 and 5).
use crate::assemble::assemble;
use crate::domain::{Work, now, write};
use crate::{CallBody, ClientSubject, Domain, Event, Key, Limits, ObservabilityOutput, Output, Record, Timer, Write};
use alloc::boxed::Box;
use jig_domain_contract as jig;
use jig_domain_core as core;
use jig_domain_core::engine::{
    Peer,
    host::{self, Hosting},
    party, store,
};
use jig_ops_domain_connectors::{Connector, connector, number};
use jig_ops_domain_infrastructure as infrastructure;
use jig_ops_domain_observability as observability;
use skein_lib::{Decision, Env, Queue, ReplyTo, Token, Wall};

pub(crate) fn work(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision<Write, Output>,
    item: Work,
    work: &mut Queue<Work>,
    out: &mut Queue<core::Request>,
) {
    match item {
        Work::Input(Event::Jig(input)) => {
            // Ops serves no public reads. Its public class uses the normal watermark.
            if let core::Event::Party(party::In::PublicRead { reply, .. }) = input {
                decision.push_held(Output::Jig(Peer::Party(party::Out::PublicRead {
                    reply,
                    answer: core::PublicAnswer::Busy,
                })));
            } else {
                domain.step_engine(env, input, out);
            }
        }
        Work::Input(Event::Observability(event)) => observability(domain, env, decision, Some(event), work),
        Work::Input(Event::Infrastructure(event)) => infrastructure(domain, env, decision, Some(event), work, out),
        Work::Input(Event::Store(_)) => unreachable!("store terminals belong to the journal"),
        Work::Input(
            entrance @ (Event::WatchApplication { .. }
            | Event::ReadApplication { .. }
            | Event::Application { .. }
            | Event::StagedCall { .. }
            | Event::Effect { .. }),
        ) => application(domain, env, entrance, work),
        Work::Timer(timer) => match timer {
            Timer::Core(timer) => core::fire(domain.engine_at(env), &env.with(env.limits.engine), timer, out),
            Timer::Observability => observability(domain, env, decision, None, work),
            Timer::Infrastructure => infrastructure(domain, env, decision, None, work, out),
            Timer::Finish => {}
        },
    }
}

fn send(work: &mut Queue<Work>, event: Event) {
    work.push(Work::Input(event));
}

fn jig(work: &mut Queue<Work>, input: core::Event) {
    send(work, Event::Jig(input));
}

fn application(domain: &mut Domain, env: &Env<Limits>, event: Event, work: &mut Queue<Work>) {
    match event {
        Event::WatchApplication { watcher, sign_in, scope, subject, window } => {
            let token = domain.token();
            let number = prepare_subject(token, subject, work);
            jig(
                work,
                core::Event::Party(party::In::Watch {
                    watcher,
                    sign_in,
                    subject: core::documents::Watched::Application { scope, connector: number, subject: token },
                    window,
                }),
            );
        }
        Event::ReadApplication { reply, sign_in, scope, subject } => {
            let token = domain.token();
            let number = prepare_subject(token, subject, work);
            jig(
                work,
                core::Event::Party(party::In::Read {
                    reader: core::reads::Reader::Party { reply, sign_in },
                    read: core::reads::Read::Application {
                        scope,
                        connector: number,
                        read: token,
                        window: core::documents::Window { rows: env.limits.engine.documents.rows, after: None },
                    },
                }),
            );
        }
        Event::Application { reply_to, sign_in, key, project, digest, value } => {
            let owner = domain.token();
            send(work, Event::Infrastructure(infrastructure::Event::ApplicationPrepare { owner, value }));
            jig(
                work,
                core::Event::Party(party::In::Act {
                    act: Box::new(jig_domain_contract::ops::Act::one(
                        jig_domain_contract::ops::Actor::Party { reply: reply_to, sign_in, key },
                        jig_domain_core::people::ApplicationScope::Project(project),
                        jig_domain_contract::ops::Op::Application {
                            connector: number(Connector::Infrastructure),
                            digest,
                        },
                    )),
                    carrying: Some(core::Carrying::Application { owner, carried: None, named_tasks: Box::new([]) }),
                    models: Box::new([]),
                }),
            );
        }
        Event::StagedCall { channel, call } => {
            let crate::StagedCall { key, name, tool, input, deadline, body } = *call;
            let (connector, writes, checks): (_, _, Box<[host::CallCheck]>) = match &body {
                CallBody::Read { description, .. } => {
                    (Connector::Observability, false, Box::new([host::CallCheck::Read(Box::new(description.clone()))]))
                }
                CallBody::Effect { .. } => (Connector::Infrastructure, true, Box::new([])),
            };
            let owner = domain.token();
            domain.staged_calls.insert(owner, (tool.clone(), body)).expect("one call staged for its fence");
            jig(
                work,
                core::Event::Host(
                    channel,
                    host::In::Call(Box::new(host::Call {
                        run: Token::new(key.task),
                        attempt: Token::new(key.attempt),
                        name,
                        tool,
                        input,
                        writes,
                        deadline,
                        decoded: host::Decoded::Staged {
                            completion: key.completion,
                            position: key.position,
                            connector: jig::Connector(number(connector)),
                            owner,
                            recorded: writes,
                            checks,
                            named_tasks: Box::new([]),
                            answers: None,
                        },
                    })),
                ),
            );
        }
        Event::Effect { to, key, effect, deadline, proposal } => {
            start_effect(domain, env, to, key, effect, deadline, proposal, work);
        }
        Event::Jig(_) | Event::Infrastructure(_) | Event::Observability(_) | Event::Store(_) => {
            unreachable!("not an application entrance")
        }
    }
}

fn prepare_subject(token: Token, subject: ClientSubject, work: &mut Queue<Work>) -> u16 {
    match subject {
        ClientSubject::Infrastructure(subject) => {
            send(work, Event::Infrastructure(infrastructure::Event::DocumentPrepare { token, subject }));
            number(Connector::Infrastructure)
        }
        ClientSubject::Observability(subject) => {
            send(work, Event::Observability(observability::Event::DocumentPrepare { token, subject }));
            number(Connector::Observability)
        }
    }
}

pub(crate) fn engine_out(
    domain: &mut Domain,
    decision: &mut Decision<Write, Output>,
    out: &mut Queue<core::Request>,
    work: &mut Queue<Work>,
) {
    for _ in 0..out.len() {
        match out.pop().expect("engine output count") {
            core::Request::Write(stored) => store_write(domain, decision, stored),
            core::Request::Ask(owner, request) => ask(domain, owner, request, work),
            core::Request::AskDecided(owner, request, _) => {
                let jig::requests::Ask::Call { .. } = &request else {
                    unreachable!("typed parts accompany call asks");
                };
                ask(domain, owner, jig::Ask::Requests(request), work);
            }
            core::Request::AskApplication(_) => unreachable!("ops does not judge party acts"),
            core::Request::Held(peer) => {
                if let Some(output) = assembled(domain, peer, work) {
                    decision.push_held(output);
                }
            }
            core::Request::Now(peer) => {
                if let Some(output) = assembled(domain, peer, work) {
                    now(domain, output);
                }
            }
        }
    }
}

fn assembled(domain: &mut Domain, peer: Peer, work: &mut Queue<Work>) -> Option<Output> {
    let assembled = assemble(domain, peer);
    if let Some((owner, subject)) = assembled.forget {
        let event = match connector(owner) {
            Some(Connector::Infrastructure) => Event::Infrastructure(infrastructure::Event::DocumentForget { subject }),
            Some(Connector::Observability) => Event::Observability(observability::Event::DocumentForget { subject }),
            None => unreachable!("configured connector"),
        };
        send(work, event);
    }
    assembled.output
}

// Staged calls still belong to the root until the engine takes them up or
// drops them. All other asks go to the numbered connector unread.
fn ask(domain: &mut Domain, owner: jig::Connector, request: jig::Ask, work: &mut Queue<Work>) {
    match request {
        jig::Ask::Requests(jig::requests::Ask::Call { owner: staged, to, key, deadline, .. }) => {
            let (tool, body) = domain.staged_calls.remove(&staged).expect("the engine takes up one staged call");
            if domain.stopping || domain.settling {
                jig(work, core::Event::Hosting(Hosting::Answered { to, answer: None }));
            } else {
                match (connector(owner.0), body) {
                    (Some(Connector::Observability), CallBody::Read { read, .. }) => {
                        let token = domain.token();
                        domain.read_calls.insert(token, ReadCall { to, tool }).expect("uncapped read calls");
                        send(work, Event::Observability(observability::Event::StagedRead { token, read }));
                    }
                    (Some(Connector::Infrastructure), CallBody::Effect { effect, proposal }) => {
                        send(work, Event::Effect { to, key, effect, deadline, proposal });
                    }
                    (Some(Connector::Observability), CallBody::Effect { .. })
                    | (Some(Connector::Infrastructure), CallBody::Read { .. })
                    | (None, _) => unreachable!("staged request belongs to the named connector"),
                }
            }
        }
        jig::Ask::Requests(jig::requests::Ask::Drop { owner }) if domain.staged_calls.remove(&owner).is_some() => {}
        request @ (jig::Ask::Lifecycle(_)
        | jig::Ask::Resources(_)
        | jig::Ask::Effects(_)
        | jig::Ask::Topics(_)
        | jig::Ask::Parts(_)
        | jig::Ask::Procedures(_)
        | jig::Ask::Projections(_)
        | jig::Ask::Settings(_)
        | jig::Ask::Requests(_)) => match connector(owner.0) {
            Some(Connector::Infrastructure) => send(work, Event::Infrastructure(infrastructure::Event::Ask(request))),
            Some(Connector::Observability) => send(work, Event::Observability(observability::Event::Ask(request))),
            None => unreachable!("configured connector"),
        },
    }
}

/// The iteration feeds each callback back as one event, in release order.
pub(crate) fn released(output: Output) -> Output {
    match output {
        Output::Jig(Peer::Resume(resume)) => Output::ToChild(Box::new(Event::Jig(core::Event::Resume(resume)))),
        Output::Jig(Peer::Connector(owner, released)) => Output::ToChild(Box::new(match connector(owner.0) {
            Some(Connector::Infrastructure) => Event::Infrastructure(infrastructure::Event::Released(released)),
            Some(Connector::Observability) => Event::Observability(observability::Event::Released(released)),
            None => unreachable!("configured connector"),
        })),
        Output::Infrastructure(infrastructure::Held::AfterCommit(event)) => {
            Output::ToChild(Box::new(Event::Infrastructure(*event)))
        }
        Output::Observability(ObservabilityOutput::Held(observability::Held::AfterCommit(event))) => {
            Output::ToChild(Box::new(Event::Observability(*event)))
        }
        external @ (Output::Jig(
            Peer::Store(_)
            | Peer::Host(..)
            | Peer::Party(_)
            | Peer::Application(_)
            | Peer::Account(_)
            | Peer::Hosting(_),
        )
        | Output::ApplicationDocument { .. }
        | Output::Application { .. }
        | Output::Commit { .. }
        | Output::Observability(_)
        | Output::Infrastructure(_)
        | Output::ToChild(_)
        | Output::Stop) => external,
    }
}

fn store_write(domain: &mut Domain, decision: &mut Decision<Write, Output>, stored: store::Write) {
    match stored {
        store::Write::Wires => write(domain, decision, Write::Wires),
        store::Write::Output { task, record } => write(domain, decision, Write::Output { task, record }),
        store::Write::DropHistory { task } => {
            write(domain, decision, Write::DropHistory { task });
        }
        store::Write::DropTranscript { task } => {
            write(domain, decision, Write::DropTranscript { task });
        }
        store::Write::CopySettingsRevision(number) => {
            write(domain, decision, Write::CopySettingsRevision(number));
        }
        store::Write::Save(record) => {
            write(domain, decision, Write::Save(Record::Core(record)));
        }
        store::Write::Erase(key) => write(domain, decision, Write::Erase(Key::Core(key))),
    }
}

#[expect(clippy::too_many_arguments, reason = "the staged effect's envelope and typed part")]
fn start_effect(
    domain: &mut Domain,
    env: &Env<Limits>,
    to: ReplyTo,
    key: core::CallKey,
    effect: infrastructure::Effect,
    deadline: Wall,
    proposal: Option<Box<[u8]>>,
    work: &mut Queue<Work>,
) {
    let request = domain.token();
    let number = number(Connector::Infrastructure);
    let mut out = Queue::uncapped();
    request_effect_owner(domain, env, number, request, &mut out);
    let Some(core::Request::Ask(connector, jig::Ask::Effects(jig::effects::Ask::Owner { request: echoed, owner }))) =
        out.pop()
    else {
        unreachable!("the engine gives the effect owner within the step");
    };
    assert!(connector.0 == number && echoed == request && out.is_empty(), "one matching owner notification");
    let origin = match proposal {
        Some(reason) => core::EffectOrigin::Propose { to, key, reason, as_holder: false },
        None => core::EffectOrigin::Call { to, key, deadline },
    };
    send(work, Event::Infrastructure(infrastructure::Event::StageEffect { owner, effect }));
    jig(work, core::Event::Connector(connector, jig::Up::Effects(jig::effects::Up::Start { owner, origin })));
}

// Take the owner inline so staging and Start keep their places among siblings.
fn request_effect_owner(
    domain: &mut Domain,
    env: &Env<Limits>,
    number: u16,
    request: Token,
    out: &mut Queue<core::Request>,
) {
    domain.step_engine(
        env,
        core::Event::Connector(jig::Connector(number), jig::Up::Effects(jig::effects::Up::Owner { request })),
        out,
    );
}

/// One connector read's route back to the engine.
#[derive(Debug)]
pub(crate) struct ReadCall {
    to: ReplyTo,
    tool: Box<[u8]>,
}

fn infrastructure(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision<Write, Output>,
    event: Option<infrastructure::Event>,
    work: &mut Queue<Work>,
    out: &mut Queue<core::Request>,
) {
    use infrastructure::Out as I;
    let number = number(Connector::Infrastructure);
    let child_env = env.with(env.limits.infrastructure);
    let mut said = Queue::uncapped();
    match event {
        Some(event) => infrastructure::step(&mut domain.infrastructure, &child_env, event, &mut said),
        None => infrastructure::fire(&mut domain.infrastructure, &child_env, &mut said),
    }
    for _ in 0..said.len() {
        match said.pop().expect("connector output count") {
            I::Up(up) => {
                if let jig::Up::Effects(jig::effects::Up::Owner { request }) = up {
                    request_effect_owner(domain, env, number, request, out);
                } else {
                    jig(work, core::Event::Connector(jig::Connector(number), up));
                }
            }
            I::Write(request) => match request {
                infrastructure::Write::Save { record } => {
                    write(domain, decision, Write::Save(Record::Infrastructure(record)));
                }
                infrastructure::Write::Erase { key } => write(domain, decision, Write::Erase(Key::Infrastructure(key))),
            },
            I::Held(held) => decision.push_held(Output::Infrastructure(held)),
            I::Now(request) => match request {},
        }
    }
}

fn observability(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision<Write, Output>,
    event: Option<observability::Event>,
    work: &mut Queue<Work>,
) {
    use observability::Out as O;
    let number = number(Connector::Observability);
    let child_env = env.with(env.limits.observability);
    let mut said = Queue::uncapped();
    match event {
        Some(event) => observability::step(&mut domain.observability, &child_env, event, &mut said),
        None => observability::fire(&mut domain.observability, &child_env, &mut said),
    }
    for _ in 0..said.len() {
        match said.pop().expect("connector output count") {
            O::Up(up) => jig(work, core::Event::Connector(jig::Connector(number), up)),
            O::Write(request) => match request {
                observability::Write::Save { record } => {
                    write(domain, decision, Write::Save(Record::Observability(record)));
                }
                observability::Write::Erase { key } => write(domain, decision, Write::Erase(Key::Observability(key))),
            },
            O::Held(held) => decision.push_held(Output::Observability(ObservabilityOutput::Held(held))),
            O::Now(output) => now(domain, Output::Observability(ObservabilityOutput::Now(output))),
            O::StagedReadAnswer { token, bytes } => {
                if let Some(call) = domain.read_calls.remove(&token) {
                    match bytes {
                        Some(bytes) => read_answer(call, false, bytes, work),
                        None => read_answer(call, true, Box::from(&b"unavailable"[..]), work),
                    }
                }
            }
            O::Changed { service } => send(
                work,
                Event::Infrastructure(infrastructure::Event::ObservedServiceChanged {
                    environment: service.environment,
                    name: service.name,
                }),
            ),
        }
    }
}

fn read_answer(call: ReadCall, error: bool, body: Box<[u8]>, work: &mut Queue<Work>) {
    let answer = core::SettledCall { serial: 0, tool: call.tool, answer: core::SettledAnswer::Host { error, body } };
    jig(work, core::Event::Hosting(Hosting::Answered { to: call.to, answer: Some(answer) }));
}
