//! Two reference services joined by loopback, with independent parties and durable rows.
//! Contract: protocol/channel/testing.md, 1, on the real deployment store.
use crate::{
    fixtures,
    processes::{self, Machine, Proc},
};
use jig_domain_core as core;
use jig_domain_people as people;
use jig_fake_parties as parties;
use jig_protocol_worker_wire::Record;
use jig_test_domain as root;
use jig_test_service::PartyOutput;
use skein_lib::Duration;
use skein_world::domain::Verdict;
use std::{cell::RefCell, rc::Rc};

mod receipts;
pub mod store;
pub(crate) use store::{Capture, Store};

#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub seed: u64,
    pub config: skein_sim::Config,
    /// Look for grant values at every root step, for the fuzzy suite.
    pub roots_every_step: bool,
}
#[derive(Clone, Debug)]
pub struct Script {
    pub words: Box<[u8]>,
    pub result: Box<[u8]>,
    pub leading_turns: u32,
    pub latency: Duration,
    pub story: crate::stories::Story,
    pub recorded: Option<Recorded>,
}
#[derive(Clone, Debug)]
pub struct Recorded {
    pub(crate) turn: jig_protocol_worker_wire::Turn,
    pub(crate) answer: jig_protocol_worker_wire::Answer,
}
#[derive(Debug)]
#[expect(clippy::struct_excessive_bools, reason = "independent protocol observations for story assertions")]
pub struct Outcome {
    pub restart: crate::restarts::Evidence,
    pub figures: Vec<jig_protocol_worker_wire::Figures>,
    pub verdict: Verdict,
    pub turns_committed: u32,
    pub answers_acknowledged: u32,
    pub calls_answered: u32,
    pub application_answer: Option<(skein_lib::Token, skein_lib::Token, u64, jig_domain_host::AskAnswer)>,
    pub calls_busy: u32,
    pub named_call_error_observed: bool,
    pub services_empty: bool,
    pub messages_ended: u32,
    pub refusal: Option<u16>,
    pub reset_injected: bool,
    pub adopting_hellos: u32,
    pub hellos: u32,
    pub admitted_hellos: u32,
    pub cuts: u32,
    pub agent_starts: u32,
    pub starts_telling_parts: u32,
    pub parts_received: usize,
    pub parts_acknowledged: usize,
    pub failed_starts: u32,
    pub activity_seen: bool,
    pub text_bytes: usize,
    pub text_prefixes: Vec<Box<[u8]>>,
    pub text_committed: bool,
    pub input_seen: bool,
    pub input_committed: bool,
    pub start_messages: u32,
    pub waited: bool,
    pub windows: u32,
    pub resumed_turns: Option<u32>,
    pub resumed_tries: Option<jig_domain_tasks::Tries>,
    pub identity_kept: bool,
    pub heartbeats: u32,
    pub channel_closed: bool,
    pub lost: u32,
    pub shut_down: bool,
    pub contact_cancelled: bool,
    pub shutdown_cancelled: bool,
    pub refused_messages: Vec<jig_protocol_worker_wire::MessageRefusal>,
    pub recorded: Option<Recorded>,
    pub refusals_kept: bool,
    pub engine_drained: bool,
    pub commits_waiting_at_drain: usize,
    pub durable_at_restart: u64,
    pub held_at_restart: Option<u64>,
    pub recovered_commits: Vec<u64>,
    pub query_submissions: Option<u32>,
    pub held_turn_submissions: Option<u32>,
    pub providers_before: (Option<u32>, Vec<(u32, u32, u32)>),
    pub providers_after: (Option<u32>, Vec<(u32, u32, u32)>),
}

/// Run one person's chat through the actual agent and all channel layers.
#[must_use]
pub fn run(settings: Settings, script: Script) -> Outcome {
    let before_cut = if matches!(script.story, crate::stories::Story::DurableRestart) {
        // Replay the identical prefix, releasing its first observed held turn instead of killing it.
        Some(run_at(settings, script.clone(), None).0.held_turn_submissions.expect("first observed held turn"))
    } else if matches!(script.story, crate::stories::Story::Refusals(crate::stories::MessageRefusal::Replay)) {
        // Replay the same prefix, cutting after the worker receives the message
        // and before its next turn carries the refusal back to the engine.
        Some(run_at(settings, script.clone(), None).1.expect("message received by the native run"))
    } else {
        None
    };
    run_at(settings, script, before_cut).0
}

fn run_at(mut settings: Settings, script: Script, before_cut: Option<u32>) -> (Outcome, Option<u32>) {
    if matches!(script.story, crate::stories::Story::MidFrame) {
        settings.config.buffer = 64;
    }
    let store = Rc::new(RefCell::new(Store::new()));
    let views = Rc::new(RefCell::new(Views::default()));
    let cut_ready = Rc::new(std::cell::Cell::new(0));
    let mut referee = make_referee(
        &script,
        settings.roots_every_step,
        store.clone(),
        views.clone(),
        matches!(script.story, crate::stories::Story::DurableRestart) && before_cut.is_none(),
    );
    referee.cut_ready = cut_ready.clone();
    let mut machine = skein_fake_machine::Machine::new();
    let _store_root = machine.lay(&[]);
    let client_root = machine.lay(&[]);
    let root = (!matches!(script.story, crate::stories::Story::Opening(_))).then(|| machine.lay(&[]));
    if matches!(script.story, crate::stories::Story::Resume(_) | crate::stories::Story::Crash(..)) {
        let workspace = machine.lay(&crate::restarts::files(matches!(
            script.story,
            crate::stories::Story::Crash(crate::restarts::Point::Answer, _)
        )));
        machine.close(workspace);
    }
    let root = if matches!(
        script.story,
        crate::stories::Story::Shutdown | crate::stories::Story::Resume(_) | crate::stories::Story::Crash(..)
    ) {
        machine.close(root.expect("worker root to reopen through startup"));
        None
    } else {
        root
    };
    let mut harness = skein_world::World::new_controlled(
        settings.seed,
        settings.config,
        skein_world::Memory::Unchecked,
        |controls| {
            referee.controls = Some(controls);
            referee
        },
    )
    .with_machine(Machine(machine, Some(views.clone())));
    launch(&mut harness, root, &script, before_cut);
    harness.spawn_root(skein_sim::Handle::new(client_root.raw()), |root| {
        let mut client = jig_client_protocol_kit::native::NativeClient::new(
            jig_client_protocol_kit::native::settings(),
            root,
            1000,
            settings.seed,
            jig_client_protocol_kit::native::Script::account_sign_in(),
        );
        client.hold_for_account_sign_in();
        Proc::Client(Box::new(client))
    });
    let scenario = script.story;
    drop(script);
    let mut reset_injected = false;
    let mut cuts = 0;
    let orphan_story = matches!(scenario, crate::stories::Story::Crash(_, crate::restarts::CrashScope::Worker));
    let settled = harness.run_with_faults(|at, _, submissions| {
        if orphan_story {
            views.borrow_mut().restart.observe_orphan_submissions(at, submissions);
        }
        let reset_once = !reset_injected && (matches!(scenario, crate::stories::Story::MidFrame) && at == 0
            && submissions.iter().any(|submission| matches!(&submission.kind,
                skein_io::kernel::Op::Send { bytes, from, .. }
                if *from > 8 && bytes.len() >= 8 && skein_channel::parse_header(&bytes[..8]).is_ok_and(|head| head.kind == 0x0180))) || matches!(scenario, crate::stories::Story::Reconnect) && at == 1 && submissions.iter().any(|submission| matches!(&submission.kind, skein_io::kernel::Op::Send { bytes, .. } if bytes.len() >= 8 && skein_channel::parse_header(&bytes[..8]).is_ok_and(|head| head.kind == 0x0104))));
        let cut = matches!(scenario, crate::stories::Story::Cuts { times } if cuts < times)
            && at == 1 && submissions.iter().any(|submission| matches!(&submission.kind,
                skein_io::kernel::Op::Recv { .. }));
        // The referee arms the next cut only after the engine has received the hello.
        let cut = cut && cuts < cut_ready.get();
        let reset = reset_once || cut;
        if cut { cuts += 1; }
        if reset { reset_injected = true; }
        Some(skein_sim::Faults { reset: if reset { 1000 } else { 0 }, ..settings.config.faults })
    });
    if orphan_story {
        assert!(settled.killed.is_empty(), "the world did not kill the worker's agent or any other hosted child");
    }
    crate::referee::roots_at_end(&settled.procs);
    (
        outcome(&settled.procs, &store.borrow(), &views.borrow(), reset_injected, cuts, settled.killed.len()),
        views.borrow().refusal_message_submissions,
    )
}

fn outcome(procs: &[Proc], store: &Store, views: &Views, reset_injected: bool, cuts: u32, killed: usize) -> Outcome {
    let worker = procs.iter().find_map(|proc| match proc {
        Proc::Worker(host) => Some(&host.wire),
        Proc::Probe(peer) => Some(&peer.wire),
        Proc::Engine(_) | Proc::Agent { .. } | Proc::Peer(_) | Proc::Auth(_) | Proc::Client(_) => None,
    });
    let refusal = procs.iter().find_map(|proc| if let Proc::Probe(peer) = proc { peer.refused } else { None });
    let turns: Vec<_> = store.turns().collect();
    let assignments: Vec<_> = worker
        .into_iter()
        .flat_map(|wire| wire.frames.iter())
        .filter(|(_, kind, _)| *kind == 0x0180)
        .map(|(_, _, bytes)| {
            jig_protocol_worker_wire::Assignment::decode(
                &jig_protocol_worker_wire::CEILINGS,
                &mut skein_lib::Reader::new(bytes),
            )
            .expect("received assignment")
        })
        .collect();
    Outcome {
        restart: views.restart.evidence.clone(),
        figures: worker.into_iter().flat_map(|wire| wire.frames.iter()).filter(|(_, kind, _)| *kind == jig_protocol_worker_wire::Kind::Figures.number()).map(|(_, _, body)| jig_protocol_worker_wire::Figures::decode(&jig_protocol_worker_wire::CEILINGS, &mut skein_lib::Reader::new(body)).expect("figures record")).collect(),
        failed_starts: procs.iter().find_map(|p| if let Proc::Engine(e) = p { Some(e.failed_starts.ended) } else { None }).unwrap_or(0),
        durable_at_restart: views.durable_at_restart,
        held_at_restart: views.held_at_restart,
        query_submissions: views.query_submissions,
        held_turn_submissions: views.held_turn_submissions,
        providers_before: views.providers_before.clone(),
        providers_after: views.providers_after.clone(),
        recovered_commits: store.recovered.iter().copied().collect(),
        engine_drained: views.engine_drained,
        commits_waiting_at_drain: views.commits_waiting_at_drain,
        recorded: recorded(worker),
        refusals_kept: views.refusals_kept,
        refused_messages: collect_refusals(procs),
        contact_cancelled: cancelled(worker, &jig_protocol_worker_wire::CancelReason::Contact),
        shutdown_cancelled: cancelled(worker, &jig_protocol_worker_wire::CancelReason::Shutdown),
        lost: u32::try_from(store.rows.values().filter(|row| matches!(row, root::Record::Core(core::Record::Core(core::CoreRecord::Terminal(answer))) if answer.end == jig_domain_tasks::End::Failed(jig_domain_tasks::Class::Lost))).count()).expect("lost terminals"),
        shut_down: procs.iter().any(|proc| matches!(proc, Proc::Worker(host) if host.stopping)),
        heartbeats: procs.iter().find_map(|proc| if let Proc::Probe(peer) = proc { Some(peer.heartbeats) } else { None }).unwrap_or(0),
        channel_closed: procs.iter().any(|proc| matches!(proc, Proc::Engine(host) if host.wire.closed)),
        windows: u32::try_from(turns.iter().filter(|turn| turn.opens_window).count().saturating_sub(1)).expect("window count"),
        resumed_turns: assignments.last().map(|assignment| transcript_count(assignment.transcript.as_ref())),
        resumed_tries: views.resumed_tries,
        identity_kept: assignments.last().is_some_and(|next| assignments[0].identity == next.identity),
        activity_seen: views.activity_seen,
        text_bytes: views.text_bytes,
        text_prefixes: views.reply.prefixes.clone(),
        text_committed: views.reply.committed,
        input_seen: views.input.seen,
        input_committed: views.input.committed,
        verdict: Verdict::Passed,
        turns_committed: u32::try_from(turns.len()).expect("bounded turns"),
        answers_acknowledged: worker.map_or(0, |wire| u32::try_from(wire.acknowledgements.len()).expect("bounded answers")),
        application_answer: views.application_answer.clone(),
        calls_answered: worker.map_or(0, |wire| wire.calls_answered),
        calls_busy: worker.map_or(0, |wire| u32::try_from(wire.frames.iter().filter(|(_, kind, bytes)| {
            *kind == 0x0182 && jig_protocol_worker_wire::Relayed::decode(&jig_protocol_worker_wire::CEILINGS,
                &mut skein_lib::Reader::new(bytes)).is_ok_and(|relay| matches!( &relay.answer, jig_protocol_worker_wire::RelayAnswer::Busy))
        }).count()).expect("busy count")),
        named_call_error_observed: procs.iter().any(|proc| {
            let Proc::Peer(peer) = proc else { return false };
            smith_agent_process_world::fake::queries(peer).any(|query| {
                use skein_fake_llm_domain::api::Part;
                query.messages.iter().flat_map(|message| message.parts.iter()).any(|part| {
                    let Part::ToolOutput { id, output, .. } = part else { return false };
                    output.as_ref() == b"Error: call too large" && query.messages.iter().flat_map(|message| message.parts.iter()).any(|part|
                        matches!(part, Part::ToolCall { id: original, name, arguments } if original == id && name.as_ref() == b"recall" && arguments.len() == 65))
                })
            })
        }),
        services_empty: procs.iter().all(|proc| match proc {
            Proc::Engine(host) | Proc::Worker(host) => host.service.is_empty(),
            Proc::Agent { .. } | Proc::Peer(_) | Proc::Auth(_) | Proc::Client(_) | Proc::Probe(_) => true,
        }),
        refusal,
        reset_injected,
        cuts,
        hellos: procs.iter().find_map(|p| if let Proc::Engine(e) = p { Some(e.wire.hellos) } else { None }).unwrap_or(0),
        admitted_hellos: procs.iter().find_map(|p| if let Proc::Engine(e) = p { Some(e.wire.admitted_hellos) } else { None }).unwrap_or(0),
        adopting_hellos: worker.map_or(0, |wire| wire.adopting_hellos),
        starts_telling_parts: procs.iter().filter_map(|proc| match proc {
            Proc::Worker(host) => Some(host.service.starts_telling_parts()),
            Proc::Engine(_) | Proc::Probe(_) | Proc::Agent { .. } | Proc::Peer(_) | Proc::Auth(_) | Proc::Client(_) => None,
        }).sum(),
        parts_received: procs.iter().filter_map(|proc| if let Proc::Engine(host) = proc { Some(&host.wire) } else { None }).flat_map(|wire| &wire.frames).filter(|(_, kind, _)| *kind == jig_protocol_worker_wire::Kind::Part.number()).count(),
        parts_acknowledged: worker.map_or(0, |wire| wire.frames.iter().filter(|(_, kind, _)| *kind == jig_protocol_worker_wire::Kind::PartKept.number()).count()),
        agent_starts: u32::try_from(if views.restart.killed_at.is_some() { views.restart.killed_agents } else { killed }
            + procs.iter().filter(|proc| matches!(proc, Proc::Agent { .. })).count()).expect("agent count"),
        messages_ended: u32::try_from(views.messages_ended).expect("bounded messages"),
        start_messages: worker.map_or(0, |wire| wire.start_messages),
        waited: worker.is_some_and(|wire| wire.waited),
    }
}

pub(crate) fn terminal(store: &Store, task: u64, attempt: u64, scenario: crate::stories::Story) -> bool {
    let key = root::Key::Core(core::Key::Core(core::CoreKey::Terminal { task, attempt }));
    matches!(store.rows.get(&key),
        Some(root::Record::Core(core::Record::Core(core::CoreRecord::Terminal(answer))))
        if answer.task == task && answer.attempt == attempt && if matches!(scenario, crate::stories::Story::InvalidCharter) {
            answer.end == jig_domain_tasks::End::Failed(jig_domain_tasks::Class::Invalid)
        } else if matches!(scenario, crate::stories::Story::InvalidTranscript) && attempt == 2 {
            answer.end == jig_domain_tasks::End::Failed(jig_domain_tasks::Class::Transient)
        } else if matches!(scenario, crate::stories::Story::InvalidTranscript | crate::stories::Story::Facts | crate::stories::Story::Input)
            || matches!(scenario, crate::stories::Story::Window) && attempt <= 2 {
            answer.end == jig_domain_tasks::End::Parked
        } else if matches!(scenario, crate::stories::Story::BeyondGrace) {
            answer.end == jig_domain_tasks::End::Recheck
        } else if matches!(scenario, crate::stories::Story::Crash(..)) && attempt == 1 {
            matches!(answer.end, jig_domain_tasks::End::Suspended(jig_domain_tasks::Suspended { worker: 1, why: jig_domain_tasks::SuspendWhy::Restarted, .. }))
        } else if matches!(scenario, crate::stories::Story::Shutdown | crate::stories::Story::Resume(_)) && attempt == 1 {
            matches!(answer.end, jig_domain_tasks::End::Suspended(jig_domain_tasks::Suspended { worker: 1, why: jig_domain_tasks::SuspendWhy::Stopped, .. }))
        } else { matches!(answer.end, jig_domain_tasks::End::Finished { .. }) }
    )
}
pub(crate) fn pending_turn(store: &Store) -> bool {
    store.pending.iter().any(|pending| {
        pending.writes.iter().any(|write| {
            matches!(write, root::Write::Save(root::Record::Core(core::Record::Core(core::CoreRecord::Turn(_)))))
        })
    })
}

pub(crate) fn answer_store(
    host: &mut processes::ServiceHost,
    store: &mut Store,
    rules: &mut crate::referee::Rules,
    hold: bool,
    scenario: crate::stories::Story,
    now: skein_lib::Time,
) -> Result<(), String> {
    host.holding = hold;
    host.corrupt_transcript = matches!(scenario, crate::stories::Story::InvalidTranscript);
    let names = if matches!(scenario, crate::stories::Story::Providers) {
        fixtures::providers_store_names()
    } else {
        fixtures::store_names()
    };
    for commit in store.check(&mut host.files.events, &host.codec, names, &host.store_limits.root.connector)? {
        for write in &commit.writes {
            if let root::Write::Save(row) = write {
                match row {
                    root::Record::Core(core::Record::Core(core::CoreRecord::Turn(turn))) => {
                        rules.turned(turn.task, turn.attempt, turn.turn);
                        rules.read(turn.task, turn.attempt, turn.read);
                    }
                    root::Record::Core(core::Record::Core(core::CoreRecord::Terminal(answer))) => {
                        answer_refusals(host, store, answer, rules)?;
                        if answer.end == jig_domain_tasks::End::Failed(jig_domain_tasks::Class::Lost) {
                            rules.lost_ended(answer.task, answer.attempt, now);
                        } else if matches!(
                            answer.end,
                            jig_domain_tasks::End::Suspended(jig_domain_tasks::Suspended {
                                why: jig_domain_tasks::SuspendWhy::Restarted,
                                ..
                            })
                        ) {
                            rules.unhosted_ended(answer.task, answer.attempt);
                        } else {
                            rules.answered(answer.task, answer.attempt);
                        }
                    }
                    root::Record::Core(core::Record::Tasks(
                        jig_domain_tasks::Stored::Live(task) | jig_domain_tasks::Stored::Ended(task),
                    )) => {
                        for &name in task.refused() {
                            rules.message_refused(task.number, task.attempt, name);
                        }
                    }
                    root::Record::Core(_) | root::Record::Connector { .. } => {}
                }
            }
        }
    }
    Ok(())
}

// An ended attempt drops its refusal marks; its refused messages remain in the durable inbox (domain/tasks/messages.md, 2).
fn answer_refusals(
    host: &processes::ServiceHost,
    store: &Store,
    terminal: &core::TerminalRecord,
    rules: &mut crate::referee::Rules,
) -> Result<(), String> {
    for (_, kind, bytes) in &host.wire.frames {
        if *kind != 0x0103 {
            continue;
        }
        let answer = jig_protocol_worker_wire::Answer::decode(
            &jig_protocol_worker_wire::CEILINGS,
            &mut skein_lib::Reader::new(bytes),
        )
        .map_err(|why| format!("received terminal: {why:?}"))?;
        if (answer.task, answer.attempt) != (terminal.task, terminal.attempt) {
            continue;
        }
        for refused in &answer.refused {
            let retained = store.rows.values().any(|row| match row {
                root::Record::Core(core::Record::Tasks(
                    jig_domain_tasks::Stored::Live(task) | jig_domain_tasks::Stored::Ended(task),
                )) => {
                    task.number == terminal.task
                        && task.attempt == terminal.attempt
                        && task.inbox.iter().any(|word| word.number == refused.name)
                }
                root::Record::Core(_) | root::Record::Connector { .. } => false,
            });
            if !retained {
                return Err(format!("refused message {} is retained in the durable terminal inbox", refused.name));
            }
            rules.message_refused(terminal.task, terminal.attempt, refused.name);
        }
    }
    Ok(())
}

pub(crate) fn answer_parties(
    engine: &mut jig_test_service::Engine,
    party: &mut parties::Party,
    views: &mut Views,
) -> Result<(), String> {
    while let Some(output) = engine.parties_out().pop() {
        match output {
            PartyOutput::Held(root::Delivery::Party(core::engine::party::Out::Reply { to, reply })) => {
                let reply = match reply {
                    people::Reply::SignedIn { person, sign_in, .. } => parties::Reply::SignedIn { person, sign_in },
                    people::Reply::Outcome(people::Outcome::Created { first: task, .. }) => {
                        parties::Reply::Started { task }
                    }
                    people::Reply::Outcome(people::Outcome::Said { task, message }) => {
                        parties::Reply::Said { task, message }
                    }
                    people::Reply::Signer(_) | people::Reply::Full { .. } => {
                        parties::Reply::Again(parties::Again::Busy)
                    }
                    people::Reply::Again(reason) => parties::Reply::Again(match reason {
                        people::Again::Busy | people::Again::TableFull(_) => parties::Again::Busy,
                        people::Again::Full { held, room_at } => parties::Again::Full { held, room_at },
                        people::Again::NotReady => parties::Again::NotReady,
                    }),
                    other @ (people::Reply::SignedOut
                    | people::Reply::Renewed { .. }
                    | people::Reply::Outcome(_)
                    | people::Reply::Refused(_)) => {
                        return Err(format!("one-chat reply {other:?}"));
                    }
                };
                party.reply(to.into_token().raw(), reply);
            }
            PartyOutput::Immediate(core::engine::party::Out::SignInRefused { to }) => {
                party.reply(to.into_token().raw(), parties::Reply::Again(parties::Again::NotReady));
            }
            PartyOutput::Held(root::Delivery::Party(core::engine::party::Out::Delivery { watcher, document })) => {
                if let core::documents::Document::Task(task) = &*document {
                    views.activity_seen |= task.chip.details.observation.is_some();
                }
                if let core::documents::Document::Run(run) = &*document
                    && let Some(writing) = &run.writing
                    && (writing.turn.turn <= run.committed_turn)
                {
                    return Err(String::from("committed turns have no writing"));
                }
                engine.scripted_inputs().push(root::Event::Engine(jig_domain_core::Event::Party(
                    core::engine::party::In::Delivered { watcher },
                )));
            }
            PartyOutput::Immediate(core::engine::party::Out::RunText { watcher, text, .. }) => {
                views.text_bytes += text.len();
                engine.scripted_inputs().push(root::Event::Engine(jig_domain_core::Event::Party(
                    core::engine::party::In::StreamDelivered { watcher },
                )));
            }
            PartyOutput::Busy(event) => {
                engine.scripted_inputs().push(*event);
            }
            PartyOutput::Held(_) | PartyOutput::Immediate(_) | PartyOutput::Assemble(_) => {}
        }
    }
    Ok(())
}

pub(crate) fn diagnostics(procs: &[Proc]) -> String {
    check_diagnostics(procs).unwrap_or_else(|why| panic!("{why}"))
}

pub(crate) fn check_diagnostics(procs: &[Proc]) -> Result<String, String> {
    let mut rendered = Vec::new();
    for proc in procs {
        match proc {
            Proc::Agent { errors, .. } => rendered.push(String::from_utf8_lossy(&errors.bytes()).into_owned()),
            Proc::Worker(host) => {
                let endings: Vec<_> = host
                    .wire
                    .frames
                    .iter()
                    .filter(|(_, kind, _)| *kind == 0x0103)
                    .map(|(_, _, bytes)| {
                        jig_protocol_worker_wire::Answer::decode(
                            &jig_protocol_worker_wire::CEILINGS,
                            &mut skein_lib::Reader::new(bytes),
                        )
                        .map(|answer| answer.ending.clone())
                        .map_err(|why| format!("answer: {why:?}"))
                    })
                    .collect::<Result<_, _>>()?;
                rendered.push(format!("{endings:?}"));
            }
            Proc::Peer(peer) => rendered.push(format!(
                "{:?}",
                peer.observations()
                    .iter()
                    .filter(|o| matches!(o, skein_fake_peers::llm::Observation::Answered { .. }))
                    .collect::<Vec<_>>()
            )),
            Proc::Engine(host) => {
                let turns: Vec<_> = host
                    .wire
                    .frames
                    .iter()
                    .filter(|(_, kind, _)| *kind == 0x0101)
                    .map(|(_, _, bytes)| {
                        jig_protocol_worker_wire::Turn::decode(
                            &jig_protocol_worker_wire::CEILINGS,
                            &mut skein_lib::Reader::new(bytes),
                        )
                        .map(|t| (t.task, t.attempt, t.number, t.spent, t.read, t.opens_window))
                        .map_err(|why| format!("wire turn: {why:?}"))
                    })
                    .collect::<Result<_, _>>()?;
                rendered.push(format!("engine turns {turns:?}"));
            }
            Proc::Probe(_) | Proc::Auth(_) | Proc::Client(_) => {}
        }
    }
    Ok(rendered.join("\n"))
}

pub(crate) fn worker_wire(procs: &[Proc]) -> &processes::Wire {
    check_worker_wire(procs).unwrap_or_else(|why| panic!("{why}"))
}

pub(crate) fn check_worker_wire(procs: &[Proc]) -> Result<&processes::Wire, String> {
    procs
        .iter()
        .find_map(|proc| match proc {
            Proc::Worker(worker) => Some(&worker.wire),
            Proc::Probe(peer) => Some(&peer.wire),
            Proc::Engine(_) | Proc::Agent { .. } | Proc::Peer(_) | Proc::Auth(_) | Proc::Client(_) => None,
        })
        .ok_or_else(|| String::from("worker's wire observations"))
}

#[derive(Default)]
pub(crate) struct Views {
    pub(crate) restart: crate::restarts::State,
    pub(crate) application_answer: Option<(skein_lib::Token, skein_lib::Token, u64, jig_domain_host::AskAnswer)>,
    pub(crate) activity_seen: bool,
    pub(crate) text_bytes: usize,
    pub(crate) reply: crate::live_text::Reply,
    pub(crate) input: crate::live_input::Input,
    pub(crate) messages_ended: usize,
    pub(crate) refusals_kept: bool,
    pub(crate) engine_drained: bool,
    pub(crate) commits_waiting_at_drain: usize,
    pub(crate) durable_at_restart: u64,
    pub(crate) held_at_restart: Option<u64>,
    pub(crate) query_submissions: Option<u32>,
    pub(crate) held_turn_submissions: Option<u32>,
    pub(crate) refusal_message_submissions: Option<u32>,
    pub(crate) resumed_tries: Option<jig_domain_tasks::Tries>,
    pub(crate) providers_before: (Option<u32>, Vec<(u32, u32, u32)>),
    pub(crate) providers_after: (Option<u32>, Vec<(u32, u32, u32)>),
}

fn transcript_count(bytes: &[u8]) -> u32 {
    let mut reader = skein_lib::Reader::new(bytes);
    let mut count = 0;
    while !reader.is_empty() {
        let length = reader.u32().expect("transcript piece length");
        reader.skip(length).expect("transcript piece body");
        count += 1;
    }
    count
}

fn make_referee(
    script: &Script,
    roots_every_step: bool,
    store: Rc<RefCell<Store>>,
    views: Rc<RefCell<Views>>,
    calibrating_held_turn: bool,
) -> crate::referee::Referee {
    crate::referee::Referee {
        finding: None,
        controls: None,
        calibrating_held_turn,
        redial_ceiling: fixtures::worker_redial_ceiling(),
        store,
        cut_ready: Rc::new(std::cell::Cell::new(0)),
        accounts: crate::account_setup::Setup::default(),
        party: parties::Party::new(1, parties::Role::Owner, 100, fixtures::party_script(script)),
        period: false,
        passed: false,
        stopped: false,
        rules: crate::referee::Rules::default(),
        observed: 0,
        expected_turns: match script.story {
            crate::stories::Story::InvalidCharter
            | crate::stories::Story::BeyondGrace
            | crate::stories::Story::Cuts { .. } => 0,
            crate::stories::Story::Resume(_) | crate::stories::Story::Crash(..) => 3,
            crate::stories::Story::Input => 1,
            crate::stories::Story::Window => 7,
            crate::stories::Story::Facts | crate::stories::Story::InvalidTranscript => 2,
            crate::stories::Story::Drain
            | crate::stories::Story::Shutdown
            | crate::stories::Story::ApplicationGeneration
            | crate::stories::Story::Key { .. }
            | crate::stories::Story::Providers
            | crate::stories::Story::Ask
            | crate::stories::Story::Chat
            | crate::stories::Story::Stalled
            | crate::stories::Story::Quiet
            | crate::stories::Story::Replaced
            | crate::stories::Story::Reconnect
            | crate::stories::Story::Refusals(_)
            | crate::stories::Story::Opening(_)
            | crate::stories::Story::Progress
            | crate::stories::Story::Inbox
            | crate::stories::Story::Call
            | crate::stories::Story::Wait
            | crate::stories::Story::MidFrame
            | crate::stories::Story::Restart { .. }
            | crate::stories::Story::FailedStarts { .. }
            | crate::stories::Story::HeldCommit
            | crate::stories::Story::DurableRestart
            | crate::stories::Story::Partition { .. } => script.leading_turns + 1,
        },
        expected_answers: expected_answers(script.story),
        story: script.story,
        injected: false,
        resumed_attempt: 0,
        engine_observed: 0,
        root_checks: crate::referee::RootChecks::new(roots_every_step),
        formatted: String::new(),
        engine_instance: None,
        views,
    }
}

#[expect(clippy::too_many_lines, reason = "scenario factories share one launch sequence")]
fn launch(
    harness: &mut skein_world::World<Proc, crate::referee::Referee, Machine>,
    root: Option<skein_fake_machine::Opened>,
    script: &Script,
    before_cut: Option<u32>,
) {
    let agent_program = skein_world::HostedProgram {
        program: b"agent-program".as_slice().into(),
        make: if matches!(script.story, crate::stories::Story::Resume(_) | crate::stories::Story::Crash(..)) {
            crate::restarts::agent
        } else if matches!(script.story, crate::stories::Story::BeyondGrace) {
            processes::agent_slow
        } else if matches!(script.story, crate::stories::Story::Providers) {
            processes::agent_providers
        } else if matches!(script.story, crate::stories::Story::Key { .. }) {
            processes::agent_anthropic
        } else {
            processes::agent
        },
        instances: 2,
        operations: smith_agent_process_world::limits()
            .routes
            .checked_add(
                if matches!(script.story, crate::stories::Story::Resume(_) | crate::stories::Story::Crash(..)) {
                    8
                } else {
                    2
                },
            )
            .expect("agent operations"),
    };
    if matches!(script.story, crate::stories::Story::Resume(_) | crate::stories::Story::Crash(..)) {
        harness.host_roots(agent_program, crate::restarts::roots);
        harness.host_roots(
            skein_world::HostedProgram {
                program: b"/bin/sh".as_slice().into(),
                make: crate::restarts::command,
                instances: 1,
                operations: 8,
            },
            crate::restarts::command_roots,
        );
    } else {
        harness.host(agent_program);
    }
    let engine_factory = if matches!(script.story, crate::stories::Story::Resume(_) | crate::stories::Story::Crash(..))
    {
        crate::restarts::engine
    } else if matches!(script.story, crate::stories::Story::Providers) {
        processes::engine_providers
    } else if matches!(
        script.story,
        crate::stories::Story::Refusals(
            crate::stories::MessageRefusal::TooLarge | crate::stories::MessageRefusal::Replay
        )
    ) {
        processes::engine_message
    } else if matches!(script.story, crate::stories::Story::Drain | crate::stories::Story::Providers) {
        processes::engine_drain
    } else if matches!(script.story, crate::stories::Story::Call) {
        processes::engine_calls
    } else if matches!(script.story, crate::stories::Story::Window) {
        processes::engine_window
    } else if matches!(script.story, crate::stories::Story::ApplicationGeneration) {
        processes::engine_application_generation
    } else {
        processes::engine
    };
    let mut roots =
        vec![skein_world::StartupRoot { name: b"state".as_slice().into(), path: b"state".as_slice().into() }];
    if matches!(script.story, crate::stories::Story::Drain | crate::stories::Story::Providers) {
        roots.push(skein_world::StartupRoot {
            name: b"restart-state".as_slice().into(),
            path: b"state".as_slice().into(),
        });
    }
    let engine_factory = if matches!(script.story, crate::stories::Story::FailedStarts { .. }) {
        for name in [b"failed-first".as_slice(), b"failed-second".as_slice()] {
            roots.push(skein_world::StartupRoot { name: name.into(), path: b"state".as_slice().into() });
        }
        processes::engine_failed_starts
    } else {
        engine_factory
    };
    harness.spawn_restartable(roots, engine_factory);
    if let Some(before) = before_cut {
        harness.cut(0, before, skein_world::Cut::Kill);
    }
    if let crate::stories::Story::Restart { before } | crate::stories::Story::FailedStarts { before } = script.story {
        harness.cut(0, before, skein_world::Cut::Kill);
    }

    spawn_channel_side(harness, root, script);
    if !matches!(
        script.story,
        crate::stories::Story::Opening(_)
            | crate::stories::Story::Cuts { .. }
            | crate::stories::Story::Stalled
            | crate::stories::Story::Quiet
            | crate::stories::Story::Replaced
            | crate::stories::Story::Refusals(
                crate::stories::MessageRefusal::Full | crate::stories::MessageRefusal::NameInUse
            )
    ) {
        harness.spawn(|| {
            let scripts = Box::new([skein_fake_llm_domain::api::Script {
                pace: None,
                cue: Box::default(),
                turns: fixtures::provider_turns(script),
            }]);
            let peer = if matches!(script.story, crate::stories::Story::Window) {
                processes::window_provider(scripts)
            } else if matches!(script.story, crate::stories::Story::Key { .. }) {
                let mut peer = fixtures::provider(
                    scripts,
                    skein_llm::Credential::key(fixtures::KEY.into()),
                    script.latency,
                    skein_fake_peers::Transport::Plaintext,
                    skein_fake_llm_protocol::documents::Provider::Anthropic,
                );
                peer.accept(skein_llm::Credential::key(fixtures::NEXT_KEY.into())).expect("the next key");
                peer
            } else {
                fixtures::provider(
                    scripts,
                    skein_llm::Credential::bearer(fixtures::TOKEN.into()),
                    script.latency,
                    skein_fake_peers::Transport::Plaintext,
                    skein_fake_llm_protocol::documents::Provider::OpenAi,
                )
            };
            Proc::Peer(Box::new(peer))
        });
    }
}

fn spawn_channel_side(
    harness: &mut skein_world::World<Proc, crate::referee::Referee, Machine>,
    root: Option<skein_fake_machine::Opened>,
    script: &Script,
) {
    if matches!(
        script.story,
        crate::stories::Story::Refusals(
            crate::stories::MessageRefusal::Full | crate::stories::MessageRefusal::NameInUse
        )
    ) {
        harness.spawn(|| {
            Proc::Probe(Box::new(crate::relay::Peer::refusing(
                if matches!(script.story, crate::stories::Story::Refusals(crate::stories::MessageRefusal::Full)) {
                    jig_protocol_worker_wire::MessageRefusal::Full
                } else {
                    jig_protocol_worker_wire::MessageRefusal::NameInUse
                },
                script.recorded.clone().expect("recorded native wire"),
            )))
        });
    } else if matches!(script.story, crate::stories::Story::Replaced) {
        harness.spawn(|| Proc::Probe(Box::new(crate::relay::Peer::silent(false))));
        harness.spawn(|| {
            let mut peer = crate::relay::Peer::silent(false);
            peer.start_at = skein_lib::Time::from_nanos(1_000_000_000);
            Proc::Probe(Box::new(peer))
        });
    } else if matches!(script.story, crate::stories::Story::Stalled | crate::stories::Story::Quiet) {
        harness.spawn(|| {
            Proc::Probe(Box::new(crate::relay::Peer::silent(matches!(script.story, crate::stories::Story::Stalled))))
        });
    } else if let crate::stories::Story::Opening(case) = script.story {
        harness.spawn(|| Proc::Probe(Box::new(crate::relay::Peer::opening(case))));
    } else if matches!(
        script.story,
        crate::stories::Story::Shutdown | crate::stories::Story::Resume(_) | crate::stories::Story::Crash(..)
    ) {
        let mut roots =
            vec![skein_world::StartupRoot { name: b"worker".as_slice().into(), path: b"worker".as_slice().into() }];
        if !matches!(script.story, crate::stories::Story::Crash(..)) {
            roots.push(skein_world::StartupRoot {
                name: b"replacement".as_slice().into(),
                path: b"worker".as_slice().into(),
            });
        }
        harness.spawn_restartable(
            roots,
            if matches!(script.story, crate::stories::Story::Resume(_) | crate::stories::Story::Crash(..)) {
                crate::restarts::worker_restarting
            } else {
                processes::worker_restarting
            },
        );
    } else {
        let factory = if matches!(script.story, crate::stories::Story::Providers) {
            processes::worker_providers
        } else if matches!(
            script.story,
            crate::stories::Story::Refusals(
                crate::stories::MessageRefusal::TooLarge | crate::stories::MessageRefusal::Replay
            )
        ) {
            processes::worker_message
        } else if matches!(script.story, crate::stories::Story::InvalidCharter) {
            processes::worker_bad_charter
        } else if matches!(script.story, crate::stories::Story::Call) {
            processes::worker_calls
        } else {
            processes::worker
        };
        harness.spawn_root(skein_sim::Handle::new(root.expect("worker root").raw()), factory);
    }
}

fn cancelled(worker: Option<&processes::Wire>, reason: &jig_protocol_worker_wire::CancelReason) -> bool {
    worker.is_some_and(|wire| wire.frames.iter().any(|(_, kind, bytes)| {
        *kind == 0x0103 && jig_protocol_worker_wire::Answer::decode(&jig_protocol_worker_wire::CEILINGS,
            &mut skein_lib::Reader::new(bytes)).is_ok_and(|answer| matches!( &answer.ending, jig_protocol_worker_wire::Ending::Failed(failed)
                if matches!( &failed.failure, jig_protocol_worker_wire::Failure::Cancelled(value) if (&value.value) == reason)))
    }))
}

fn collect_refusals(procs: &[Proc]) -> Vec<jig_protocol_worker_wire::MessageRefusal> {
    procs
        .iter()
        .filter_map(|proc| if let Proc::Engine(host) = proc { Some(host) } else { None })
        .flat_map(|host| host.wire.frames.iter())
        .flat_map(|(_, kind, bytes)| match *kind {
            0x0101 => jig_protocol_worker_wire::Turn::decode(
                &jig_protocol_worker_wire::CEILINGS,
                &mut skein_lib::Reader::new(bytes),
            )
            .expect("turn")
            .refused
            .iter()
            .map(|r| r.reason.clone())
            .collect::<Vec<_>>(),
            0x0103 => jig_protocol_worker_wire::Answer::decode(
                &jig_protocol_worker_wire::CEILINGS,
                &mut skein_lib::Reader::new(bytes),
            )
            .expect("answer")
            .refused
            .iter()
            .map(|r| r.reason.clone())
            .collect::<Vec<_>>(),
            _ => Vec::new(),
        })
        .collect()
}

fn recorded(worker: Option<&processes::Wire>) -> Option<Recorded> {
    let wire = worker?;
    let turn = wire.frames.iter().find_map(|(_, kind, bytes)| {
        if *kind == 0x0101 {
            Some(
                jig_protocol_worker_wire::Turn::decode(
                    &jig_protocol_worker_wire::CEILINGS,
                    &mut skein_lib::Reader::new(bytes),
                )
                .expect("native turn"),
            )
        } else {
            None
        }
    })?;
    let answer = wire.frames.iter().find_map(|(_, kind, bytes)| {
        if *kind == 0x0103 {
            Some(
                jig_protocol_worker_wire::Answer::decode(
                    &jig_protocol_worker_wire::CEILINGS,
                    &mut skein_lib::Reader::new(bytes),
                )
                .expect("native answer"),
            )
        } else {
            None
        }
    })?;
    Some(Recorded { turn, answer })
}

pub(crate) fn provider_choices(store: &Store) -> (Option<u32>, Vec<(u32, u32, u32)>) {
    let main = store.rows.values().find_map(|row| {
        if let root::Record::Core(core::Record::Tasks(
            jig_domain_tasks::Stored::Live(task) | jig_domain_tasks::Stored::Ended(task),
        )) = row
        {
            task.kept_account()
        } else {
            None
        }
    });
    let bindings = store
        .rows
        .values()
        .find_map(|row| {
            if let root::Record::Core(core::Record::Core(core::CoreRecord::RunProof(proof))) = row {
                Some(proof.accounts.iter().map(|a| (a.provider, a.account, a.source)).collect())
            } else {
                None
            }
        })
        .unwrap_or_default();
    (main, bindings)
}

fn expected_answers(story: crate::stories::Story) -> usize {
    match story {
        crate::stories::Story::Window => 3,
        crate::stories::Story::Resume(_)
        | crate::stories::Story::InvalidTranscript
        | crate::stories::Story::Shutdown => 2,
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skein_world::Referee as _;

    #[test]
    fn the_horizon_leaves_recovery_time_after_the_profiles_fleet_grace() {
        let mut script = fixtures::one_chat(b"Hello");
        script.story = crate::stories::Story::MidFrame;
        let referee = make_referee(
            &script,
            false,
            Rc::new(RefCell::new(Store::new())),
            Rc::new(RefCell::new(Views::default())),
            false,
        );
        let horizon = referee.next_deadline().expect("unsettled story deadline");
        let grace = fixtures::store_limits().root.engine.fleet.grace;
        let redial = fixtures::worker_redial_ceiling();
        assert!(
            horizon > skein_lib::Time::ZERO.saturating_add(grace).saturating_add(redial),
            "the horizon {horizon:?} leaves a margin after fleet grace {grace:?} and redial {redial:?}"
        );
        assert!(horizon >= skein_lib::Time::from_nanos(300_000_000_000), "300 s remains the floor");
    }

    #[test]
    fn the_channel_world_returns_a_broken_safety_expectation() {
        let mut referee = make_referee(
            &fixtures::one_chat(b"Hello"),
            false,
            Rc::new(RefCell::new(Store::new())),
            Rc::new(RefCell::new(Views::default())),
            false,
        );
        referee.rules.turned(1, 1, 1);
        referee.rules.turned(1, 1, 1);
        let mut machine = skein_fake_machine::Machine::new();
        let root = machine.lay(&[]);
        let mut world =
            skein_world::World::new(fixtures::SEED, skein_sim::Config::calm(), referee, skein_world::Memory::Unchecked)
                .with_machine(Machine(machine, None));
        world.spawn_root(skein_sim::Handle::new(root.raw()), processes::worker);
        let Err(why) = world.try_run() else { panic!("a duplicate durable turn must fail the world") };
        assert!(why.contains("a turn reaches the durable engine once"), "{why}");
    }
}
