//! Each variant fixes its destination. Replace connector arms when copying;
//! retain the journal marks and the engine's ports (domain/root.md, 5).
use crate::domain::{Work, child, held, now, write};
use crate::{CallBody, Domain, Event, Key, Limits, Output, Record, Released, Store, Write};
use alloc::boxed::Box;
use jig_domain_contract as jig;
use jig_domain_core as core;
use jig_domain_core::engine::{
    self, Peer, application,
    host::{self, Assemble, Hosting},
    party, store,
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
        Work::Engine(input) => {
            let mut out = Queue::uncapped();
            domain.step_engine(env, input, &mut out);
            engine_out(domain, env, decision, out, work);
        }
        Work::Finish => {}
        Work::Infrastructure(event) => {
            let mut out = Queue::uncapped();
            infrastructure::step(&mut domain.infrastructure, &env.with(env.limits.infrastructure), event, &mut out);
            for _ in 0..out.len() {
                let request = out.pop().expect("connector output count");
                infrastructure_out(domain, env, decision, request, work);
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
            work.push(Work::Engine(core::Event::Party(party::In::Watch {
                watcher,
                sign_in,
                subject: core::documents::Watched::Application { scope, connector: number, subject: token },
                window,
            })));
        }
        Event::ReadApplication { reply, sign_in, scope, subject } => {
            let token = domain.token();
            let number = crate::client_documents::prepare(token, subject, work);
            work.push(Work::Engine(core::Event::Party(party::In::Read {
                reader: core::reads::Reader::Party { reply, sign_in },
                read: core::reads::Read::Application {
                    scope,
                    connector: number,
                    read: token,
                    window: core::documents::Window { rows: env.limits.engine.documents.rows, after: None },
                },
            })));
        }
        Event::Application { reply_to, sign_in, key, project, digest, value } => {
            let owner = domain.token();
            work.push(Work::Infrastructure(infrastructure::Event::ApplicationPrepare { owner, value }));
            work.push(Work::Engine(core::Event::Party(party::In::Act {
                act: Box::new(jig_domain_contract::ops::Act::one(
                    jig_domain_contract::ops::Actor::Party { reply: reply_to, sign_in, key },
                    jig_domain_core::people::ApplicationScope::Project(project),
                    jig_domain_contract::ops::Op::Application {
                        connector: jig_ops_domain_connectors::number(Connector::Infrastructure),
                        digest,
                    },
                )),
                carrying: Some(core::Carrying::Application { owner, carried: None, named_tasks: Box::new([]) }),
                models: Box::new([]),
            })));
        }
        Event::Party(party::In::PublicRead { reply, .. }) => {
            held(decision, Output::Party(party::Out::PublicRead { reply, answer: core::PublicAnswer::Busy }));
        }
        Event::Party(input) => work.push(Work::Engine(core::Event::Party(input))),
        Event::Engine(input) => work.push(Work::Engine(input)),
        Event::Infrastructure(event) => work.push(Work::Infrastructure(event)),
        Event::Observability(event) => work.push(Work::Observability(event)),
        Event::Host { channel, input } => work.push(Work::Engine(core::Event::Host(channel, input))),
        Event::Restart { pending } => {
            work.push(Work::Engine(core::Event::Store(store::In::Opened { pending })));
        }
        Event::Store(store) => match store {
            Store::Engine(answer) => work.push(Work::Engine(core::Event::Store(answer))),
            Store::Committed { .. } | Store::Failed { .. } => unreachable!("store terminals belong to the journal"),
        },
        Event::Released(released) => match released {
            Released::Hosting(input) => work.push(Work::Engine(core::Event::Hosting(Hosting::Assembled(input)))),
            Released::Unencodable { channel, run, attempt } => {
                work.push(Work::Engine(crate::link::invalid_assignment(channel, run, attempt)));
            }
            Released::Infrastructure(event) => work.push(Work::Infrastructure(event)),
            Released::Observability(event) => work.push(Work::Observability(event)),
            Released::Resume(resume) => work.push(Work::Engine(core::Event::Resume(resume))),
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
            let crate::StagedCall { key, name, tool, input, deadline, body } = *call;
            let (connector, writes, checks): (_, _, Box<[host::CallCheck]>) = match &body {
                CallBody::Read { description, .. } => {
                    (Connector::Observability, false, Box::new([host::CallCheck::Read(Box::new(description.clone()))]))
                }
                CallBody::Effect { .. } => (Connector::Infrastructure, true, Box::new([])),
            };
            let owner = domain.token();
            domain.staged_calls.insert(owner, (tool.clone(), body)).expect("one call staged for its fence");
            work.push(Work::Engine(core::Event::Host(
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
                        connector: jig::Connector(jig_ops_domain_connectors::number(connector)),
                        owner,
                        recorded: writes,
                        checks,
                        named_tasks: Box::new([]),
                        answers: None,
                    },
                })),
            )));
        }
        Event::Hosting(input) => work.push(Work::Engine(core::Event::Hosting(input))),
        Event::CallAnswered { to, call } => {
            work.push(Work::Engine(core::Event::Hosting(Hosting::Answered { to, answer: Some(call) })));
        }
        Event::Effect { to, key, effect, deadline, proposal } => {
            let request = domain.token();
            let number = jig_ops_domain_connectors::number(Connector::Infrastructure);
            let mut out = request_effect_owner(domain, env, number, request);
            let Some(core::Request::Ask(
                connector,
                jig::Ask::Effects(jig::effects::Ask::Owner { request: echoed, owner }),
            )) = out.pop()
            else {
                unreachable!("the engine gives the effect owner within the step");
            };
            assert!(connector.0 == number && echoed == request && out.is_empty(), "one matching owner notification");
            let origin = match proposal {
                Some(reason) => core::EffectOrigin::Propose { to, key, reason, as_holder: false },
                None => core::EffectOrigin::Call { to, key, deadline },
            };
            work.push(Work::Infrastructure(infrastructure::Event::StageEffect { owner, effect }));
            work.push(Work::Engine(core::Event::Connector(
                connector,
                jig::Up::Effects(jig::effects::Up::Start { owner, origin }),
            )));
        }
        Event::Timer(timer) => {
            let mut out = Queue::uncapped();
            engine::fire(domain.engine_at(env), &env.with(env.limits.engine), timer, &mut out);
            engine_out(domain, env, decision, out, work);
        }
        Event::Continue => unreachable!("the root takes its own continuation"),
        Event::InfrastructureTimer => {
            let mut out = Queue::uncapped();
            infrastructure::fire(&mut domain.infrastructure, &env.with(env.limits.infrastructure), &mut out);
            for _ in 0..out.len() {
                let request = out.pop().expect("connector output count");
                infrastructure_out(domain, env, decision, request, work);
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

pub(crate) fn engine_out(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision<Write, Output>,
    mut out: Queue<core::Request>,
    work: &mut Queue<Work>,
) {
    for _ in 0..out.len() {
        match out.pop().expect("engine output count") {
            core::Request::AskApplication(_) => unreachable!("this application does not judge party acts"),
            core::Request::Write(write) => store_write(domain, decision, write),
            core::Request::Now(Peer::Application(report)) => match report {
                application::Out::Numbered { commits } => domain.restored_commits = Some(commits),
                application::Out::Start { phase } => {
                    domain.start = crate::domain::StartState::Reported(phase);
                    now(domain, Output::EngineApplication(application::Out::Start { phase }));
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
                    assert!(domain.start_failure.is_some(), "a refused row records its start failure");
                }
                application::Out::BriefFailed { .. }
                | application::Out::Workers(_)
                | application::Out::Providers(_)
                | application::Out::SettingsRestored { .. }
                | application::Out::SettingsBrought(_)
                | application::Out::RunSettingsRefused { .. }
                | application::Out::SettingsHead { .. }
                | application::Out::CaughtUp { .. }
                | application::Out::FundingPolicy { .. }
                | application::Out::SoleOwner { .. }
                | application::Out::FundingPeriod { .. }
                | application::Out::Status { .. }
                | application::Out::Catalogue { .. }
                | application::Out::RequestRefused { .. } => {}
                other @ (application::Out::Indexed { .. }
                | application::Out::Recalled { .. }
                | application::Out::NotesRefused { .. }
                | application::Out::RecipesMoved { .. }
                | application::Out::ChartersRefused { .. }) => now(domain, Output::EngineApplication(other)),
                application::Out::ProjectMade { .. }
                | application::Out::Acted { .. }
                | application::Out::Read { .. }
                | application::Out::Facts { .. }
                | application::Out::TaskWatch(_)
                | application::Out::Drained
                | application::Out::Restarting { .. } => {
                    unreachable!("application output is held")
                }
            },
            core::Request::Held(Peer::Party(output)) => party_held(domain, decision, output, work),
            core::Request::Now(Peer::Party(output)) => now(domain, Output::PartyNow(output)),
            core::Request::Held(Peer::Hosting(value)) => hosting_held(decision, value),
            core::Request::Now(Peer::Hosting(value)) => hosting_now(domain, value),
            core::Request::Held(Peer::Application(value)) => application_held(decision, value),
            core::Request::Now(Peer::Account(request)) => now(domain, Output::Account(request)),
            core::Request::Now(Peer::Host(channel, down)) => {
                let output = crate::link::delivery(domain, env, channel, down);
                now(domain, output);
            }
            core::Request::Held(Peer::Host(channel, down)) => {
                held(decision, crate::link::delivery(domain, env, channel, down));
            }
            core::Request::Now(Peer::Store(_) | Peer::Connector(..) | Peer::Resume(_))
            | core::Request::Held(Peer::Account(_)) => {
                unreachable!("engine port output mark")
            }
            core::Request::Held(Peer::Resume(resume)) => child(decision, Released::Resume(resume)),
            core::Request::Ask(_, jig::Ask::Requests(jig::requests::Ask::Call { owner, to, key, deadline, .. }))
            | core::Request::AskDecided(_, jig::requests::Ask::Call { owner, to, key, deadline, .. }, _) => {
                let (tool, body) = domain.staged_calls.remove(&owner).expect("the engine takes up one staged call");
                if domain.stopping || domain.settling {
                    work.push(Work::Engine(core::Event::Hosting(Hosting::Answered { to, answer: None })));
                } else {
                    match body {
                        CallBody::Read { read, .. } => {
                            crate::assemble::connector_read(domain, to, tool, read, work);
                        }
                        CallBody::Effect { effect, proposal } => {
                            work.push(Work::Event(Event::Effect { to, key, effect, deadline, proposal }));
                        }
                    }
                }
            }
            core::Request::AskDecided(..) => unreachable!("typed parts accompany call asks"),
            core::Request::Ask(_, jig::Ask::Requests(jig::requests::Ask::Drop { owner }))
                if domain.staged_calls.remove(&owner).is_some() => {}
            core::Request::Ask(number, ask) => match jig_ops_domain_connectors::connector(number.0) {
                Some(Connector::Infrastructure) => work.push(Work::Infrastructure(infrastructure::Event::Ask(ask))),
                Some(Connector::Observability) => work.push(Work::Observability(observability::Event::Ask(ask))),
                None => unreachable!("configured connector"),
            },
            core::Request::Held(Peer::Connector(connector, released)) => {
                child(decision, Released::Connector(connector, released));
            }
            core::Request::Held(Peer::Store(load)) => held(decision, Output::Store(load)),
        }
    }
}

fn hosting_held(decision: &mut Decision<Write, Output>, value: Assemble) {
    match value {
        Assemble::Claimed(claimed) => child(decision, Released::Hosting(crate::assemble::assemble(*claimed))),
        Assemble::Answer { .. } => held(decision, Output::Assemble(value)),
        Assemble::Dropped { .. }
        | Assemble::ProofRestored { .. }
        | Assemble::ProofDropped { .. }
        | Assemble::Read { .. }
        | Assemble::Effect { .. }
        | Assemble::CharterRoom { .. }
        | Assemble::Refused { .. }
        | Assemble::CallRoomRefused { .. }
        | Assemble::LoadedNote { .. }
        | Assemble::NoteBusy { .. } => unreachable!("host output is now"),
    }
}

fn hosting_now(domain: &mut Domain, value: Assemble) {
    match value {
        Assemble::Dropped { .. }
        | Assemble::ProofRestored { .. }
        | Assemble::ProofDropped { .. }
        | Assemble::CallRoomRefused { .. } => {}
        Assemble::Read { .. }
        | Assemble::Effect { .. }
        | Assemble::Refused { .. }
        | Assemble::NoteBusy { .. }
        | Assemble::CharterRoom { .. } => {
            now(domain, Output::Assemble(value));
        }
        Assemble::LoadedNote { .. } => unreachable!("this root does not check loaded notes"),
        Assemble::Claimed(_) | Assemble::Answer { .. } => unreachable!("host output is held"),
    }
}

fn application_held(decision: &mut Decision<Write, Output>, value: application::Out) {
    match value {
        application::Out::FundingPolicy { .. } | application::Out::SoleOwner { .. } => {}
        application::Out::Facts { .. } | application::Out::TaskWatch(_) => unreachable!("no in-process consumer"),
        application::Out::ProjectMade { project, period } => held(decision, Output::ProjectMade { project, period }),
        other @ (application::Out::Drained
        | application::Out::Restarting { .. }
        | application::Out::Acted { .. }
        | application::Out::Read { .. }) => {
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
        | application::Out::SettingsRestored { .. }
        | application::Out::SettingsBrought(_)
        | application::Out::RunSettingsRefused { .. }
        | application::Out::SettingsHead { .. }
        | application::Out::CaughtUp { .. }
        | application::Out::FundingPeriod { .. }
        | application::Out::Status { .. }
        | application::Out::Catalogue { .. }
        | application::Out::Indexed { .. }
        | application::Out::Recalled { .. }
        | application::Out::NotesRefused { .. }
        | application::Out::RecipesMoved { .. }
        | application::Out::ChartersRefused { .. } => unreachable!("application output is now"),
    }
}

fn store_write(domain: &mut Domain, decision: &mut Decision<Write, Output>, stored: store::Write) {
    match stored {
        store::Write::Wires => write(domain, decision, Write::Wires),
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

fn party_held(domain: &mut Domain, decision: &mut Decision<Write, Output>, value: party::Out, work: &mut Queue<Work>) {
    if let party::Out::PublicRead { .. } = value {
        return;
    }
    if let party::Out::ApplicationDelivery { watcher, connector, subject } = value {
        let document = crate::client_documents::take(domain, connector, subject);
        held(decision, Output::ApplicationDocument { watcher, document });
        return;
    }
    if let party::Out::ApplicationWatchEnded { watcher, connector, subject, why } = value {
        crate::client_documents::forget(connector, subject, work);
        held(decision, Output::Party(party::Out::WatchEnded { watcher, why }));
        return;
    }
    if let party::Out::Applied { to, connector, token } = value {
        assert!(connector == jig_ops_domain_connectors::number(Connector::Infrastructure), "application request owner");
        let outcome = domain
            .infrastructure
            .application_outcome(token)
            .expect("kept people token has its retained connector outcome");
        held(decision, Output::Application { to, outcome });
        return;
    }
    held(decision, Output::Party(value));
}

// Take the owner inline so staging and Start keep their positions among the siblings.
fn request_effect_owner(domain: &mut Domain, env: &Env<Limits>, number: u16, request: Token) -> Queue<core::Request> {
    let mut out = Queue::uncapped();
    domain.step_engine(
        env,
        core::Event::Connector(jig::Connector(number), jig::Up::Effects(jig::effects::Up::Owner { request })),
        &mut out,
    );
    out
}

fn infrastructure_out(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision<Write, Output>,
    request: infrastructure::Out,
    work: &mut Queue<Work>,
) {
    use infrastructure::Out as I;
    let number = jig_ops_domain_connectors::number(Connector::Infrastructure);
    match request {
        I::LoadRestore => held(decision, Output::ConnectorLoad(crate::Range::Infrastructure)),
        I::Up(jig::Up::Effects(jig::effects::Up::Owner { request })) => {
            let out = request_effect_owner(domain, env, number, request);
            engine_out(domain, env, decision, out, work);
        }
        I::Up(up) => work.push(Work::Engine(core::Event::Connector(jig::Connector(number), up))),
        I::Save { record } => write(domain, decision, Write::Save(Record::Infrastructure(record))),
        I::Erase { key } => write(domain, decision, Write::Erase(Key::Infrastructure(key))),
        I::System(request) => held(decision, Output::Infrastructure(request)),
        I::AfterCommit(event) => child(decision, Released::Infrastructure(*event)),
        I::Continue(event) => work.push(Work::Infrastructure(*event)),
        I::Changed { resource } => work.push(Work::Infrastructure(infrastructure::Event::ResourceChanged { resource })),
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
        O::Up(up) => work.push(Work::Engine(core::Event::Connector(jig::Connector(number), up))),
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
            work.push(Work::Engine(core::Event::Connector(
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
