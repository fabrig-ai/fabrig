//! Total boundary translations for the testing application's tools, effects
//! and restart script (`domain/root.md`, sections 3 and 11;
//! `domain/engine/restart.md` and `domain/engine/executors.md`).

use alloc::boxed::Box;
use jig_domain_contract as jig;
use jig_domain_core as core;
use jig_domain_core::engine::{self, In, Out, Peer, application, host::Assemble};
use jig_domain_tasks as tasks;
use jig_test_connector as connector;
use skein_lib::{Decision, Env, List, Queue};

use crate::{Delivery, Domain, Key, Limits, Record, Work, Write, hold, write};

pub(super) fn route_core(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision<Write, Delivery>,
    requests: Queue<core::Request>,
    work: &mut Queue<Work>,
) {
    let mut out = Queue::with_capacity(requests.len());
    engine::append(&mut domain.engine, &env.with(env.limits.core), requests, &mut out);
    route_engine(domain, decision, out, work);
}

pub(super) fn step_engine(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision<Write, Delivery>,
    input: In,
    work: &mut Queue<Work>,
) {
    // The connector keeps its document under the construction token, not the party's watcher.
    let document = if let In::Connector(number, jig::Up::Parts(jig::parts::Up::Made { watcher, .. })) = &input
        && let Some(document) = crate::numbered(domain, number.0).take_document(*watcher)
    {
        Some((number.0, document))
    } else {
        None
    };
    let mut out = Queue::uncapped();
    engine::step(&mut domain.engine, &env.with(env.limits.core), input, &mut out);
    route_engine_outputs(domain, decision, out, work, document);
}

pub(super) fn route_engine(
    domain: &mut Domain,
    decision: &mut Decision<Write, Delivery>,
    out: Queue<Out>,
    work: &mut Queue<Work>,
) {
    route_engine_outputs(domain, decision, out, work, None);
}

fn route_engine_outputs(
    domain: &mut Domain,
    decision: &mut Decision<Write, Delivery>,
    mut out: Queue<Out>,
    work: &mut Queue<Work>,
    mut document: Option<(u16, connector::ClientDocument)>,
) {
    for _ in 0..out.len() {
        match out.pop().expect("engine output count") {
            Out::Core(request) => {
                if let core::Request::Held(held) = &request
                    && let core::Held::ApplicationDelivery { watcher, connector: number, .. } = **held
                {
                    let (owner, value) = document.take().expect("construction owns the delivered document");
                    assert_eq!(owner, number, "construction keeps its connector");
                    hold(decision, Delivery::ApplicationDocument { watcher, number, document: Box::new(value) });
                } else {
                    route_request(domain, decision, request, work);
                }
            }
            Out::Write(write) => route_request(domain, decision, core::Request::Write(write), work),
            Out::Now(Peer::Application(report)) => application_now(domain, report),
            Out::Held(Peer::Application(value)) => match value {
                application::Out::ProjectMade { project } => hold(decision, Delivery::ProjectMade { project }),
                other @ (application::Out::Drained
                | application::Out::Restarting { .. }
                | application::Out::Acted { .. }) => hold(decision, Delivery::EngineApplication(other)),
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
            },
            Out::Held(Peer::Hosting(Assemble::Claimed(claimed))) => {
                let assembled = crate::assemble::assemble(domain, *claimed);
                hold(decision, Delivery::Hosting(assembled));
            }
            Out::Held(Peer::Hosting(value @ Assemble::Answer { .. })) => hold(decision, Delivery::Assemble(value)),
            Out::Now(Peer::Hosting(Assemble::Dropped { .. })) => {}
            Out::Now(Peer::Hosting(Assemble::NoteBusy { to, .. })) => crate::stopping::call(to, work),
            Out::Now(Peer::Hosting(
                value @ (Assemble::Read { .. } | Assemble::Effect { .. } | Assemble::Refused { .. }),
            )) => domain.now.push(crate::Request::Assemble(value)),
            Out::Now(Peer::Hosting(Assemble::Claimed(_) | Assemble::Answer { .. }))
            | Out::Held(Peer::Hosting(
                Assemble::Dropped { .. }
                | Assemble::Read { .. }
                | Assemble::Effect { .. }
                | Assemble::Refused { .. }
                | Assemble::NoteBusy { .. },
            )) => unreachable!("host assembly marks"),
            Out::Now(Peer::Account(request)) => domain.now.push(crate::Request::Account(request)),
            Out::Now(Peer::Host(channel, down)) => {
                domain.journal.now(crate::link::delivery(channel, down, false)).expect("uncapped host delivery door");
            }
            Out::Held(Peer::Host(channel, down)) => hold(decision, crate::link::delivery(channel, down, true)),
            Out::Held(Peer::Resume(resume)) => hold(decision, Delivery::Resume(resume)),
            Out::Now(Peer::Store(_) | Peer::Connector(..) | Peer::Resume(_)) | Out::Held(Peer::Account(_)) => {
                unreachable!("engine peers use their declared durability class")
            }
            Out::Ask(
                jig::Connector(0),
                jig::Ask::Requests(ask @ (jig::requests::Ask::Call { .. } | jig::requests::Ask::Drop { .. })),
            ) => {
                domain.now.push(crate::Request::Staged(ask));
            }
            Out::Ask(connector, ask) => match connector.0 {
                1 => work.push(Work::Connector { number: 1, event: connector::Event::Ask(ask) }),
                2 => work.push(Work::Connector { number: 2, event: connector::Event::Ask(ask) }),
                _ => unreachable!("engine asks a configured connector"),
            },
            Out::Held(Peer::Connector(connector, released)) => hold(decision, Delivery::Connector(connector, released)),
            Out::Held(Peer::Store(load)) => hold(decision, Delivery::Store(load)),
        }
    }
}

fn application_now(domain: &mut Domain, report: application::Out) {
    match report {
        application::Out::Start { phase } => {
            domain.start_phase = phase;
            domain.start_opened = phase.is_none();
        }
        application::Out::Numbered { commits } => domain.decision_numbering = Some(commits),
        application::Out::Refused { phase, failure } => domain.start_failure = Some((phase, failure)),
        application::Out::Workers(workers) => domain.now.push(crate::Request::Workers(workers)),
        application::Out::Providers(_) | application::Out::RestoreRefused | application::Out::RequestRefused { .. } => {
        }
        application::Out::Catalogue { models } => {
            domain.catalogue_pending = true;
            let names = core::settings::model_names(&core::settings::catalogue::rows(&models));
            domain.now.push(crate::Request::StoreCatalogue { names });
            domain.now.push(crate::Request::ClientsCatalogue { models });
        }
        application::Out::BriefFailed { task, failure } => domain.brief_failures.push((task, failure)),
        other @ (application::Out::Indexed { .. }
        | application::Out::Recalled { .. }
        | application::Out::NotesRefused { .. }
        | application::Out::RecipesMoved { .. }
        | application::Out::ChartersRefused { .. }) => domain.now.push(crate::Request::ApplicationNow(other)),
        application::Out::ProjectMade { .. }
        | application::Out::Acted { .. }
        | application::Out::Drained
        | application::Out::Restarting { .. } => {
            unreachable!("application output is held")
        }
    }
}

fn route_request(
    domain: &mut Domain,
    decision: &mut Decision<Write, Delivery>,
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
        core::Request::Held(held) => route_held(domain, decision, *held, work),
        core::Request::Now(now) => route_now(domain, *now),
        core::Request::Ask { .. } => unreachable!("connector asks cross the engine port"),
    }
}

fn route_held(domain: &mut Domain, decision: &mut Decision<Write, Delivery>, held: core::Held, work: &mut Queue<Work>) {
    if let core::Held::PublicRead { .. } | core::Held::PublicWait { .. } = held {
        hold(decision, Delivery::Core(held));
    } else if let core::Held::ApplicationDelivery { .. } = held {
        unreachable!("document delivery is paired with its construction output");
    } else if let core::Held::ApplicationWatchEnded { watcher, connector: number, subject, why } = held {
        work.push(Work::Connector { number, event: connector::Event::DocumentForget { subject } });
        hold(decision, Delivery::Core(core::Held::WatchEnded { watcher, why }));
    } else if let core::Held::Applied { to, connector: number, token } = held {
        let outcome = crate::numbered(domain, number)
            .application_outcome(token)
            .expect("the connector retains every kept people token");
        hold(decision, Delivery::Application { to, number, outcome });
    } else {
        if let core::Held::Store(_) | core::Held::Hosting(_) = held {
            unreachable!("loads and host assembly cross their engine ports");
        }
        hold(decision, Delivery::Core(held));
    }
}

fn route_now(domain: &mut Domain, now: core::Now) {
    match now {
        core::Now::Account(_) => unreachable!("accounts use the accounts port"),
        core::Now::Hosting(_) | core::Now::Host(_) | core::Now::PartBusy { .. } => {
            unreachable!("work belongs to the hosts' port")
        }
        core::Now::Application(_) => unreachable!("application reports cross the port"),
        other @ (core::Now::SignInRefused { .. } | core::Now::WatchRefused { .. } | core::Now::RunText { .. }) => {
            domain.now.push(crate::Request::Now(other));
        }
    }
}

pub(super) fn route_connector(
    domain: &mut Domain,
    decision: &mut Decision<Write, Delivery>,
    number: u16,
    requests: &mut Queue<connector::Out>,
    work: &mut Queue<Work>,
) {
    for _ in 0..requests.len() {
        match requests.pop().expect("connector output count") {
            connector::Out::Up(up) => work.push(Work::Engine(In::Connector(jig::Connector(number), up))),
            connector::Out::Save(record) => write(domain, decision, Write::Save(Record::Connector { number, record })),
            connector::Out::Erase(key) => write(domain, decision, Write::Erase(Key::Connector { number, key })),
            connector::Out::System(call) => hold(decision, Delivery::System { connector: number, call }),
            connector::Out::LostRead { task, attempt, resource, call } => {
                hold(decision, Delivery::LostRead { connector: number, task, attempt, resource, call });
            }
            connector::Out::Projection(feed) => hold(decision, Delivery::Projection { connector: number, feed }),
            connector::Out::Procedure { task, step, code, context } => {
                hold(decision, Delivery::Procedure { task, step, connector: number, code, context });
            }
            connector::Out::ReadAnswered { reply, answer } => {
                hold(decision, Delivery::ApplicationRead { reply, number, answer });
            }
            connector::Out::EffectOwner { effect, origin } => {
                let owner = domain.engine.core_mut().effect_owner();
                work.push(Work::Connector {
                    number,
                    event: connector::Event::StageEffect { owner, effect, start: Some(origin) },
                });
            }
            connector::Out::ApplicationRelease { request, project, release } => {
                let intent = jig::requests::PartyIntent::one(
                    jig::requests::ApplicationScope::Project(project),
                    jig::ops::Op::Release { task: release.task, revision: release.revision, again: release.again },
                );
                work.push(Work::Engine(In::Connector(
                    jig::Connector(number),
                    jig::Up::Requests(jig::requests::Up::Part { request, intent }),
                )));
            }
            connector::Out::Topic { token, resources } => {
                crate::topics::described(domain, number, token, resources, work);
            }
            connector::Out::LoadLive { after } => hold(decision, Delivery::ConnectorLoad { number, after }),
        }
    }
}

pub(crate) fn declaration(
    connector: jig_domain_contract::Connector,
    config: &connector::Config,
    resources: &[tasks::ResourceKind],
) -> jig_domain_contract::Declaration {
    use jig_domain_contract::effects::{EffectForm, EffectKind, Recovery};
    let mut effects = List::with_capacity(u32::try_from(config.kinds.len()).expect("configured effect kinds"));
    for kind in &config.kinds {
        let form = match kind.form {
            connector::Form::Creation => EffectForm::Creation,
            connector::Form::Transition => EffectForm::Transition,
            connector::Form::Set => EffectForm::Set,
        };
        let recovery = match kind.recovery {
            connector::Recovery::Keyed => Recovery::Keyed,
            connector::Recovery::Conditional => Recovery::Conditional,
            connector::Recovery::Idempotent => Recovery::Idempotent,
            connector::Recovery::Unrecoverable => Recovery::Unrecoverable,
        };
        effects
            .push(EffectKind { kind: kind.kind, form, recovery, waits_for_dependencies: kind.waits_for_dependencies })
            .expect("one declaration per configured effect kind");
    }
    jig_domain_contract::Declaration {
        connector,
        resources: Box::from(resources),
        effects: effects.into_boxed(),
        projects_goals: true,
        plans: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::fixtures;
    use skein_lib::Token;

    #[test]
    #[expect(clippy::too_many_lines, reason = "check the restore edits, answer and writes in one round trip")]
    fn a_restore_ask_reaches_the_connector_and_its_answer_reaches_the_core() {
        let mut domain = fixtures::domain();
        let env = fixtures::env();
        let mut config = jig_test_connector_kit::config(1);
        config.settings = Some(connector::SettingsKind {
            kind: 71,
            project: false,
            value_bytes: 16,
            per_scope: 4,
            charters: false,
            defaults: Box::from([]),
        });
        domain.first = connector::Domain::new(config, &env.limits.connector);
        let mut requests = Queue::uncapped();
        connector::step(
            &mut domain.first,
            &env.with(env.limits.connector),
            connector::Event::Restore {
                record: connector::Record::SettingReplaced {
                    kind: 71,
                    scope: 0,
                    number: 1,
                    revision: 7,
                    value: Box::from(&b"old"[..]),
                },
            },
            &mut requests,
        );
        assert!(requests.is_empty());
        let owner = Token::new(900);
        let edits = [
            core::settings::application::RestoredEdit::Set { revision: 7 },
            core::settings::application::RestoredEdit::Remove,
            core::settings::application::RestoredEdit::Reset,
            core::settings::application::RestoredEdit::Set { revision: 6 },
        ];
        let mut items = List::with_capacity(4);
        for (index, edit) in edits.iter().cloned().enumerate() {
            items
                .push(core::settings::application::Restored {
                    kind: 71,
                    scope: 0,
                    number: u32::try_from(index).expect("four items") + 1,
                    edit,
                })
                .expect("four items");
        }
        let mut out = Queue::uncapped();
        let ask = jig::Ask::Settings(jig::settings::Ask::Restore { owner, proposal: 12, items: items.into_boxed() });
        out.push(Out::Ask(jig::Connector(1), ask));
        let mut decision = domain.journal.decide();
        let mut work = fixtures::work();
        route_engine(&mut domain, &mut decision, out, &mut work);
        let Work::Connector { number, event } = work.pop().expect("restore reaches connector") else {
            panic!("restore routes to connector");
        };
        assert_eq!(number, 1);
        let connector::Event::Ask(jig::Ask::Settings(jig::settings::Ask::Restore { owner: asked, proposal, items })) =
            &event
        else {
            panic!("restore keeps its owner, proposal and edits");
        };
        assert_eq!((*asked, *proposal), (owner, 12));
        assert_eq!(items.len(), 4);
        for (item, edit) in items.iter().zip(edits) {
            assert_eq!((item.kind, item.scope, &item.edit), (71, 0, &edit));
        }
        connector::step(&mut domain.first, &env.with(env.limits.connector), event, &mut requests);
        route_connector(&mut domain, &mut decision, number, &mut requests, &mut work);
        let Some(Work::Engine(In::Connector(
            jig::Connector(1),
            jig::Up::Settings(jig::settings::Up::Restored { owner: returned, judged }),
        ))) = work.pop()
        else {
            panic!("restored answer reaches core");
        };
        assert_eq!(returned, owner);
        assert_eq!(
            judged.as_ref(),
            [
                jig::settings::Judged::Accept { size: 3, charters: Box::from([]) },
                jig::settings::Judged::Accept { size: 0, charters: Box::from([]) },
                jig::settings::Judged::Accept { size: 0, charters: Box::from([]) },
                jig::settings::Judged::Refuse { why: Box::from(&b"no value kept"[..]) },
            ]
        );
        assert!(work.is_empty());
        domain.journal.accept(decision);
        assert_eq!(domain.journal.commit().expect("proposal records share one commit").writes.len(), 3);
        let mut out = Queue::uncapped();
        out.push(Out::Ask(jig::Connector(1), jig::Ask::Settings(jig::settings::Ask::ForgetReplaced { before: 8 })));
        let mut decision = domain.journal.decide();
        route_engine(&mut domain, &mut decision, out, &mut work);
        let Some(Work::Connector { number: 1, event }) = work.pop() else {
            panic!("forget reaches connector");
        };
        connector::step(&mut domain.first, &env.with(env.limits.connector), event, &mut requests);
        let Some(connector::Out::Erase(connector::RecordKey::SettingReplaced {
            kind: 71,
            scope: 0,
            number: 1,
            revision: 7,
        })) = requests.pop()
        else {
            panic!("that replaced setting was erased");
        };
        assert!(requests.is_empty());
    }
}
