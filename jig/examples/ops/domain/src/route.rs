//! Each variant fixes its destination. Replace connector arms when copying;
//! retain the journal marks and the engine's ports (domain/root.md, 5).
use crate::domain::{Work, child, held, now, write};
use crate::{CallBody, Domain, Event, Key, Limits, Output, Record, Released, Store, Write};
use alloc::boxed::Box;
use jig_domain_contract as jig;
use jig_domain_core as core;
use jig_domain_core::engine::{
    self, In, Out, Peer, application,
    host::{self, Assemble, Hosting},
    store,
};
use jig_ops_domain_connectors::Connector;
use jig_ops_domain_infrastructure as infrastructure;
use jig_ops_domain_observability as observability;
use skein_lib::{Decision, Env, Queue, ReplyTo, Token};

pub(crate) fn work(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision<Write, Output>,
    item: Work,
    work: &mut Queue<Work>,
) {
    match item {
        Work::Event(event) => event_in(domain, env, decision, event, work),
        Work::Core(event) => {
            let event = match domain.charter_room.settings(&domain.engine.core().current, event) {
                Ok(event) => event,
                Err((to, at, setting, failure)) => {
                    let why = jig_domain_people::Refusal::Judged { at, setting, why: failure.words() };
                    held(
                        decision,
                        Output::Core(core::Held::PeopleReply { to, reply: jig_domain_people::Reply::Refused(why) }),
                    );
                    return;
                }
            };
            let mut out = Queue::uncapped();
            engine::step(&mut domain.engine, &env.with(env.limits.core), In::Core(event), &mut out);
            engine_out(domain, env, decision, out, work);
        }
        Work::Engine(input) => {
            let mut out = Queue::uncapped();
            engine::step(&mut domain.engine, &env.with(env.limits.core), input, &mut out);
            engine_out(domain, env, decision, out, work);
        }
        Work::Finish => {}
        Work::ResumeFleet => {
            let requests = core::resume_fleet(domain.engine.core_mut(), &env.with(env.limits.core));
            core_out(domain, env, decision, requests, work);
        }
        Work::Infrastructure(event) => {
            let mut out = Queue::uncapped();
            infrastructure::step(&mut domain.infrastructure, &env.with(env.limits.infrastructure), event, &mut out);
            for _ in 0..out.len() {
                let request = out.pop().expect("connector output count");
                infrastructure_out(domain, decision, request, work);
            }
        }
        Work::Observability(event) => {
            let mut out = Queue::uncapped();
            observability::step(&mut domain.observability, &env.with(env.limits.observability), event, &mut out);
            for _ in 0..out.len() {
                let request = out.pop().expect("connector output count");
                observability_out(domain, decision, request, work);
            }
        }
    }
}

#[expect(clippy::too_many_lines, reason = "the application input vocabulary is routed exhaustively")]
fn event_in(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision<Write, Output>,
    event: Event,
    work: &mut Queue<Work>,
) {
    match event {
        Event::WatchApplication { watcher, sign_in, scope, subject, window } => {
            let token = domain.token();
            let number = crate::client_documents::prepare(token, subject, work);
            work.push(Work::Core(core::Event::Watch {
                watcher,
                sign_in,
                subject: core::documents::Watched::Application { scope, connector: number, subject: token },
                window,
            }));
        }
        Event::ReadApplication { reply, sign_in, scope, subject } => {
            let token = domain.token();
            let number = crate::client_documents::prepare(token, subject, work);
            work.push(Work::Core(core::Event::Read {
                reader: core::reads::Reader::Party { reply, sign_in },
                read: core::reads::Read::Application {
                    scope,
                    connector: number,
                    read: token,
                    window: core::documents::Window { rows: env.limits.core.documents.rows, after: None },
                },
            }));
        }
        Event::Application { reply_to, sign_in, key, project, digest, value } => {
            let owner = domain.token();
            work.push(Work::Infrastructure(infrastructure::Event::ApplicationPrepare { owner, value }));
            work.push(Work::Core(core::Event::Act {
                act: Box::new(jig_domain_contract::ops::Act::one(
                    jig_domain_contract::ops::Actor::Party { reply: reply_to, sign_in, key },
                    jig_domain_people::ApplicationScope::Project(project),
                    jig_domain_contract::ops::Op::Application {
                        connector: jig_ops_domain_connectors::number(Connector::Infrastructure),
                        digest,
                    },
                )),
                carrying: Some(core::Carrying::Application { owner, carried: None }),
                models: Box::new([]),
            }));
        }
        Event::Core(core::Event::PublicRead { reply, .. }) => {
            held(decision, Output::Core(core::Held::PublicRead { reply, answer: core::PublicAnswer::Busy }));
        }
        Event::Core(event) => work.push(Work::Core(event)),
        Event::Engine(input) => work.push(Work::Engine(input)),
        Event::Infrastructure(event) => work.push(Work::Infrastructure(event)),
        Event::Observability(event) => work.push(Work::Observability(event)),
        Event::Host { channel, input } => work.push(Work::Engine(In::Host(channel, input))),
        Event::Restart { pending } => {
            work.push(Work::Engine(In::Store(store::In::Opened { pending })));
        }
        Event::Store(store) => match store {
            Store::Engine(answer) => work.push(Work::Engine(In::Store(answer))),
            Store::Loaded(event) => work.push(Work::Core(event)),
            Store::Committed { .. } | Store::Failed { .. } => unreachable!("store terminals belong to the journal"),
        },
        Event::Released(released) => match released {
            Released::Core(event) => work.push(Work::Core(event)),
            Released::Hosting(input) => work.push(Work::Engine(In::Hosting(Hosting::Assembled(input)))),
            Released::Unencodable { channel, run, attempt } => {
                work.push(Work::Engine(crate::link::invalid_assignment(channel, run, attempt)));
            }
            Released::Infrastructure(event) => work.push(Work::Infrastructure(event)),
            Released::Observability(event) => work.push(Work::Observability(event)),
            Released::Resume(resume) => work.push(Work::Engine(In::Resume(resume))),
            Released::Connector(number, released) => match jig_ops_domain_connectors::connector(number.0) {
                Some(Connector::Infrastructure) => {
                    work.push(Work::Infrastructure(infrastructure::Event::Released(released)));
                }
                Some(Connector::Observability) => {
                    work.push(Work::Observability(observability::Event::Released(released)));
                }
                None => unreachable!("configured connector"),
            },
        },
        Event::StagedCall { channel, call } => {
            let crate::StagedCall { key, name, tool, deadline, body } = *call;
            let (connector, writes) = match &body {
                CallBody::Read(_) => (Connector::Observability, false),
                CallBody::Effect { .. } => (Connector::Infrastructure, true),
            };
            let owner = domain.token();
            domain.staged_calls.insert(owner, (tool.clone(), body)).expect("one call staged for its fence");
            work.push(Work::Engine(In::Host(
                channel,
                host::In::Call(Box::new(host::Call {
                    run: Token::new(key.task),
                    attempt: Token::new(key.attempt),
                    name,
                    tool,
                    writes,
                    deadline,
                    decoded: host::Decoded::Staged {
                        completion: key.completion,
                        position: key.position,
                        connector: jig::Connector(jig_ops_domain_connectors::number(connector)),
                        owner,
                    },
                })),
            )));
        }
        Event::Hosting(input) => work.push(Work::Engine(In::Hosting(input))),
        Event::CallAnswered { to, call } => {
            work.push(Work::Engine(In::Hosting(Hosting::Answered { to, answer: Some(call) })));
        }
        Event::ConnectorRead { to, task, name: _, tool, read } => {
            crate::assemble::connector_read(domain, env, to, task, tool, read, work);
        }
        Event::Effect { to, key, effect, deadline, proposal } => {
            let owner = domain.engine.core_mut().effect_owner();
            let origin = match proposal {
                Some(reason) => core::EffectOrigin::Propose { to, key, reason, as_holder: false },
                None => core::EffectOrigin::Call { to, key, deadline },
            };
            work.push(Work::Infrastructure(infrastructure::Event::StageEffect { owner, effect }));
            work.push(Work::Engine(In::Connector(
                jig::Connector(jig_ops_domain_connectors::number(Connector::Infrastructure)),
                jig::Up::Effects(jig::effects::Up::Start { owner, origin }),
            )));
        }
        Event::Timer(timer) => {
            let mut out = Queue::uncapped();
            engine::fire(&mut domain.engine, &env.with(env.limits.core), timer, &mut out);
            engine_out(domain, env, decision, out, work);
        }
        Event::InfrastructureTimer => {
            let mut out = Queue::uncapped();
            infrastructure::fire(&mut domain.infrastructure, &env.with(env.limits.infrastructure), &mut out);
            for _ in 0..out.len() {
                let request = out.pop().expect("connector output count");
                infrastructure_out(domain, decision, request, work);
            }
        }
        Event::ObservabilityTimer => {
            let mut out = Queue::uncapped();
            observability::fire(&mut domain.observability, &env.with(env.limits.observability), &mut out);
            for _ in 0..out.len() {
                let request = out.pop().expect("connector output count");
                observability_out(domain, decision, request, work);
            }
        }
    }
}

fn engine_out(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision<Write, Output>,
    mut out: Queue<Out>,
    work: &mut Queue<Work>,
) {
    for _ in 0..out.len() {
        match out.pop().expect("engine output count") {
            Out::Core(request) => core_request(domain, decision, request, work),
            Out::Write(write) => core_request(domain, decision, core::Request::Write(write), work),
            Out::Now(Peer::Application(report)) => match report {
                application::Out::Numbered { commits } => domain.restored_commits = Some(commits),
                application::Out::Start { phase } => {
                    if domain.start_phase() == Some(core::start::Phase::LoadCore)
                        && phase != Some(core::start::Phase::LoadCore)
                        && let Err(failure) = domain.charter_room.current(&domain.engine.core().current)
                    {
                        domain.start_failure = Some((core::start::Phase::LoadCore, failure.restore_failure()));
                        domain.journal.stop();
                        return;
                    }
                    domain.start = crate::domain::StartState::Reported(phase);
                    #[cfg(test)]
                    if let Some(phase) = phase {
                        domain.start_phases.push(phase).expect("the start's finite phase list");
                    }
                }
                application::Out::Refused { phase, failure } => {
                    domain.start_failure = Some((phase, failure));
                    domain.journal.stop();
                }
                application::Out::RestoreRefused => {
                    assert!(domain.engine.core().start_failure().is_some(), "a refused row records its start failure");
                }
                application::Out::BriefFailed { .. }
                | application::Out::Workers(_)
                | application::Out::Providers(_)
                | application::Out::Catalogue { .. }
                | application::Out::RequestRefused { .. } => {}
                other @ (application::Out::Indexed { .. }
                | application::Out::Recalled { .. }
                | application::Out::NotesRefused { .. }
                | application::Out::RecipesMoved { .. }
                | application::Out::ChartersRefused { .. }) => now(domain, Output::EngineApplication(other)),
                application::Out::ProjectMade { .. }
                | application::Out::Acted { .. }
                | application::Out::Drained
                | application::Out::Restarting { .. } => {
                    unreachable!("application output is held")
                }
            },
            Out::Held(Peer::Hosting(value)) => hosting_held(decision, value),
            Out::Now(Peer::Hosting(value)) => hosting_now(domain, value),
            Out::Held(Peer::Application(value)) => application_held(decision, value),
            Out::Now(Peer::Account(request)) => now(domain, Output::Account(request)),
            Out::Now(Peer::Host(channel, down)) => {
                let output = crate::link::delivery(domain, env, channel, down);
                now(domain, output);
            }
            Out::Held(Peer::Host(channel, down)) => held(decision, crate::link::delivery(domain, env, channel, down)),
            Out::Now(Peer::Store(_) | Peer::Connector(..) | Peer::Resume(_)) | Out::Held(Peer::Account(_)) => {
                unreachable!("engine port output mark")
            }
            Out::Held(Peer::Resume(resume)) => child(decision, Released::Resume(resume)),
            Out::Ask(_, jig::Ask::Requests(jig::requests::Ask::Call { owner, to, key, deadline })) => {
                let (tool, body) = domain.staged_calls.remove(&owner).expect("the engine takes up one staged call");
                if domain.engine.core().stopping() || domain.engine.core().settling() {
                    work.push(Work::Engine(In::Hosting(Hosting::Answered { to, answer: None })));
                } else {
                    match body {
                        CallBody::Read(read) => {
                            crate::assemble::connector_read(domain, env, to, key.task, tool, read, work);
                        }
                        CallBody::Effect { effect, proposal } => {
                            work.push(Work::Event(Event::Effect { to, key, effect, deadline, proposal }));
                        }
                    }
                }
            }
            Out::Ask(_, jig::Ask::Requests(jig::requests::Ask::Drop { owner }))
                if domain.staged_calls.remove(&owner).is_some() => {}
            Out::Ask(number, ask) => match jig_ops_domain_connectors::connector(number.0) {
                Some(Connector::Infrastructure) => work.push(Work::Infrastructure(infrastructure::Event::Ask(ask))),
                Some(Connector::Observability) => work.push(Work::Observability(observability::Event::Ask(ask))),
                None => unreachable!("configured connector"),
            },
            Out::Held(Peer::Connector(connector, released)) => {
                child(decision, Released::Connector(connector, released));
            }
            Out::Held(Peer::Store(load)) => held(decision, Output::Store(load)),
        }
    }
}

fn hosting_held(decision: &mut Decision<Write, Output>, value: Assemble) {
    match value {
        Assemble::Claimed(claimed) => child(decision, Released::Hosting(crate::assemble::assemble(*claimed))),
        Assemble::Answer { .. } => held(decision, Output::Assemble(value)),
        Assemble::Dropped { .. }
        | Assemble::Read { .. }
        | Assemble::Effect { .. }
        | Assemble::Refused { .. }
        | Assemble::NoteBusy { .. } => unreachable!("host output is now"),
    }
}

fn hosting_now(domain: &mut Domain, value: Assemble) {
    match value {
        Assemble::Dropped { .. } => {}
        Assemble::Read { .. } | Assemble::Effect { .. } | Assemble::Refused { .. } | Assemble::NoteBusy { .. } => {
            now(domain, Output::Assemble(value));
        }
        Assemble::Claimed(_) | Assemble::Answer { .. } => unreachable!("host output is held"),
    }
}

fn application_held(decision: &mut Decision<Write, Output>, value: application::Out) {
    match value {
        application::Out::ProjectMade { project } => held(decision, Output::ProjectMade { project }),
        other @ (application::Out::Drained | application::Out::Restarting { .. } | application::Out::Acted { .. }) => {
            held(decision, Output::EngineApplication(other));
        }
        application::Out::Numbered { .. }
        | application::Out::Start { .. }
        | application::Out::Refused { .. }
        | application::Out::RequestRefused { .. }
        | application::Out::RestoreRefused
        | application::Out::BriefFailed { .. }
        | application::Out::Workers(_)
        | application::Out::Providers(_)
        | application::Out::Catalogue { .. }
        | application::Out::Indexed { .. }
        | application::Out::Recalled { .. }
        | application::Out::NotesRefused { .. }
        | application::Out::RecipesMoved { .. }
        | application::Out::ChartersRefused { .. } => unreachable!("application output is now"),
    }
}

pub(crate) fn core_out(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision<Write, Output>,
    requests: Queue<core::Request>,
    work: &mut Queue<Work>,
) {
    let mut out = Queue::uncapped();
    engine::append(&mut domain.engine, &env.with(env.limits.core), requests, &mut out);
    engine_out(domain, env, decision, out, work);
}

fn core_request(
    domain: &mut Domain,
    decision: &mut Decision<Write, Output>,
    request: core::Request,
    work: &mut Queue<Work>,
) {
    match request {
        core::Request::Write(core::Write::Wires) => write(domain, decision, Write::Wires),
        core::Request::Write(core::Write::DropHistory { task }) => {
            write(domain, decision, Write::DropHistory { task });
        }
        core::Request::Write(core::Write::DropTranscript { task }) => {
            write(domain, decision, Write::DropTranscript { task });
        }
        core::Request::Write(core::Write::CopySettingsRevision(number)) => {
            write(domain, decision, Write::CopySettingsRevision(number));
        }
        core::Request::Write(core::Write::Save(record)) => {
            write(domain, decision, Write::Save(Record::Core(record)));
        }
        core::Request::Write(core::Write::Erase(key)) => write(domain, decision, Write::Erase(Key::Core(key))),
        core::Request::Held(value) => core_held(domain, decision, *value, work),
        core::Request::Now(value) => core_now(domain, *value),
        core::Request::Ask { .. } => unreachable!("connector asks cross the engine port"),
    }
}
fn core_held(domain: &mut Domain, decision: &mut Decision<Write, Output>, value: core::Held, work: &mut Queue<Work>) {
    if let core::Held::PublicRead { .. } = value {
        return;
    }
    if let core::Held::PublicWait { read } = value {
        child(decision, Released::Core(core::Event::PublicDurable { read }));
        return;
    }
    if let core::Held::Store(_) = value {
        unreachable!("store loads cross the engine port (jig/docs/design/domain/engine/vocabulary.md, 2.4)")
    }

    if let core::Held::ApplicationDelivery { watcher, connector, subject } = value {
        let document = crate::client_documents::take(domain, connector, subject);
        held(decision, Output::ApplicationDocument { watcher, document });
        return;
    }
    if let core::Held::ApplicationWatchEnded { watcher, connector, subject, why } = value {
        crate::client_documents::forget(connector, subject, work);
        held(decision, Output::Core(core::Held::WatchEnded { watcher, why }));
        return;
    }
    if let core::Held::Applied { to, connector, token } = value {
        assert!(connector == jig_ops_domain_connectors::number(Connector::Infrastructure), "application request owner");
        let outcome = domain
            .infrastructure
            .application_outcome(token)
            .expect("kept people token has its retained connector outcome");
        held(decision, Output::Application { to, outcome });
        return;
    }
    if let core::Held::Read { .. }
    | core::Held::Delivery { .. }
    | core::Held::WatchEnded { .. }
    | core::Held::PeopleReply { .. }
    | core::Held::CarriedUnused { .. }
    | core::Held::NeedArrived { .. }
    | core::Held::Result { .. }
    | core::Held::SourceSignedOut { .. } = value
    {
        held(decision, Output::Core(value));
        return;
    }
    unreachable!("connector releases cross the engine port: {value:?}");
}

fn infrastructure_out(
    domain: &mut Domain,
    decision: &mut Decision<Write, Output>,
    request: infrastructure::Out,
    work: &mut Queue<Work>,
) {
    use infrastructure::Out as I;
    let number = jig_ops_domain_connectors::number(Connector::Infrastructure);
    match request {
        I::LoadRestore => held(decision, Output::ConnectorLoad(crate::Range::Infrastructure)),
        I::Up(up) => work.push(Work::Engine(In::Connector(jig::Connector(number), up))),
        I::Save { record } => write(domain, decision, Write::Save(Record::Infrastructure(record))),
        I::Erase { key } => write(domain, decision, Write::Erase(Key::Infrastructure(key))),
        I::System(request) => held(decision, Output::Infrastructure(request)),
        I::AfterCommit(event) => child(decision, Released::Infrastructure(*event)),
        I::Continue(event) => work.push(Work::Infrastructure(*event)),
        I::Changed { resource } => work.push(Work::Infrastructure(infrastructure::Event::ResourceChanged { resource })),
        I::EffectOwner { task } => {
            let owner = domain.engine.core_mut().effect_owner();
            work.push(Work::Infrastructure(infrastructure::Event::EffectOwner { task, owner }));
        }
        I::ClientRead { reply, answer } => {
            held(decision, Output::ApplicationRead { reply, answer: crate::client_documents::infrastructure(answer) });
        }
    }
}

fn observability_out(
    domain: &mut Domain,
    decision: &mut Decision<Write, Output>,
    request: observability::Out,
    work: &mut Queue<Work>,
) {
    use observability::Out as O;
    let number = jig_ops_domain_connectors::number(Connector::Observability);
    match request {
        O::LoadRestore => held(decision, Output::ConnectorLoad(crate::Range::Observability)),
        O::Up(up) => work.push(Work::Engine(In::Connector(jig::Connector(number), up))),
        O::Save { record } => write(domain, decision, Write::Save(Record::Observability(record))),
        O::Erase { key } => write(domain, decision, Write::Erase(Key::Observability(key))),
        O::AfterCommit(event) => child(decision, Released::Observability(*event)),
        O::Continue(event) => work.push(Work::Observability(*event)),
        O::ClientRead { reply, answer } => {
            held(decision, Output::ApplicationRead { reply, answer: crate::client_documents::observability(answer) });
        }
        O::System(request @ observability::SystemRequest::Read { .. }) => now(domain, Output::Observability(request)),
        O::System(
            request @ (observability::SystemRequest::Facts { .. }
            | observability::SystemRequest::Silence { .. }
            | observability::SystemRequest::FindSilence { .. }),
        ) => held(decision, Output::Observability(request)),
        O::Answer { token, bytes } => {
            if let Some(call) = domain.read_calls.remove(&token) {
                crate::assemble::read_answer(call, false, bytes, work);
            } else {
                now(domain, Output::Read { owner: token, bytes });
            }
        }
        O::ReadRefused { token } => {
            if let Some(call) = domain.read_calls.remove(&token) {
                crate::assemble::read_answer(call, true, Box::from(&b"unavailable"[..]), work);
            }
        }
        O::WatchInterest { task, subscription, topic } => {
            work.push(Work::Engine(In::Connector(
                jig::Connector(number),
                jig::Up::Topics(jig::topics::Up::Subscribe {
                    reply: ReplyTo::new(Token::new(subscription)),
                    task,
                    subscription: jig::topics::Subscription {
                        number: subscription,
                        kind: jig::ops::SubscriptionKind::Topic { connector: number, topic },
                    },
                }),
            )));
        }
        O::AssociationRefused { task, step, reason } => {
            held(decision, Output::IncidentAssociationRefused { task, step, reason });
        }
        O::Changed { service } => work.push(Work::Infrastructure(infrastructure::Event::ObservedServiceChanged {
            environment: service.environment,
            name: service.name,
        })),
    }
}

fn core_now(domain: &mut Domain, value: core::Now) {
    match value {
        core::Now::Account(_) => unreachable!("accounts use the accounts port"),
        core::Now::Hosting(_) | core::Now::Host(_) | core::Now::PartBusy { .. } => {
            unreachable!("host work crosses the engine port")
        }
        core::Now::Application(_) => unreachable!("application reports cross the engine port"),
        other @ (core::Now::SignInRefused { .. } | core::Now::WatchRefused { .. } | core::Now::RunText { .. }) => {
            now(domain, Output::Now(other));
        }
    }
}
