//! Exhaustive child routing and synchronous handoffs (jig's domain/root.md, 5).
//! Party words to a change route before admission (temper/docs/design/domain/forge/change/questions.md, 1).
mod application;
mod applications;
pub(crate) mod approvals;
mod asks;
pub(crate) mod calendar;
pub(crate) mod checkpoints;
mod copy_read;
mod diagnostics;
pub(crate) mod documents_read;
pub(crate) mod forge_route;
pub(crate) mod held;
pub(crate) mod host_route;
pub(crate) mod hosting;
pub(crate) mod land_offer;
mod making;
mod opened;
pub(crate) mod playground;
pub(crate) mod standing;
mod worker_asks;
pub use host_route::{AskHow, HostDelivery, HostRequest};
mod decided;
pub(crate) mod document;
mod finding_tool;
pub(crate) mod findings;
mod follow_tool;
mod goal;
mod kinds;
pub(crate) mod landing;
mod limit_settings;
pub(crate) mod now;
mod panels;
pub(crate) mod parts;
pub(crate) mod policy_translate;
pub(crate) mod public;
mod red_tool;
pub(crate) mod remember;
pub(crate) mod see;
mod seeds;
pub(crate) mod settings_parts;
#[cfg(test)]
pub(crate) use seeds::forge_reply as ask_seed_for_test;
mod tools;
pub(crate) mod trials;
pub(crate) mod ways;
pub(crate) mod work;
use crate::boundary::{Call, Event, ForgeWorkspace, MessageForm, ProposedAction, Request, Tool, Work};
use crate::domain::{
    Domain, close, emit, forge_release_ending, internal, journal_outputs, now, route, save, step_released,
};
use crate::limits::{Limits, core_limits, environment_core};
use crate::store_route::{accept_load, load_decision, load_outputs};
use crate::translate::{
    call_needs_input, checked_call, connector_answer, core_call, environment_forge, keep_connector_answer, named_call,
    relay_call, tool_kind,
};
use crate::{CallAnswer, CallKey, Decision, Delivery, Key, Record, Write, loads};
use alloc::boxed::Box;
pub use forge_route::adopt_repository_part;
use jig_domain_authority as authority;
use jig_domain_contract::ops::{Act, Actor, MessageKind, Op};
use jig_domain_contract::{Up, procedures, requests};
use jig_domain_core as core;
use jig_domain_core::engine::{Peer, application as application_port, host::Hosting, party, store};
use jig_domain_core::{Delegate, ProcedureStep, StepEnd};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
pub use landing::{Approval, Freshness, Gate, LandingRule};
use skein_lib::{Env, List, Queue, ReplyTo, Token};
use temper_engine_domain_forge as forge;
use temper_engine_domain_forge_change as forge_change;
use temper_engine_domain_forge_issues as forge_issues;
pub(crate) use tools::relay_payload;

/// Select by the producer's phase; jig admits the routed ask as a direct message.
fn party_words_producer(domain: &Domain, task: u64) -> Option<u64> {
    let producer = forge_route::live_producer(domain, domain.forge.change(task)?.delegate)?;
    let row = domain.engine.core().tasks.task(producer)?;
    match row.phase {
        tasks::Phase::Active(_) | tasks::Phase::Held { was: tasks::Was::Active(_), .. } => Some(producer),
        tasks::Phase::Waiting
        | tasks::Phase::Closing(_)
        | tasks::Phase::Ended(_)
        | tasks::Phase::Held { was: tasks::Was::Waiting | tasks::Was::Closing(_), .. } => None,
    }
}

fn procedure_step(connector: u16, task: u64, step: u64, code: u32, decision: ProcedureStep) -> Work {
    use jig_domain_contract::{Connector, Up, procedures};
    Work::Connector(Connector(connector), Up::Procedures(procedures::Up::Step { task, step, code, decision }))
}

/// Route one admitted input and its synchronous continuations in one decision.
/// Admission is `try_step`'s, including public reading's immediate busy answer
/// (jig/docs/design/domain/root.md, 3).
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
            let mut next = before;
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
            domain.work.push(Work::Engine(core::Event::Account(jig_domain_accounts::Event::Credential {
                number,
                generation,
                valid,
            })));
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
            None if project != 0 && period >= domain.engine.core().period(project) => {
                let times = match domain.engine.core().tasks.funding(tasks::Funder::Period { project, period }) {
                    Some(row) => row.period,
                    None => None,
                };
                match times {
                    Some(times) if times.next.is_some() => {
                        // Replaying the first source cannot move a durable boundary.
                        domain.work.push(Work::Engine(core::Event::Application(application_port::In::Period {
                            project,
                            period,
                            budget,
                            next: times.next,
                        })));
                    }
                    Some(times) => calendar::route(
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
                    None => calendar::route(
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
        Event::Party(crate::PartyInput::Act { act, carrying, models, kinds }) => {
            party_act(domain, act, carrying, models, kinds);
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
            if !filled.is_empty() {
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
        Event::Store(crate::StoreInput::PartLoaded { waiter, result }) => {
            domain.work.push(Work::PartsLoaded { waiter, result });
        }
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
        }
        Event::Worker(crate::WorkerInput::Ask { asking, decoded }) => {
            domain.work.push(Work::WorkerAsk { asking, decoded });
        }
        Event::Worker(crate::WorkerInput::Asked { asking, answer }) => {
            worker_asks::answered(domain, asking, answer);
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

// A done end refreshes the change before its queued Met activation can step it
// (temper/docs/design/domain/forge/change/repairs.md).
fn dependencies_met(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, record: &core::Record) {
    let core::Record::Tasks(tasks::Stored::Ended(ended)) = record else { return };
    let tasks::Phase::Ended(tasks::Ending::Done(_)) = ended.phase else { return };
    for live in domain.engine.core().tasks.view_tasks() {
        let Some(row) = domain.engine.core().tasks.task(live.number) else { continue };
        if let tasks::Phase::Held { why: tasks::Hold::Dependency(_), .. } = row.phase {
            continue;
        }
        if row.dependencies.contains(&ended.number) && domain.forge.change(live.number).is_some() {
            let all_met = row.waiting_on.is_empty();
            forge_route::dependency_releases_change(domain, env, decision, live.number);
            if all_met {
                forge_event(domain, env, decision, forge::Event::DependenciesMet { task: live.number });
            }
        }
    }
}

/// Route one core batch: writes join the decision, asks and outputs go to their owners.
pub(crate) fn route_engine_requests(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    mut outputs: Queue<core::Request>,
) {
    forge_route::limit_holds::reconcile(domain, env, decision);
    if outputs.is_empty() {
        crate::assemble::retire_document_titles(domain);
        return;
    }
    let mut job_answer = None;
    standing::saved(domain, env, decision, &outputs);
    let note_projects = parts::note_projects(&outputs);
    let amended = crate::decided::amended(&outputs);
    for _ in 0..outputs.len() {
        let Some(write) =
            engine_output(domain, env, decision, outputs.pop().expect("engine output count"), &mut job_answer)
        else {
            if domain.start_stop.is_some() {
                return;
            }
            continue;
        };
        match write {
            store::Write::Wires => {
                save(decision, &env.limits, Write::Wires);
            }
            store::Write::Save(record) => {
                if let core::Record::Core(core::CoreRecord::Settings(core::settings::Record::Revision {
                    history: false,
                    revision,
                })) = &record
                    && revision.head.number == domain.settings_revision()
                {
                    domain.give_deployment_charters();
                }
                temper_engine_domain_views::parts::saved(&mut domain.parts, &record);
                crate::decided::saved(domain, &record, &amended);
                forge_route::milestone_saved(domain, &record);
                forge_route::follow_route::saved(domain, &record);
                findings::escalating::saved(domain, env, decision, &record);
                if let core::Record::Tasks(tasks::Stored::Live(row)) = &record {
                    drop(domain.catch_up_making.remove(&row.number));
                }
                forge_route::revision_saved(domain, env, decision, &record);
                trials::saved(domain, env, &record);
                ways::saved(domain, &record);
                limit_settings::saved(domain, env, decision, &record);
                keep_produced_title(domain, &record);
                forge_route::delegate_record::saved(domain, env, decision, &record);
                dependencies_met(domain, env, decision, &record);
                if let core::Record::Tasks(tasks::Stored::Ended(child)) = &record
                    && let tasks::Party::Task(requester) = child.requester
                    && let Some(at) = child.ended_at
                {
                    domain.forge.closer_delegate_ended(requester, child.number, at);
                    forge_route::way_catch_up::ended(domain, env, requester, child);
                }
                forge_route::job_history::saved(domain, &record, job_answer);
                if let core::Record::Core(core::CoreRecord::Call(row)) = &record {
                    let answer = forge_route::effect_answer(domain, row.key, &row.part);
                    if let core::CallPart::Effect { .. } = row.part {
                        keep_connector_answer(domain, row.key, answer).expect("admitted effect call payload");
                    }
                    save_connector_answer(domain, &env.limits, decision, row.key);
                }
                let write = Write::Save(Record::Core(record));
                domain.hold_bytes(crate::budget::turn_bytes(&write));
                let replaced = save(decision, &env.limits, write);
                domain.release_bytes(replaced, "replaced write's turn body was held");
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
                temper_engine_domain_views::parts::erased(&mut domain.parts, &key, &note_projects);
                if let core::Key::Accounts(jig_domain_accounts::Key::Account { number }) = &key {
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
    crate::assemble::retire_document_titles(domain);
}

/// Consume port outputs at their mark. Store writes return to the write route.
fn engine_output(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    output: core::Request,
    job_answer: &mut Option<forge_route::job_history::Answer>,
) -> Option<store::Write> {
    match output {
        core::Request::Write(write) => return Some(write),
        core::Request::Held(Peer::Party(output)) => held::party_held(domain, env, decision, output),
        core::Request::Now(Peer::Party(output)) => now::party_now(domain, output),
        core::Request::Now(Peer::Application(report)) => application::now(domain, env, decision, report),
        core::Request::Held(Peer::Application(report)) => application::held(domain, env, decision, report),
        core::Request::Held(Peer::Resume(resume)) => {
            emit(decision, &env.limits, Delivery::Resume(crate::StartResume::Core(resume)));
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
        core::Request::Ask(connector, ask) => asks::connector_ask(domain, env, decision, connector, ask),
        core::Request::Held(Peer::Connector(connector, released)) => {
            asks::connector_released(domain, env, decision, connector, released);
        }
        core::Request::Held(Peer::Store(load)) => {
            if let store::Out::Load { range: store::Range::Start { ranges, after }, .. } = &load {
                domain.start_page = domain.start_walk.waiting(ranges, after.as_ref());
                if let Some(after) = after
                    && domain.start_walk.at_core_end(after)
                    && let Err(failure) = domain.check_room()
                {
                    domain.stop_start(crate::StartStop::Room(failure));
                    return None;
                }
            }
            emit(decision, &env.limits, Delivery::EngineStore(load));
        }
    }
    None
}

pub(crate) fn route_into(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision) {
    loop {
        if domain.start_stop().is_some() {
            return;
        }
        if refuse_forge_fit(domain) {
            return;
        }
        trials::observe(domain, env);
        let Some(work) = domain.work.pop() else {
            if domain.ready() && forge_route::form_landings(domain, env) {
                continue;
            }
            break;
        };
        match work {
            Work::PartsFailed { waiter, why } => parts::failed(domain, env, decision, waiter, why),
            Work::PartsLoaded { waiter, result } => parts::joined(domain, env, decision, waiter, result),
            Work::EngineResume(resume) => {
                let routed = forge_route::step_engine(domain, env, core::Event::Resume(resume));
                route_engine_requests(domain, env, decision, routed);
            }
            Work::Engine(core::Event::Application(input)) => application::step(domain, env, decision, input),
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
                // Connector records can outlive their tasks (including during reconciliation).
                // Only a live core task can own a wait report.
                if let Up::Procedures(procedures::Up::Waits { task, .. }) = &up {
                    let Some(row) = domain.tasks().task(*task) else { continue };
                    if let tasks::Phase::Ended(_) = row.phase {
                        continue;
                    }
                }
                let routed = forge_route::step_engine(domain, env, core::Event::Connector(connector, up));
                route_engine_requests(domain, env, decision, routed);
            }
            Work::EngineStore(answer) => {
                let routed = forge_route::step_engine(domain, env, core::Event::Store(answer));
                route_engine_requests(domain, env, decision, routed);
            }
            Work::EscalateFindings(row) => {
                assert!(domain.engine.has_task(row.task), "a preflighted escalation was made");
                let mut out = Queue::uncapped();
                domain.forge.commit_escalation(&env.limits.forge, row, &mut out);
                forge_route::outputs(domain, env, decision, &mut out);
            }
            Work::RecordFindingDecision(row) => findings::record_decision(domain, env, decision, row),
            Work::RepairFindings { goal, writes, answered } => {
                assert!(domain.engine.core().tasks.task(goal).is_some(), "a preflighted repair goal was made");
                if let Some(task) = answered {
                    let mut out = Queue::uncapped();
                    domain.forge.consume_escalation(&env.limits.forge, task, &mut out);
                    forge_route::outputs(domain, env, decision, &mut out);
                }
                for write in writes {
                    findings::commit(domain, env, decision, write, false).expect("prepared repair finding");
                }
            }
            #[cfg(test)]
            Work::Tasks(event) => {
                let routed = crate::tests::step_tasks_for_test(domain, env, event);
                route_engine_requests(domain, env, decision, routed);
            }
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
            Work::StatusAccount { procedure } => forge_route::status_route::check_account(domain, procedure),
            Work::Forge(event) => forge_event(domain, env, decision, event),
            Work::ForgeSettings(mut output) => forge_route::outputs(domain, env, decision, &mut output),
            Work::ProjectGoal(goal) => forge_route::project_goal(domain, env, &goal, decision),
            Work::GoalSubscribe(subscriber) => forge_route::goal_subscribed(domain, env, subscriber),
            Work::DocumentsAnswered(event) => domain.work.push(Work::Forge(*event)),
            Work::AgreedGoal(read) => goal::ready(domain, env, *read),
            Work::CloserReportReady { task } => forge_route::resume_closer_step(domain, env, decision, task),
            Work::TaskFactsLoaded { read, row } => crate::archive::task_facts_ready(domain, env, decision, read, row),
        }
    }
    // Every synchronous projection has now answered. Only the change gathers
    // still in flight can use candidates from this decision.
    forge_route::entry_numbers::retain(domain, env);
}

pub(crate) fn call_answer(domain: &Domain, key: CallKey) -> Option<CallAnswer> {
    match domain.engine.core().replay_call(key) {
        Some(core::CallReplay::Core(part)) => Some(forge_route::effect_answer(domain, key, &part)),
        Some(core::CallReplay::Connector { .. }) => connector_answer(domain, key),
        None => None,
    }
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
    let input = core::Event::Hosting(Hosting::ConnectorDecided { connector, key, part });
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
        let Some(core::Request::Write(store::Write::Save(record))) = outputs.pop() else {
            unreachable!("kept named call saves its core record");
        };
        save(decision, &env.limits, Write::Save(Record::Core(record)));
        assert!(outputs.is_empty(), "named call decision only keeps its core record");
    }
    // The connector's full answer, including render-only fields, stays on this relay.
    relay_call(domain, &env.limits, decision, to, answer);
}

pub(crate) fn delegate_call(domain: &mut Domain, env: &Env<Limits>, to: ReplyTo, key: CallKey, batch: Box<[Delegate]>) {
    if let Some(context) = domain.engine.core().tasks.delegation(key.task)
        && let Err(body) = forge_route::follow_route::check_batch(
            domain,
            env,
            context.project,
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

fn run_act(domain: &mut Domain, to: ReplyTo, key: CallKey, op: Op, carrying: Option<core::Carrying>) {
    if let Some(act) = domain.engine.core().run_act(key, to, op, carrying) {
        domain.work.push(Work::Engine(core::Event::Hosting(act)));
    }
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

pub(crate) fn current_proof(domain: &Domain, task: u64, attempt: u64) -> bool {
    domain.engine.core().current_proof(task, attempt)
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
    domain.work.push(Work::Connector(jig_domain_contract::Connector(domain.config.forge_connector), up));
}

fn forge_event(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, event: forge::Event) {
    let mut out = Queue::uncapped();
    // Task saves keep the projection current during a gather and at merge
    // judgement. Refresh restored projections before reads start, and the
    // subject at each change step (gates.md, 1, Valid at a spec revision).
    if let forge::Event::CatchUp
    | forge::Event::Ask(jig_domain_contract::Ask::Lifecycle(jig_domain_contract::lifecycle::Ask::CatchUp)) = &event
    {
        temper_engine_domain_views::parts::restored(&mut domain.parts, domain.engine.core(), &domain.forge);
        prepare_wait_catch_up(domain);
        for task in domain.forge.change_tasks() {
            if let Some(row) = domain.engine.core().tasks.task(task) {
                let hold = forge_route::task_hold(domain.config.forge_connector, row);
                domain.forge.refresh_task_hold(task, hold);
                domain.forge.refresh_spec_revision(task, row.revisions.spec, &mut out);
            }
        }
    } else if let forge::Event::StepChange { task, .. } = &event
        && let Some(row) = domain.engine.core().tasks.task(*task)
    {
        let hold = forge_route::task_hold(domain.config.forge_connector, row);
        domain.forge.refresh_task_hold(*task, hold);
        domain.forge.refresh_spec_revision(*task, row.revisions.spec, &mut out);
    }
    if let forge::Event::PersonOf { .. } = &event {
        let party = domain.engine.core().people.sole_owner();
        forge::step(&mut domain.forge, &environment_forge(env), forge::Event::Owner { party }, &mut out);
    }
    forge::step(&mut domain.forge, &environment_forge(env), event, &mut out);
    if refuse_forge_fit(domain) {
        return;
    }
    forge_route::outputs(domain, env, decision, &mut out);
}

fn prepare_wait_catch_up(domain: &mut Domain) {
    let rows = domain.engine.core().tasks.view_tasks();
    let capacity = u32::try_from(rows.len()).expect("bounded live tasks");
    let mut live = List::with_capacity(capacity);
    let mut writers = skein_lib::Set::with_capacity(capacity);
    for row in &rows {
        let Some(task) = domain.engine.core().tasks.task(row.number) else { continue };
        match task.phase {
            tasks::Phase::Waiting
            | tasks::Phase::Active(_)
            | tasks::Phase::Held { was: tasks::Was::Active(_) | tasks::Was::Waiting, .. } => {
                writers.insert(task.number).expect("counted tasks");
            }
            tasks::Phase::Closing(_)
            | tasks::Phase::Held { was: tasks::Was::Closing(_), .. }
            | tasks::Phase::Ended(_) => {}
        }
        if let tasks::Executor::Procedure {
            connector,
            code: code @ (forge_route::CHANGE_CODE | forge_route::LANDING_CODE | forge_route::GOAL_CLOSER_CODE),
        } = task.executor
            && connector == domain.config.forge_connector
        {
            match task.phase {
                tasks::Phase::Ended(_) => {}
                tasks::Phase::Waiting
                | tasks::Phase::Active(_)
                | tasks::Phase::Closing(_)
                | tasks::Phase::Held { .. } => {
                    live.push(task.number).expect("live procedure is among live tasks");
                    if code == forge_route::GOAL_CLOSER_CODE {
                        domain.forge.bind_closer_project(task.number, task.project);
                    }
                }
            }
        }
    }
    domain.forge.prepare_room_catch_up(&writers);
    domain.forge.prepare_wait_catch_up(live);
}

// Refuse at the step still waiting for this connector, before any output translation.
pub(crate) fn refuse_forge_fit(domain: &mut Domain) -> bool {
    if domain.forge_fit_failure().is_none() {
        return false;
    }
    let failure = *domain.forge_fit_failure().expect("forge fit failure");
    domain.stop_start(crate::StartStop::ForgeFit { phase: domain.start_phase(), failure });
    true
}

/// Judge settings at their entrances, not at acceptance of stored proposals
/// (temper/docs/design/domain/agent/room.md, 4.1).
fn party_act(
    domain: &mut Domain,
    mut act: Box<Act>,
    carrying: Option<core::Carrying>,
    models: Box<[Box<[u8]>]>,
    kinds: Box<[crate::KindValue]>,
) {
    let refusal = match &carrying {
        Some(core::Carrying::Settings(change)) => {
            let refusal = settings_refusal(domain, &change.items, &kinds);
            domain.kinds = kinds;
            refusal
        }
        Some(core::Carrying::Proposed(change)) => {
            let refusal = settings_refusal(domain, &change.items, &kinds);
            domain.kinds = kinds;
            refusal
        }
        Some(core::Carrying::Model(model @ core::settings::catalogue::ModelAct::Add { .. })) => {
            if let Ok(item) = core::settings::model_item(domain.engine.core(), model.clone()) {
                settings_refusal(domain, &[item], &[])
            } else {
                None // Jig answers malformed catalogue acts.
            }
        }
        Some(
            core::Carrying::Model(core::settings::catalogue::ModelAct::Picker { .. })
            | core::Carrying::Key(_)
            | core::Carrying::Application { .. },
        )
        | None => None,
    };
    if let Some(why) = refusal {
        let Actor::Party { reply, .. } = act.by else { unreachable!("client party act") };
        let request = Request::Party(crate::PartyRequest::Deliver(Delivery::WebReply {
            to: reply,
            reply: people::Reply::Refused(why),
        }));
        assert!(now(domain, request), "settings refusal door reserved");
        return;
    }
    // Only a standalone message was redirected; a question answer or compound keeps its task.
    if !act.compound
        && let Some(Op::Message { task, kind: MessageKind::Words, .. }) = act.ops.get_mut(0)
        && let Some(producer) = party_words_producer(domain, *task)
    {
        *task = producer;
    }
    domain.work.push(Work::Engine(core::Event::Party(party::In::Act { act, carrying, models })));
}

fn settings_refusal(
    domain: &Domain,
    items: &[core::settings::Item],
    kinds: &[crate::KindValue],
) -> Option<people::Refusal> {
    if let Some(refusal) = room_refusal(domain, items, kinds) {
        return Some(refusal);
    }
    crate::deployment_charters::revision_refusal(domain, items, kinds)
}

pub(crate) fn room_refusal(
    domain: &Domain,
    items: &[core::settings::Item],
    kinds: &[crate::KindValue],
) -> Option<people::Refusal> {
    let in_force = core_limits(&domain.limits);
    let next = crate::room::next_limits(domain, items, kinds, &in_force);
    let mut found = room_in(domain, items, kinds, &in_force, &next, true);
    if (next.settings.alternatives != in_force.settings.alternatives || next.run_bytes != in_force.run_bytes)
        && let Some(live) = room_in(domain, items, kinds, &in_force, &in_force, false)
        && earlier(live.0, found)
    {
        // Charter and model edits take effect now, even when new limits wait for restart.
        found = Some(live);
    }
    let (index, short) = found?;
    Some(people::Refusal::Judged {
        at: u32::try_from(index).expect("bounded settings items"),
        setting: items.get(index).expect("checked item position").setting,
        why: short.words(),
    })
}

fn room_in(
    domain: &Domain,
    items: &[core::settings::Item],
    kinds: &[crate::KindValue],
    in_force: &core::Limits,
    limits: &core::Limits,
    prospective: bool,
) -> Option<(usize, crate::room::Refusal)> {
    use core::settings::{Edit, Setting, check};
    let current = &domain.engine.core().current;
    let mut first = None;
    let mut indirect_checked = false;
    for (index, item) in items.iter().enumerate() {
        if let Setting::Charter(number) = item.setting {
            if let Edit::Set(_) = &item.edit
                && let Some(charter) = crate::room::carried_charter(current, number, items, limits)
                && let Err(short) = domain.host_part.check(&charter)
            {
                return Some((index, short));
            }
            if let Some(link) = current.charter_capabilities
                && (number == link.source || number == link.target)
                && let Some(charter) = crate::room::carried_charter(current, link.target, items, limits)
                && let Err(short) = domain.host_part.check(&charter)
            {
                return Some((index, short));
            }
        } else if !indirect_checked && moves_models(item.setting) {
            indirect_checked = true;
            for setting in check::offered(current, false, items).into_boxed() {
                let Setting::Charter(number) = setting else { continue };
                if let Some(charter) = crate::room::carried_charter(current, number, items, limits)
                    && let Err(short) = domain.host_part.check(&charter)
                    && let Some(at) = indirect_cause(domain, &charter, items, kinds, in_force, limits, prospective)
                    && earlier(at, first)
                {
                    first = Some((at, short));
                }
            }
        }
        if let Some((at, short)) = first
            && at == index
        {
            return Some((index, short));
        }
    }
    None
}

fn earlier(index: usize, found: Option<(usize, crate::room::Refusal)>) -> bool {
    match found {
        Some((at, _)) => index < at,
        None => true,
    }
}

fn moves_models(setting: core::settings::Setting) -> bool {
    use core::settings::Setting;
    if let Setting::Model(_) = setting { true } else { limit_item(setting) }
}

fn limit_item(setting: core::settings::Setting) -> bool {
    setting == core::settings::Setting::Limits || setting == crate::room::RUN_BYTES_SETTING
}

fn indirect_cause(
    domain: &Domain,
    charter: &core::Charter,
    items: &[core::settings::Item],
    kinds: &[crate::KindValue],
    in_force: &core::Limits,
    limits: &core::Limits,
    prospective: bool,
) -> Option<usize> {
    let current = &domain.engine.core().current;
    for (index, item) in items.iter().enumerate() {
        if !moves_models(item.setting) || (!prospective && limit_item(item.setting)) {
            continue;
        }
        // Price the full change; only for a refusal, omit each possible cause
        // to find the first item that moves this charter's resolution.
        let mut without = List::with_capacity(u32::try_from(items.len()).expect("bounded settings items"));
        for (at, kept) in items.iter().enumerate() {
            if at != index {
                without.push(kept.clone()).expect("bounded settings items");
            }
        }
        let without = without.as_slice();
        let limits =
            if limit_item(item.setting) { crate::room::next_limits(domain, without, kinds, in_force) } else { *limits };
        if crate::room::carried_charter(current, charter.number, without, &limits).as_ref() != Some(charter) {
            return Some(index);
        }
    }
    None
}
