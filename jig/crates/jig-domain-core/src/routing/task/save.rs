//! Task records, their projections, and the people entries they update
//! (jig/docs/design/domain/engine/vocabulary.md, 1.4).

mod needs;

use crate::engine::Request;
use crate::{
    Core, CoreRecord, Limits, Output, Record, Write,
    routing::{children::append_people, view::routes::touch_task},
};
use alloc::boxed::Box;
use jig_domain_contract as contract;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Env, Queue};

pub(crate) fn save(
    core: &mut Core,
    env: &Env<Limits>,
    record: tasks::Stored,
    pending: &mut Queue<tasks::Request>,
    out: &mut Queue<Output>,
) {
    crate::routing::settings::dispatch::proposal_saved(core, &record, out);
    if let tasks::Stored::Activity(line) = &record {
        let _retained = core.remember_question(line);
    }
    if let tasks::Stored::Live(task) | tasks::Stored::Ended(task) = &record {
        let has_run = match core.tasks.task(task.number) {
            Some(row) => row.settings.run.is_some(),
            None => false,
        };
        if !has_run {
            core.runs.forget_prepared_models(task.number);
        }
        crate::effects::charter_holders::saved(core, task, false);
        if let tasks::Phase::Ended(_) = task.phase {
            core.waits.alarms_mut().forget(task.number);
        } else {
            core.waits.alarms_mut().changed(task.number);
        }
        // A routed batch can carry earlier snapshots of the same task.
        let due = match core.tasks.task(task.number) {
            Some(current) => current.phase == tasks::Phase::Active(tasks::Active::Due),
            None => false,
        };
        if !due {
            core.preparation.discard_due(task.number);
        }
        core.prune_questions(task.number);
        crate::runs::waits::reports::task_saved(core, task.number, out);
    }
    if let Some(archive) = crate::admission::proposals::decision_record(&record, env.wall) {
        // Accepted task batches already saved their member numbers
        // with Made; the history row must not replace that evidence.
        let by_task = match archive.proposer {
            people::Proposer::Task(_) => true,
            people::Proposer::Party(_) => false,
        };
        let made =
            archive.kind == tasks::ProposalKind::Batch && archive.choice == people::ProposalChoice::Accepted && by_task;
        if !made {
            out.push(Output::Port(Request::Write(Write::Save(Record::Core(CoreRecord::ProposalDecision(archive))))));
        }
    }
    let record = prepare_record(core, env, record, out);
    crate::reads::indexes::save(core, &record, env.wall, out);
    // Charter backfill at Switch changes live bindings and sessions, not the linked inbox.
    let refresh_inbox = if let tasks::Stored::Live(_) = &record {
        core.start_phase() != Some(crate::start::Phase::Switch)
    } else {
        true
    };
    task_saved(core, env, &record, refresh_inbox, pending, out);
    touch_record(core, env, &record);
    let waiting = if refresh_inbox { waiting(core, env, &record) } else { None };
    history(core, env, &record, out);
    let refused = if let tasks::Stored::Activity(row) = &record
        && let tasks::Line::RunEnded { end: tasks::EndKind::Refused, .. } = row.line
    {
        crate::reads::application_watch::refused(core, row.task)
    } else {
        None
    };
    out.push(Output::Port(Request::Write(Write::Save(Record::Tasks(record)))));
    if let Some(refused) = refused {
        out.push(Output::Port(refused));
    }
    if let Some((source, entries, first_questions)) = waiting {
        // A connector's charter backfill saves followers before the people census links.
        if let Some(crate::start::Phase::RestoreConnector { .. }) = core.start_phase() {
            core.project(&env.limits, people::RestoreProjection::Waiting { source, entries, first_questions });
        } else {
            if let people::NeedSource::Task(task) = source {
                needs::projected(core, env, task, &entries, pending);
            }
            append_people(core, env, people::Event::Waiting { source, entries, first_questions }, out);
        }
    }
}

fn prepare_record(core: &mut Core, env: &Env<Limits>, record: tasks::Stored, out: &mut Queue<Output>) -> tasks::Stored {
    match record {
        tasks::Stored::Ended(mut task) => {
            let position = crate::fresh(&mut core.counters, crate::Family::Message)
                .expect("ending position preflighted before mutation");
            task.result_position = position;
            core.runs.remember_ending_position(task.number, position);
            match task.requester {
                tasks::Party::Person(person) => {
                    core.touch_party(person);
                    core.people.remember_result(
                        &env.limits.people,
                        person,
                        people::ResultRef {
                            task: task.number,
                            project: task.project,
                            at: task.ended_at.expect("ended row has its durable time"),
                            position,
                            forgettable: (task.flags.retention == tasks::Retention::ForgottenOnceRead).then_some(
                                people::Forgettable {
                                    label: task.label,
                                    listed: task.flags.listed,
                                    turns_read: core.people.conversation_seen(person, task.number).unwrap_or(0)
                                        >= task.last_reply(),
                                    last_reply: task.flags.conversation.then_some(task.last_reply()),
                                },
                            ),
                        },
                    );
                }
                tasks::Party::Task(_) | tasks::Party::Deployment { .. } => {}
            }
            tasks::Stored::Ended(task)
        }
        tasks::Stored::Summary(mut summary) => {
            summary.result_position = core.runs.ending_position(summary.number).expect("summary follows its ended row");
            tasks::Stored::Summary(summary)
        }
        tasks::Stored::History(ref row) => {
            if let Some(proposal) = &row.proposal {
                let terminal = match proposal.state {
                    tasks::ProposalState::Pending { .. } => false,
                    tasks::ProposalState::Accepted { .. }
                    | tasks::ProposalState::Rejected { .. }
                    | tasks::ProposalState::Withdrawn => true,
                };
                if terminal {
                    match proposal.action {
                        tasks::ProposalAction::Effect { connector, .. }
                        | tasks::ProposalAction::ProcedureEffect { connector, .. } => {
                            out.push(Output::Port(Request::Ask(
                                contract::Connector(connector),
                                contract::Ask::Effects(contract::effects::Ask::DropProposal {
                                    proposal: proposal.number,
                                }),
                            )));
                        }
                        tasks::ProposalAction::Settings { .. }
                        | tasks::ProposalAction::Batch(_)
                        | tasks::ProposalAction::Amend { .. }
                        | tasks::ProposalAction::Widen { .. }
                        | tasks::ProposalAction::ReleasePlaced { .. }
                        | tasks::ProposalAction::Release { .. } => {}
                    }
                }
            }
            record
        }
        tasks::Stored::Live(_)
        | tasks::Stored::Attempt(_)
        | tasks::Stored::Timeline(_)
        | tasks::Stored::Hold(_)
        | tasks::Stored::Activity(_)
        | tasks::Stored::Writer(_)
        | tasks::Stored::Result(_)
        | tasks::Stored::EndedByParty(_)
        | tasks::Stored::EndedByProject(_)
        | tasks::Stored::EndedWorkByProject(_)
        | tasks::Stored::EndedTrackedByProject(_)
        | tasks::Stored::EndedDelegate(_)
        | tasks::Stored::Delegate(_)
        | tasks::Stored::Update(_)
        | tasks::Stored::Pool(_)
        | tasks::Stored::ClosedLedger(_)
        | tasks::Stored::DecidedProposal(_)
        | tasks::Stored::Ledger(_)
        | tasks::Stored::PlacedHold(_)
        | tasks::Stored::Retention(_)
        | tasks::Stored::Work(_)
        | tasks::Stored::LiveCold { .. }
        | tasks::Stored::Stub(_)
        | tasks::Stored::PersonProposal(_) => record,
    }
}

fn task_saved(
    core: &mut Core,
    env: &Env<Limits>,
    record: &tasks::Stored,
    refresh_inbox: bool,
    pending: &mut Queue<tasks::Request>,
    out: &mut Queue<Output>,
) {
    if let tasks::Stored::Live(task) | tasks::Stored::Ended(task) = record {
        if refresh_inbox
            && let Some(to) = core.conversation_requester(task)
            && let Some(from) = core.people.chat_owner(task.number)
            && from != to
        {
            append_people(
                core,
                env,
                people::Event::MoveChat { task: task.number, project: task.project, from, to },
                out,
            );
        }
        let seen = match core.conversation_requester(task) {
            Some(party) => core.people.conversation_seen(party, task.number),
            None => None,
        };
        if refresh_inbox && let Some(party) = core.conversation_requester(task) {
            let live = match record {
                tasks::Stored::Live(_) => true,
                tasks::Stored::Ended(_) => false,
                tasks::Stored::Activity(_)
                | tasks::Stored::Attempt(_)
                | tasks::Stored::Timeline(_)
                | tasks::Stored::Hold(_)
                | tasks::Stored::PersonProposal(_)
                | tasks::Stored::History(_)
                | tasks::Stored::PlacedHold(_)
                | tasks::Stored::Summary(_)
                | tasks::Stored::Retention(_)
                | tasks::Stored::Work(_)
                | tasks::Stored::LiveCold { .. }
                | tasks::Stored::Stub(_)
                | tasks::Stored::Ledger(_)
                | tasks::Stored::Writer(_)
                | tasks::Stored::Result(_)
                | tasks::Stored::EndedByParty(_)
                | tasks::Stored::EndedByProject(_)
                | tasks::Stored::EndedWorkByProject(_)
                | tasks::Stored::EndedTrackedByProject(_)
                | tasks::Stored::EndedDelegate(_)
                | tasks::Stored::Delegate(_)
                | tasks::Stored::Update(_)
                | tasks::Stored::Pool(_)
                | tasks::Stored::ClosedLedger(_)
                | tasks::Stored::DecidedProposal(_) => unreachable!("matched task header"),
            };
            append_people(
                core,
                env,
                people::Event::ChatState {
                    party,
                    project: task.project,
                    task: task.number,
                    last_reply: task.last_reply(),
                    live,
                    seen: None,
                    replies: crate::inbox::reply_refs(&env.limits, task, party),
                },
                out,
            );
        }
        if let tasks::Stored::Ended(_) = &record {
            core.cache_ended_chat(&env.limits, task, seen);
        }
        match task.phase {
            tasks::Phase::Ended(_) => {
                crate::routing::run::briefs::release(core, task.number, out);
                core.preparation.discard_credentials(task.number);
            }
            tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Closing(_) | tasks::Phase::Held { .. } => {}
        }
        clear_stale_preparation(core, env, task, pending, out);
        crate::effects::projections::save(core, &env.limits, task, out);
        touch_task(core, &env.limits, task);
        crate::public::follow(core, &env.limits, task);
    }
}

fn touch_record(core: &mut Core, env: &Env<Limits>, record: &tasks::Stored) {
    match record {
        tasks::Stored::Ended(task) => {
            core.ended_index_changed(task.requester, task.project, task.label, task.flags.listed);
            // A detached last member stops the ended root reading the live recipe names.
            if task.work != 0 && task.work != task.number && core.tasks.work(task.work).is_none() {
                core.ended_rows_changed();
            }
            touch_task(core, &env.limits, task);
        }
        tasks::Stored::EndedWorkByProject(row) => core.ended_work_changed(row.project),
        tasks::Stored::EndedTrackedByProject(row) => core.ended_tracked_changed(row.project),
        tasks::Stored::PersonProposal(row) | tasks::Stored::DecidedProposal(row) => {
            core.touch_deployment();
            core.touch_project_objects(row.project);
            core.touch_party(row.proposer);
        }
        tasks::Stored::Ledger(row) | tasks::Stored::ClosedLedger(row) => match row.funder {
            tasks::Funder::Pool { project, person, .. } => {
                core.touch_project_objects(project);
                core.touch_party(person);
            }
            tasks::Funder::Period { project, .. } => core.touch_project_parties(project),
            tasks::Funder::Recurring { project, .. } => core.touch_project_objects(project),
            tasks::Funder::Task(_) => {}
        },
        tasks::Stored::Live(_)
        | tasks::Stored::Writer(_)
        | tasks::Stored::Result(_)
        | tasks::Stored::EndedByParty(_)
        | tasks::Stored::EndedByProject(_)
        | tasks::Stored::EndedDelegate(_)
        | tasks::Stored::Delegate(_)
        | tasks::Stored::Update(_)
        | tasks::Stored::Pool(_)
        | tasks::Stored::History(_)
        | tasks::Stored::Attempt(_)
        | tasks::Stored::Timeline(_)
        | tasks::Stored::Hold(_)
        | tasks::Stored::Activity(_)
        | tasks::Stored::PlacedHold(_)
        | tasks::Stored::Summary(_)
        | tasks::Stored::Retention(_)
        | tasks::Stored::Work(_)
        | tasks::Stored::LiveCold { .. }
        | tasks::Stored::Stub(_) => {}
    }
}

fn waiting(
    core: &Core,
    env: &Env<Limits>,
    record: &tasks::Stored,
) -> Option<(people::NeedSource, Box<[people::Entry]>, u32)> {
    match record {
        tasks::Stored::Live(task) | tasks::Stored::Ended(task) => {
            let (entries, first_questions) = core.waiting_projection(&env.limits, task);
            Some((people::NeedSource::Task(task.number), entries, first_questions))
        }
        tasks::Stored::PersonProposal(row) | tasks::Stored::DecidedProposal(row) => {
            if row.first() == tasks::PROPOSAL_WITHOUT_TASK {
                None
            } else {
                Some((
                    people::NeedSource::Proposal { party: row.proposer, number: row.number },
                    core.person_proposal_entries(row),
                    0,
                ))
            }
        }
        tasks::Stored::Ledger(_)
        | tasks::Stored::Writer(_)
        | tasks::Stored::Result(_)
        | tasks::Stored::EndedByParty(_)
        | tasks::Stored::EndedByProject(_)
        | tasks::Stored::EndedWorkByProject(_)
        | tasks::Stored::EndedTrackedByProject(_)
        | tasks::Stored::EndedDelegate(_)
        | tasks::Stored::Delegate(_)
        | tasks::Stored::Update(_)
        | tasks::Stored::Pool(_)
        | tasks::Stored::ClosedLedger(_)
        | tasks::Stored::History(_)
        | tasks::Stored::Attempt(_)
        | tasks::Stored::Timeline(_)
        | tasks::Stored::Hold(_)
        | tasks::Stored::Activity(_)
        | tasks::Stored::PlacedHold(_)
        | tasks::Stored::Summary(_)
        | tasks::Stored::Retention(_)
        | tasks::Stored::Work(_)
        | tasks::Stored::LiveCold { .. }
        | tasks::Stored::Stub(_) => None,
    }
}

fn history(core: &mut Core, env: &Env<Limits>, record: &tasks::Stored, out: &mut Queue<Output>) {
    match record {
        tasks::Stored::Hold(row) => crate::effects::projections::history(
            core,
            &env.limits,
            row.task,
            crate::ProjectionMilestone {
                identity: crate::MilestoneId::Lifecycle { task: row.task, position: row.position },
                phase: Some(tasks::Phase::Held {
                    was: row.held.was.clone(),
                    why: row.held.why,
                    source: row.held.source.clone(),
                }),
                change: None,
                words: Box::new([]),
            },
            out,
        ),
        tasks::Stored::Ended(row) => crate::effects::projections::history(
            core,
            &env.limits,
            row.number,
            crate::ProjectionMilestone {
                identity: crate::MilestoneId::Lifecycle { task: row.number, position: row.milestone },
                phase: Some(row.phase.clone()),
                change: None,
                words: Box::new([]),
            },
            out,
        ),
        tasks::Stored::History(row) => crate::effects::projections::history(
            core,
            &env.limits,
            row.task,
            crate::ProjectionMilestone {
                identity: crate::MilestoneId::Revision { task: row.task, revision: row.revision },
                phase: None,
                change: Some(row.change),
                words: row.reason.clone(),
            },
            out,
        ),
        tasks::Stored::Timeline(_)
        | tasks::Stored::Attempt(_)
        | tasks::Stored::Activity(_)
        | tasks::Stored::Live(_)
        | tasks::Stored::PersonProposal(_)
        | tasks::Stored::Ledger(_)
        | tasks::Stored::Writer(_)
        | tasks::Stored::Result(_)
        | tasks::Stored::EndedByParty(_)
        | tasks::Stored::EndedByProject(_)
        | tasks::Stored::EndedWorkByProject(_)
        | tasks::Stored::EndedTrackedByProject(_)
        | tasks::Stored::EndedDelegate(_)
        | tasks::Stored::Delegate(_)
        | tasks::Stored::Update(_)
        | tasks::Stored::Pool(_)
        | tasks::Stored::ClosedLedger(_)
        | tasks::Stored::DecidedProposal(_)
        | tasks::Stored::PlacedHold(_)
        | tasks::Stored::Summary(_)
        | tasks::Stored::Retention(_)
        | tasks::Stored::Work(_)
        | tasks::Stored::LiveCold { .. }
        | tasks::Stored::Stub(_) => {}
    }
}

fn clear_stale_preparation(
    core: &mut Core,
    env: &Env<Limits>,
    task: &tasks::TaskRecord,
    pending: &mut Queue<tasks::Request>,
    out: &mut Queue<Output>,
) {
    let stale = match core.preparation.context(task.number) {
        Some(context) => !crate::routing::run::parts::preparation_current(core, context),
        None => false,
    };
    if stale {
        crate::routing::effect::note::abandon_preparation(core, task.number);
        crate::routing::run::results::clear(core, task.number);
        core.preparation.discard_context(task.number);
        core.runs.discard_results(task.number);
        core.discard_transcript(task.number);
        crate::routing::run::briefs::abandon(core, env, task.number, out);
        if task.phase == tasks::Phase::Active(tasks::Active::Preparing) {
            let mut follow = Queue::uncapped();
            crate::routing::step::step_tasks(
                core,
                env,
                tasks::Event::PreparationWaiting { task: task.number },
                &mut follow,
            );
            for _ in 0..follow.len() {
                pending.push(follow.pop().expect("stale preparation output count"));
            }
        }
    }
}
