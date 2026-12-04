//! Core dispatch of the in-process connector port (jig/docs/design/domain/engine/vocabulary.md, 2.5).

use super::{
    Work, application_routes, children,
    effect::procedure::ProcedureCall,
    party,
    run::{briefs, delegation},
    stopping, task, view,
};
use crate::engine::Request;
use crate::{Core, Limits, Output, judgements::Subject};
use alloc::boxed::Box;
use jig_domain_contract::{
    Up, effects, lifecycle, parts, procedures, projections, requests, resources, settings, topics,
};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_domain_views as views;
use skein_lib::{Env, List, Queue, ReplyTo};

/// Numbering is synchronous bookkeeping: it neither drains sibling work nor wakes any loads.
pub(super) mod questions;

pub(crate) fn entry_numbers(core: &mut Core, source: u16, up: effects::EntryNumbers, out: &mut Queue<Output>) {
    let (request, entry) = match up {
        effects::EntryNumbers::Reserve { request } => {
            let entry = core.counters.reserve_connector_candidate();
            (request, entry)
        }
        effects::EntryNumbers::Take { request } => {
            let entry = crate::fresh(&mut core.counters, crate::Family::ConnectorRow);
            (request, entry)
        }
        effects::EntryNumbers::Kept { entry } => {
            core.counters.keep_connector_candidate(entry);
            return;
        }
        effects::EntryNumbers::Review => {
            if let Some(through) = core.counters.connector_candidate_ceiling() {
                let ask = jig_domain_contract::Ask::Effects(effects::Ask::EntryCandidateCeiling { through });
                out.push(Output::Port(Request::Ask(jig_domain_contract::Connector(source), ask)));
            }
            return;
        }
        effects::EntryNumbers::Held { last } => {
            if core.counters.connector_candidate_ceiling().is_some() {
                core.counters.retain_connector_candidates(last);
            }
            return;
        }
    };
    let ask = jig_domain_contract::Ask::Effects(effects::Ask::EntryNumbered { request, entry });
    out.push(Output::Port(Request::Ask(jig_domain_contract::Connector(source), ask)));
}

#[expect(clippy::too_many_lines, reason = "exhaustive cases route each capability to its owner")]
pub(super) fn step(core: &mut Core, env: &Env<Limits>, work: &mut Queue<Work>, source: u16, up: Up) -> Queue<Output> {
    match up {
        Up::Lifecycle(up) => match up {
            lifecycle::Up::Done { .. } => stopping::empty(), // catch-up reports go to the start
            lifecycle::Up::Adopt { .. } => unreachable!("adoption preflight is answered by the engine port"),
            lifecycle::Up::Released { project } => crate::admission::deletion::released(core, env, source, project),
            lifecycle::Up::Decided { request, outcome } => {
                super::dispatch_people(core, env, work, people::Event::Decided { request, outcome })
            }
            lifecycle::Up::Collaborators { project, collaborators } => {
                super::dispatch_people(core, env, work, people::Event::Seed { project, collaborators })
            }
            lifecycle::Up::Adopted { project, name, role, home } => {
                assert_resource_phase(core, name.connector);
                crate::effects::adopted(core, &env.limits, project, name, role, home);
                stopping::empty()
            }
        },
        Up::Resources(up) => match up {
            resources::Up::TaskContexts { .. } => unreachable!("task contexts are answered by the engine port"),
            resources::Up::Holdings { request, holdings, refused } => {
                core.decision.judgements_mut().answered(source, Subject::Holdings(request));
                party::holdings::route_holdings(core, env, work, request, source, holdings, refused)
            }
            resources::Up::DelegateHoldings { request, holdings, refused } => {
                core.decision.judgements_mut().answered(source, Subject::DelegateHoldings(request));
                delegation::delegate_holdings(core, env, work, request, source, holdings, refused)
            }
            resources::Up::ProcedureHoldings { request, holdings, refused } => {
                core.decision.judgements_mut().answered(source, Subject::ProcedureHoldings(request));
                if core.stopping() || core.settling() {
                    return stopping::empty();
                }
                delegation::procedure_holdings(core, env, work, request, source, holdings, refused)
            }
            resources::Up::Resource { project, name, role, hold } => {
                assert_resource_phase(core, name.connector);
                crate::effects::resource(core, &env.limits, work, project, name, role, hold);
                stopping::empty()
            }
            resources::Up::IdleBound { task, resource, bound } => {
                if resource.connector != source {
                    return stopping::empty();
                }
                task_operation(core, env, work, tasks::Event::IdleBound { task, resource, bound })
            }
            resources::Up::PoolSlots { name, slots } => {
                work.push(Work::Tasks(tasks::Event::Slots { pool: name, slots }));
                stopping::empty()
            }
            resources::Up::Drift { task, resource } => {
                work.push(Work::Tasks(tasks::Event::HoldFrom {
                    task,
                    why: tasks::Hold::Drift,
                    source: Box::new(tasks::HoldSource::Resource(resource)),
                }));
                stopping::empty()
            }
            resources::Up::ReadAfresh { resource } => {
                task_event(core, env, work, tasks::Event::ReadAfresh { resource })
            }
            resources::Up::Hold { task, why, source: hold_source, fence } => {
                if let Some(fence) = fence
                    && let Err(why) = core.tasks.fence_hold(task, fence)
                {
                    let mut out = Queue::uncapped();
                    task::terminals::resource_notice(&mut out, source, resources::Ask::TaskHoldRefused { task, why });
                    return out;
                }
                let event = match hold_source {
                    Some(source) => tasks::Event::HoldFrom { task, why, source },
                    None => tasks::Event::HoldTask { task, why },
                };
                task_operation(core, env, work, event)
            }
            resources::Up::Retained { task, root, holding } => {
                task_operation(core, env, work, tasks::Event::Retained { task, root, holding })
            }
            resources::Up::Writer { reply, task, resource, entry } => {
                task_operation(core, env, work, tasks::Event::EffectInFlight { reply_to: reply, task, resource, entry })
            }
            resources::Up::WriterFreed { resource, entry } => {
                task_operation(core, env, work, tasks::Event::EffectSettled { resource, entry, task: None })
            }
        },
        Up::Effects(up) => crate::effects::up(core, env, work, source, up),
        Up::Topics(up) => match up {
            topics::Up::NumberTopic { .. } | topics::Up::NumberCall { .. } | topics::Up::ReserveCall { .. } => {
                unreachable!("subscription exchanges do not drain siblings")
            }
            topics::Up::News { task, subscription, class, each, words, topic: _ } => {
                if let Some(topics::Up::Notice { task, word }) =
                    core.connector_news(task, subscription, class, each, words, env.wall)
                {
                    work.push(Work::Tasks(tasks::Event::Notice { task, word }));
                }
                stopping::empty()
            }
            topics::Up::Subscribe { reply, task, subscription } => {
                task_operation(core, env, work, tasks::Event::SubscribeTopic { reply_to: reply, task, subscription })
            }
            topics::Up::Unsubscribe { reply, task, subscription } => {
                task_operation(core, env, work, tasks::Event::Unsubscribe { reply_to: reply, task, subscription })
            }
            topics::Up::Notice { task, word } => task_operation(core, env, work, tasks::Event::Notice { task, word }),
            topics::Up::Hold { task, subject, generation, line, wakes } => task_operation(
                core,
                env,
                work,
                tasks::Event::Hold { connector: source, task, subject, generation, line, wakes },
            ),
            topics::Up::Settle { task, subject, generation } => {
                task_operation(core, env, work, tasks::Event::Settle { connector: source, task, subject, generation })
            }
            topics::Up::Defer { task, subject, generation, attempt, until, words } => task_operation(
                core,
                env,
                work,
                tasks::Event::DeferHolding { connector: source, task, subject, generation, attempt, until, words },
            ),
        },
        Up::Parts(up) => match up {
            parts::Up::Made { watcher, outcome } => {
                view::routes::route_view(core, env, views::Event::Made { watcher, outcome })
            }
            parts::Up::Lines { token, parts } => crate::reads::parts::answered(core, env, source, token, parts),
            parts::Up::Freed => {
                crate::reads::parts::retry::freed(core, source);
                stopping::empty()
            }
            parts::Up::Public { reply, answer } => {
                let token = reply.into_token();
                core.decision.judgements_mut().answered(source, Subject::Public(token));
                crate::public::reads::answered(core, token, answer)
            }
            parts::Up::Planned { task, sections, workspace } => {
                briefs::planned(core, env, work, source, task, briefs::Plan { sections, workspace })
            }
            parts::Up::Claim { request, part, taken } => {
                super::run::claim::answered(core, env, work, source, (request, part, taken))
            }
            parts::Up::Sized { task, section, size } => briefs::step(
                core,
                env,
                work,
                jig_domain_brief::GatherEvent::Sized {
                    brief: skein_lib::Token::new(task),
                    connector: source,
                    section,
                    size,
                },
            ),
            parts::Up::Failed { task, section, failure } => briefs::step(
                core,
                env,
                work,
                jig_domain_brief::GatherEvent::Missing {
                    brief: skein_lib::Token::new(task),
                    connector: source,
                    section,
                    why: failure,
                },
            ),
            parts::Up::Marked { tasks } => {
                view::part_marks::records(core, source, &tasks);
                stopping::empty()
            }
            parts::Up::Signers { project, persons } => {
                view::signers::replace(core, source, project, persons, env.limits.people.holdings);
                stopping::empty()
            }
        },
        Up::Procedures(up) => match up {
            procedures::Up::Seed { .. } | procedures::Up::SeedPerson { .. } => {
                unreachable!("seed requests answer at the engine entrance")
            }
            procedures::Up::Step { task, step, code, decision } => {
                if core.stopping() || core.settling() {
                    return stopping::empty();
                }
                delegation::procedure_step(
                    core,
                    env,
                    work,
                    ProcedureCall { task, step, connector: source },
                    code,
                    decision,
                )
            }
            procedures::Up::Waits { task, waits } => crate::runs::waits::report(core, env, source, task, waits),
            procedures::Up::Wake { task } => task_operation(core, env, work, tasks::Event::WakeProcedure { task }),
            procedures::Up::Control { reply, by, control } => {
                let Some(event) = control_event(core, reply, by, control) else { return stopping::empty() };
                task_operation(core, env, work, event)
            }
            procedures::Up::Make { reply, reads_project, maker, places, creator, batch } => {
                let reply_to = core.bind_make_reply(reply);
                task_operation(
                    core,
                    env,
                    work,
                    tasks::Event::Make { reply_to, reads_project, maker, places, creator, batch },
                )
            }
            procedures::Up::MakeSameDecision { reply, creator, batch } => {
                // The application keeps its writes only when this making succeeds.
                let checked =
                    core.check_make_batch(&env.limits, creator, tasks::MakeOrigin::Ordinary(None), &batch, &[]);
                let reply_to = core.bind_make_reply(reply);
                if let Err(why) = checked {
                    let mut out = Queue::uncapped();
                    task::refused::refused(
                        core,
                        env,
                        reply_to,
                        tasks::Problem::new(None, why),
                        &mut Queue::uncapped(),
                        &mut out,
                    );
                    return out;
                }
                task_operation(
                    core,
                    env,
                    work,
                    tasks::Event::Make {
                        reply_to,
                        reads_project: false,
                        maker: None,
                        places: Box::new([]),
                        creator,
                        batch,
                    },
                )
            }
            procedures::Up::MakeApplicationDelegate { reply, task, batch } => {
                let reply_to = core.bind_make_reply(reply);
                task_operation(
                    core,
                    env,
                    work,
                    tasks::Event::MakeApplicationDelegate { reply_to, reads_project: false, task, batch },
                )
            }
            procedures::Up::MakePersonQuestion(question) => questions::make(core, env, work, source, *question),
            procedures::Up::MakePersonApproval(approval) => questions::approval(core, env, work, source, *approval),
            procedures::Up::MakePartyPerson(made) => {
                questions::make_party_person(work, *made);
                Queue::uncapped()
            }
            // Repair is finishing work, also while stopping. Each queued child event
            // takes the task entrance, including its gate and deletion advance.
            procedures::Up::Repair(repair) => task::route_connector_repair(core, work, *repair),
        },
        Up::Projections(up) => match up {
            projections::Up::Settled { goal } => children::route_projection_settled(core, goal, source),
            projections::Up::Outbox { entry, outcome } => {
                crate::effects::projection_outbox(core, work, source, entry, outcome);
                stopping::empty()
            }
        },
        Up::Settings(up) => match up {
            settings::Up::Unfit { .. } => stopping::empty(),
            settings::Up::Judged { owner, judged } => {
                core.decision.judgements_mut().answered(source, Subject::SettingsJudge(owner));
                crate::settings::application::judged(core, env, work, owner, judged)
            }
            settings::Up::Restored { owner, judged } => {
                core.decision.judgements_mut().answered(source, Subject::SettingsRestore(owner));
                super::settings::restore::restored(core, env, work, owner, judged)
            }
            settings::Up::Defaults { defaults, dropped } => {
                crate::settings::application::defaults(core, source, defaults, dropped);
                stopping::empty()
            }
        },
        Up::Requests(up) => match up {
            requests::Up::Reserve { .. } => unreachable!("call reservations are answered by the engine port"),
            requests::Up::KeyHeld { party, key, digest } => {
                core.application.hold_key(source, party, key, digest);
                stopping::empty()
            }
            requests::Up::KeyFreed { party, key } => {
                core.application.free_key(source, party, key);
                stopping::empty()
            }
            requests::Up::Continue { request, named } => {
                application_routes::continued(core, env, source, request, &named)
            }
            // An admitted party's part can finish while the engine drains.
            requests::Up::Part { request, intent } => application_routes::part(core, env, work, request, intent),
            requests::Up::Decided { request, outcome } => {
                application_routes::finished(core, env, work, request, outcome)
            }
            requests::Up::Marked { subjects } => view::routes::marked(core, source, subjects),
        },
        Up::Act { act, carried } => {
            let carrying = match carried {
                Some(carried) => Some(crate::Carrying::Key(carried)),
                None => None,
            };
            party::deployment_acts::start(core, env, work, Some(source), act, carrying, Box::new([]))
        }
    }
}

// Route the task event here, without using a sibling slot.
fn task_operation(core: &mut Core, env: &Env<Limits>, work: &mut Queue<Work>, event: tasks::Event) -> Queue<Output> {
    super::dispatch_tasks(core, env, work, event)
}

pub(crate) fn task_event(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    event: tasks::Event,
) -> Queue<Output> {
    let mut out = task::route_tasks(core, env, work, event);
    crate::admission::deletion::advance(core, env, &mut out);
    out
}

fn assert_resource_phase(core: &Core, connector: u16) {
    if let Some(phase) = core.start_phase() {
        assert!(super::takes_connector_resource(phase, connector), "connector resources load before Link");
    }
}

fn control_event(
    core: &mut Core,
    reply_to: ReplyTo,
    by: tasks::Party,
    control: procedures::Control,
) -> Option<tasks::Event> {
    Some(match control {
        procedures::Control::Cancel(operation) => tasks::Event::Cancel { reply_to, by, operation },
        procedures::Control::Fail(operation) => tasks::Event::Fail { reply_to, by, operation },
        procedures::Control::Release(operation) => tasks::Event::Release { reply_to, by, operation },
        procedures::Control::Compound { project, operations, period, pool_budget, period_budget } => {
            let mut numbered = List::with_capacity(operations.len());
            for operation in operations.into_boxed() {
                let operation = match operation {
                    procedures::Operation::Cancel(cancel) => tasks::Operation::Cancel(cancel),
                    procedures::Operation::Move(moved) => tasks::Operation::Move(moved),
                    procedures::Operation::Amend { funder, task, stop_run, amendment } => {
                        let message = crate::fresh(&mut core.counters, crate::Family::Message)?;
                        tasks::Operation::Amend(tasks::Amend { funder, task, message, stop_run, amendment })
                    }
                    procedures::Operation::Release(release) => tasks::Operation::Release(release),
                    procedures::Operation::Message(message) => tasks::Operation::Message(message),
                    procedures::Operation::Stop { task, hold, reason } => tasks::Operation::Stop { task, hold, reason },
                };
                numbered.push(operation).expect("one numbered operation per connector operation");
            }
            tasks::Event::Compound { reply_to, by, project, operations: numbered, period, pool_budget, period_budget }
        }
    })
}
