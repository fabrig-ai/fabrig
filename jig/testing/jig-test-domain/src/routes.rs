//! Total boundary translations for the testing application's tools, effects
//! and restart script (`domain/root.md`, sections 3 and 11;
//! `domain/engine/restart.md` and `domain/engine/executors.md`).

use alloc::boxed::Box;
use jig_domain_contract as jig;
use jig_domain_core as core;
use jig_domain_core::engine::{Peer, application, host::Assemble, party, store};
use jig_domain_tasks as tasks;
use jig_test_connector as connector;
use skein_lib::{Decision, Env, List, Queue, Token};

use crate::{Delivery, Domain, Key, Limits, Record, Work, Write, hold, write};

pub(super) fn step_engine(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision<Write, Delivery>,
    input: core::Event,
    work: &mut Queue<Work>,
) {
    // The connector keeps its document under the construction token, not the party's watcher.
    let document = if let core::Event::Connector(number, jig::Up::Parts(jig::parts::Up::Made { watcher, .. })) = &input
        && let Some(document) = crate::numbered(domain, number.0).take_document(*watcher)
    {
        Some((number.0, document))
    } else {
        None
    };
    let mut out = Queue::uncapped();
    domain.step_engine(env, input, &mut out);
    route_engine_outputs(domain, decision, out, work, document);
}

pub(super) fn route_engine(
    domain: &mut Domain,
    decision: &mut Decision<Write, Delivery>,
    out: Queue<core::Request>,
    work: &mut Queue<Work>,
) {
    route_engine_outputs(domain, decision, out, work, None);
}

#[expect(clippy::too_many_lines, reason = "keep the engine's exhaustive output and durability routing together")]
fn route_engine_outputs(
    domain: &mut Domain,
    decision: &mut Decision<Write, Delivery>,
    mut out: Queue<core::Request>,
    work: &mut Queue<Work>,
    mut document: Option<(u16, connector::ClientDocument)>,
) {
    for _ in 0..out.len() {
        match out.pop().expect("engine output count") {
            core::Request::AskApplication(_) => unreachable!("this application does not judge party acts"),
            core::Request::Held(Peer::Party(party::Out::ApplicationDelivery {
                watcher, connector: number, ..
            })) => {
                let (owner, value) = document.take().expect("construction owns the delivered document");
                assert_eq!(owner, number, "construction keeps its connector");
                hold(decision, Delivery::ApplicationDocument { watcher, number, document: Box::new(value) });
            }
            core::Request::Held(Peer::Party(value)) => party_held(domain, decision, value, work),
            core::Request::Now(Peer::Party(value)) => domain.now.push(crate::Request::Party(value)),
            core::Request::Write(write) => store_write(domain, decision, write),
            core::Request::Now(Peer::Application(report)) => application_now(domain, report),
            core::Request::Held(Peer::Application(value)) => match value {
                application::Out::FundingPolicy { .. } | application::Out::SoleOwner { .. } => {}
                application::Out::Facts { .. } | application::Out::TaskWatch(_) => {
                    unreachable!("no in-process consumer")
                }
                application::Out::ProjectMade { project, period } => {
                    hold(decision, Delivery::ProjectMade { project, period });
                }
                other @ (application::Out::Drained
                | application::Out::Restarting { .. }
                | application::Out::Acted { .. }
                | application::Out::CharterNotesErased { .. }
                | application::Out::Read { .. }) => hold(decision, Delivery::EngineApplication(other)),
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
            },
            core::Request::Held(Peer::Hosting(Assemble::Claimed(claimed))) => {
                let assembled = crate::assemble::assemble(domain, *claimed);
                hold(decision, Delivery::Hosting(assembled));
            }
            core::Request::Held(Peer::Hosting(value @ Assemble::Answer { .. })) => {
                hold(decision, Delivery::Assemble(value));
            }
            core::Request::Now(Peer::Hosting(
                Assemble::Dropped { .. }
                | Assemble::ProofRestored { .. }
                | Assemble::ProofDropped { .. }
                | Assemble::CallRoomRefused { .. },
            )) => {}
            core::Request::Now(Peer::Hosting(Assemble::NoteBusy { to, .. })) => crate::stopping::call(to, work),
            core::Request::Now(Peer::Hosting(
                value @ (Assemble::Read { .. }
                | Assemble::Effect { .. }
                | Assemble::Refused { .. }
                | Assemble::CharterRoom { .. }),
            )) => domain.now.push(crate::Request::Assemble(value)),
            core::Request::Now(Peer::Hosting(Assemble::LoadedNote { .. })) => {
                unreachable!("this root does not check loaded notes")
            }
            core::Request::Now(Peer::Hosting(Assemble::Claimed(_) | Assemble::Answer { .. }))
            | core::Request::Held(Peer::Hosting(
                Assemble::Dropped { .. }
                | Assemble::ProofRestored { .. }
                | Assemble::ProofDropped { .. }
                | Assemble::Read { .. }
                | Assemble::Effect { .. }
                | Assemble::CharterRoom { .. }
                | Assemble::Refused { .. }
                | Assemble::CallRoomRefused { .. }
                | Assemble::LoadedNote { .. }
                | Assemble::NoteBusy { .. },
            )) => unreachable!("host assembly marks"),
            core::Request::Now(Peer::Account(request)) => domain.now.push(crate::Request::Account(request)),
            core::Request::Now(Peer::Host(channel, down)) => {
                domain.journal.now(crate::link::delivery(channel, down, false)).expect("uncapped host delivery door");
            }
            core::Request::Held(Peer::Host(channel, down)) => {
                hold(decision, crate::link::delivery(channel, down, true));
            }
            core::Request::Held(Peer::Resume(resume)) => hold(decision, Delivery::Resume(resume)),
            core::Request::Now(Peer::Store(_) | Peer::Connector(..) | Peer::Resume(_))
            | core::Request::Held(Peer::Account(_)) => {
                unreachable!("engine peers use their declared durability class")
            }
            core::Request::Ask(
                jig::Connector(0),
                jig::Ask::Requests(ask @ (jig::requests::Ask::Call { .. } | jig::requests::Ask::Drop { .. })),
            )
            | core::Request::AskDecided(jig::Connector(0), ask @ jig::requests::Ask::Call { .. }, _) => {
                domain.now.push(crate::Request::Staged(ask));
            }
            core::Request::AskDecided(..) => unreachable!("typed call parts go to the local connector"),
            core::Request::Ask(connector, ask) => {
                let event = scripted_part_answer(domain, ask);
                match connector.0 {
                    1 => work.push(Work::Connector { number: 1, event }),
                    2 => work.push(Work::Connector { number: 2, event }),
                    _ => unreachable!("engine asks a configured connector"),
                }
            }
            core::Request::Held(Peer::Connector(connector, released)) => {
                hold(decision, Delivery::Connector(connector, released));
            }
            core::Request::Held(Peer::Store(load)) => hold(decision, Delivery::Store(load)),
        }
    }
}

// The scripted create keeps its exact answer for the world, then uses the
// fake's existing application continuation to finish the keyed request.
fn scripted_part_answer(domain: &mut Domain, ask: jig::Ask) -> connector::Event {
    use jig_domain_people::Outcome;
    if let jig::Ask::Requests(jig::requests::Ask::PartAnswered { request, outcome, .. }) = &ask
        && let Some((expected, saved)) = &mut domain.scripted_part_reply
        && *expected == *request
    {
        let answer = if let Outcome::Created { .. } = outcome {
            connector::ApplicationCoreAnswer::Released
        } else {
            connector::ApplicationCoreAnswer::Refused(connector::application_core::Refusal::NotOffered)
        };
        *saved = Some(outcome.clone());
        connector::Event::ApplicationCore { request: *request, answer }
    } else {
        connector::Event::Ask(ask)
    }
}

fn application_now(domain: &mut Domain, report: application::Out) {
    match report {
        application::Out::Start { phase } => {
            domain.start_phase = phase;
            domain.start_opened = phase.is_none();
            domain.now.push(crate::Request::ApplicationNow(application::Out::Start { phase }));
        }
        application::Out::Numbered { commits } => domain.decision_numbering = Some(commits),
        application::Out::Refused { phase, failure } => {
            domain.start_failure = Some((phase, failure.clone()));
            domain.now.push(crate::Request::ApplicationNow(application::Out::Refused { phase, failure }));
        }
        application::Out::Workers(workers) => domain.now.push(crate::Request::Workers(workers)),
        application::Out::Providers(_)
        | application::Out::RestoreRefused
        | application::Out::RequestRefused { .. }
        | application::Out::SettingsRestored { .. }
        | application::Out::SettingsBrought(_)
        | application::Out::RunSettingsRefused { .. }
        | application::Out::SettingsHead { .. }
        | application::Out::CaughtUp { .. }
        | application::Out::FundingPolicy { .. }
        | application::Out::SoleOwner { .. }
        | application::Out::FundingPeriod { .. }
        | application::Out::Status { .. } => {}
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
        | application::Out::Read { .. }
        | application::Out::Facts { .. }
        | application::Out::TaskWatch(_)
        | application::Out::CharterNotesErased { .. }
        | application::Out::Drained
        | application::Out::Restarting { .. } => {
            unreachable!("application output is held")
        }
    }
}

fn store_write(domain: &mut Domain, decision: &mut Decision<Write, Delivery>, stored: store::Write) {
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

fn party_held(domain: &mut Domain, decision: &mut Decision<Write, Delivery>, held: party::Out, work: &mut Queue<Work>) {
    if let party::Out::ApplicationWatchEnded { watcher, connector: number, subject, why } = held {
        work.push(Work::Connector { number, event: connector::Event::DocumentForget { subject } });
        hold(decision, Delivery::Party(party::Out::WatchEnded { watcher, why }));
    } else if let party::Out::Applied { to, connector: number, token } = held {
        let outcome = crate::numbered(domain, number)
            .application_outcome(token)
            .expect("the connector retains every kept people token");
        hold(decision, Delivery::Application { to, number, outcome });
    } else {
        hold(decision, Delivery::Party(held));
    }
}

// The synchronous notification does not take a place ahead of staging or Start in the work queue.
fn request_effect_owner(domain: &mut Domain, env: &Env<Limits>, number: u16, request: Token) -> Queue<core::Request> {
    let mut out = Queue::uncapped();
    domain.step_engine(
        env,
        core::Event::Connector(jig::Connector(number), jig::Up::Effects(jig::effects::Up::Owner { request })),
        &mut out,
    );
    out
}

pub(super) fn ask_effect_owner(domain: &mut Domain, env: &Env<Limits>, number: u16) -> Token {
    let request = domain.fresh();
    let mut out = request_effect_owner(domain, env, number, request);
    let Some(core::Request::Ask(connector, jig::Ask::Effects(jig::effects::Ask::Owner { request: echoed, owner }))) =
        out.pop()
    else {
        unreachable!("the engine gives the effect owner within the step");
    };
    assert!(connector.0 == number && echoed == request && out.is_empty(), "one matching owner notification");
    owner
}

pub(super) fn route_connector(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision<Write, Delivery>,
    number: u16,
    requests: &mut Queue<connector::Out>,
    work: &mut Queue<Work>,
) {
    for _ in 0..requests.len() {
        match requests.pop().expect("connector output count") {
            connector::Out::Up(jig::Up::Effects(jig::effects::Up::Owner { request })) => {
                let out = request_effect_owner(domain, env, number, request);
                route_engine(domain, decision, out, work);
            }
            connector::Out::Up(up) => work.push(Work::Engine(core::Event::Connector(jig::Connector(number), up))),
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
            connector::Out::ApplicationRelease { request, project, release } => {
                let intent = match domain.scripted_part.take() {
                    Some(intent) => {
                        domain.scripted_part_reply = Some((request, None));
                        intent
                    }
                    None => jig::requests::PartyIntent::one(
                        jig::requests::ApplicationScope::Project(project),
                        jig::ops::Op::Release { task: release.task, revision: release.revision, again: release.again },
                    ),
                };
                work.push(Work::Engine(core::Event::Connector(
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
        settings_revisions: false,
        judges_entrances: false,
        held_keys: 0,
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
        let ask = jig::Ask::Settings(jig::settings::Ask::Restore {
            owner,
            proposal: 12,
            items: items.into_boxed(),
            facts: Box::new(jig::settings::Facts::rules_only(
                domain.settings().newest(),
                domain.settings().rules().clone(),
            )),
        });
        out.push(core::Request::Ask(jig::Connector(1), ask));
        let mut decision = domain.journal.decide();
        let mut work = fixtures::work();
        route_engine(&mut domain, &mut decision, out, &mut work);
        let Work::Connector { number, event } = work.pop().expect("restore reaches connector") else {
            panic!("restore routes to connector");
        };
        assert_eq!(number, 1);
        let connector::Event::Ask(jig::Ask::Settings(jig::settings::Ask::Restore {
            owner: asked,
            proposal,
            items,
            ..
        })) = &event
        else {
            panic!("restore keeps its owner, proposal and edits");
        };
        assert_eq!((*asked, *proposal), (owner, 12));
        assert_eq!(items.len(), 4);
        for (item, edit) in items.iter().zip(edits) {
            assert_eq!((item.kind, item.scope, &item.edit), (71, 0, &edit));
        }
        connector::step(&mut domain.first, &env.with(env.limits.connector), event, &mut requests);
        route_connector(&mut domain, &env, &mut decision, number, &mut requests, &mut work);
        let Some(Work::Engine(core::Event::Connector(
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
        out.push(core::Request::Ask(
            jig::Connector(1),
            jig::Ask::Settings(jig::settings::Ask::ForgetReplaced { before: 8 }),
        ));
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
