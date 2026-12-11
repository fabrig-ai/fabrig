//! People-child outputs translated to durable replies and one exhaustive party
//! request dispatcher (`domain/people/acts.md`, section 1). `party/decisions`
//! selects person-origin goals before live task proposals before ended records;
//! current escalation revisions before ended records. Other families select
//! disjoint variants.

use crate::engine::application;
use crate::engine::{Peer, Request};
use crate::loads::point::{self, Point};
use crate::{
    Core, Key, Limits, Output, Record, Write,
    routing::{
        Work,
        effect::note::edit_note_request,
        party::{
            controls::{
                amend_route, answer_question_request, cancel_request, measure_request, move_request,
                person_task_request, release_request, say_request, stop_request,
            },
            decisions::{escalation_request, proposal_request},
            holdings::{adopt_request, change_policy_request, make_service_request, pool_route, roles_route},
        },
    },
};
use alloc::boxed::Box;
use jig_domain_accounts as accounts;
use jig_domain_contract::ops::{Amending, Batch, MessageKind, NotePlace, Op, Proposed};
use jig_domain_people as people;
use skein_lib::{Env, List, Queue, ReplyTo};

pub(crate) fn route_people(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    event: people::Event,
) -> Queue<Output> {
    let mut restore_out = Queue::uncapped();
    if let people::Event::Forget { task, .. } = &event {
        core.inbox.forget_ended_chat(*task);
    }
    let event = match event {
        people::Event::Decided { request, outcome } => {
            let outcome = crate::routing::settings::restore::outcome(core, request, outcome, &mut restore_out);
            let request = match core.flights.land_kind(request, crate::routing::flight::Kind::Party) {
                Some(crate::routing::flight::Flight::Party { request }) => request,
                Some(crate::routing::flight::Flight::PartyPart { application, original, connector }) => {
                    return answer_part(core, application, original, connector, outcome);
                }
                Some(_) | None => return Queue::uncapped(),
            };
            people::Event::Decided { request, outcome }
        }
        people::Event::BudgetsUnchanged { request, budgets } => {
            match core.flights.land_kind(request, crate::routing::flight::Kind::Party) {
                Some(crate::routing::flight::Flight::Party { request }) => {
                    people::Event::BudgetsUnchanged { request, budgets }
                }
                Some(crate::routing::flight::Flight::PartyPart { application, original, connector }) => {
                    return answer_part(
                        core,
                        application,
                        original,
                        connector,
                        people::Outcome::BudgetsSet { budgets },
                    );
                }
                Some(_) | None => return Queue::uncapped(),
            }
        }
        people::Event::ConversationSeen { request, project, last_reply } => {
            let Some(crate::routing::flight::Flight::Party { request }) =
                core.flights.land_kind(request, crate::routing::flight::Kind::Party)
            else {
                return Queue::uncapped();
            };
            people::Event::ConversationSeen { request, project, last_reply }
        }
        people::Event::ReissueService { request } => {
            let Some(crate::routing::flight::Flight::Party { request }) =
                core.flights.land_kind(request, crate::routing::flight::Kind::Party)
            else {
                return Queue::uncapped();
            };
            people::Event::ReissueService { request }
        }
        people::Event::SignOut { reply_to, sign_in } => {
            if let Some(person) = core.people.person(sign_in, env.now, env.wall) {
                crate::routing::run::results::clear_person(core, person);
            }
            people::Event::SignOut { reply_to, sign_in }
        }
        other @ (people::Event::ChatState { .. }
        | people::Event::MoveChat { .. }
        | people::Event::Deleting { .. }
        | people::Event::CloseProject { .. }
        | people::Event::ForgetProject { .. }
        | people::Event::Forget { .. }
        | people::Event::MakeService { .. }
        | people::Event::Seed { .. }
        | people::Event::Waiting { .. }
        | people::Event::ApplyRoles { .. }
        | people::Event::SignedIn { .. }
        | people::Event::Roles { .. }
        | people::Event::Act { .. }
        | people::Event::Whose { .. }
        | people::Event::Renew { .. }
        | people::Event::Restore { .. }) => other,
    };
    let mut child = Queue::uncapped();
    crate::routing::step::step_people(core, env, event, &mut child);
    let mut tagged = tag_people(core, env, child, work);
    for _ in 0..tagged.len() {
        restore_out.push(tagged.pop().expect("tagged people output"));
    }
    restore_out
}

fn answer_part(
    core: &mut Core,
    application: skein_lib::Token,
    original: skein_lib::Token,
    connector: u16,
    outcome: people::Outcome,
) -> Queue<Output> {
    let (_, flight) = core.flights.application_mut(application).expect("application part owner");
    let closed = flight.part.take().expect("one part was routed");
    people::application_part_done(&mut core.people, original);
    crate::routing::application_routes::answer(connector, application, outcome, closed)
}

pub(crate) fn sign_in(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    reply_to: ReplyTo,
    identity: people::Identity,
    held: Option<u64>,
    until: Option<skein_lib::Wall>,
) -> Queue<Output> {
    let mut out = Queue::uncapped();
    if !core.people.ready() {
        out.push(Output::Port(Request::Held(Peer::Party(crate::engine::party::Out::Reply {
            to: reply_to,
            reply: people::Reply::Again(people::Again::NotReady),
        }))));
    } else if core.store.fill() >= env.limits.fill_mark
        || core.counters.deployment().people == u64::MAX
        || core.counters.deployment().sign_ins == u64::MAX
    {
        out.push(Output::Port(Request::Now(Peer::Party(crate::engine::party::Out::SignInRefused { to: reply_to }))));
    } else {
        let person = crate::fresh(&mut core.counters, crate::Family::Person).expect("person counter available");
        let sign_in = crate::fresh(&mut core.counters, crate::Family::SignIn).expect("sign-in counter available");
        let kind = if identity.key.provider == core.settings.configured().deployment_provider {
            people::Kind::Service
        } else {
            people::Kind::Person
        };
        work.push(Work::People(people::Event::SignedIn { until, reply_to, person, sign_in, identity, kind, held }));
    }
    out
}
pub(crate) fn tag_people(
    core: &mut Core,
    env: &Env<Limits>,
    child: Queue<people::Request>,
    work: &mut Queue<Work>,
) -> Queue<Output> {
    tag_people_part(core, env, child, work, None)
}

#[expect(clippy::too_many_lines, reason = "one exhaustive party vocabulary routes its bounded child decision")]
pub(crate) fn tag_people_part(
    core: &mut Core,
    env: &Env<Limits>,
    mut child: Queue<people::Request>,
    work: &mut Queue<Work>,
    part: Option<(skein_lib::Token, skein_lib::Token, u16)>,
) -> Queue<Output> {
    let mut pending = Queue::uncapped();
    for _ in 0..child.len() {
        pending.push(child.pop().expect("party output count"));
    }
    let mut routed = super::dispatch::Routed::new(work);
    let mut rosters = List::uncapped();
    for _ in 0..env.limits.routes {
        let Some(next) = pending.pop() else { break };
        let request = match next {
            people::Request::Act { request, connector: _, act } => {
                let request = core.flights.fly(crate::routing::flight::Flight::Party { request });
                super::deployment_acts::route(core, env, &mut routed.work, &mut routed.out, request, *act);
                continue;
            }
            people::Request::NeedArrived { party, project, task, needs } => {
                Output::Port(Request::Held(Peer::Party(crate::engine::party::Out::NeedArrived {
                    party,
                    project,
                    project_name: match core.project_name(project) {
                        Some(name) => Some(Box::from(name)),
                        None => None,
                    },
                    task,
                    needs,
                })))
            }
            people::Request::ConnectorActed { key, outcome } => {
                if outcome == people::Outcome::Again(people::Again::Busy) {
                    core.touch_deployment();
                }
                Output::Port(Request::Held(super::deployment_acts::acted(None, key, outcome)))
            }
            people::Request::Acted { to, outcome } => {
                if outcome == people::Outcome::Again(people::Again::Busy) {
                    core.touch_deployment();
                }
                Output::Port(Request::Held(Peer::Application(application::Out::Acted { to, outcome })))
            }
            people::Request::ServiceMade { request, outcome } => {
                routed.work.push(Work::People(people::Event::Decided { request, outcome }));
                continue;
            }
            people::Request::Save { record } => {
                if let people::Stored::Roles { project, .. } = &record {
                    rosters.push(*project).expect("uncapped roster saves");
                }
                crate::routing::view::routes::touch_people_row(core, &record);
                Output::Port(Request::Write(Write::Save(Record::People(record))))
            }
            people::Request::Erase { key } => {
                match key {
                    people::Key::Answer(_) | people::Key::Acted(_) => core.touch_deployment(),
                    people::Key::Person(_)
                    | people::Key::ReadResults { .. }
                    | people::Key::EndedRead { .. }
                    | people::Key::ReadConversation { .. }
                    | people::Key::SignIn(_)
                    | people::Key::Roles(_)
                    | people::Key::Deletion(_)
                    | people::Key::Deleted(_)
                    | people::Key::Public(_)
                    | people::Key::Policy(_) => {}
                }
                Output::Port(Request::Write(Write::Erase(Key::People(key))))
            }
            people::Request::Reply { to, reply } => match reply {
                people::Reply::Outcome(people::Outcome::Restored { .. }) => {
                    Output::Port(Request::Held(Peer::Party(crate::engine::party::Out::Reply { to, reply })))
                }
                reply @ (people::Reply::Full { .. }
                | people::Reply::Again(people::Again::Busy)
                | people::Reply::Outcome(people::Outcome::Again(people::Again::Busy))) => {
                    core.touch_deployment();
                    Output::Port(Request::Held(Peer::Party(crate::engine::party::Out::Reply { to, reply })))
                }
                people::Reply::Outcome(people::Outcome::Applied { connector, token }) => {
                    Output::Port(Request::Held(Peer::Party(crate::engine::party::Out::Applied {
                        to,
                        connector,
                        token,
                    })))
                }
                reply @ (people::Reply::Signer(_)
                | people::Reply::SignedIn { .. }
                | people::Reply::SignedOut
                | people::Reply::Renewed { .. }
                | people::Reply::Again(..)
                | people::Reply::Refused(..)
                | people::Reply::Outcome(
                    people::Outcome::Compound { .. }
                    | people::Outcome::Again(..)
                    | people::Outcome::SignedOut
                    | people::Outcome::MarkedSeen { .. }
                    | people::Outcome::NoteEdited { .. }
                    | people::Outcome::ServiceMade { .. }
                    | people::Outcome::ServiceReissued { .. }
                    | people::Outcome::Adopted { .. }
                    | people::Outcome::Created { .. }
                    | people::Outcome::Proposed { .. }
                    | people::Outcome::Withdrawn { .. }
                    | people::Outcome::Left { .. }
                    | people::Outcome::Stopped { .. }
                    | people::Outcome::Concluded { .. }
                    | people::Outcome::Cancelled { .. }
                    | people::Outcome::Lifted { .. }
                    | people::Outcome::Released { .. }
                    | people::Outcome::PersonTaken { .. }
                    | people::Outcome::PersonHandedBack { .. }
                    | people::Outcome::PersonAnswered { .. }
                    | people::Outcome::Moved { .. }
                    | people::Outcome::ProposalDecided { .. }
                    | people::Outcome::Said { .. }
                    | people::Outcome::QuestionAnswered { .. }
                    | people::Outcome::Amended { .. }
                    | people::Outcome::RolesSet { .. }
                    | people::Outcome::PolicyChanged { .. }
                    | people::Outcome::Renamed { .. }
                    | people::Outcome::ProjectMade { .. }
                    | people::Outcome::ProjectRemoved { .. }
                    | people::Outcome::VisibilitySet { .. }
                    | people::Outcome::SettingsChanged { .. }
                    | people::Outcome::MovedToNewest { .. }
                    | people::Outcome::BudgetsSet { .. }
                    | people::Outcome::PoolSet { .. }
                    | people::Outcome::EscalationDecided { .. }
                    | people::Outcome::AccountSignInStarted { .. }
                    | people::Outcome::AccountProgramDeclared { .. }
                    | people::Outcome::AccountKeyKept { .. }
                    | people::Outcome::AccountMovingOut { .. }
                    | people::Outcome::AccountFinishing { .. }
                    | people::Outcome::AccountMovedIn { .. }
                    | people::Outcome::AccountReading { .. }
                    | people::Outcome::AccountLoginAsked { .. }
                    | people::Outcome::WorkerPauseAsked { .. }
                    | people::Outcome::AccountChanged
                    | people::Outcome::AccountRemoved { .. }
                    | people::Outcome::AccountSignedOut { .. }
                    | people::Outcome::Refused(_),
                )) => Output::Port(Request::Held(Peer::Party(crate::engine::party::Out::Reply { to, reply }))),
            },
            people::Request::ReadingLost { project, parties } => {
                routed.work.push(Work::Tasks(jig_domain_tasks::Event::ReadingLost { project, parties }));
                continue;
            }
            people::Request::RolesApplied { .. } => continue,
            people::Request::RolesRefused { .. } | people::Request::RestoreRefused { .. } => {
                core.start_collect_failure();
                assert!(core.start_failure().is_some(), "people refusal names its fit");
                continue;
            }
            people::Request::Route { request, person, project, role, mut intent, models } => {
                let request = match part {
                    Some((application, original, connector)) => {
                        core.flights.fly(crate::routing::flight::Flight::PartyPart { application, original, connector })
                    }
                    None => core.flights.fly(crate::routing::flight::Flight::Party { request }),
                };
                if !crate::runs::model_names::resolve(&mut intent, &models, &core.settings.configured().models) {
                    routed.work.push(Work::People(people::Event::Decided {
                        request,
                        outcome: people::Outcome::refused(people::Refusal::Unknown),
                    }));
                    continue;
                }
                let party = super::dispatch::Party { request, person, project, role };
                if intent.compound {
                    crate::admission::compound::route(core, env, &mut routed.work, party, intent.ops);
                    continue;
                }
                let op = intent.ops.swap_remove(0).expect("single operation admitted");
                let admission = if let Op::RemoveProject { .. } | Op::SetVisibility { .. } = &op {
                    Ok(())
                } else {
                    crate::acts::request(core, &env.limits, person, project, role, &op, env.wall)
                };
                if let Err(why) = admission {
                    routed
                        .work
                        .push(Work::People(people::Event::Decided { request, outcome: people::Outcome::refused(why) }));
                    continue;
                }
                match op {
                    Op::SetVisibility { public, .. } => {
                        super::projects::visibility_request(core, env, &mut routed, party, public);
                    }
                    Op::Restore { revision, reason } => {
                        let mut restoring =
                            crate::routing::settings::restore::start(core, env, party, revision, reason);
                        for _ in 0..restoring.out.len() {
                            routed.out.push(restoring.out.pop().expect("restore outputs"));
                        }
                        for _ in 0..restoring.work.len() {
                            routed.work.push(restoring.work.pop().expect("restore continuations"));
                        }
                    }
                    Op::RemoveProject { grace } => {
                        let result = if !core.open_project(project) {
                            Err(people::Refusal::Unknown)
                        } else if role != Some(people::Role::Owner) {
                            Err(people::Refusal::Role { held: role })
                        } else if let Some(why) = crate::admission::deletion::live_roots(core, project) {
                            Err(why)
                        } else {
                            crate::admission::deletion::begin(
                                core,
                                env,
                                &mut routed.work,
                                &mut routed.out,
                                request,
                                project,
                                grace,
                            )
                        };
                        if let Err(why) = result {
                            routed.work.push(Work::People(people::Event::Decided {
                                request,
                                outcome: people::Outcome::refused(why),
                            }));
                        }
                    }
                    Op::Application { connector, .. } => {
                        crate::routing::application_routes::admitted(
                            core,
                            env,
                            &mut routed,
                            party,
                            connector,
                            intent.scope,
                        );
                    }
                    Op::TakePerson { task, .. } => {
                        person_task_request(
                            core,
                            &env.limits,
                            &mut routed,
                            party,
                            crate::admission::person_task::Action::Take { task },
                        );
                    }
                    Op::HandBackPerson { task, .. } => {
                        person_task_request(
                            core,
                            &env.limits,
                            &mut routed,
                            party,
                            crate::admission::person_task::Action::HandBack { task },
                        );
                    }
                    Op::AnswerPerson { task, revision, result, .. } => {
                        person_task_request(
                            core,
                            &env.limits,
                            &mut routed,
                            party,
                            crate::admission::person_task::Action::Answer { task, revision, result },
                        );
                    }
                    Op::Stop { task, reason, .. } => stop_request(core, env, &mut routed, party, task, reason),
                    Op::Conclude { task, .. } => {
                        super::controls::conclude_request(core, env, &mut routed, party, task);
                    }
                    Op::Cancel { task, reason, grace, .. } => {
                        cancel_request(core, env, &mut routed, party, task, reason, grace);
                    }
                    Op::Lift { hold, revision, with_tasks } => {
                        super::controls::lift_request(core, &mut routed, party, hold, revision, with_tasks);
                    }
                    Op::Release { task, revision, again, .. } => {
                        release_request(core, env, &mut routed, party, task, revision, again);
                    }
                    Op::Measure { task, revision, .. } => {
                        measure_request(core, env, &mut routed, party, task, revision);
                    }
                    Op::MakeService { role: service_role, .. } => {
                        make_service_request(core, env, party, &mut pending, service_role);
                    }
                    Op::ReissueService { .. } => {
                        routed.work.push(Work::People(people::Event::ReissueService { request }));
                    }
                    Op::EditNote { name, place, change } => {
                        let NotePlace::People(scope) = *place else { unreachable!("party note place") };
                        let scope = Box::new(scope);
                        edit_note_request(core, &mut routed, party, name, scope, *change);
                    }
                    Op::Adopt { adoption, .. } => {
                        adopt_request(core, env, &mut routed, party, adoption);
                    }
                    Op::SetPool { person: beneficiary, budget, .. } => {
                        pool_route(core, env, &mut routed, party, beneficiary, budget);
                    }
                    Op::DecideProposal { proposer, proposal, decision, running, .. } => proposal_request(
                        core,
                        env,
                        &mut routed,
                        party,
                        super::dispatch::Proposal { proposer, number: proposal, decision, running },
                    ),
                    Op::SetRoles { holdings, .. } => {
                        roles_route(core, env, &mut routed, party, holdings);
                    }
                    Op::Amend { task, revision, change: Amending::People { amendment, release } } => {
                        amend_route(
                            core,
                            env,
                            &mut routed,
                            party,
                            super::dispatch::Amendment { task, revision, change: *amendment, release, standing: None },
                            super::amendment_reads::Evidence::new(&env.limits.tasks),
                        );
                    }
                    Op::Rename { name, .. } => {
                        super::projects::rename_request(core, env, &mut routed, party, name);
                    }
                    Op::PauseWorker { worker, mode } => {
                        let outcome = match worker.checked_sub(1) {
                            Some(position) if core.fleet.worker_channel(position).is_some() => {
                                crate::routing::children::append_fleet(
                                    core,
                                    env,
                                    &mut routed.work,
                                    jig_domain_fleet::Event::PauseWorker { worker: position, mode },
                                    &mut routed.out,
                                );
                                people::Outcome::WorkerPauseAsked { worker }
                            }
                            Some(_) | None => people::Outcome::refused(people::Refusal::Unlinked { worker }),
                        };
                        routed.work.push(Work::People(people::Event::Decided { request, outcome }));
                    }
                    Op::SetBudgets { budgets } => {
                        set_budgets(core, &mut routed.work, request, budgets);
                    }
                    Op::MoveToNewest { revision } => {
                        let outcome = match crate::routing::settings::dispatch::move_to_newest(
                            core,
                            env,
                            &mut routed.out,
                            revision,
                        ) {
                            Ok(moved) => people::Outcome::MovedToNewest {
                                newest: core.settings.current().newest(),
                                moved: moved.moved,
                                stayed: moved.stayed,
                            },
                            Err(why) => people::Outcome::refused(why),
                        };
                        routed.work.push(Work::People(people::Event::Decided { request, outcome }));
                    }
                    Op::ChangeSettings { against, .. } => {
                        crate::routing::settings::dispatch::admitted(core, env, &mut routed, party, against);
                    }
                    Op::MakeProject { name, policy, .. } => {
                        super::projects::make_project_request(core, env, &mut routed, party, name, policy);
                    }
                    Op::ChangePolicy { change, .. } => {
                        change_policy_request(core, env, &mut routed, party, change);
                    }
                    Op::DecideEscalation { task, revision, decision, .. } => {
                        escalation_request(core, env, &mut routed, party, task, revision, decision);
                    }
                    Op::Delegate { task, batch, .. } => super::create::create_request(
                        core,
                        env,
                        &mut routed,
                        super::create::Creation {
                            request,
                            person,
                            project,
                            role: role.expect("admitted role"),
                            beneath: Some(task),
                            batch,
                        },
                    ),
                    Op::Create { batch: Batch::People(batch) } => super::create::create_request(
                        core,
                        env,
                        &mut routed,
                        super::create::Creation {
                            request,
                            person,
                            project,
                            role: role.expect("admitted role"),
                            beneath: None,
                            batch,
                        },
                    ),
                    Op::Propose { proposed, reason, .. } => match proposed {
                        Proposed::Settings { against, .. } => {
                            crate::routing::settings::dispatch::propose_admitted(
                                core,
                                env,
                                &mut routed,
                                party,
                                against,
                                reason,
                            );
                        }
                        Proposed::Batch(Batch::People(batch)) => super::propose::propose_request(
                            core,
                            env,
                            &mut routed,
                            super::create::Creation {
                                request,
                                person,
                                project,
                                role: role.expect("admitted role"),
                                beneath: None,
                                batch,
                            },
                            reason,
                        ),
                        Proposed::Amend { task, revision, amendment } => super::propose::amend_request(
                            core,
                            env,
                            &mut routed.work,
                            super::propose::Edit {
                                request,
                                person,
                                project,
                                role,
                                task,
                                revision,
                                amendment: *amendment,
                                reason,
                            },
                        ),
                        Proposed::Batch(Batch::Tasks(_)) | Proposed::Goal { .. } | Proposed::Task(_) => {
                            unreachable!("only party proposals are admitted")
                        }
                    },
                    Op::AccountChange { holder, change } => {
                        let holder = super::account_requests::holder(holder, person);
                        let request = core.flights.fly(crate::routing::flight::Flight::Key { request, route: None });
                        match super::key_routes::admitted(core, request, holder, Some(person), change) {
                            Ok(change) => {
                                routed.work.push(Work::Account(accounts::Event::Change { request, holder, change }));
                            }
                            Err(why) => {
                                let outcome = people::Outcome::refused(why);
                                let (request, unused) = super::key_routes::finished(core, request, &outcome)
                                    .expect("admitted account continuation");
                                if let Some(number) = unused {
                                    routed.out.push(crate::routing::application_routes::unused(number));
                                }
                                routed.work.push(Work::People(people::Event::Decided { request, outcome }));
                            }
                        }
                    }
                    Op::AccountSignIn { holder, provider } => {
                        let holder = super::account_requests::holder(holder, person);
                        let request = core.flights.fly(crate::routing::flight::Flight::Key { request, route: None });
                        routed.work.push(Work::Account(accounts::Event::SignIn {
                            request,
                            holder,
                            by: person,
                            provider,
                        }));
                    }
                    Op::AccountSignOut { holder, source } => {
                        let holder = super::account_requests::holder(holder, person);
                        let request = core.flights.fly(crate::routing::flight::Flight::Key { request, route: None });
                        routed.work.push(Work::Account(accounts::Event::SignOut { request, holder, source }));
                    }
                    Op::Withdraw { proposal, .. } => super::propose::withdraw_request(
                        core,
                        &env.limits,
                        &mut routed,
                        super::propose::Withdrawal { request, person, project, proposal },
                    ),
                    Op::Seen { seen } => match seen {
                        people::Seen::Words { task, through } => {
                            seen_words(core, &mut routed.work, request, person, task, through);
                        }
                        people::Seen::Results { through } => {
                            let mut loading = false;
                            for result in core.people.cached_results(person).unwrap_or(&[]) {
                                loading |= result.position <= through
                                    && result.forgettable.is_some()
                                    && core.people.conversation_mark_loading(
                                        result.task,
                                        core.flights.people_request(request).expect("party route"),
                                    );
                            }
                            if loading {
                                routed.work.push(Work::People(people::Event::Decided {
                                    request,
                                    outcome: people::Outcome::Again(people::Again::Busy),
                                }));
                                continue;
                            }
                            routed.work.push(Work::People(people::Event::Decided {
                                request,
                                outcome: people::Outcome::MarkedSeen { seen },
                            }));
                            for result in core.people.cached_results(person).unwrap_or(&[]) {
                                if result.position <= through
                                    && core.tasks.task(result.task).is_none()
                                    && let Some(owner) = crate::reads::forget::Owner::of_result(person, result)
                                {
                                    let turns = if result.forgettable.expect("forgettable owner").turns_read {
                                        owner.last_reply
                                    } else {
                                        None
                                    };
                                    if crate::reads::forget::forgets(
                                        &owner,
                                        crate::reads::forget::Reading {
                                            results: through,
                                            turns,
                                            named: core.tasks.stub(owner.task).is_some(),
                                        },
                                    )
                                    .is_some()
                                    {
                                        routed.work.push(Work::Forget { owner });
                                    }
                                }
                            }
                        }
                        people::Seen::Conversation { task, .. }
                            if core.people.conversation_mark_loading(
                                task,
                                core.flights.people_request(request).expect("party route"),
                            ) =>
                        {
                            routed.work.push(Work::People(people::Event::Decided {
                                request,
                                outcome: people::Outcome::Again(people::Again::Busy),
                            }));
                        }
                        people::Seen::Conversation { task, .. } => match core.tasks.task(task) {
                            Some(row) => {
                                if core.conversation_requester(row) == Some(person)
                                    && core.people.role(person, row.project).is_some()
                                {
                                    routed.work.push(Work::People(people::Event::ConversationSeen {
                                        project: row.project,
                                        request,
                                        last_reply: row.last_reply(),
                                    }));
                                } else {
                                    routed.work.push(Work::People(people::Event::Decided {
                                        request,
                                        outcome: people::Outcome::refused(people::Refusal::Role {
                                            held: core.people.role(person, row.project),
                                        }),
                                    }));
                                }
                            }
                            None => {
                                point::party(
                                    core,
                                    &env.limits,
                                    &mut routed,
                                    request,
                                    Point::SeenConversation { request, task },
                                );
                            }
                        },
                    },
                    Op::Talk { task, words, .. } => {
                        super::controls::talk_request(core, env, &mut routed, party, task, words);
                    }
                    Op::Leave { task, .. } => super::controls::leave_request(core, &mut routed, party, task),
                    Op::Message { task, kind: MessageKind::Words, words } => {
                        say_request(core, env, &mut routed, party, task, words);
                    }
                    Op::Message { task, kind: MessageKind::Answer { question }, words } => {
                        answer_question_request(core, env, &mut routed, party, task, question, words);
                    }
                    Op::Move { task, reason, .. } => {
                        move_request(core, env, &mut routed, party, task, reason);
                    }
                    Op::Amend { change: Amending::Tasks { .. }, .. }
                    | Op::Create { batch: Batch::Tasks(_) }
                    | Op::AskAbove { .. }
                    | Op::Message { .. }
                    | Op::Introduce { .. }
                    | Op::MarkRead { .. }
                    | Op::Defer { .. }
                    | Op::DeferHolding { .. }
                    | Op::Subscribe { .. }
                    | Op::Unsubscribe { .. }
                    | Op::Note { .. }
                    | Op::NoteLines { .. }
                    | Op::AddKey { .. }
                    | Op::RemoveAccount { .. }
                    | Op::MakeStanding { .. }
                    | Op::AmendStanding { .. }
                    | Op::Close { .. } => unreachable!("only party operation forms are admitted"),
                }
                continue;
            }
        };
        routed.out.push(request);
    }
    assert!(pending.is_empty(), "party_routes_drained");
    // ReadingLost from the roster must reach the old requester's tree first.
    for project in rosters.into_boxed() {
        if project == people::DEPLOYMENT {
            core.tell_sole_owner(false, &mut routed.out);
        }
        routed.work.push(Work::MoveStanding { project, preferred: None, period: None });
    }
    routed.finish(work)
}

impl Core {
    pub(crate) fn tell_sole_owner(&mut self, starting: bool, out: &mut Queue<Output>) {
        let person = self.people.sole_owner();
        if (starting || self.start_opened()) && self.watches.remember_sole_owner(person, starting) {
            out.push(Output::Port(Request::Now(Peer::Application(application::Out::SoleOwner { person }))));
        }
    }
}

fn seen_words(core: &Core, work: &mut Queue<Work>, request: skein_lib::Token, person: u64, task: u64, through: u64) {
    use jig_domain_tasks as tasks;
    let outcome = if let Some(row) = core.tasks.task(task) {
        let address = match (row.taken_by(), row.executor(), row.requester) {
            (Some(taker), tasks::Executor::Person(_), _) => Some(tasks::PersonAddress::Person(taker)),
            (None, tasks::Executor::Person(address), _) => Some(address),
            (_, _, tasks::Party::Person(person)) => Some(tasks::PersonAddress::Person(person)),
            (_, _, tasks::Party::Task(_) | tasks::Party::Deployment { .. }) => None,
        };
        if let Some(address) = address
            && crate::inbox::words_for(core, person, row, address)
        {
            for word in &row.inbox {
                if word.number <= through && tasks::words_address(row, word).is_some() {
                    work.push(Work::Tasks(tasks::Event::TakeWords { task, through }));
                    break;
                }
            }
            people::Outcome::MarkedSeen { seen: people::Seen::Words { task, through } }
        } else {
            people::Outcome::refused(people::Refusal::Role { held: core.people.role(person, row.project) })
        }
    } else {
        people::Outcome::refused(people::Refusal::Unknown)
    };
    work.push(Work::People(people::Event::Decided { request, outcome }));
}

fn set_budgets(
    core: &mut Core,
    work: &mut Queue<Work>,
    request: skein_lib::Token,
    budgets: jig_domain_contract::settings::Budgets,
) {
    if core.counters.deployment.budgets == budgets {
        work.push(Work::People(people::Event::BudgetsUnchanged { request, budgets }));
        return;
    }
    core.counters.deployment.budgets = budgets;
    core.counters.header = crate::numbers::Header::Dirty;
    core.tell_budgets();
    core.touch_frames();
    if !core.budgets_on() {
        work.push(Work::Tasks(jig_domain_tasks::Event::ReleaseBudgetHolds));
        work.push(Work::RecheckBudgetsOff);
    }
    work.push(Work::People(people::Event::Decided { request, outcome: people::Outcome::BudgetsSet { budgets } }));
}
