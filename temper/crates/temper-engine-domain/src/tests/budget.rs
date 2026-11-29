//! Ownership identities beside the byte pacing world stories.
use super::{agent_assignment, agent_claim, claim_requests, held_assignment, keep_run_workspace, resume_fixture, turn};
use crate::{Decision, Delivery, Domain, Event, Limits, Request, Write};
use alloc::boxed::Box;
use jig_domain_core as core;
use jig_domain_tasks as tasks;
use skein_lib::{Env, Queue, ReplyTo, Token};

fn now(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, output: core::Now) {
    let mut requests = Queue::with_capacity(1);
    requests.push(core::Request::Now(Box::new(output)));
    crate::route::route_core_requests(domain, env, decision, requests);
}

fn pending_turn(domain: &mut Domain, env: &Env<Limits>) -> Token {
    use core::engine::{In, host as port};
    use jig_domain_link as host;
    let channel = port::Channel(Token::new(7));
    let run = Token::new(1);
    let attempt = Token::new(1);
    let hello = super::worker_hello(Box::new([host::Hosting { run, attempt, phase: host::Phase::Active }]));
    let _opened = crate::engine::step(&mut domain.engine, env, In::Host(channel, port::In::Hello { worker: 0, hello }));
    let pending = crate::engine::step(
        &mut domain.engine,
        env,
        In::Host(
            channel,
            port::In::Up(host::LinkUp::Turn {
                run,
                attempt,
                turn: host::Turn {
                    turn: 1,
                    spent: 1,
                    read: None,
                    opens_window: true,
                    refused: Box::new([]),
                    body: b"turn body".as_slice().into(),
                },
            }),
        ),
    );
    assert!(pending.is_empty(), "the engine keeps the turn for a stray waiting for adoption: {pending:?}");
    // The only retained payload is the first token in the engine's host namespace.
    Token::tagged(15, 1).unwrap()
}

fn keep_assignment(domain: &mut Domain, assignment: crate::Assignment) {
    let crate::Assignment { task, sections, saved, workstream, workspace, transcript, parts, answered, .. } =
        assignment;
    let transcript_bytes = crate::budget::transcript_bytes(&transcript, &parts);
    domain
        .assignment_parts
        .insert(
            task,
            crate::boundary::AssignmentParts { sections, saved, workstream, workspace, answered, transcript_bytes },
        )
        .unwrap();
}

#[test]
fn dropped_and_refused_turn_payloads_release_their_bodies() {
    for refused in [false, true] {
        let (mut domain, env) = turn_root();
        let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
        let token = pending_turn(&mut domain, &env);
        assert_eq!(domain.held_bytes(), 9);
        let output = if refused {
            core::host_work::HostWork::RefusedPayload {
                request: token,
                problem: tasks::Problem::new(Some(1), tasks::Refusal::Read),
            }
        } else {
            core::host_work::HostWork::DropPayload { payload: token }
        };
        let mut requests = Queue::uncapped();
        requests.push(core::Request::Now(Box::new(core::Now::Host(output))));
        crate::route::route_core_requests(&mut domain, &env, &mut decision, requests);
        assert_eq!(domain.held_bytes(), 0);
        domain.reclaim();
        assert_eq!(domain.held_bytes(), 0, "slot reclamation changes no body ownership");
    }
}

#[test]
fn prepared_sections_are_counted_until_the_assignment_is_dropped() {
    let (mut domain, env) = resume_fixture::root();
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    let mut assignment = agent_assignment(1);
    let task = assignment.task;
    let workspace = keep_run_workspace(&mut domain, task, Token::new(5), Box::new([]));
    assert_eq!(domain.held_bytes(), 0);
    assignment.brief = Box::new([jig_domain_brief::GatherPlaced::Core {
        kind: jig_domain_brief::Core::Task,
        text: b"completed section".as_slice().into(),
    }]);
    let claim = agent_claim(assignment, Box::new([workspace]), Box::new([]));
    crate::route::route_core_requests(&mut domain, &env, &mut decision, claim_requests(claim));
    assert_eq!(domain.held_bytes(), 17);
    now(&mut domain, &env, &mut decision, core::Now::DropAssignment { task });
    assert_eq!(domain.held_bytes(), 0);
}

#[test]
fn dropped_and_released_assignments_release_their_turns_and_sections_once() {
    for path in 0_u8..3 {
        let (mut domain, env) = resume_fixture::root();
        let mut assignment = held_assignment();
        assignment.transcript = Box::new([b"history".as_slice().into()]);
        assignment.parts = Box::new([jig_domain_link::KeptPart {
            attempt: 1,
            turn: 2,
            thread: 0,
            call: 0,
            kind: jig_domain_link::PartKind::Answer,
            body: b"parts".as_slice().into(),
        }]);
        let bytes = crate::budget::assignment_bytes(&assignment);
        assert_eq!(bytes, 17);
        domain.hold_bytes(bytes);
        let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
        let mut out = Queue::uncapped();
        match path {
            0 => {
                keep_assignment(&mut domain, assignment);
                now(&mut domain, &env, &mut decision, core::Now::DropAssignment { task: 1 });
                assert_eq!(domain.held_bytes(), 0);
            }
            1 => {
                crate::decision::carry_delivery(
                    &mut decision,
                    &env.limits.journal,
                    Delivery::Assigned { channel: Token::new(7), assignment },
                );
                assert_eq!(domain.held_bytes(), bytes, "a move into the decision changes nothing");
                crate::decision::accept_routed(
                    &mut domain.journal,
                    &mut domain.engine.core_mut().counters,
                    &env.limits.journal,
                    decision,
                    false,
                )
                .unwrap();
                crate::release(&mut domain, &env, &mut out);
                assert_eq!(domain.held_bytes(), 0);
                let Some(Request::Worker(crate::WorkerRequest::Deliver(Delivery::Assigned { .. }))) = out.pop() else {
                    panic!("released assignment")
                };
                crate::release(&mut domain, &env, &mut out);
                assert!(out.is_empty());
            }
            2 => {
                out.push(crate::boundary::delivery_output(Delivery::Assigned { channel: Token::new(7), assignment }));
                crate::domain::stage_now(&mut domain, &mut out);
                assert_eq!(domain.held_bytes(), bytes, "the journal door still owns the assignment");
                crate::release(&mut domain, &env, &mut out);
                assert_eq!(domain.held_bytes(), 0, "the door release pass also transfers ownership");
            }
            _ => unreachable!(),
        }
    }
}

#[test]
fn replacing_a_turn_write_releases_only_the_old_body_and_issue_releases_the_new_one() {
    let (mut domain, env) = resume_fixture::root();
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    let mut requests = Queue::with_capacity(2);
    for length in [5, 7] {
        let write = turn(1, length);
        let Write::Save(crate::Record::Core(row)) = write else { unreachable!() };
        requests.push(core::Request::Write(core::Write::Save(row)));
    }
    crate::route::route_core_requests(&mut domain, &env, &mut decision, requests);
    assert_eq!(domain.held_bytes(), 7);
    crate::decision::accept_routed(
        &mut domain.journal,
        &mut domain.engine.core_mut().counters,
        &env.limits.journal,
        decision,
        true,
    )
    .unwrap();
    assert_eq!(domain.held_bytes(), 7, "unsent journal write keeps its body charged");
    let mut out = Queue::uncapped();
    crate::release(&mut domain, &env, &mut out);
    assert_eq!(domain.held_bytes(), 0, "issue, before durability, transfers the body to the store");
    let Some(Request::Store(crate::StoreRequest::Commit { number, .. })) = out.pop() else { panic!("issued write") };
    crate::try_step(&mut domain, &env, Event::Store(crate::StoreInput::Committed { number, fill: 0 })).unwrap();
    assert_eq!(domain.held_bytes(), 0, "durability acknowledges metadata only");
}

// A real task in the child with its current proof, for accepted-turn callbacks
// that the fleet would ordinarily produce. Its bodies enter through the link.
fn turn_root() -> (Domain, Env<Limits>) {
    let (mut domain, env) = resume_fixture::root();
    let mut out = Queue::uncapped();
    let task_env = env.with(env.limits.tasks);
    for event in [
        tasks::Event::Restored,
        tasks::Event::OpenPeriod { reply_to: ReplyTo::new(Token::new(2)), project: 1, period: 1, budget: 100 },
        tasks::Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: ReplyTo::new(Token::new(3)),
            creator: tasks::Party::Deployment { project: 1 },
            batch: Box::new([tasks::New {
                recipe: None,
                recipes: None,
                symbols: Box::new([]),
                charter: None,
                charter_scope: tasks::CharterScope::Project,
                number: 1,
                project: 1,
                label: 0,
                flags: tasks::Flags::PLAIN,
                executor: tasks::Executor::Agent { charter: 1 },
                llm: None,
                spec: tasks::Spec {
                    job: None,
                    asks: false,
                    words: b"turn task".as_slice().into(),
                    parameters: Box::new([]),
                    inputs: Box::new([]),
                },
                contract: tasks::Contract::Report { words: 1 },
                deadline: tasks::Deadline::Named,
                authority: held_assignment().run.authority,
                numbers: tasks::Numbers { budget: 1, spent: 0, spent_below: 0, reserved: 0 },
                funder: tasks::Funder::Period { project: 1, period: 1 },
                dependencies: Box::new([]),
                holdings: Box::new([]),
                wake: tasks::WakePolicy::DEFAULT,
                recurring: None,
                tracked: None,
            }]),
        },
    ] {
        tasks::step(&mut domain.engine.core_mut().tasks, &task_env, event, &mut out);
        while out.pop().is_some() {}
    }
    assert!(domain.engine.core().tasks.task(1).is_some());
    domain
        .engine
        .core_mut()
        .proofs
        .insert(
            1,
            core::RunProof {
                kept_part: 0,
                worker: None,
                task: 1,
                attempt: 1,
                conversation: 1,
                endpoint: None,
                credentials: Box::new([]),
                accounts: Box::new([]),
                placement: Some(Token::new(7)),
                account_failure: None,
                account_terminal: false,
                window: None,
                crossed: false,
                host: jig_domain_fleet::HostKind::Worker,
                offered: None,
                outstanding: Box::new([]),
                turn: None,
                terminal: None,
            },
        )
        .unwrap();
    (domain, env)
}

#[test]
fn accepted_new_turns_move_the_charge_to_a_write_and_already_turns_release_it() {
    for accepted in [tasks::Accepted::New, tasks::Accepted::Already] {
        let (mut domain, env) = turn_root();
        let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
        let token = pending_turn(&mut domain, &env);
        assert_eq!(domain.engine.core().transcript_bytes(), 9, "the engine holds the body up to the write");
        let mut requests = Queue::uncapped();
        requests.push(core::Request::Now(Box::new(core::Now::Host(core::host_work::HostWork::AcceptedTurn {
            payload: token,
            task: 1,
            attempt: 1,
            turn: 1,
            accepted,
        }))));
        let mut routed = Queue::uncapped();
        core::engine::append(&mut domain.engine, &crate::limits::environment_core(&env), requests, &mut routed);
        assert_eq!(domain.engine.core().transcript_bytes(), 0, "the engine no longer owns the body");
        crate::route::route_engine_requests(&mut domain, &env, &mut decision, routed);
        let expected = if accepted == tasks::Accepted::New { 9 } else { 0 };
        assert_eq!(domain.held_bytes(), expected);
        crate::decision::accept_routed(
            &mut domain.journal,
            &mut domain.engine.core_mut().counters,
            &env.limits.journal,
            decision,
            true,
        )
        .unwrap();
        let mut out = Queue::uncapped();
        crate::release(&mut domain, &env, &mut out);
        assert_eq!(domain.held_bytes(), 0);
    }
}

#[test]
fn stray_and_stopping_worker_turns_release_their_bodies() {
    for stopping in [false, true] {
        let (mut domain, env) = resume_fixture::root();
        if stopping {
            crate::step(&mut domain, &env, Event::Stop);
        }
        crate::try_step(
            &mut domain,
            &env,
            Event::Worker(crate::WorkerInput::Link {
                channel: Token::new(7),
                link: crate::Link::Up {
                    up: jig_domain_host::LinkUp::Turn {
                        run: Token::new(99),
                        attempt: Token::new(99),
                        turn: jig_domain_host::Turn {
                            turn: 1,
                            spent: 1,
                            read: None,
                            opens_window: true,
                            refused: Box::new([]),
                            body: b"stray turn".as_slice().into(),
                        },
                    },
                    parts: crate::Parts::none(),
                },
            }),
        )
        .unwrap();
        for _ in 0_u32..4 {
            crate::step(&mut domain, &env, Event::Resume);
        }
        assert_eq!(domain.held_bytes(), 0, "fleet drops stray bodies, including while stopping");
    }
}
