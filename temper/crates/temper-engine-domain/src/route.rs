//! Exhaustive child routing and synchronous handoffs.
//! Party words to a change route before admission.
use temper_engine_domain_boundary::routing::procedure_step;
mod application;
#[cfg(test)]
pub(crate) use application::judged_act_outputs;
mod applications;
mod asks;
pub(crate) mod calendar;
pub(crate) mod checkpoints;
mod copy_hearing;
pub(crate) mod copy_marks;
pub(crate) mod copy_read;
mod diagnostics;
pub(crate) mod documents_read;
pub(crate) mod forge_route;
pub(crate) mod handed_file;
pub(crate) mod held;
mod holding_notices;
pub(crate) mod host_route;
pub(crate) mod hosting;
pub(crate) mod land_offer;
mod making;
pub(crate) mod playground;
pub(crate) mod publication;
pub(crate) mod sent_files;
mod worker_asks;
mod written;
pub use host_route::{AskHow, HostDelivery, HostRequest};
mod decided;
pub(crate) mod document;
mod finding_tool;
pub(crate) mod findings;
pub(crate) mod flake_trials;
mod follow_tool;
pub(crate) mod goal;
mod kinds;
mod limit_settings;
pub(crate) mod now;
pub(crate) mod page_reads;
pub(crate) mod panels;
pub(crate) mod parts;
pub(crate) mod public;
mod red_tool;
pub(crate) mod remember;
mod roots;
pub(crate) mod see;
mod seeds;
pub(crate) mod settings_parts;
pub(crate) mod warm_jobs;
#[cfg(test)]
pub(crate) use seeds::forge_reply as ask_seed_for_test;
mod tools;
pub(crate) mod trials;
pub(crate) mod ways;
pub(crate) mod work;
pub(crate) mod work_settings;
use crate::boundary::{Call, Event, ForgeWorkspace, MessageForm, ProposedAction, Request, Tool, Work};
use crate::domain::{
    Domain, close, emit, forge_release_ending, internal, journal_outputs, now, route, save, step_released,
};
use crate::limits::{Limits, core_limits};
use crate::store_route::{accept_load, load_decision, load_outputs};
use crate::translate::{
    call_needs_input, checked_call, core_call, environment_forge, keep_connector_answer, named_call, relay_call,
    tool_kind,
};
use crate::{CallAnswer, CallKey, Decision, Delivery, Key, Record, Write, loads};
use alloc::boxed::Box;
pub use forge_route::adopt_repository_part;
use jig_domain_contract::ops::{Act, Actor, MessageKind, Op};
use jig_domain_contract::{Up, procedures, requests};
use jig_domain_core as core;
use jig_domain_core::engine::{Peer, application as application_port, host::Hosting, party, store};
use jig_domain_core::{Delegate, ProcedureStep, StepEnd};
use jig_domain_core_vocabulary::authority;
use jig_domain_core_vocabulary::people;
use jig_domain_core_vocabulary::tasks;
use skein_lib::{Env, List, Queue, ReplyTo, Token};
use temper_engine_domain_forge as forge;
use temper_engine_domain_forge_change as forge_change;
use temper_engine_domain_forge_issues as forge_issues;
use temper_engine_domain_translate::job_history::Answer as JobHistoryAnswer;
pub use temper_engine_domain_translate::landing_policy::{Approval, Freshness, Gate, LandingRule};
pub(crate) use tools::relay_payload;

/// Select by the producer's phase; jig admits the routed ask as a direct message.
fn party_words_producer(domain: &Domain, task: u64) -> Option<u64> {
    let context = domain.forge.procedure_context(task)?;
    let producer =
        temper_engine_domain_procedures::relay::live_producer(context, domain.forge.change(task)?.delegate.as_ref())?;
    match forge_route::delegate_state(context, producer)?.phase {
        tasks::Phase::Active(_) | tasks::Phase::Held { was: tasks::Was::Active(_), .. } => Some(producer),
        tasks::Phase::Waiting
        | tasks::Phase::Closing(_)
        | tasks::Phase::Ended(_)
        | tasks::Phase::Held { was: tasks::Was::Waiting | tasks::Was::Closing(_), .. } => None,
    }
}

/// Route one admitted input and its synchronous continuations in one decision.
/// Admission is `try_step`'s, including public reading's immediate busy answer.
#[expect(
    clippy::too_many_lines,
    reason = "one exhaustive input match keeps every input before a single decision close"
)]
pub(crate) fn step_routed(domain: &mut Domain, env: &Env<Limits>, event: Event, out: &mut Queue<Request>) {
    crate::domain::invalidate_input(domain, &event);
    assert!(domain.application.is_none(), "application value cleared in its admission step");
    let raising = match &event {
        Event::LimitsRaised => true,
        Event::Setup { .. }
        | Event::Store(_)
        | Event::Worker(_)
        | Event::Party(_)
        | Event::Account(_)
        | Event::Credential { .. }
        | Event::Forge(_)
        | Event::Released(_)
        | Event::Restart { .. }
        | Event::Resume
        | Event::Stop => false,
    };
    assert!(raising || domain.limits == env.limits, "root uses configured limits");
    if domain.journal.stopped() || domain.start_stop().is_some() {
        discard_after_stop(domain, event);
        return;
    }
    let event = match crate::stopping::defer(domain, event) {
        Ok(event) => event,
        Err(forge) => {
            out.push(Request::Busy(forge));
            return;
        }
    };
    match event {
        Event::Setup { .. } => return, // The root keeps nothing of a plan's terminal.
        Event::LimitsRaised => {
            let before = domain.limits;
            assert!(env.limits.transcript_memory >= before.transcript_memory, "transcript budget only rises");
            let mut next = before.with_live_from(&env.limits);
            next.transcript_memory = env.limits.transcript_memory;
            next.forge = env.limits.forge;
            assert_eq!(next, env.limits, "other root limits wait for the next start");
            domain.limits = next;
            domain.work.push(Work::Forge(forge::Event::LimitsRaised));
            for (member, old, new) in [
                (b"forge.tasks".as_slice(), before.forge.tasks, env.limits.forge.tasks),
                (b"forge.holds".as_slice(), before.forge.holds, env.limits.forge.holds),
                (b"forge.entries".as_slice(), before.forge.entries, env.limits.forge.entries),
                (b"forge.client.entries".as_slice(), before.forge.client.entries, env.limits.forge.client.entries),
            ] {
                if new > old {
                    domain.end_forge_limit_holds(member, u64::from(new));
                }
            }
        }
        Event::Resume => {
            crate::domain::resume_routed(domain, env, out);
            return;
        }
        Event::Released(released) => {
            step_released(domain, env, released, out);
            return;
        }
        Event::Forge(event) => {
            if !domain.ready()
                && let forge::Event::Hint { .. } = &*event
            {
                return;
            }
            domain.work.push(Work::Forge(*event));
        }
        Event::Stop => crate::settling::start(domain),
        Event::Credential { number, generation, valid } => {
            domain.work.push(Work::Engine(core::Event::Account(
                jig_domain_core_vocabulary::accounts::Event::Credential { number, generation, valid },
            )));
        }
        Event::Account(event) => domain.work.push(Work::Engine(core::Event::Account(event))),
        Event::Party(crate::PartyInput::PublicRead { reply, read }) => {
            let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
            public::start(domain, env, &mut decision, reply, read);
            route_into(domain, env, &mut decision);
            close(domain, env, decision, out);
            return;
        }
        Event::Party(crate::PartyInput::StartRecurring { project, authority, template }) => {
            domain.work.push(Work::Engine(core::Event::Application(application_port::In::StartRecurring {
                project,
                authority,
                template,
            })));
        }
        Event::Party(crate::PartyInput::Period { project, period, budget, next }) => match next {
            None if project != 0 && period >= latest_period(domain, project) => {
                let times = domain.funding_periods.get(&project).copied();
                match times {
                    Some(times) if times.number == period && times.next.is_some() => {
                        // Replaying the first source cannot move a durable boundary.
                        domain.work.push(Work::Engine(core::Event::Application(application_port::In::Period {
                            project,
                            period,
                            budget,
                            next: times.next,
                        })));
                    }
                    Some(times) if times.number == period => calendar::route(
                        domain,
                        env,
                        temper_engine_domain_calendar::Event::Restored {
                            project,
                            period,
                            began: times.began,
                            next: None,
                        },
                        Some(budget),
                    ),
                    Some(_) | None => calendar::route(
                        domain,
                        env,
                        temper_engine_domain_calendar::Event::Began { project, period, began: env.wall },
                        Some(budget),
                    ),
                }
            }
            None | Some(_) => domain.work.push(Work::Engine(core::Event::Application(application_port::In::Period {
                project,
                period,
                budget,
                next,
            }))),
        },
        Event::Party(crate::PartyInput::ProcedureStep { task, step, connector, code, decision }) => {
            domain.work.push(procedure_step(connector, task, step, code, decision));
        }
        Event::Party(crate::PartyInput::Whose { reply_to, sign_in }) => {
            domain.work.push(Work::Engine(core::Event::Party(party::In::Whose { reply_to, sign_in })));
        }
        Event::Party(crate::PartyInput::Renew { reply_to, sign_in }) => {
            domain.work.push(Work::Engine(core::Event::Party(party::In::Renew { reply_to, sign_in })));
        }
        Event::Party(crate::PartyInput::Act { act, carrying, models, kinds }) => {
            let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
            party_act(domain, env, &mut decision, act, carrying, models, kinds);
            route_into(domain, env, &mut decision);
            close(domain, env, decision, out);
            return;
        }
        Event::Party(crate::PartyInput::SignOut { reply_to, sign_in }) => {
            domain.work.push(Work::Engine(core::Event::Party(party::In::SignOut { reply_to, sign_in })));
        }
        Event::Party(crate::PartyInput::SignedIn { until, reply_to, identity, held }) => {
            domain.work.push(Work::Engine(core::Event::Party(party::In::SignIn { until, reply_to, identity, held })));
        }
        Event::Party(crate::PartyInput::Application { reply_to, sign_in, key, digest, scope, request, carried }) => {
            let admission = applications::Admission { reply_to, sign_in, key, digest, scope, carried };
            applications::start(domain, admission, request);
        }
        Event::Party(crate::PartyInput::ForgeRead { reply, sign_in, scope, query }) => {
            domain.work.push(Work::ForgeRead { reply, sign_in, scope, query });
        }
        Event::Party(crate::PartyInput::Read { reply_to, sign_in, read }) => {
            domain.work.push(Work::Engine(core::Event::Party(party::In::Read {
                reader: core::reads::Reader::Party { reply: reply_to, sign_in },
                read: *read,
            })));
        }
        Event::Party(crate::PartyInput::Watch { watcher, sign_in, subject, window }) => {
            domain.work.push(Work::Engine(core::Event::Party(party::In::Watch { watcher, sign_in, subject, window })));
        }
        Event::Party(crate::PartyInput::WatchRun { watcher, sign_in, task, turn, offset }) => {
            domain.work.push(Work::Engine(core::Event::Party(party::In::WatchRun {
                watcher,
                sign_in,
                task,
                turn,
                offset,
            })));
        }
        Event::Party(crate::PartyInput::Unwatch { watcher }) => {
            domain.work.push(Work::Engine(core::Event::Party(party::In::Unwatch { watcher })));
        }
        Event::Party(crate::PartyInput::Delivered { watcher }) => {
            domain.work.push(Work::Engine(core::Event::Party(party::In::Delivered { watcher })));
        }
        Event::Party(crate::PartyInput::StreamDelivered { watcher }) => {
            domain.work.push(Work::Engine(core::Event::Party(party::In::StreamDelivered { watcher })));
        }
        Event::Store(crate::StoreInput::Checkpointed { token, checkpoint }) => {
            checkpoints::terminal(domain, token, Ok(checkpoint));
        }
        Event::Store(crate::StoreInput::CheckpointRefused { token, why }) => {
            checkpoints::terminal(domain, token, Err(why));
        }
        Event::Store(crate::StoreInput::Census(census)) => {
            // Open is the engine's first input. A report that reached the
            // root before it travels with the other queued store answers.
            if domain.start_wall.is_none() && !domain.opened {
                domain.store_answers.push(Event::Store(crate::StoreInput::Census(census)));
                return;
            }
            domain.work.push(Work::EngineStore(store::In::Census(census)));
        }
        Event::Store(crate::StoreInput::Committed { number, fill }) => {
            crate::committed(&mut domain.journal, number);
            if domain.journal.stopped() {
                domain.journal_stop = Some(crate::JournalStop::Refused {
                    commit: number,
                    sent: domain.sent_commit,
                    durable: domain.durable_commit,
                });
                out.push(Request::Stop);
                return;
            }
            domain.durable_commit = number;
            let filled =
                crate::engine::step(&mut domain.engine, env, core::Event::Store(store::In::Fill { bytes: fill }));
            // A tour's Needs read only durable facts.
            if !filled.is_empty()
                || domain.tours.kept.needs_due(&domain.forge, domain.commit_position(), domain.deployment().commits)
            {
                let mut decision = load_decision(domain, &env.limits);
                route_engine_requests(domain, env, &mut decision, filled);
                route_into(domain, env, &mut decision);
                close(domain, env, decision, out);
            }
            return;
        }
        Event::Store(crate::StoreInput::Uncommitted { number }) => {
            let mut journal_out = Queue::with_capacity(1);
            crate::uncommitted(&mut domain.journal, number, &mut journal_out);
            journal_outputs(&mut journal_out, out);
            return;
        }
        Event::Store(crate::StoreInput::Loaded { owner, rows, next }) => {
            let mut decision = Some(load_decision(domain, &env.limits));
            let mut load_out = Queue::with_capacity(1);
            loads::loaded(&mut domain.loads, owner, rows, next, &mut load_out);
            load_outputs(domain, env, &mut load_out, &mut decision, out);
            accept_load(domain, env, decision);
            return;
        }
        Event::Store(crate::StoreInput::Unloaded { owner }) => {
            let mut decision = Some(load_decision(domain, &env.limits));
            let mut load_out = Queue::with_capacity(1);
            loads::unloaded(&mut domain.loads, owner, &mut load_out);
            load_outputs(domain, env, &mut load_out, &mut decision, out);
            accept_load(domain, env, decision);
            return;
        }
        Event::Store(crate::StoreInput::MissingLink { owner, record, target }) => {
            crate::store_route::missing(domain, owner, record, target);
            return;
        }
        Event::Store(crate::StoreInput::Switched) => {
            domain.work.push(Work::EngineStore(store::In::Switched));
        }
        // Milestone parts get their joined lines in the ask and issue no part load.
        Event::Store(crate::StoreInput::PartLoaded { .. }) => {}
        Event::Store(crate::StoreInput::Engine(answer)) => domain.work.push(Work::EngineStore(answer)),
        Event::Restart { pending } => {
            if domain.start_wall.is_some() {
                return;
            }
            domain.start_wall = Some(env.wall);
            domain.start_pending = pending;
            // A setup host may hand the forge a kept record before its store walk.
            domain.forge.restore_begin_at(&environment_forge(env));
            domain.work.push(Work::EngineStore(store::In::Opened { pending }));
            while let Some(Event::Store(crate::StoreInput::Census(_))) = domain.store_answers.iter().next() {
                let Some(Event::Store(crate::StoreInput::Census(census))) = domain.store_answers.pop() else {
                    unreachable!("queued census is first");
                };
                domain.work.push(Work::EngineStore(store::In::Census(census)));
            }
            // Live store answers need no capacity reserved by pre-open census reports.
            if domain.store_answers.is_empty() {
                domain.store_answers = Queue::with_capacity(domain.store_answers.capacity());
            }
        }
        Event::Worker(crate::WorkerInput::Ask { asking, decoded }) => {
            domain.work.push(Work::WorkerAsk { asking, decoded });
        }
        Event::Worker(crate::WorkerInput::Asked { asking, answer, refused_at_fence }) => {
            worker_asks::answered(domain, asking, answer, refused_at_fence);
        }
        Event::Worker(crate::WorkerInput::Opened { worker, statement }) => {
            domain.openings.push(crate::WorkerOpening { worker, statement, at: env.wall });
            return;
        }
        Event::Worker(crate::WorkerInput::Link { channel, link }) => {
            let input = crate::link::receive(domain, channel, link);
            domain.work.push(Work::Engine(input));
        }
        Event::Worker(crate::WorkerInput::Call { channel, call }) => host_route::arrival(domain, channel, *call),
        Event::Worker(crate::WorkerInput::DecodedSettingsNote { to, body }) => {
            domain.work.push(Work::Decoded { to, body });
        }
        Event::Worker(crate::WorkerInput::RenderedHostCall { to, answer }) => host_route::rendered(domain, to, answer),
    }
    let decision = route(domain, env);
    close(domain, env, decision, out);
}

fn keep_produced_title(domain: &mut Domain, record: &core::Record) {
    if let core::Record::Tasks(tasks::Stored::Ended(row)) = record
        && let tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Change { title, words, .. })) = &row.phase
        && let tasks::Party::Task(task) = row.requester
    {
        domain.work.push(Work::Forge(forge::Event::ProducedTitle {
            task,
            child: row.number,
            title: title.words.clone(),
            report: words.clone(),
        }));
    }
}

// A Met notice refreshes the change before its queued activation can step it.
fn dependency_met(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, task: u64) {
    let Some(context) = domain.forge.procedure_context(task) else { return };
    if let tasks::Phase::Held { why: tasks::Hold::Dependency(_), .. } = context.phase {
        return;
    }
    if domain.forge.change(task).is_some() {
        let all_met = context.pending.is_empty();
        forge_route::dependency_releases_change(domain, env, decision, task);
        if all_met {
            forge_event(domain, env, decision, forge::Event::DependenciesMet { task });
        }
    }
}

/// Route one core batch: writes join the decision, asks and outputs go to their owners.
#[expect(
    clippy::too_many_lines,
    reason = "the engine batch joins its writes and lifecycle outputs in order under one mark"
)]
pub(crate) fn route_engine_requests(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    mut outputs: Queue<core::Request>,
) {
    forge_route::limit_holds::reconcile(domain, env, decision);
    if outputs.is_empty() {
        return;
    }
    let makings = forge_route::waiting_makings(domain, env);
    let mut job_answer = None;
    let mut dropped_call = None;
    let mut retired_titles = skein_lib::Set::with_capacity(env.limits.tasks.tasks);
    host_route::proof_diagnostic(domain, &outputs);
    let note_projects = parts::note_projects(&outputs);
    let amended = crate::decided::amended(&outputs);
    application::keep_head(domain, &outputs);
    for _ in 0..outputs.len() {
        let Some(write) = engine_output(
            domain,
            env,
            decision,
            outputs.pop().expect("engine output count"),
            &mut job_answer,
            &mut dropped_call,
        ) else {
            if domain.start_stop.is_some() {
                return;
            }
            continue;
        };
        copy_marks::core_write(domain, env, decision, &write);
        match write {
            store::Write::Wires => {
                save(decision, &env.limits, Write::Wires);
            }
            store::Write::Save(record) => {
                if let Some(rehearsal) = &mut domain.rehearsal {
                    rehearsal.saved(&record);
                }
                if let core::Record::Core(core::CoreRecord::Settings(core::settings::Record::ProjectCharters(set))) =
                    &record
                {
                    domain.work_settings.keep(set.clone());
                }
                if let core::Record::Tasks(tasks::Stored::Live(row) | tasks::Stored::Ended(row)) = &record
                    && domain.brief_document_titles.contains_key(&row.number)
                {
                    if row.phase == tasks::Phase::Active(tasks::Active::Preparing) {
                        let _preparing = retired_titles.remove(&row.number);
                    } else {
                        retired_titles.insert(row.number).expect("one retirement per title list");
                    }
                }
                if let core::Record::Tasks(tasks::Stored::Live(row) | tasks::Stored::Ended(row)) = &record {
                    playground::tours::question_record(domain, row, env.wall);
                }
                temper_engine_domain_views::parts::saved(&mut domain.parts, &record);
                crate::decided::saved(domain, &record, &amended);
                forge_route::milestone_saved(domain, &record);
                forge_route::follow_route::saved(domain, &record);
                forge_route::owner_answer::saved(domain, &record);
                if let core::Record::Tasks(tasks::Stored::Ended(row)) = &record
                    && let tasks::Executor::Agent { .. } = row.executor()
                {
                    findings::holdings::ended(domain, env, decision, row.project, row.number);
                    let mut out = Queue::uncapped();
                    domain.forge.copy_holder_ended(row.number, &mut out);
                    forge_route::outputs(domain, env, decision, &mut out);
                }
                findings::escalating::saved(domain, env, decision, &record);
                if let core::Record::Tasks(tasks::Stored::Live(row)) = &record {
                    drop(domain.catch_up.made(row.number));
                }
                forge_route::revision_saved(domain, env, decision, &record);
                trials::saved(domain, env, &record);
                ways::saved(domain, &record);
                limit_settings::saved(domain, &record);
                keep_produced_title(domain, &record);
                forge_route::delegate_record::saved(domain, env, decision, &record);
                publication::saved(domain, env, decision, &record);
                if let core::Record::Tasks(tasks::Stored::Ended(child)) = &record
                    && let tasks::Party::Task(requester) = child.requester
                    && let Some(at) = child.ended_at
                {
                    domain.forge.closer_delegate_ended(requester, child.number, at);
                    forge_route::way_catch_up::ended(domain, env, requester, child);
                }
                forge_route::job_history::saved(domain, &record, job_answer);
                if let core::Record::Tasks(tasks::Stored::Ended(row)) = &record {
                    flake_trials::ended(domain, env, decision, row);
                    warm_jobs::ended(domain, env, row);
                } else if let core::Record::Tasks(tasks::Stored::Live(row)) = &record {
                    flake_trials::backed_off(domain, env, decision, row);
                    warm_jobs::live(domain, env, row);
                }
                if let core::Record::Core(core::CoreRecord::Call(row)) = &record {
                    let answer = forge_route::effect_answer(domain, row.key, &row.part);
                    if let core::CallPart::Effect { .. } = row.part {
                        keep_connector_answer(domain, row.key, answer).expect("admitted effect call payload");
                    }
                    save_connector_answer(domain, &env.limits, decision, row.key);
                }
                if let core::Record::People(people::Stored::Person { .. } | people::Stored::Roles { .. }) = &record {
                    refresh_signers(domain);
                }
                let write = Write::Save(Record::Core(record));
                domain.hold_bytes(crate::budget::turn_bytes(&write));
                let replaced = save(decision, &env.limits, write);
                domain.release_bytes(replaced, "replaced write's turn body was held");
            }
            store::Write::Output { task, record } => {
                let write = Write::Output { task, record };
                domain.hold_bytes(crate::budget::turn_bytes(&write));
                save(decision, &env.limits, write);
            }
            store::Write::DropHistory { task } => {
                save(decision, &env.limits, Write::DropHistory { task });
            }
            store::Write::DropTranscript { task } => {
                save(decision, &env.limits, Write::DropTranscript { task });
            }
            store::Write::CopySettingsRevision(number) => {
                save(decision, &env.limits, Write::CopySettingsRevision(number));
            }
            store::Write::Erase(key) => {
                if let core::Key::People(people::Key::Roles(project)) = &key {
                    ways::roles_changed(domain, *project);
                }
                if let core::Key::People(people::Key::Person(_) | people::Key::Roles(_)) = &key {
                    refresh_signers(domain);
                }
                if let core::Key::Core(core::CoreKey::Settings(core::settings::Key::ProjectCharters {
                    project,
                    revision,
                })) = &key
                {
                    domain.work_settings.erase(*project, *revision);
                }
                temper_engine_domain_views::parts::erased(&mut domain.parts, &key, &note_projects);
                if let core::Key::Accounts(jig_domain_core_vocabulary::accounts::Key::Account { number }) = &key {
                    trials::route(domain, env, temper_engine_domain_trials::Event::AccountGone { account: *number });
                }
                if let core::Key::Core(core::CoreKey::Call(call)) = key
                    && domain.forge.forget_named_answer(named_call(call)).is_some()
                {
                    save(decision, &env.limits, Write::Erase(Key::Forge(forge::Key::Call(named_call(call)))));
                }
                let replaced = save(decision, &env.limits, Write::Erase(Key::Core(key)));
                domain.release_bytes(replaced, "erased write's turn body was held");
            }
        }
    }
    forge_route::retry_makings(domain, makings);
    // A claim in this batch may still name a missing document's title.
    for task in &retired_titles {
        drop(domain.brief_document_titles.remove(task));
    }
}

/// Consume port outputs at their mark. Store writes return to the write route.
fn engine_output(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    output: core::Request,
    job_answer: &mut Option<JobHistoryAnswer>,
    dropped_call: &mut Option<host_route::Staged>,
) -> Option<store::Write> {
    match output {
        core::Request::Write(write) => return Some(write),
        core::Request::Held(Peer::Party(output)) => held::party_held(domain, env, decision, output),
        core::Request::Now(Peer::Party(output)) => now::party_now(domain, env, decision, output),
        core::Request::Now(Peer::Application(report)) => application::now(domain, env, decision, report),
        core::Request::Held(Peer::Application(report)) => application::held(domain, env, decision, report),
        core::Request::Held(Peer::Resume(resume)) => {
            emit(decision, &env.limits, Delivery::Resume(crate::StartResume::Core(resume)));
        }
        core::Request::Now(Peer::Hosting(core::engine::host::Assemble::Refused {
            to,
            key,
            admission: Some(admission),
            ..
        })) => {
            let staged = dropped_call.take().expect("admission refusal follows the staged drop");
            host_route::admission_refused(domain, env, decision, to, key, staged, *admission);
        }
        core::Request::Now(Peer::Hosting(value)) => hosting::now(domain, env, decision, value),
        core::Request::Held(Peer::Hosting(value)) => hosting::held(domain, env, decision, value),
        core::Request::Now(Peer::Account(request)) => {
            assert!(now(domain, Request::Account(request)), "admitted account output fits the door");
        }
        core::Request::Now(Peer::Host(channel, down)) => crate::link::now(domain, env, channel, down),
        core::Request::Held(Peer::Host(channel, down)) => {
            let delivery = crate::link::delivery(domain, env, channel, down);
            emit(decision, &env.limits, delivery);
        }
        core::Request::Now(Peer::Store(_) | Peer::Connector(..) | Peer::Resume(_))
        | core::Request::Held(Peer::Account(_)) => {
            unreachable!("engine port marks determine their delivery")
        }
        core::Request::Ask(
            connector,
            jig_domain_contract::Ask::Resources(jig_domain_contract::resources::Ask::Left { task, attempt, part }),
        ) => {
            if connector.0 == domain.config.forge_connector
                && let Some(answer) = crate::link::left(domain, env, task, attempt, part)
            {
                assert!(job_answer.replace(answer).is_none(), "one job answer in its decision");
            }
        }
        core::Request::Ask(_, jig_domain_contract::Ask::Requests(requests::Ask::Drop { owner }))
            if domain.host_calls.has_staged(&owner) =>
        {
            *dropped_call = domain.host_calls.take_staged(&owner);
        }
        core::Request::AskApplication(_) => unreachable!("party entrances are answered in the step that asks"),
        core::Request::Ask(connector, ask) => asks::connector_ask(domain, env, decision, connector, ask),
        core::Request::AskDecided(connector, ask, part) => {
            assert_eq!(connector.0, domain.config.forge_connector, "staged calls name temper's forge connector");
            host_route::take_up(domain, env, decision, ask, Some(part));
        }
        core::Request::Held(Peer::Connector(connector, released)) => {
            asks::connector_released(domain, env, decision, connector, released);
        }
        core::Request::Held(Peer::Store(load)) => {
            if load == store::Out::Switch {
                // The core's restored settings are in. Link the forge and judge its
                // kept trees before backfilling any project charter set.
                forge_route::restore_links(domain, env, decision);
                if domain.start_stop.is_none() {
                    forge_route::project_charters::begin_restore(domain, env, decision);
                }
                return None;
            }
            if let store::Out::Load { range: store::Range::Start { ranges, after }, .. } = &load {
                domain.start_page = domain.start_walk.waiting(ranges, after.as_ref());
            }
            emit(decision, &env.limits, Delivery::EngineStore(load));
        }
    }
    None
}

fn advance_ready(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision) -> bool {
    domain.ready()
        && (forge_route::form_landings(domain, env)
            || flake_trials::advance(domain, env, decision)
            || playground::advance(domain, env, decision))
}

#[expect(clippy::too_many_lines, reason = "the work queue is dispatched in one exhaustive match")]
pub(crate) fn route_into(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision) {
    loop {
        if domain.start_stop().is_some() {
            return;
        }
        if refuse_forge_fit(domain) {
            return;
        }
        let Some(work) = domain.work.pop() else {
            if advance_ready(domain, env, decision) {
                continue;
            }
            break;
        };
        if domain.work.is_empty() {
            // Every slot is sized for a forge change row. Release the empty
            // buffer before the last handoff can allocate its outputs.
            domain.work = Queue::uncapped();
        }
        match work {
            Work::PartsFailed { waiter, why } => parts::failed(domain, env, decision, waiter, why),

            Work::EngineResume(resume) => {
                let routed = forge_route::step_engine(domain, env, core::Event::Resume(resume));
                route_engine_requests(domain, env, decision, routed);
            }
            Work::Engine(core::Event::Application(input)) => application::step(domain, env, decision, input),
            Work::ReconcileRoles { project, retry } => {
                forge_route::role_files::compare(domain, env, decision, project, retry);
            }
            Work::JudgedAct { input, kinds } => application::judge_act(domain, env, decision, *input, kinds),
            Work::Engine(input) => {
                let routed = forge_route::step_engine(domain, env, input);
                route_engine_requests(domain, env, decision, routed);
            }
            Work::JigCall { channel, call, from } => host_route::jig_call(domain, env, decision, channel, call, from),
            Work::WorkerAsk { asking, decoded } => worker_asks::arrival(domain, env, decision, asking, decoded),
            Work::Decoded { to, body } => host_route::decoded_note(domain, env, decision, to, body),
            Work::ForgeRead { reply, sign_in, scope, query } => {
                kinds::read(domain, env, decision, reply, sign_in, scope, query);
            }
            Work::Connector(connector, up) => {
                // Check after a queued make's notices. An ended procedure's row can still appear
                // in panels; a chat has no procedure context and reports through its copy topic.
                if connector.0 == domain.config.forge_connector
                    && let Up::Procedures(procedures::Up::Waits { task, .. }) = &up
                    && domain.forge.procedure_context(*task).is_none()
                    && !domain.forge.reports_copy_waits(*task)
                {
                    continue;
                }
                let routed = forge_route::step_engine(domain, env, core::Event::Connector(connector, up));
                route_engine_requests(domain, env, decision, routed);
            }
            Work::EngineStore(answer) => {
                let routed = forge_route::step_engine(domain, env, core::Event::Store(answer));
                route_engine_requests(domain, env, decision, routed);
            }
            Work::EscalateFindings(row) => {
                // The person-question receipt already named the new task.
                let mut out = Queue::uncapped();
                domain.forge.commit_escalation(&env.limits.forge, row, &mut out);
                forge_route::outputs(domain, env, decision, &mut out);
            }
            Work::RecordFindingDecision(row) => findings::record_decision(domain, env, decision, row),
            Work::RecheckAcceptance { task, project, revision } => {
                forge_route::recheck_acceptance(domain, env, decision, task, project, revision);
            }
            Work::RepairFindings { writes, answered } => {
                // The repair make already confirmed the goal's live write.
                if let Some(task) = answered {
                    let mut out = Queue::uncapped();
                    domain.forge.consume_escalation(&env.limits.forge, task, &mut out);
                    forge_route::outputs(domain, env, decision, &mut out);
                }
                for write in writes {
                    findings::commit(domain, env, decision, write, findings::Notice::Finding)
                        .expect("prepared repair finding");
                }
            }
            #[cfg(test)]
            Work::FixtureTask(slot) => {
                let event = crate::tests::take_task(domain, slot);
                let routed = crate::tests::step_tasks_for_test(domain, env, event);
                route_engine_requests(domain, env, decision, routed);
            }
            #[cfg(not(test))]
            Work::FixtureTask(_) => unreachable!("task work is injected only by root unit tests"),
            Work::ForgeLimitHold { row, words } => {
                forge_route::limit_holds::apply_hold(domain, env, decision, row, words);
            }
            Work::ForgeLimitRelease { task, revision } => {
                forge_route::limit_holds::release(domain, env, decision, task, revision);
            }
            Work::Forge(forge::Event::StatusTask { project, party, task }) => {
                let event = forge_route::status_route::admission(domain, project, party, task);
                forge_event(domain, env, decision, event);
            }
            Work::LandingAdmission { row, names } => {
                forge_route::landing_admission(domain, env, decision, row, &names);
            }
            Work::Forge(event) => forge_event(domain, env, decision, event),
            Work::ForgeSettings(mut output) => forge_route::outputs(domain, env, decision, &mut output),
            Work::ProjectGoal { feed, context } => forge_route::project_goal(domain, env, &feed, context.as_deref()),
            Work::GoalSubscribe(subscriber) => forge_route::goal_subscribed(domain, env, subscriber),
            Work::RoleTopics { task, attempt } => {
                forge_route::role_topics::reconcile(domain, env, decision, task, attempt);
            }
            Work::DocumentsAnswered(event) => domain.work.push(Work::Forge(*event)),
            Work::AgreedGoal(read) => goal::ready(domain, env, *read),
            Work::CloserReportReady { task } => forge_route::resume_closer_step(domain, env, decision, task),
        }
    }
    // Every synchronous projection has now answered. Only the change gathers
    // still in flight can use candidates from this decision.
    forge_route::entry_numbers::retain(domain, env);
}

pub(crate) fn decide_call(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    to: ReplyTo,
    key: CallKey,
    answer: CallAnswer,
) {
    let part = answer.core_part(domain.config.forge_connector);
    let connector_owned = match &part {
        core::CallPart::Connector { .. } | core::CallPart::Effect { .. } => true,
        core::CallPart::EffectDenied { .. }
        | core::CallPart::ToolDenied { .. }
        | core::CallPart::EscalationDecided { .. }
        | core::CallPart::EscalationRefused(_)
        | core::CallPart::Proposed { .. }
        | core::CallPart::ProposalDecided { .. }
        | core::CallPart::ProposalRefused(_)
        | core::CallPart::Again { .. }
        | core::CallPart::PassedUp { .. }
        | core::CallPart::Revised { .. }
        | core::CallPart::Moved { .. }
        | core::CallPart::Controlled
        | core::CallPart::EffectRefused(_)
        | core::CallPart::ControlRefused(_)
        | core::CallPart::ControlDenied { .. }
        | core::CallPart::Sent { .. }
        | core::CallPart::Introduced
        | core::CallPart::MessageRefused(_)
        | core::CallPart::Carded { .. }
        | core::CallPart::CardRefused { .. }
        | core::CallPart::Subscribed { .. }
        | core::CallPart::Unsubscribed
        | core::CallPart::SubscriptionRefused(_)
        | core::CallPart::Delegated(_)
        | core::CallPart::DelegationDenied { .. }
        | core::CallPart::DelegationRefused(_)
        | core::CallPart::WordsRecorded { .. }
        | core::CallPart::NoteWritten { .. }
        | core::CallPart::NoteDeleted { .. }
        | core::CallPart::NoteRecalled { .. }
        | core::CallPart::NoteRefused(_)
        | core::CallPart::SettingsRefused(_)
        | core::CallPart::HoldOwner { .. }
        | core::CallPart::Unavailable => false,
    };
    let connector = jig_domain_contract::Connector(domain.config.forge_connector);
    let input = core::Event::Hosting(Hosting::ConnectorDecided { connector, key, part: part.clone() });
    let right = to.into_token();
    let mut outputs = crate::engine::step(&mut domain.engine, env, input);
    if !outputs.is_empty() {
        let Some(core::Request::Ask(source, jig_domain_contract::Ask::Requests(requests::Ask::Kept { key: kept }))) =
            outputs.pop()
        else {
            unreachable!("named call decision notifies its connector before its write");
        };
        assert!(source == connector && kept == key, "notice for this named call");
        if connector_owned {
            assert!(keep_connector_answer(domain, key, answer.clone()) == Ok(None), "connector answer room reserved");
        }
        save_connector_answer(domain, &env.limits, decision, key);
        let retained = forge_route::effect_answer(domain, key, &part);
        host_route::kept(domain, right, &retained, Box::new([]));
        let Some(core::Request::Write(store::Write::Save(record))) = outputs.pop() else {
            unreachable!("kept named call saves its core record");
        };
        save(decision, &env.limits, Write::Save(Record::Core(record)));
        assert!(outputs.is_empty(), "named call decision only keeps its core record");
    }
    // The connector's full answer, including render-only fields, stays on this relay.
    relay_call(domain, &env.limits, decision, ReplyTo::new(right), answer);
}

pub(crate) fn delegate_call(domain: &mut Domain, env: &Env<Limits>, to: ReplyTo, key: CallKey, batch: Box<[Delegate]>) {
    let right = to.into_token();
    let to = ReplyTo::new(right);
    if let Some(project) = call_project(domain, key, right)
        && let Err(body) = temper_engine_domain_procedures::follow::check_batch(
            &domain.forge,
            domain.config.forge_connector,
            env,
            project,
            tasks::Party::Task(key.task),
            &batch,
            &[],
        )
    {
        host_route::rendered(domain, to, core::SettledAnswer::Host { error: true, body });
        return;
    }
    run_act(domain, to, key, Op::Create { batch: jig_domain_contract::ops::Batch::Tasks(batch) }, None);
}

fn call_project(domain: &Domain, key: CallKey, right: Token) -> Option<u32> {
    // Asynchronous host continuations retain the admitted project with the call.
    if let Some(flight) = domain.host_calls.render(&right)
        && let Some(project) = flight.project
    {
        return Some(project);
    }
    Some(domain.claimed_run(key.task, key.attempt)?.project)
}

fn run_act(domain: &mut Domain, to: ReplyTo, key: CallKey, op: Op, carrying: Option<core::Carrying>) {
    let right = to.into_token();
    let Some(project) = call_project(domain, key, right) else { return };
    let actor = Actor::Run { call: key, reply: ReplyTo::new(right) };
    let act = Act::one(actor, requests::ApplicationScope::Project(project), op);
    let input = Hosting::Act { act: Box::new(act), carrying, models: Box::new([]) };
    domain.work.push(Work::Engine(core::Event::Hosting(input)));
}

pub(crate) fn discard_after_stop(domain: &mut Domain, event: Event) {
    match event {
        Event::Store(crate::StoreInput::Loaded { owner, rows, next, .. }) => {
            loads::abandon(&mut domain.loads, owner);
            let mut out = Queue::with_capacity(1);
            loads::loaded(&mut domain.loads, owner, rows, next, &mut out);
            assert!(out.is_empty(), "halted waiter emits no delivery");
        }
        Event::Store(crate::StoreInput::Unloaded { owner }) => {
            loads::abandon(&mut domain.loads, owner);
            let mut out = Queue::with_capacity(1);
            loads::unloaded(&mut domain.loads, owner, &mut out);
            assert!(out.is_empty(), "halted waiter emits no delivery");
        }
        Event::Released(_)
        | Event::Worker(_)
        | Event::Party(_)
        | Event::Forge(_)
        | Event::Credential { .. }
        | Event::Setup { .. }
        | Event::Restart { .. }
        | Event::LimitsRaised
        | Event::Resume
        | Event::Stop
        | Event::Store(
            crate::StoreInput::Checkpointed { .. }
            | crate::StoreInput::CheckpointRefused { .. }
            | crate::StoreInput::MissingLink { .. }
            | crate::StoreInput::Switched
            | crate::StoreInput::Census(..)
            | crate::StoreInput::Committed { .. }
            | crate::StoreInput::Uncommitted { .. }
            | crate::StoreInput::Engine(_)
            | crate::StoreInput::PartLoaded { .. },
        )
        | Event::Account(_) => {}
    }
}

pub(crate) fn save_connector_answer(domain: &Domain, limits: &Limits, decision: &mut Decision, key: CallKey) {
    if let Some(answer) = domain.forge.named_answer(named_call(key)) {
        save(
            decision,
            limits,
            Write::Save(Record::Forge { row: Box::new(forge::Stored::Call { key: named_call(key), answer }) }),
        );
    }
}

/// A connector answer or fact that belongs to the current decision.
pub(crate) fn forge_procedure(domain: &mut Domain, up: procedures::Up) {
    forge_up(domain, Up::Procedures(up));
}

pub(crate) fn forge_up(domain: &mut Domain, up: Up) {
    if let Up::Requests(requests::Up::Marked { subjects }) = &up
        && subjects.as_slice().contains(&Token::new(crate::APPROVALS_SUBJECT))
    {
        refresh_signers(domain);
    }
    domain.work.push(Work::Connector(jig_domain_contract::Connector(domain.config.forge_connector), up));
}

fn refresh_signers(domain: &mut Domain) {
    let mut projects = domain.forge.approval_signers();
    for quote in domain.forge.writable_adoptions() {
        if !projects.contains_key(&quote.project) {
            projects.insert(quote.project, List::with_capacity(0)).expect("bounded projects");
        }
    }
    let connector = jig_domain_contract::Connector(domain.config.forge_connector);
    for (&project, persons) in &projects {
        domain.work.push(Work::Connector(
            connector,
            Up::Parts(jig_domain_contract::parts::Up::Signers { project, persons: persons.clone().into_boxed() }),
        ));
    }
}

fn forge_event(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, event: forge::Event) {
    let mut out = Queue::uncapped();
    // Task saves keep the projection current during a gather and at merge
    // judgement. Refresh restored projections before reads start, and the
    // subject at each change step.
    if let forge::Event::CatchUp
    | forge::Event::Ask(jig_domain_contract::Ask::Lifecycle(jig_domain_contract::lifecycle::Ask::CatchUp)) = &event
    {
        temper_engine_domain_views::parts::restored(&mut domain.parts, &domain.forge);
        prepare_wait_catch_up(domain);
        publication::restored(domain);
        flake_trials::catch_up(domain);
        for task in domain.forge.change_tasks() {
            if let Some(row) = domain.forge.procedure_context(task) {
                let hold =
                    forge_route::task_hold(domain.config.forge_connector, &row.phase, row.placed, row.revisions.hold);
                let revision = row.revisions.spec;
                domain.forge.refresh_task_hold(task, hold);
                domain.forge.refresh_spec_revision(task, revision, &mut out);
            }
        }
    } else if let forge::Event::StepChange { task, .. } = &event
        && let Some(row) = domain.forge.procedure_context(*task)
    {
        let hold = forge_route::task_hold(domain.config.forge_connector, &row.phase, row.placed, row.revisions.hold);
        let revision = row.revisions.spec;
        domain.forge.refresh_task_hold(*task, hold);
        domain.forge.refresh_spec_revision(*task, revision, &mut out);
        forge_route::owner_ask::recover(domain, env, *task, &mut out);
    }
    if let forge::Event::PersonOf { .. } = &event {
        let party = domain.sole_owner;
        forge::step(&mut domain.forge, &environment_forge(env), forge::Event::Owner { party }, &mut out);
    }
    forge::step(&mut domain.forge, &environment_forge(env), event, &mut out);
    if refuse_forge_fit(domain) {
        return;
    }
    forge_route::outputs(domain, env, decision, &mut out);
}

fn prepare_wait_catch_up(domain: &mut Domain) {
    let contexts = domain.forge.procedure_contexts();
    let mut live = List::with_capacity(contexts.len());
    let mut closers = List::with_capacity(contexts.len());
    let mut follow_holds = List::with_capacity(contexts.len());
    let mut writers = skein_lib::Set::with_capacity(domain.limits.tasks.tasks);
    for context in &contexts {
        if can_write(&context.phase) {
            writers.insert(context.task).expect("bounded live tasks");
        }
        if let tasks::Executor::Procedure {
            connector,
            code:
                code @ (forge_route::CHANGE_CODE
                | forge_route::LANDING_CODE
                | forge_route::GOAL_CLOSER_CODE
                | forge_route::FOLLOW_CODE
                | forge_route::AFTER_LANDING_CODE
                | forge::PUBLISH_WAYS_CODE
                | forge::FLAKE_TRIALS_CODE),
        } = context.executor
            && connector == domain.config.forge_connector
        {
            live.push(context.task).expect("bounded procedures");
            if code == forge_route::GOAL_CLOSER_CODE {
                closers.push((context.task, context.project)).expect("bounded procedures");
            } else if code == forge_route::FOLLOW_CODE
                && let tasks::Phase::Held { why, .. } = context.phase
            {
                follow_holds.push((context.task, why)).expect("bounded follow holds");
            }
        }
    }
    for holder in &domain.forge.holder_contexts() {
        if can_write(&holder.phase) {
            writers.insert(holder.task).expect("bounded live tasks");
        }
    }
    for (task, project) in closers.into_boxed() {
        domain.forge.bind_closer_project(task, project);
    }
    for (task, why) in follow_holds.into_boxed() {
        forge_route::follow_route::held_wait(&mut domain.forge, task, why);
    }
    domain.forge.prepare_room_catch_up(&writers);
    domain.forge.prepare_wait_catch_up(live);
}

fn can_write(phase: &tasks::Phase) -> bool {
    match phase {
        tasks::Phase::Waiting
        | tasks::Phase::Active(_)
        | tasks::Phase::Held { was: tasks::Was::Active(_) | tasks::Was::Waiting, .. } => true,
        tasks::Phase::Closing(_) | tasks::Phase::Ended(_) | tasks::Phase::Held { was: tasks::Was::Closing(_), .. } => {
            false
        }
    }
}

fn latest_period(domain: &Domain, project: u32) -> u64 {
    match domain.funding_periods.get(&project) {
        Some(period) => period.number,
        None => 0,
    }
}

// Refuse at the step still waiting for this connector, before any output translation.
pub(crate) fn refuse_forge_fit(domain: &mut Domain) -> bool {
    let Some(failure) = domain.forge.restore_fit_failure().copied() else { return false };
    domain.stop_start(crate::StartStop::ForgeFit { phase: domain.start_phase(), failure });
    true
}

/// Screen application-specific values before asking the core.
pub(crate) fn party_act(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    mut act: Box<Act>,
    carrying: Option<core::Carrying>,
    models: Box<[Box<[u8]>]>,
    kinds: Box<[crate::KindValue]>,
) {
    let refusal = match roots::party(domain, env, decision, &act) {
        Some(why) => Some(why),
        None => match forge_route::role_files::party_refusal(domain, env, decision, &act) {
            Some(why) => Some(why),
            None => forge_route::owner_answer::refusal(domain, env, decision, &act),
        },
    };
    if let Some(why) = refusal {
        let Actor::Party { reply, .. } = act.by else { unreachable!("client party act") };
        let request = Request::Party(crate::PartyRequest::Deliver(Delivery::WebReply {
            to: reply,
            reply: people::Reply::Refused(why),
        }));
        assert!(now(domain, request), "party refusal door reserved");
        return;
    }
    // Only a standalone message was redirected; a question answer or compound keeps its task.
    if !act.compound
        && let Some(Op::Message { task, kind: MessageKind::Words, .. }) = act.ops.get_mut(0)
        && let Some(producer) = party_words_producer(domain, *task)
    {
        *task = producer;
    }
    domain
        .work
        .push(Work::JudgedAct { input: Box::new(core::Event::Party(party::In::Act { act, carrying, models })), kinds });
}

/// New and changed holdings must be people.
fn roster_refusal(domain: &Domain, roles: &application_port::RoleChange) -> Option<u64> {
    for member in &roles.proposed {
        if kept_role(&roles.roster, member.number) == Some(member.role) {
            continue;
        }
        if member.kind == people::Kind::Service {
            return Some(member.number);
        }
        if let Some((forge, user)) = forge::key_user(&member.identity)
            && domain.forge.is_writer(forge, user)
        {
            return Some(member.number);
        }
    }
    None
}

fn kept_role(roster: &jig_domain_contract::settings::Roster, party: u64) -> Option<people::Role> {
    for member in &roster.members {
        if member.number == party {
            return Some(member.role);
        }
    }
    None
}

/// Judge next-start room and retained methods, in that order. Jig judges live charter room next.
fn entrance_verdict(
    domain: &Domain,
    ask: &application_port::JudgeEntrance,
    kinds: &[crate::KindValue],
) -> application_port::ActVerdict {
    use application_port::ActVerdict;
    if let Some(roles) = &ask.roles
        && let Some(party) = roster_refusal(domain, roles)
    {
        return ActVerdict::NotAPerson { party };
    }
    if let Some(settings) = &ask.settings {
        let refusal = match room_refusal(domain, settings.values.preview(), &settings.items, kinds) {
            Some(why) => Some(why),
            None => crate::deployment_charters::revision_refusal(domain, settings, kinds),
        };
        if let Some(people::Refusal::Judged { at, setting, why }) = refusal {
            return ActVerdict::Refused { at, setting, words: why };
        }
    }
    ActVerdict::Accept
}

pub(crate) fn room_refusal(
    domain: &Domain,
    current: jig_domain_core_vocabulary::settings::preview::Preview<'_>,
    items: &[core::settings::Item],
    kinds: &[crate::KindValue],
) -> Option<people::Refusal> {
    let in_force = core_limits(&domain.limits);
    let change = crate::room::limit_change(domain, kinds);
    let (index, short) =
        temper_engine_domain_room::next_start_refusal(current, &domain.host_part, items, &in_force, &change)?;
    Some(people::Refusal::Judged {
        at: u32::try_from(index).expect("bounded settings items"),
        setting: items.get(index).expect("checked item position").setting,
        why: short.words(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use jig_domain_contract::settings::{Member, Roster};
    use people::Kind as PartyKind;
    use people::Role::{Member as Plain, Owner};

    fn member(number: u64, kind: PartyKind, role: people::Role, user: Option<u64>) -> Member {
        let identity = match user {
            Some(user) => forge::user_key(1, user),
            None => {
                jig_domain_contract::lifecycle::IdentityKey { provider: 0, subject: Box::from(number.to_be_bytes()) }
            }
        };
        Member { number, kind, role, identity }
    }

    #[test]
    fn a_roster_names_the_first_new_or_changed_service_or_forge_writer() {
        const WRITER: u64 = 7;
        let (mut domain, env) = crate::tests::resume_fixture::root();
        domain.forge.restore_begin(env.wall);
        let record = forge::Stored::Writer(skein_forge_client::Writer { forge: 1, author: WRITER });
        forge::step(
            &mut domain.forge,
            &env.with(env.limits.forge),
            forge::Event::Restore { record },
            &mut Queue::uncapped(),
        );
        let owner = member(1, PartyKind::Person, Owner, None);
        let other = member(2, PartyKind::Person, Plain, Some(8));
        let service = |role| member(3, PartyKind::Service, role, None);
        let writer = |role| member(4, PartyKind::Person, role, Some(WRITER));
        // The roster at hand holds the service as a member, and nobody else but the two people.
        let kept = Roster { scope: 1, members: Box::new([owner.clone(), other.clone(), service(Plain)]) };
        for (label, proposed, expected) in [
            (
                "the service changed to owner, before a new writer",
                [owner.clone(), other.clone(), service(Owner), writer(Plain)],
                Some(3),
            ),
            (
                "a new writer, before the service changed",
                [owner.clone(), other.clone(), writer(Plain), service(Owner)],
                Some(4),
            ),
            (
                "the service unchanged beside the people",
                [owner.clone(), other.clone(), service(Plain), owner.clone()],
                None,
            ),
            ("people alone", [owner.clone(), other.clone(), owner.clone(), other.clone()], None),
        ] {
            let roles = application_port::RoleChange {
                roster: Roster { scope: kept.scope, members: kept.members.clone() },
                proposed: Box::new(proposed),
            };
            assert_eq!(roster_refusal(&domain, &roles), expected, "{label}");
        }
        let omitted = application_port::RoleChange { roster: kept, proposed: Box::new([owner, other]) };
        assert_eq!(roster_refusal(&domain, &omitted), None, "omitting the service removes it, which no rule refuses");
    }
}
