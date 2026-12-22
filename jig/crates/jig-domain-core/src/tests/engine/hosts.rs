//! Hosts send records and receive held decisions through the engine's port.

mod admission;
mod entrance;
mod loaded_notes;
mod request_context;
mod run_calls;
use super::{environment, fixtures};
use crate::engine::application;
use crate::engine::{host::Assemble, hosts::HostWork};
use crate::test_access;
use crate::{
    CoreEvent, CoreRecord, Limits, Output, Record, SettledAnswer, SettledCall, Timer,
    engine::{
        self, Admit, Class, Engine, Event, Peer, Request, Resume,
        host::{self, Assembled, Channel, Down, Hosting, Job, RelaySource, SettingsFacts},
    },
    tests::{
        self,
        runs::{briefs, run_choice},
    },
};
use core::hash::{BuildHasher, BuildHasherDefault};
use jig_domain_accounts as accounts;
use jig_domain_contract::{Connector, Up, ops, parts};
use jig_domain_fleet as fleet;
use jig_domain_link as link;
use jig_domain_tasks as tasks;
use skein_lib::{Duration, Env, Journal, Queue, ReplyTo, Time, Token, Wall};
use std::hash::DefaultHasher;

const FIRST: Channel = Channel(Token::new(7));
const SECOND: Channel = Channel(Token::new(8));
pub(super) const RUN: Token = Token::new(2);
const WORKSPACE: Connector = Connector(1);
const JOB: link::JobBound =
    link::JobBound { kind: link::JobKind(9), spec: 20, result: 20, deadline: Duration::from_secs(2) };

fn fresh(jobs: Box<[link::JobBound]>) -> (Engine, Env<Limits>) {
    let mut env = environment();
    env.limits.fleet.workers = 2;
    env.limits.fleet.slots = 2;
    let mut config = tests::config(41);
    config.jobs = jobs;
    let declarations = tests::empty_declarations(&config);
    let mut engine = Engine::new(config, &declarations, &env.limits).unwrap();
    fixtures::open_core(&mut engine.core, &env);
    (engine, env)
}

fn step(engine: &mut Engine, env: &Env<Limits>, input: Event) -> Queue<Request> {
    let mut out = Queue::uncapped();
    engine::step(engine, env, input, &mut out);
    out
}

fn host(engine: &mut Engine, env: &Env<Limits>, channel: Channel, input: host::In) -> Queue<Request> {
    step(engine, env, Event::Host(channel, input))
}

fn hello(engine: &mut Engine, env: &Env<Limits>, channel: Channel, worker: u32, jobs: Box<[link::JobBound]>) {
    let out = host(
        engine,
        env,
        channel,
        host::In::Hello {
            worker,
            hello: link::Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs,
                bounds: fixtures::bounds(),
                slots: 1,
                stop_bound: Duration::ZERO,
                workstreams: Box::new([]),
                hosting: Box::new([]),
            },
        },
    );
    for output in &out {
        if let Request::Held(Peer::Host(_, Down::Refuse { .. })) = output {
            panic!("fixture host: {out:?}");
        }
    }
}

fn place(engine: &mut Engine, env: &Env<Limits>) -> Queue<Request> {
    let requests = crate::routing::resume_fleet(&mut engine.core, env);
    let mut out = Queue::uncapped();
    engine::hosts::emit(&mut engine.core, env, requests, &mut out);
    out
}

#[test]
fn admission_names_the_workers_position_channel_and_reply_bound() {
    let (mut engine, env) = fresh(Box::new([]));
    let mut bounds = fixtures::bounds();
    bounds.reply_bytes = Some(4096);
    let out = host(
        &mut engine,
        &env,
        FIRST,
        host::In::Hello {
            worker: 0,
            hello: link::Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::new([]),
                bounds,
                slots: 1,
                stop_bound: Duration::ZERO,
                workstreams: Box::new([]),
                hosting: Box::new([]),
            },
        },
    )
    .into_boxed();
    let [Request::Held(Peer::Host(channel, Down::Link(link::LinkDown::Sources { .. }, Some(admission))))] =
        out.as_ref()
    else {
        panic!("admitted worker: {out:?}");
    };
    assert_eq!((*channel, admission.worker, admission.reply_bound), (FIRST, 0, Some(4096)));
}

#[test]
fn a_hello_keeps_its_configured_worker_position_while_position_zero_is_occupied() {
    let (mut engine, env) = fresh(Box::new([]));
    hello(&mut engine, &env, SECOND, 0, Box::new([]));
    hello(&mut engine, &env, FIRST, 1, Box::new([]));
    let view = first_view(&engine).expect("position one joins");
    assert_eq!((view.worker, view.connected), (Some(1), true), "its configured position, not the first free one");
}

#[test]
fn hello_mismatch_and_loss_reach_the_worker_position() {
    let (mut engine, env) = fresh(Box::new([]));
    hello(&mut engine, &env, FIRST, 0, Box::new([]));
    let view = first_view(&engine).expect("hello admits the worker");
    assert_eq!((view.worker, view.slots, view.connected, view.draining), (Some(0), 1, true, false));
    host(&mut engine, &env, FIRST, host::In::Mismatch);
    assert!(first_view(&engine).expect("known worker").draining);
    host(&mut engine, &env, FIRST, host::In::Lost);
    if let Some(view) = first_view(&engine) {
        assert!(!view.connected);
    }
}

#[expect(clippy::manual_find, reason = "step tests use loops without closures")]
fn first_view(engine: &Engine) -> Option<fleet::HostView> {
    for view in test_access::core(engine).fleet.host_views().into_boxed() {
        if view.channel == FIRST.0 {
            return Some(view);
        }
    }
    None
}

fn committed_claim(guide_limit: u32) -> (Engine, Env<Limits>, Assembled) {
    committed_claim_with_entrance(guide_limit, false)
}

fn committed_claim_with_entrance(guide_limit: u32, judges_entrances: bool) -> (Engine, Env<Limits>, Assembled) {
    committed_claim_with_calls(guide_limit, judges_entrances, tests::limits().fleet.calls)
}

fn committed_claim_with_calls(
    guide_limit: u32,
    judges_entrances: bool,
    calls: u32,
) -> (Engine, Env<Limits>, Assembled) {
    let planner = [WORKSPACE.0];
    let serving: &[u16] = if guide_limit == 0 { &[] } else { &planner };
    let configure = if judges_entrances {
        |_: &mut crate::Config, declarations: &mut [jig_domain_contract::Declaration]| {
            declarations[0].judges_entrances = true;
        }
    } else {
        |_: &mut crate::Config, _: &mut [jig_domain_contract::Declaration]| {}
    };
    let (core, mut limits) = tests::tree_core_with_declarations(
        Box::new([]),
        Box::new([]),
        &[],
        &[],
        serving,
        tests::limits().brief,
        configure,
    );
    limits.fleet.calls = calls;
    let core = tests::make_tree_in(core, &limits);
    let (engine, env, claimed) = claim(core, &limits, guide_limit);
    let crate::ClaimedRun::Agent { assignment, kinds, version, .. } = claimed.run else { panic!("an agent claim") };
    (engine, env, Assembled::Run { assignment, workstream: RUN.raw(), kinds, version })
}

fn claim(mut core: crate::Core, limits: &Limits, guide_limit: u32) -> (Engine, Env<Limits>, crate::Claimed) {
    core.fleet = run_choice::placement_fleet(&core, limits);
    run_choice::account(&mut core, limits, accounts::Event::Want);
    run_choice::granted(&mut core, limits, 1);
    let env = Env { now: Time::from_nanos(17), wall: Wall::EPOCH, limits: *limits };
    let mut engine = Engine::from_core(core);
    hello(&mut engine, &env, FIRST, 0, Box::new([]));
    host(&mut engine, &env, FIRST, host::In::Up(link::LinkUp::Logins { logins: Box::new([]) }));
    let mut outputs = briefs::finish_index(&mut engine, &env, RUN.raw());
    if guide_limit != 0 {
        let task = RUN.raw();
        let part = Token::new(10);
        let planned = step(
            &mut engine,
            &env,
            Event::Connector(
                WORKSPACE,
                Up::Parts(parts::Up::Planned {
                    task,
                    sections: Box::new([]),
                    workspace: parts::Workspace::Items(parts::Items {
                        optional: Box::new([]),
                        token: part,
                        size: 0,
                        writes: Box::new([]),
                        holds: Box::new([]),
                        credentials: Box::new([]),
                        guide_limit,
                    }),
                }),
            ),
        );
        let mut claim = None;
        for output in &planned {
            if let Request::Ask(WORKSPACE, jig_domain_contract::Ask::Parts(parts::Ask::Claim { request, .. })) = output
            {
                assert!(claim.replace(*request).is_none(), "one workspace claim");
            }
        }
        let request = claim.expect("the preparation asks for its workspace");
        outputs = step(
            &mut engine,
            &env,
            Event::Connector(WORKSPACE, Up::Parts(parts::Up::Claim { request, part, taken: true })),
        )
        .into_boxed();
    }
    let mut journal = Journal::uncapped(32, 0);
    let mut decision = journal.decide();
    for out in outputs {
        match out {
            Request::AskApplication(_) => unreachable!("this fixture does not judge party acts"),
            Request::Write(write) => decision.push_write(write),
            Request::Held(Peer::Hosting(Assemble::Claimed(claimed))) => {
                decision.push_held(claimed);
            }
            Request::Ask(..) | Request::AskDecided(..) | Request::Held(_) | Request::Now(_) => {}
        }
    }
    journal.accept(decision);
    let mut released = Queue::uncapped();
    journal.release(&mut released);
    assert!(released.is_empty(), "the claim is still held");
    let commit = journal.commit().expect("the claim has writes");
    journal.committed(commit.number);
    journal.release(&mut released);
    let claimed = released.pop().expect("the durable claim is released");
    assert_eq!(claimed.task, RUN.raw());
    (engine, env, *claimed)
}

pub(super) fn assigned() -> (Engine, Env<Limits>, Token) {
    assigned_with_guides(0)
}

fn assigned_with_guides(guide_limit: u32) -> (Engine, Env<Limits>, Token) {
    let (engine, env, assembled) = committed_claim(guide_limit);
    assign(engine, env, assembled)
}

fn assign(mut engine: Engine, env: Env<Limits>, assembled: Assembled) -> (Engine, Env<Limits>, Token) {
    let Assembled::Run { assignment, .. } = &assembled else { panic!("an agent claim") };
    let attempt = Token::new(assignment.attempt);
    let hash = BuildHasherDefault::<DefaultHasher>::default();
    let expected = hash.hash_one(assignment);
    let out = step(&mut engine, &env, Event::Hosting(Hosting::Assembled(assembled)));
    let following = place(&mut engine, &env);
    for output in out.iter().chain(&following) {
        if let Request::Held(Peer::Host(FIRST, Down::Assign(actual))) = output {
            assert_eq!(hash.hash_one(actual), expected, "the assignment is unchanged");
            return (engine, env, attempt);
        }
    }
    panic!("the fleet offers the held assignment");
}

#[test]
fn a_due_advance_appends_the_waiting_placement_through_the_host_port() {
    fn waiting() -> (Engine, Env<Limits>, Queue<Request>) {
        let (mut engine, env, assembled) = committed_claim(0);
        let out = step(&mut engine, &env, Event::Hosting(Hosting::Assembled(assembled)));
        assert!(test_access::core(&engine).fleet.ready_to_resume(true), "the durable claim awaits placement");
        (engine, env, out)
    }

    let (mut direct, env, mut expected) = waiting();
    let following = place(&mut direct, &env);
    let previous = expected.len();
    for out in following.into_boxed() {
        expected.push(out);
    }
    assert!(expected.len() > previous, "the placement appends a host assignment");

    let (mut engine, env, mut out) = waiting();
    for admit in [Admit::All, Admit::Finishing] {
        assert_eq!(engine::due(&engine, env.now, env.wall, admit), Some(Timer::Advance));
        assert_eq!(engine::next_deadline(&engine, env.now, env.wall, admit), Some(env.now));
    }
    engine::fire(&mut engine, &env, Timer::Advance, &mut out);
    let hash = BuildHasherDefault::<DefaultHasher>::default();
    assert_eq!(hash.hash_one(&out), hash.hash_one(&expected), "the same placement appends in order");
    assert_eq!(hash.hash_one(test_access::core(&engine)), hash.hash_one(test_access::core(&direct)));
}

#[test]
fn a_claimed_review_names_its_requester_executor_and_contract() {
    let (mut core, limits) = tests::tree_core();
    let parent = tests::new_row(&core, 1, tasks::Funder::Period { project: 1, period: 1 }, None);
    let mut review = tests::new_row(&core, RUN.raw(), tasks::Funder::Task(1), None);
    let contract = tasks::Contract::Verdict {
        choices: Box::new([tasks::Verdict { code: 7, words: 32, followups: 0, fields: Box::new([]) }]),
    };
    review.contract = contract.clone();
    fixtures::make_batch(&mut core, &limits, tasks::Party::Person(1), Box::new([parent]));
    fixtures::make_batch(&mut core, &limits, tasks::Party::Task(1), Box::new([review]));

    let (_, _, claimed) = claim(core, &limits, 0);
    assert_eq!(claimed.project, 1);
    assert_eq!(claimed.requester, tasks::Party::Task(1));
    let crate::ClaimedRun::Agent { assignment, .. } = claimed.run else { panic!("agent review claim") };
    assert_eq!(assignment.charter, 1);
    assert_eq!(assignment.run.contract, contract);
}

#[test]
fn a_committed_claim_leaves_as_the_same_assignment() {
    assigned();
}

#[test]
fn a_refused_assembly_settles_without_placing_the_attempt() {
    const REASON: &[u8] = b"the assignment cannot include every required section";
    let (mut engine, env, assembled) = committed_claim(0);
    let Assembled::Run { assignment, .. } = assembled else { panic!("a durable agent claim") };
    let task = RUN.raw();
    let attempt = assignment.attempt;
    let spent = engine.core.tasks.task(task).expect("claimed task").numbers.spent;
    let refusal = Assembled::Refused { task, attempt, reason: REASON.into() };
    let out = step(&mut engine, &env, Event::Hosting(Hosting::Assembled(refusal)));

    let (terminal, row) = refusal_writes(&out, task);
    assert_eq!((terminal.task, terminal.attempt, terminal.cumulative), (task, attempt, 0));
    assert_eq!(terminal.end, tasks::End::FailedWithReason { class: tasks::Class::Permanent, reason: REASON.into() });
    assert_eq!((row.last_answer(), row.numbers.spent), (Some(attempt), spent));
    assert_eq!(
        row.retry_notice(),
        Some(&tasks::RetryNotice::Failed {
            class: tasks::Class::Permanent,
            count: 1,
            allowance: env.limits.tasks.retries.permanent.retries,
            reason: Some(REASON.into()),
        })
    );
    let placed = place(&mut engine, &env);
    let acknowledged = step(&mut engine, &env, Event::Resume(resume_from(&out)));
    for request in out.iter().chain(&placed).chain(&acknowledged) {
        match request {
            Request::Held(peer) | Request::Now(peer) => match peer {
                Peer::Host(..) => unreachable!("the refusal sends nothing to a worker: {request:?}"),
                Peer::Party(_)
                | Peer::Store(_)
                | Peer::Connector(..)
                | Peer::Hosting(_)
                | Peer::Application(_)
                | Peer::Resume(_)
                | Peer::Account(_) => {}
            },
            Request::Write(_) | Request::Ask(..) | Request::AskApplication(_) | Request::AskDecided(..) => {}
        }
    }
    assert!(engine.core.fleet.attempt_views().is_empty(), "the claim did not enter the fleet");
}

fn refusal_writes(out: &Queue<Request>, task: u64) -> (&crate::TerminalRecord, &tasks::TaskRecord) {
    let mut terminal = None;
    let mut live = None;
    for request in out {
        match request {
            Request::Write(crate::Write::Save(Record::Core(CoreRecord::Terminal(row)))) => {
                terminal = terminal.or(Some(row));
            }
            Request::Write(crate::Write::Save(Record::Tasks(tasks::Stored::Live(row)))) => {
                if row.number == task {
                    live = live.or(Some(row.as_ref()));
                }
            }
            Request::Write(
                crate::Write::Save(
                    Record::Core(
                        CoreRecord::Settings(_)
                        | CoreRecord::Deployment(_)
                        | CoreRecord::RunProof(_)
                        | CoreRecord::Part(_)
                        | CoreRecord::Call(_)
                        | CoreRecord::Projection(_)
                        | CoreRecord::Turn(_)
                        | CoreRecord::ProposalDecision(_)
                        | CoreRecord::EscalationDecision(_),
                    )
                    | Record::Tasks(
                        tasks::Stored::Timeline(_)
                        | tasks::Stored::Summary(_)
                        | tasks::Stored::Retention(_)
                        | tasks::Stored::PlacedHold(_)
                        | tasks::Stored::Update(_)
                        | tasks::Stored::Result(_)
                        | tasks::Stored::EndedByParty(_)
                        | tasks::Stored::EndedByProject(_)
                        | tasks::Stored::EndedDelegate(_)
                        | tasks::Stored::Delegate(_)
                        | tasks::Stored::Activity(_)
                        | tasks::Stored::Attempt(_)
                        | tasks::Stored::Hold(_)
                        | tasks::Stored::PersonProposal(_)
                        | tasks::Stored::DecidedProposal(_)
                        | tasks::Stored::ClosedLedger(_)
                        | tasks::Stored::History(_)
                        | tasks::Stored::Work(_)
                        | tasks::Stored::LiveCold { .. }
                        | tasks::Stored::Ended(_)
                        | tasks::Stored::Stub(_)
                        | tasks::Stored::Ledger(_)
                        | tasks::Stored::Writer(_)
                        | tasks::Stored::Pool(_)
                        | tasks::Stored::EndedWorkByProject(_)
                        | tasks::Stored::EndedTrackedByProject(_),
                    )
                    | Record::People(_)
                    | Record::Notes(_)
                    | Record::Accounts(_),
                )
                | crate::Write::Output { .. }
                | crate::Write::DropTranscript { .. }
                | crate::Write::DropHistory { .. }
                | crate::Write::CopySettingsRevision(_)
                | crate::Write::Erase(_)
                | crate::Write::Wires,
            )
            | Request::Ask(..)
            | Request::AskApplication(_)
            | Request::AskDecided(..)
            | Request::Held(_)
            | Request::Now(_) => {}
        }
    }
    (
        terminal.expect("the refusal writes the claim's terminal"),
        live.expect("the refusal writes the task's settled state"),
    )
}

#[test]
fn a_busy_job_is_offered_on_another_channel_with_its_workspace() {
    let (mut engine, env) = fresh(Box::new([JOB]));
    hello(&mut engine, &env, FIRST, 0, Box::new([JOB]));
    hello(&mut engine, &env, SECOND, 1, Box::new([JOB]));
    let job = Job {
        task: RUN.raw(),
        attempt: 3,
        workstream: 1,
        kind: JOB.kind,
        spec: b"work".as_slice().into(),
        deadline: JOB.deadline,
        result: JOB.result,
        grants: Box::new([]),
        workspace: Some(b"items".as_slice().into()),
    };
    let out = step(&mut engine, &env, Event::Hosting(Hosting::Assembled(Assembled::Job(Box::new(job.clone())))));
    let initial = place(&mut engine, &env);
    let first = check_job(&out, &initial, &job);
    let out = host(
        &mut engine,
        &env,
        first,
        job_answer(Token::new(job.attempt), link::JobEnding::Refused(link::JobRefusal::Busy)),
    );
    let retry = place(&mut engine, &env);
    let second = check_job(&out, &retry, &job);
    assert_ne!(first, second, "the retry must not use the refusing host");
}

fn check_job(out: &Queue<Request>, following: &Queue<Request>, expected: &Job) -> Channel {
    for out in out.iter().chain(following) {
        if let Request::Held(Peer::Host(channel, Down::AssignJob(job))) = out {
            assert_eq!(job.as_ref(), expected, "the complete job is retained across offers");
            return *channel;
        }
    }
    panic!("a held job offer: {out:?} {following:?}");
}

const TURN_BODY: &[u8] = b"turn body";
const PART_BODY: &[u8] = b"part body";

fn turn(attempt: Token) -> host::In {
    numbered_turn(attempt, 1, None)
}

fn numbered_turn(attempt: Token, number: u32, read: Option<Token>) -> host::In {
    host::In::Up(link::LinkUp::Turn {
        run: RUN,
        attempt,
        turn: link::Turn {
            turn: number,
            opens_window: true,
            spent: u64::from(number),
            read,
            body: TURN_BODY.into(),
            refused: Box::new([]),
        },
    })
}

fn part(attempt: Token, number: u32) -> host::In {
    host::In::Up(link::LinkUp::Part {
        run: RUN,
        attempt,
        part: link::Part { number, turn: 2, thread: 0, call: 0, kind: link::PartKind::Answer, body: PART_BODY.into() },
    })
}

fn resume_from(out: &Queue<Request>) -> Resume {
    for out in out {
        if let Request::Held(Peer::Resume(resume)) = out {
            return *resume;
        }
    }
    panic!("a held continuation: {out:?}");
}

fn stray() -> (Engine, Env<Limits>, crate::Assignment) {
    let (mut engine, env, assembled) = committed_claim(0);
    let Assembled::Run { assignment, .. } = assembled else { panic!("a durable claim") };
    let attempt = Token::new(assignment.attempt);
    // The fleet has restarted; its worker lists the durable claim before adoption.
    engine.core.fleet = run_choice::placement_fleet(test_access::core(&engine), &env.limits);
    let hello_out = host(
        &mut engine,
        &env,
        FIRST,
        host::In::Hello {
            worker: 0,
            hello: link::Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::new([]),
                bounds: fixtures::bounds(),
                slots: 1,
                stop_bound: Duration::ZERO,
                workstreams: Box::new([]),
                hosting: Box::new([link::Hosting { run: RUN, attempt, phase: link::Phase::Active }]),
            },
        },
    );
    let attempts = test_access::core(&engine).fleet.attempt_views().into_boxed();
    let [reported] = attempts.as_ref() else { panic!("the worker lists one stray: {hello_out:?} {attempts:?}") };
    assert_eq!((reported.run, reported.attempt, reported.state), (RUN, attempt, fleet::AttemptState::Stray));
    (engine, env, *assignment)
}

#[test]
fn a_turn_writes_its_body_before_its_held_acknowledgement() {
    let (mut engine, env, attempt) = assigned();
    let before = test_access::core(&engine).transcript_bytes();
    let out = host(&mut engine, &env, FIRST, turn(attempt));
    let mut journal = Journal::uncapped(32, 0);
    let mut decision = journal.decide();
    let mut saw_turn = false;
    for output in out.into_boxed() {
        match output {
            Request::AskApplication(_) => unreachable!("this fixture does not judge party acts"),
            Request::Write(write) => {
                if let crate::Write::Save(Record::Core(CoreRecord::Turn(row))) = &write {
                    assert_eq!((row.transcript.as_ref(), row.turn), (TURN_BODY, 1));
                    saw_turn = true;
                }
                decision.push_write(write);
            }
            Request::Held(Peer::Resume(resume)) => decision.push_held(resume),
            Request::Held(Peer::Host(_, Down::Link(link::LinkDown::TurnKept { .. }, _)))
            | Request::Now(Peer::Host(_, Down::Link(link::LinkDown::TurnKept { .. }, _))) => {
                panic!("the turn acknowledgement follows durability");
            }
            Request::Ask(..) | Request::AskDecided(..) | Request::Held(_) | Request::Now(_) => {}
        }
    }
    assert!(saw_turn, "the live turn and its body reach the write in the input decision");
    assert_eq!(test_access::core(&engine).transcript_bytes(), before, "the body has left in the write");
    journal.accept(decision);
    let mut released = Queue::uncapped();
    journal.release(&mut released);
    assert!(released.is_empty(), "the turn is not durable yet");
    let commit = journal.commit().expect("the turn has writes");
    journal.committed(commit.number);
    journal.release(&mut released);
    let resume = released.pop().expect("commit releases the turn acknowledgement continuation");
    let ack = step(&mut engine, &env, Event::Resume(resume));
    for output in &ack {
        if let Request::Held(Peer::Host(
            FIRST,
            Down::Link(link::LinkDown::TurnKept { run: RUN, attempt: kept, turn: 1 }, _),
        )) = output
        {
            assert_eq!(*kept, attempt);
            return;
        }
    }
    panic!("held turn acknowledgement: {ack:?}");
}

fn adopt(engine: &mut Engine, env: &Env<Limits>, assignment: crate::Assignment) -> Queue<Request> {
    let mut out = Queue::uncapped();
    tests::step_core_for_test(
        engine,
        env,
        CoreEvent::Fleet(fleet::Event::Adopt {
            reply_to: ReplyTo::new(RUN),
            run: RUN,
            attempt: Token::new(assignment.attempt),
            worker: Some(0),
            kept: 0,
            kept_part: 0,
            job: None,
            kept_output: 0,
            kind: fleet::HostKind::Worker,
            worked: false,
            holds: Box::new([]),
            grants: assignment.grants,
        }),
        &mut out,
    );
    out
}

fn stray_with_turn_and_part() -> (Engine, Env<Limits>, crate::Assignment, u64) {
    let (mut engine, env, assignment) = stray();
    let attempt = Token::new(assignment.attempt);
    let before = test_access::core(&engine).transcript_bytes();
    for input in [turn(attempt), part(attempt, 1)] {
        let held = host(&mut engine, &env, FIRST, input);
        assert!(held.is_empty(), "a stray piece awaits adoption: {held:?}");
    }
    (engine, env, assignment, before)
}

#[test]
fn adoption_moves_a_strays_turn_and_part_into_writes() {
    let (mut engine, env, assignment, before) = stray_with_turn_and_part();
    let attempt = Token::new(assignment.attempt);
    let part_bytes = skein_lib::length::len_u64(PART_BODY.len());
    let turn_bytes = skein_lib::length::len_u64(TURN_BODY.len());
    assert_eq!(test_access::core(&engine).transcript_bytes(), before + turn_bytes + part_bytes);
    adopt(&mut engine, &env, assignment);
    let turn_out = place(&mut engine, &env);
    let mut turn_saved = None;
    for output in &turn_out {
        if let Request::Write(crate::Write::Save(Record::Core(CoreRecord::Turn(row)))) = output {
            turn_saved = Some(row.transcript.as_ref());
        }
    }
    assert_eq!(turn_saved, Some(TURN_BODY), "adoption hands the turn on: {turn_out:?}");
    assert_eq!(test_access::core(&engine).transcript_bytes(), before + part_bytes, "only the stray part is still held");
    let part_out = place(&mut engine, &env);
    let mut part_saved = None;
    for output in &part_out {
        if let Request::Write(crate::Write::Save(Record::Core(CoreRecord::Part(row)))) = output {
            part_saved = Some(row.body.as_ref());
        }
    }
    assert_eq!(part_saved, Some(PART_BODY), "adoption hands the part on: {part_out:?}");
    assert_eq!(test_access::core(&engine).fleet.transcript_bytes(), 0, "the fleet has handed both bodies on");
    assert_eq!(
        test_access::core(&engine).transcript_bytes(),
        before + part_bytes,
        "only the saved resume part counts now"
    );
    step(&mut engine, &env, Event::Resume(resume_from(&turn_out)));
    step(&mut engine, &env, Event::Resume(resume_from(&part_out)));
    host(&mut engine, &env, FIRST, numbered_turn(attempt, 2, None));
    assert_eq!(
        test_access::core(&engine).transcript_bytes(),
        before,
        "the following admitted turn retires the saved part"
    );
}

#[test]
fn fencing_a_stray_releases_its_turn_and_part_without_writes() {
    let (mut engine, env, assignment, before) = stray_with_turn_and_part();
    let attempt = Token::new(assignment.attempt);
    let bytes = skein_lib::length::len_u64(TURN_BODY.len() + PART_BODY.len());
    assert_eq!(test_access::core(&engine).transcript_bytes(), before + bytes);
    let mut fenced = Queue::uncapped();
    tests::step_core_for_test(
        &mut engine,
        &env,
        CoreEvent::Fleet(fleet::Event::Cancel { run: RUN, attempt }),
        &mut fenced,
    );
    let turn = place(&mut engine, &env);
    let part = place(&mut engine, &env);
    for out in [&fenced, &turn, &part] {
        no_piece_writes(out);
    }
    assert_eq!(test_access::core(&engine).transcript_bytes(), before, "the fence released both bodies");
}

fn no_piece_writes(out: &Queue<Request>) {
    for output in out {
        if let Request::Write(crate::Write::Save(Record::Core(CoreRecord::Turn(_) | CoreRecord::Part(_)))) = output {
            panic!("a discarded piece cannot reach a write: {output:?}");
        }
    }
}

#[test]
fn read_task_and_stop_refusals_return_busy_without_retaining_turns() {
    for (number, read, stopping) in [(1, Some(Token::new(99)), false), (2, None, false), (1, None, true)] {
        let (mut engine, env, attempt) = assigned();
        if stopping {
            step(&mut engine, &env, Event::Application(application::In::Stopping));
        }
        let before = test_access::core(&engine).transcript_bytes();
        let out = host(&mut engine, &env, FIRST, numbered_turn(attempt, number, read));
        let mut busy = None;
        for output in &out {
            if let Request::Held(Peer::Host(FIRST, Down::TurnBusy { run: RUN, attempt, turn })) = output {
                busy = Some((*attempt, *turn));
            }
        }
        assert_eq!(busy, Some((attempt, number)), "the refused turn gets busy: {out:?}");
        no_piece_writes(&out);
        assert_eq!(test_access::core(&engine).transcript_bytes(), before, "no refused body was retained");
        assert_eq!(test_access::core(&engine).fleet.turns(), 0, "busy releases the admission");
    }
}

fn run_answer(attempt: Token, ending: link::Ending, spent: u64, end: Option<tasks::End>) -> host::Ended {
    host::Ended {
        run: RUN,
        attempt,
        answer: host::Answer::Run(Box::new(link::RunAnswer {
            bound: None,
            cut: Box::new([]),
            read: None,
            refused: Box::new([]),
            turns: 0,
            spent,
            ending,
        })),
        end,
        saved: None,
        invalid_saved: false,
        invalid: false,
        part: None,
        stopped: tasks::RunStop::empty(),
    }
}

fn job_answer(attempt: Token, ending: link::JobEnding) -> host::In {
    host::In::Ended(Box::new(host::Ended {
        run: RUN,
        attempt,
        answer: host::Answer::Job(Box::new(ending)),
        end: None,
        saved: None,
        invalid_saved: false,
        invalid: false,
        part: None,
        stopped: tasks::RunStop::empty(),
    }))
}

fn work() -> link::Work {
    link::Work { left: None, saved: None }
}

fn finished(attempt: Token, spent: u64, result: tasks::TaskResult) -> host::Ended {
    run_answer(
        attempt,
        link::Ending::Ended { outcome: b"wire outcome".as_slice().into(), work: work() },
        spent,
        Some(tasks::End::Finished { result, cancel_delegates: false }),
    )
}

fn recorded(engine: &Engine) -> &crate::TerminalRecord {
    test_access::core(engine)
        .runs
        .proof(RUN.raw())
        .expect("claimed attempt")
        .terminal
        .as_ref()
        .expect("recorded terminal")
}

fn ended_task(out: &Queue<Request>) -> &tasks::TaskRecord {
    for output in out {
        if let Request::Write(crate::Write::Save(Record::Tasks(tasks::Stored::Ended(row)))) = output
            && row.number == RUN.raw()
        {
            return row;
        }
    }
    panic!("the task's durable end: {out:?}");
}

#[test]
fn a_finished_run_uses_its_decoded_result_and_acknowledges_after_commit() {
    let (mut engine, env, attempt) = assigned();
    let result = tasks::TaskResult::Report { raised: Box::new([]), words: b"decoded result".as_slice().into() };
    let before = test_access::core(&engine).tasks.task(RUN.raw()).unwrap().numbers.spent;
    let out = host(&mut engine, &env, FIRST, host::In::Ended(Box::new(finished(attempt, 3, result.clone()))));
    let task = ended_task(&out);
    assert_eq!(task.numbers.spent, before + 3);
    assert_eq!(task.phase, tasks::Phase::Ended(tasks::Ending::Done(result)));
    let mut journal = Journal::uncapped(32, 0);
    let mut decision = journal.decide();
    for output in out.into_boxed() {
        #[expect(clippy::wildcard_enum_match_arm, reason = "the journal fixture needs only writes and host outcomes")]
        match output {
            Request::Write(write) => decision.push_write(write),
            Request::Held(Peer::Resume(resume)) => decision.push_held(resume),
            Request::Now(Peer::Host(..)) | Request::Held(Peer::Host(..)) => panic!("no host reply before commit"),
            _ => {}
        }
    }
    journal.accept(decision);
    let mut released = Queue::uncapped();
    journal.release(&mut released);
    assert!(released.is_empty());
    let commit = journal.commit().expect("terminal commits");
    journal.committed(commit.number);
    journal.release(&mut released);
    let resume = released.pop().expect("durable terminal resumes");
    let ack = step(&mut engine, &env, Event::Resume(resume));
    assert!(step(&mut engine, &env, Event::Resume(resume)).is_empty(), "the terminal acknowledges only once");
    assert!(test_access::core(&engine).inspection_flight(0).is_none(), "the acknowledgement flight ended");
    for output in &ack {
        if let Request::Held(Peer::Host(
            FIRST,
            Down::Link(link::LinkDown::Acknowledge { run: RUN, attempt: found }, _),
        )) = output
        {
            assert_eq!(*found, attempt);
            return;
        }
    }
    panic!("held terminal acknowledgement: {ack:?}");
}

fn proof_drops(out: &Queue<Request>) -> skein_lib::List<(u64, u64)> {
    let mut dropped = skein_lib::List::with_capacity(1);
    for output in out {
        if let Request::Now(Peer::Hosting(Assemble::ProofDropped { task, attempt })) = output {
            dropped.push((*task, *attempt)).expect("no duplicate proof drop");
        }
    }
    dropped
}

#[test]
fn a_run_finishing_with_a_result_drops_its_proof_once() {
    let (mut engine, env, attempt) = assigned();
    let result = tasks::TaskResult::Report { raised: Box::new([]), words: b"decoded result".as_slice().into() };
    let out = host(&mut engine, &env, FIRST, host::In::Ended(Box::new(finished(attempt, 0, result))));
    assert_eq!(proof_drops(&out).as_slice(), &[(RUN.raw(), attempt.raw())]);
    let ack = step(&mut engine, &env, Event::Resume(resume_from(&out)));
    assert!(proof_drops(&ack).is_empty());
}

#[test]
fn cancelling_a_task_with_a_live_run_drops_its_proof_once() {
    let (mut engine, env, attempt) = assigned();
    let task = RUN.raw();
    let mut out = Queue::uncapped();
    tests::step_core_for_test(
        &mut engine,
        &env,
        CoreEvent::Tasks(tasks::Event::Cancel {
            reply_to: ReplyTo::new(Token::new(77)),
            by: tasks::Party::Person(1),
            operation: tasks::Cancel { task, reason: b"cancel the run".as_slice().into(), grace: None, message: None },
        }),
        &mut out,
    );
    assert!(proof_drops(&out).is_empty(), "the proof is still needed for the stop's answer");
    let cancel = step(&mut engine, &env, Event::Resume(resume_from(&out)));
    let mut stopped = None;
    for output in &cancel {
        if let Request::Held(Peer::Host(FIRST, Down::Link(link::LinkDown::Cancel { run: RUN, attempt }, _))) = output {
            assert!(stopped.replace(*attempt).is_none(), "one stop for the live run");
        }
    }
    assert_eq!(stopped, Some(attempt), "the assigned run is stopped");
    assert!(proof_drops(&cancel).is_empty());
    let ended = run_answer(attempt, link::Ending::Parked { work: work() }, 0, None);
    let out = host(&mut engine, &env, FIRST, host::In::Ended(Box::new(ended)));
    assert_eq!(proof_drops(&out).as_slice(), &[(task, attempt.raw())]);
    let ack = step(&mut engine, &env, Event::Resume(resume_from(&out)));
    assert!(proof_drops(&ack).is_empty());
}

#[test]
fn a_failed_run_uses_the_default_end_unless_the_application_read_it() {
    let failure = tasks::End::Finished {
        result: tasks::TaskResult::Failure { reason: b"application failure".as_slice().into() },
        cancel_delegates: false,
    };
    for (read, expected) in [(None, tasks::End::Failed(tasks::Class::Run)), (Some(failure.clone()), failure)] {
        let (mut engine, env, attempt) = assigned();
        let ending = link::Ending::Failed {
            failure: link::Failure::Run(link::RunFailure::Model),
            detail: Box::new([]),
            work: work(),
            model: None,
        };
        let out = host(&mut engine, &env, FIRST, host::In::Ended(Box::new(run_answer(attempt, ending, 0, read))));
        if let tasks::End::Finished { result: tasks::TaskResult::Failure { reason }, .. } = expected {
            assert_eq!(ended_task(&out).phase, tasks::Phase::Ended(tasks::Ending::Failed { reason }));
        } else {
            assert_eq!(recorded(&engine).end, expected);
        }
    }
}

#[test]
fn a_hosts_bound_reaches_the_committed_run_end_as_the_tasks_bound() {
    for (from, bound) in [
        (link::Bound::Reasoning, tasks::Bound::Reasoning),
        (link::Bound::Metadata, tasks::Bound::Metadata),
        (link::Bound::Items, tasks::Bound::Items),
        (link::Bound::Answer, tasks::Bound::Answer),
        (link::Bound::Tools, tasks::Bound::Tools),
        (link::Bound::HistoryItems, tasks::Bound::HistoryItems),
        (link::Bound::History, tasks::Bound::History),
        (link::Bound::Window, tasks::Bound::Window),
        (link::Bound::Output, tasks::Bound::Output),
    ] {
        let (mut engine, env, attempt) = assigned();
        let ending = link::Ending::Failed {
            failure: link::Failure::Run(link::RunFailure::Exceeded(link::Exceeded { bound: from, value: 2048 })),
            detail: Box::new([]),
            work: work(),
            model: None,
        };
        drop(host(&mut engine, &env, FIRST, host::In::Ended(Box::new(run_answer(attempt, ending, 0, None)))));
        assert_eq!(recorded(&engine).end, tasks::End::Exceeded(tasks::Exceeded { bound, value: 2048 }), "{bound:?}");
    }
}

#[test]
fn an_unprepared_run_fails_by_its_preparations_class_and_counts_that_try() {
    for (preparation, class, permanent) in [
        (link::Preparation::Permanent { resource: None }, tasks::Class::Permanent, 1),
        (link::Preparation::Transient, tasks::Class::Infrastructure, 0),
    ] {
        let (mut engine, env, attempt) = assigned();
        let ending = link::Ending::Failed {
            failure: link::Failure::Unprepared(preparation),
            detail: Box::new([]),
            work: work(),
            model: None,
        };
        drop(host(&mut engine, &env, FIRST, host::In::Ended(Box::new(run_answer(attempt, ending, 0, None)))));
        assert_eq!(recorded(&engine).end, tasks::End::Failed(class), "{class:?}");
        let tries = test_access::core(&engine).tasks.task(RUN.raw()).expect("the task lives on").tries();
        assert_eq!(tries.permanent, permanent, "{class:?}");
    }
}

const CONNECTOR: Connector = Connector(8);
const OWNER: Token = Token::new(56);
const DEADLINE: Duration = Duration::from_secs(30);

fn call(attempt: Token, name: &[u8], writes: bool, decoded: host::Decoded) -> host::In {
    host::In::Call(Box::new(host::Call {
        run: RUN,
        attempt,
        name: name.into(),
        tool: b"message".as_slice().into(),
        input: Box::new([]),
        writes,
        deadline: DEADLINE,
        decoded,
    }))
}

fn staged(attempt: Token, name: &[u8]) -> host::In {
    call(
        attempt,
        name,
        false,
        host::Decoded::Staged {
            completion: 1,
            position: 0,
            connector: CONNECTOR,
            owner: OWNER,
            recorded: true,
            checks: Box::new([]),
            named_tasks: Box::new([]),
            answers: None,
        },
    )
}

fn call_key(attempt: Token) -> crate::CallKey {
    crate::CallKey { task: RUN.raw(), attempt: attempt.raw(), completion: 1, position: 0 }
}

fn withdraw(attempt: Token, proposal: u64) -> host::In {
    call(
        attempt,
        b"w1",
        true,
        host::Decoded::Act { completion: 1, position: 0, op: Box::new(ops::Op::Withdraw { proposal }), carrying: None },
    )
}

fn decided_history(proposal: u64, proposer: u64, state: tasks::ProposalState) -> Record {
    Record::Tasks(tasks::Stored::History(tasks::History {
        task: RUN.raw(),
        revision: 1,
        by: tasks::Party::Task(RUN.raw()),
        change: tasks::Change::Proposed,
        reason: Box::default(),
        proposal: Some(Box::new(tasks::Proposal {
            number: proposal,
            proposer,
            project: 1,
            action: tasks::ProposalAction::Release { task: 1 },
            reason: Box::default(),
            as_holder: false,
            state,
        })),
        at: Wall::EPOCH,
        amendment: None,
    }))
}

fn call_part(out: &Queue<Request>) -> Option<crate::CallPart> {
    for output in out {
        if let Request::Write(crate::Write::Save(Record::Core(CoreRecord::Call(record)))) = output {
            return Some(record.part.clone());
        }
    }
    None
}

#[test]
fn a_withdrawal_of_a_proposal_that_left_the_live_task_answers_from_its_decided_row() {
    use crate::engine::store;
    const PROPOSAL: u64 = 7;
    let me = RUN.raw();
    let party = tasks::Party::Person(1);
    let decided = |outcome| Some(crate::CallPart::ProposalDecided { proposal: PROPOSAL, outcome });
    let unknown = Some(crate::CallPart::ProposalRefused(tasks::Problem {
        task: Some(me),
        why: tasks::Refusal::Unknown,
        blocked_by: None,
        recipe: None,
        capacity: None,
        deferral: None,
    }));
    for (name, row, expected) in [
        (
            "accepted",
            Some(decided_history(PROPOSAL, me, tasks::ProposalState::Accepted { by: party })),
            decided(tasks::ProposalOutcome::Accepted),
        ),
        (
            "rejected",
            Some(decided_history(PROPOSAL, me, tasks::ProposalState::Rejected { by: party, reason: Box::default() })),
            decided(tasks::ProposalOutcome::Rejected),
        ),
        (
            "withdrawn",
            Some(decided_history(PROPOSAL, me, tasks::ProposalState::Withdrawn)),
            decided(tasks::ProposalOutcome::Withdrawn),
        ),
        ("not kept", None, unknown.clone()),
        (
            "another proposer's",
            Some(decided_history(PROPOSAL, me + 1, tasks::ProposalState::Withdrawn)),
            unknown.clone(),
        ),
        ("another number", Some(decided_history(PROPOSAL + 1, me, tasks::ProposalState::Withdrawn)), unknown),
    ] {
        let (mut engine, env, attempt) = assigned();
        let out = host(&mut engine, &env, FIRST, withdraw(attempt, PROPOSAL));
        let mut load = None;
        for output in &out {
            if let Request::Held(Peer::Store(store::Out::Load { load: token, range })) = output {
                assert_eq!(*range, store::Range::Proposal { task: me, proposal: PROPOSAL }, "{name}");
                load = Some(*token);
            }
        }
        let Some(load) = load else { panic!("{name}: the decided proposal is loaded by its number: {out:?}") };
        let records: Box<[Record]> = match row {
            Some(row) => Box::new([row]),
            None => Box::new([]),
        };
        let out = step(
            &mut engine,
            &env,
            Event::Store(store::In::Loaded {
                load,
                result: store::Answer::Rows(store::Rows::Records { records, more: false }),
            }),
        );
        let part = call_part(&out);
        assert_eq!(part, expected, "{name}");
    }
}

fn act(attempt: Token, position: u32, name: &[u8], op: ops::Op) -> host::In {
    call(attempt, name, true, host::Decoded::Act { completion: 1, position, op: Box::new(op), carrying: None })
}

fn live_subscriptions(engine: &Engine) -> Box<[tasks::Subscription]> {
    test_access::core(engine).tasks.task(RUN.raw()).expect("the run's task").subscriptions.clone()
}

const TIMER: tasks::SubscriptionKind =
    tasks::SubscriptionKind::Timer { at: Wall::from_nanos(30_000_000_000), period: None };

#[test]
fn a_timers_returned_subscription_is_the_number_its_task_keeps() {
    let (mut engine, env, attempt) = assigned();
    let out = host(&mut engine, &env, FIRST, act(attempt, 0, b"s1", ops::Op::Subscribe { kind: TIMER }));
    let Some(crate::CallPart::Subscribed { subscription }) = call_part(&out) else {
        panic!("the timer's number is answered: {:?}", call_part(&out))
    };
    let named = [tasks::Subscription { number: subscription, kind: TIMER }];
    assert_eq!(live_subscriptions(&engine).as_ref(), named);
}

#[test]
fn naming_a_timers_subscription_removes_it_from_its_task() {
    const NUMBER: u64 = 5;
    let (mut engine, env, attempt) = assigned();
    let arm = tasks::Event::Subscribe {
        reads_project: false,
        reply_to: ReplyTo::new(Token::new(1)),
        task: RUN.raw(),
        subscription: tasks::Subscription { number: NUMBER, kind: TIMER },
    };
    tests::send_task(test_access::core_mut(&mut engine), &env.limits, arm);
    assert_eq!(live_subscriptions(&engine).len(), 1);
    let out = host(&mut engine, &env, FIRST, act(attempt, 0, b"s2", ops::Op::Unsubscribe { subscription: NUMBER }));
    assert!(live_subscriptions(&engine).is_empty(), "{out:?}");
}

#[test]
fn a_decoded_action_is_decided_and_relayed_once() {
    let (mut engine, env, attempt) = assigned();
    let key = call_key(attempt);
    let out = host(
        &mut engine,
        &env,
        FIRST,
        call(
            attempt,
            b"n1",
            true,
            host::Decoded::Act {
                completion: 1,
                position: 0,
                op: Box::new(ops::Op::Message {
                    task: 1,
                    kind: tasks::MessageKind::Words,
                    words: b"hello".as_slice().into(),
                }),
                carrying: None,
            },
        ),
    );
    let mut journal = Journal::uncapped(32, 0);
    let mut decision = journal.decide();
    let mut writes = 0_u32;
    for output in out.into_boxed() {
        match output {
            Request::AskApplication(_) => unreachable!("this fixture does not judge party acts"),
            Request::Write(write) => {
                if let crate::Write::Save(Record::Core(CoreRecord::Call(record))) = &write {
                    assert_eq!(record.key, key);
                    let crate::CallPart::Sent { .. } = record.part else { panic!("sent: {:?}", record.part) };
                    writes += 1;
                }
                decision.push_write(write);
            }
            Request::Held(Peer::Hosting(Assemble::Answer { to, key: decided, .. })) => {
                assert_eq!(decided, key);
                decision.push_held(to);
            }
            Request::Now(Peer::Host(_, Down::Relayed { .. })) | Request::Held(Peer::Host(_, Down::Relayed { .. })) => {
                panic!("no relay before the decision commits")
            }
            Request::Ask(..) | Request::AskDecided(..) | Request::Held(_) | Request::Now(_) => {}
        }
    }
    assert_eq!(writes, 1);
    journal.accept(decision);
    let mut released = Queue::uncapped();
    journal.release(&mut released);
    assert!(released.is_empty());
    let commit = journal.commit().expect("message decision commits");
    journal.committed(commit.number);
    journal.release(&mut released);
    let to = released.pop().expect("one decided call");
    assert!(released.is_empty());
    let expected = terminal(false, b"Sent");
    let out = step(&mut engine, &env, Event::Hosting(Hosting::Answered { to, answer: Some(expected.clone()) }));
    let [Request::Held(Peer::Host(FIRST, Down::Relayed { run: RUN, attempt: actual, call, answer, .. }))] =
        &*out.into_boxed()
    else {
        panic!("one relayed answer")
    };
    assert_eq!((*actual, call.as_ref(), answer.as_ref()), (attempt, b"n1".as_slice(), Some(&expected)));
}

#[test]
fn a_rendered_call_commits_its_bytes_before_the_engine_relays_them() {
    use crate::Write;

    let (mut engine, env, attempt) = assigned();
    let (to, key) = admit_staged(&mut engine, &env, attempt, b"opaque name");
    let to = retain_part(&mut engine, &env, to, key);
    let before = test_access::core(&engine).transcript_bytes();
    let call = terminal(false, b"ok");
    let bytes = call.owned_bytes().expect("bounded answer");
    let input = Event::Hosting(Hosting::Rendered { to, key, call: call.clone() });
    assert_eq!(engine::class(&input), Class::Taken);
    let mut out = step(&mut engine, &env, input);
    let Some(Request::Write(write @ Write::Save(Record::Core(CoreRecord::Call(_))))) = out.pop() else {
        panic!("the rendered call writes its record")
    };
    let Write::Save(Record::Core(CoreRecord::Call(record))) = &write else { unreachable!() };
    assert_eq!(record.key, key);
    assert_eq!(record.part, crate::CallPart::Unavailable);
    let saved = record.settled.as_ref().expect("the write keeps the answer");
    assert_ne!(saved.serial, 0);
    assert_eq!(saved.tool, call.tool);
    assert_eq!(saved.answer, call.answer);
    let expected = saved.clone();
    let Some(Request::Held(Peer::Resume(resume))) = out.pop() else { panic!("the relay waits for a resume") };
    assert!(out.is_empty(), "the root has no settlement output or early relay");
    assert_eq!(test_access::core(&engine).transcript_bytes(), before.checked_add(bytes).unwrap());

    let mut journal = Journal::uncapped(32, 0);
    let mut decision = journal.decide();
    decision.push_write(write);
    decision.push_held(resume);
    journal.accept(decision);
    let mut ready = Queue::uncapped();
    let commit = journal.commit().expect("settlement commit");
    journal.release(&mut ready);
    assert!(ready.is_empty());
    journal.committed(commit.number);
    journal.release(&mut ready);
    let resume = ready.pop().expect("one durable resume");
    assert!(ready.is_empty());
    let out = step(&mut engine, &env, Event::Resume(resume)).into_boxed();
    let [Request::Now(Peer::Host(FIRST, Down::Relayed { run: RUN, attempt: actual, call, answer, .. }))] = out.as_ref()
    else {
        panic!("one relayed answer: {out:?}");
    };
    assert_eq!((*actual, call.as_ref(), answer.as_ref()), (attempt, b"opaque name".as_slice(), Some(&expected)));
    assert_eq!(test_access::core(&engine).transcript_bytes(), before);
    assert!(step(&mut engine, &env, Event::Resume(resume)).is_empty(), "a resume is consumed once");
}

fn admit_staged(engine: &mut Engine, env: &Env<Limits>, attempt: Token, name: &[u8]) -> (ReplyTo, crate::CallKey) {
    let mut out = host(engine, env, FIRST, staged(attempt, name));
    let Some(Request::Ask(
        CONNECTOR,
        jig_domain_contract::Ask::Requests(jig_domain_contract::requests::Ask::Call { to, key, .. }),
    )) = out.pop()
    else {
        panic!("one staged call admitted");
    };
    assert!(out.is_empty());
    (to, key)
}

#[test]
fn a_root_decides_a_named_call_and_gets_its_held_render_request() {
    let (mut engine, env, attempt) = assigned();
    let (to, key) = admit_staged(&mut engine, &env, attempt, b"translated call");
    let reply = to.into_token();
    let part = crate::CallPart::Unavailable;
    let input = Event::Hosting(Hosting::Decided { to: ReplyTo::new(reply), key, part: part.clone() });
    assert_eq!(engine::class(&input), Class::Taken, "the admitted call is finishing");
    let mut out = step(&mut engine, &env, input);
    let Some(Request::Write(crate::Write::Save(Record::Core(CoreRecord::Call(row))))) = out.pop() else {
        panic!("record the decision before asking for its rendering");
    };
    assert_eq!((row.key, row.part, row.settled), (key, part.clone(), None));
    let Some(Request::Held(Peer::Hosting(Assemble::Answer { to, key: answered, part: answer, .. }))) = out.pop() else {
        panic!("the recorded answer is held on the hosting port");
    };
    assert_eq!((to.into_token(), answered, answer), (reply, key, part));
    assert!(out.is_empty());
}

#[test]
fn a_call_asked_again_before_rendering_carries_the_decided_part() {
    use jig_domain_contract::requests;
    let (mut engine, env, attempt) = assigned();
    let (to, key) = admit_staged(&mut engine, &env, attempt, b"first ask");
    let part = crate::CallPart::Sent { message: 19, deferred: false, passed: None, subject: None };
    let mut out = step(&mut engine, &env, Event::Hosting(Hosting::Decided { to, key, part: part.clone() }));
    let Some(Request::Write(_)) = out.pop() else { panic!("the decision is written") };
    let Some(Request::Held(Peer::Hosting(Assemble::Answer { to, .. }))) = out.pop() else {
        panic!("the decided call has a held render request");
    };
    assert!(out.is_empty());
    // The first delivery finishes without keeping rendered bytes; its fleet slot can be used again.
    let out = step(&mut engine, &env, Event::Hosting(Hosting::Answered { to, answer: None })).into_boxed();
    let [Request::Now(Peer::Host(FIRST, Down::Relayed { answer: None, .. }))] = out.as_ref() else {
        panic!("the original call finishes without a rendered answer: {out:?}");
    };
    engine::reclaim(&mut engine);
    let record = test_access::core(&engine).call_record(key).expect("named call decision");
    assert_eq!(record.part, part);
    assert_eq!(record.settled, None);

    let out = host(&mut engine, &env, FIRST, staged(attempt, b"another ask")).into_boxed();
    let [
        Request::AskDecided(
            CONNECTOR,
            requests::Ask::Call { owner: OWNER, key: claimed, disposition: requests::Disposition::Decided, .. },
            carried,
        ),
    ] = out.as_ref()
    else {
        panic!("one decided ask before rendering: {out:?}");
    };
    assert_eq!((*claimed, carried.as_ref()), (key, &record.part));
}

#[test]
fn a_roots_run_read_is_answered_now_on_the_hosting_port() {
    use crate::reads::{Answer, Read, Reader, RunReadKind, Standing, TaskTextField};
    let (mut engine, env, attempt) = assigned();
    let (to, key) = admit_staged(&mut engine, &env, attempt, b"translated read");
    let reply = to.into_token();
    let field = TaskTextField::Specification;
    let input = Event::Hosting(Hosting::Read {
        reader: Reader::Run { to: ReplyTo::new(reply), key, standing: Standing::Itself },
        read: Read::RelatedTaskText { task: RUN.raw(), field, from: 0, room: 80 },
    });
    assert_eq!(engine::class(&input), Class::New);
    let mut out = step(&mut engine, &env, input);
    let Some(Request::Now(Peer::Hosting(Assemble::Read { to, key: answered, kind, answer, .. }))) = out.pop() else {
        panic!("a run read has an immediate hosting answer");
    };
    assert_eq!((to.into_token(), answered, kind), (reply, key, RunReadKind::RelatedTaskText));
    let Answer::RelatedTaskText(read) = *answer else { panic!("the translated task read") };
    assert!(read.is_ok(), "a run can read its own specification: {read:?}");
    assert!(out.is_empty(), "reading does not write or hold another output");
}

fn inventory_members(core: &mut crate::Core, env: &Env<Limits>) -> [jig_domain_people::Identity; 2] {
    use jig_domain_people as people;
    let owner = core.people.identity(1).expect("fixture owner").clone();
    let service = people::Identity {
        key: people::IdentityKey {
            provider: core.settings.configured().deployment_provider,
            subject: b"service".as_slice().into(),
        },
        login: b"service".as_slice().into(),
        name: b"Service".as_slice().into(),
    };
    core.people = people::Domain::new(
        &env.limits.people,
        Box::new([]),
        core.settings.configured().deployment_provider,
        Box::new([]),
    );
    core.people.start_restore(env.wall);
    let people_env = env.with(env.limits.people);
    let mut out = Queue::uncapped();
    for record in [
        people::Stored::Person { number: 1, identity: owner.clone() },
        people::Stored::Person { number: 2, identity: service.clone() },
        people::Stored::Roles {
            project: 1,
            holdings: Box::new([
                people::Holding { person: 1, role: people::Role::Owner },
                people::Holding { person: 2, role: people::Role::Member },
            ]),
        },
    ] {
        people::step(&mut core.people, &people_env, people::Event::Restore { record }, &mut out);
        assert!(out.is_empty());
    }
    tests::finish_people(&mut core.people, &people_env);
    [owner, service]
}

#[test]
fn a_settings_inventory_names_the_callers_project_members_and_model_offer() {
    use crate::reads::{Answer, Read, Reader, RunReadKind, Standing};
    use jig_domain_people as people;
    let (mut engine, env, attempt) = assigned();
    let [owner, service] = inventory_members(&mut engine.core, &env);
    // This fixture's reading authority includes the family selected for settings.
    engine.core.settings.configured_mut().tools.settings = engine.core.settings.configured().tools.read.0;
    let (to, key) = admit_staged(&mut engine, &env, attempt, b"settings inventory");
    let out = step(
        &mut engine,
        &env,
        Event::Hosting(Hosting::Read {
            reader: Reader::Run { to, key, standing: Standing::Itself },
            read: Read::Settings,
        }),
    )
    .into_boxed();
    let [
        Request::Now(Peer::Hosting(Assemble::Read {
            kind: RunReadKind::Settings, answer, settings: Some(facts), ..
        })),
    ] = out.as_ref()
    else {
        panic!("a run settings read carries inventory facts: {out:?}");
    };
    let Answer::Document(document) = answer.as_ref() else { panic!("settings inventory document") };
    let crate::documents::Document::Settings(document) = document.as_ref() else {
        panic!("settings inventory document")
    };
    assert_eq!(document.newest, test_access::core(&engine).settings.current().newest());
    let SettingsFacts::Inventory(facts) = facts.as_ref() else { panic!("inventory facts") };
    assert_eq!((facts.project, facts.payer), (1, Some(tasks::Payer::Project(1))));
    let [first, second] = facts.members.as_ref() else { panic!("both project members: {:?}", facts.members) };
    assert_eq!(
        (first.person, first.role, first.kind, &first.identity),
        (1, people::Role::Owner, people::Kind::Person, &owner)
    );
    assert_eq!(
        (second.person, second.role, second.kind, &second.identity),
        (2, people::Role::Member, people::Kind::Service, &service)
    );
    let [model] = facts.models.as_ref() else { panic!("one model offered to the payer: {:?}", facts.models) };
    assert_eq!((model.name.as_ref(), model.provider.as_ref()), (b"scripted".as_slice(), b"Fake".as_slice()));
    assert_eq!(model.efforts.as_ref(), [Box::from(b"low".as_slice()), Box::from(b"high".as_slice())]);
    assert_eq!(model.effort.as_deref(), Some(b"low".as_slice()), "the model's default effort is told");
}

#[test]
fn an_unknown_application_setting_names_the_scope_and_head_for_rendering() {
    use crate::reads::{Answer, Read, Reader, RunReadKind, Standing, Why};
    let (mut engine, env, attempt) = assigned();
    engine.core.settings.configured_mut().tools.settings = engine.core.settings.configured().tools.read.0;
    for (scope, scope_exists) in [(1, true), (2, false)] {
        let (to, key) = admit_staged(&mut engine, &env, attempt, &u32::to_be_bytes(scope));
        let reply = to.into_token();
        let setting = crate::settings::Setting::Application { kind: 2, scope, number: 1 };
        let out = step(
            &mut engine,
            &env,
            Event::Hosting(Hosting::Read {
                reader: Reader::Run { to: ReplyTo::new(reply), key, standing: Standing::Itself },
                read: Read::Setting { setting, revision: 0, project: None, proposal: None },
            }),
        )
        .into_boxed();
        let [
            Request::Now(Peer::Hosting(Assemble::Read {
                kind: RunReadKind::Settings,
                answer,
                settings: Some(facts),
                ..
            })),
        ] = out.as_ref()
        else {
            panic!("a setting read carries rendering facts: {out:?}");
        };
        assert_eq!(answer.as_ref(), &Answer::None(Why::Unknown));
        let SettingsFacts::Setting { project, head, scope_exists: known } = facts.as_ref() else {
            panic!("setting facts")
        };
        assert_eq!(
            (*project, *head, *known),
            (1, test_access::core(&engine).settings.current().newest(), scope_exists)
        );
        step(&mut engine, &env, Event::Hosting(Hosting::Answered { to: ReplyTo::new(reply), answer: None }));
        engine::reclaim(&mut engine);
    }
}

#[test]
fn only_its_live_host_link_can_record_a_runs_guides() {
    let (mut engine, env, attempt) = assigned_with_guides(1);
    let guides = [crate::Guide {
        workspace: "workspace".into(),
        commit: "source".into(),
        path: "AGENTS.md".into(),
        digest: [1; 32],
        bytes: 12,
        whole: true,
    }];
    for (channel, reported, kept) in
        [(FIRST, Token::new(attempt.raw() + 1), false), (SECOND, attempt, false), (FIRST, attempt, true)]
    {
        let input =
            Event::Host(channel, host::In::Guides { run: RUN, attempt: reported, guides: Box::new(guides.clone()) });
        assert_eq!(engine::class(&input), Class::Taken);
        let out = step(&mut engine, &env, input);
        if kept {
            let mut recorded = None;
            for output in &out {
                if let Request::Write(crate::Write::Save(Record::Tasks(tasks::Stored::Attempt(row)))) = output {
                    assert!(recorded.replace(row).is_none(), "one recorded attempt");
                }
            }
            let row = recorded.expect("the live attempt records its report");
            assert_eq!((row.task, row.attempt), (RUN.raw(), attempt.raw()));
            assert_eq!(row.sources.as_ref().expect("run sources").guides.as_deref(), Some(guides.as_slice()));
        } else {
            assert!(out.is_empty(), "a stale attempt or a different link records nothing");
        }
    }
}

#[test]
fn a_wall_due_effect_answer_is_held_under_both_admissions() {
    const ENTRY: u64 = 1;
    let deadline = Wall::from_nanos(10);
    for admit in [Admit::All, Admit::Finishing] {
        let (mut engine, mut env, attempt) = assigned();
        let (to, key) = admit_staged(&mut engine, &env, attempt, b"kept effect");
        let reply = to.into_token();
        let part = crate::CallPart::Effect { connector: CONNECTOR.0, entry: ENTRY, deadline, outcome: None };
        engine.core.calls.seed_decision(key, part.clone());
        engine.core.effects.wait_for_reply(ENTRY, ReplyTo::new(reply), key, deadline);
        tests::settle_fleet(&mut engine.core.fleet, &env.with(env.limits.fleet));
        let mut staging = Queue::uncapped();
        engine::finish(&mut engine, &env, &mut staging);
        engine::seal(&mut engine, true, &mut staging);
        assert!(engine::idle(&engine), "only the effect's deadline remains");
        env.wall = Wall::from_nanos(9);
        assert_eq!(
            engine::next_deadline(&engine, env.now, env.wall, admit),
            Some(env.now.saturating_add(Duration::from_nanos(1)))
        );
        assert_eq!(engine::due(&engine, env.now, env.wall, admit), None);
        env.wall = Wall::from_nanos(11);
        assert_eq!(engine::due(&engine, env.now, env.wall, admit), Some(Timer::Answers));
        let mut out = Queue::uncapped();
        engine::fire(&mut engine, &env, Timer::Answers, &mut out);
        let Some(Request::Held(Peer::Hosting(Assemble::Answer { to, key: answered, part: answer, .. }))) = out.pop()
        else {
            panic!("the effect's deadline releases its retained answer through the journal");
        };
        assert_eq!((to.into_token(), answered, answer), (reply, key, part));
        assert!(out.is_empty(), "the deadline does not write another answer");
        assert_eq!(engine::due(&engine, env.now, env.wall, admit), None, "the timer is consumed");
    }
}

fn retain_part(engine: &mut Engine, env: &Env<Limits>, to: ReplyTo, key: crate::CallKey) -> ReplyTo {
    let out = step(engine, env, Event::Hosting(Hosting::Decided { to, key, part: crate::CallPart::Unavailable }));
    for output in out.into_boxed() {
        if let Request::Held(Peer::Hosting(Assemble::Answer { to, key: decided, .. })) = output {
            assert_eq!(decided, key);
            return to;
        }
    }
    panic!("the call has a retained part")
}

#[test]
fn a_rendered_call_refused_on_part_size_or_serials_preserves_its_live_address() {
    let call = terminal(false, b"ok");
    for (name, part, over_bound, exhausted) in [
        (b"missing part".as_slice(), false, false, false),
        (b"over bound".as_slice(), true, true, false),
        (b"out of serials".as_slice(), true, false, true),
    ] {
        let (mut engine, mut env, attempt) = assigned();
        if over_bound {
            env.limits.call_answer_bytes = 1;
        }
        let (to, key) = admit_staged(&mut engine, &env, attempt, name);
        let to = if part { retain_part(&mut engine, &env, to, key) } else { to };
        if exhausted {
            engine.core.counters.deployment.calls = u64::MAX;
        }
        let right = to.into_token();
        let mut out = step(
            &mut engine,
            &env,
            Event::Hosting(Hosting::Rendered { to: ReplyTo::new(right), key, call: call.clone() }),
        );
        let Some(Request::Now(Peer::Hosting(Assemble::Refused {
            to,
            key: refused_key,
            name: refused_name,
            tool,
            admission: None,
        }))) = out.pop()
        else {
            panic!("settlement refusal address")
        };
        let token = to.into_token();
        assert_eq!((token, refused_key, refused_name.as_ref(), &tool), (right, key, name, &call.tool));
        assert!(out.is_empty(), "a refusal writes nothing and holds nothing");
        assert!(test_access::core(&engine).calls.settled(key).is_none());

        let refusal = terminal(true, b"busy");
        let out = step(
            &mut engine,
            &env,
            Event::Hosting(Hosting::Answered { to: ReplyTo::new(token), answer: Some(refusal.clone()) }),
        )
        .into_boxed();
        let [Request::Now(Peer::Host(FIRST, Down::Relayed { run: RUN, attempt: actual, call, answer, .. }))] =
            out.as_ref()
        else {
            panic!("the root can still answer the original call: {out:?}");
        };
        assert_eq!((*actual, call.as_ref(), answer.as_ref()), (attempt, name, Some(&refusal)));
    }
}

/// The answer bound counts the tool and the body together: an answer at the bound is kept and settled, one
/// byte past it is refused and the root can still answer the original call.
#[test]
fn a_rendered_call_answer_is_admitted_at_its_byte_bound_and_refused_one_byte_past() {
    const BOUND: u32 = 128;
    for (extra, admitted) in [(0_u32, true), (1, false)] {
        let (mut engine, mut env, attempt) = assigned();
        env.limits.call_answer_bytes = BOUND;
        let (to, key) = admit_staged(&mut engine, &env, attempt, b"answer-bound");
        let to = retain_part(&mut engine, &env, to, key);
        let mut call = terminal(false, b"");
        let body = usize::try_from(BOUND + extra).expect("small bound") - call.tool.len();
        call.answer = SettledAnswer::Host { error: false, body: skein_lib::bytes::zeroed(body) };
        assert_eq!(call.owned_bytes(), Some(u64::from(BOUND + extra)), "the bound counts the tool and the body");
        let out = step(
            &mut engine,
            &env,
            Event::Hosting(Hosting::Rendered { to: ReplyTo::new(to.into_token()), key, call: call.clone() }),
        );
        let (mut saved, mut refused) = (false, false);
        for request in &out {
            if let Request::Write(crate::Write::Save(Record::Core(CoreRecord::Call(_)))) = request {
                saved = true;
            }
            if let Request::Now(Peer::Hosting(Assemble::Refused { .. })) = request {
                refused = true;
            }
        }
        assert_eq!((saved, refused), (admitted, !admitted), "{extra} bytes past the bound");
        assert_eq!(test_access::core(&engine).calls.settled(key).is_some(), admitted);
    }
}

fn terminal(error: bool, body: &[u8]) -> SettledCall {
    SettledCall {
        serial: 0,
        tool: b"message".as_slice().into(),
        answer: SettledAnswer::Host { error, body: body.into() },
    }
}

#[test]
fn a_staged_call_is_taken_up_once_with_its_key_and_wall_deadline() {
    let (mut engine, mut env, attempt) = assigned();
    env.wall = Wall::from_nanos(109);
    let out = host(&mut engine, &env, FIRST, staged(attempt, b"n1")).into_boxed();
    let [
        Request::Ask(
            CONNECTOR,
            jig_domain_contract::Ask::Requests(jig_domain_contract::requests::Ask::Call {
                owner: OWNER,
                key,
                deadline,
                caller,
                disposition: jig_domain_contract::requests::Disposition::Fresh,
                ..
            }),
        ),
    ] = out.as_ref()
    else {
        panic!("one take-up, no drop: {out:?}")
    };
    assert_eq!((*key, deadline.as_nanos()), (call_key(attempt), env.wall.as_nanos() + DEADLINE.as_nanos()));
    assert_eq!(caller.context.task, key.task);
    assert_eq!(caller.context, test_access::core(&engine).tasks.run_context(key.task).unwrap());
    assert_eq!(caller.delegation, test_access::core(&engine).tasks.delegation(key.task).unwrap());
}

fn assert_refused(engine: &mut Engine, env: &Env<Limits>, attempt: Token, name: &[u8], expected: Option<SettledCall>) {
    let out = host(engine, env, FIRST, staged(attempt, name)).into_boxed();
    let [
        Request::Now(Peer::Host(FIRST, Down::Relayed { run: RUN, attempt: actual, call, answer, .. })),
        Request::Ask(
            CONNECTOR,
            jig_domain_contract::Ask::Requests(jig_domain_contract::requests::Ask::Drop { owner: OWNER }),
        ),
    ] = out.as_ref()
    else {
        panic!("one reply and one drop, no take-up: {out:?}")
    };
    assert_eq!((*actual, call.as_ref(), answer), (attempt, name, &expected));
}

#[test]
fn a_staged_call_from_a_stale_attempt_is_unavailable_and_dropped() {
    let (mut engine, env, attempt) = assigned();
    assert_refused(&mut engine, &env, Token::new(attempt.raw() + 1), b"n1", Some(terminal(true, b"unavailable")));
}

#[test]
fn a_staged_call_with_an_overlong_name_is_unavailable_and_dropped() {
    let (mut engine, env, attempt) = assigned();
    let name = skein_lib::bytes::zeroed(usize::try_from(env.limits.fleet.call_name_bytes + 1).unwrap());
    assert_refused(&mut engine, &env, attempt, &name, Some(terminal(true, b"unavailable")));
}

#[test]
fn a_staged_call_beyond_fleet_room_is_busy_without_a_record_room_notice() {
    let (mut engine, env, attempt) = assigned();
    for n in 0..env.limits.fleet.calls {
        let out = host(&mut engine, &env, FIRST, staged(attempt, &n.to_be_bytes())).into_boxed();
        let [
            Request::Ask(
                CONNECTOR,
                jig_domain_contract::Ask::Requests(jig_domain_contract::requests::Ask::Call { .. }),
            ),
        ] = out.as_ref()
        else {
            panic!("one admitted call: {out:?}")
        };
    }
    assert!(test_access::core(&engine).call_room(call_key(attempt)), "the record fence is not full");
    assert_refused(&mut engine, &env, attempt, b"n1", None);
}

#[test]
fn a_staged_call_while_stopping_is_busy_and_dropped() {
    let (mut engine, env, attempt) = assigned();
    step(&mut engine, &env, Event::Application(application::In::Stopping));
    assert_refused(&mut engine, &env, attempt, b"n1", None);
}

#[test]
fn an_answer_given_at_decode_is_relayed_only_if_admitted() {
    let (mut engine, env, attempt) = assigned();
    let decoded = terminal(true, b"invalid input");
    for (attempt, expected) in
        [(attempt, decoded.clone()), (Token::new(attempt.raw() + 1), terminal(true, b"unavailable"))]
    {
        let out = host(
            &mut engine,
            &env,
            FIRST,
            call(attempt, b"n1", false, host::Decoded::Answered(decoded.answer.clone())),
        )
        .into_boxed();
        let [Request::Now(Peer::Host(FIRST, Down::Relayed { run: RUN, attempt: actual, call, answer, .. }))] =
            out.as_ref()
        else {
            panic!("one answer, no commit: {out:?}")
        };
        assert_eq!((*actual, call.as_ref(), answer.as_ref()), (attempt, b"n1".as_slice(), Some(&expected)));
    }
}

fn live_relay(engine: &mut Engine, env: &Env<Limits>, attempt: Token) -> (Token, RelaySource) {
    let out = host(
        engine,
        env,
        FIRST,
        call(attempt, b"relay", false, host::Decoded::Answered(terminal(false, b"ok").answer)),
    )
    .into_boxed();
    let [Request::Now(Peer::Host(FIRST, Down::Relayed { run: RUN, attempt, source, .. }))] = out.as_ref() else {
        panic!("one relay: {out:?}");
    };
    (*attempt, *source)
}

#[test]
fn a_relay_names_the_live_revision_and_marks_a_superseded_attempt_unowned() {
    let (mut engine, env, attempt) = assigned();
    host(
        &mut engine,
        &env,
        FIRST,
        host::In::Up(link::LinkUp::Piece {
            run: RUN,
            attempt,
            piece: link::Piece {
                turn: 1,
                retry: 0,
                offset: 0,
                kind: link::LiveKind::Text,
                bytes: b"live".as_slice().into(),
            },
        }),
    );

    assert_eq!(live_relay(&mut engine, &env, attempt), (attempt, RelaySource::Owned { revision: Some(1) }));

    // The fleet takes a newer claim, fencing the old attempt while its text is still retained.
    fleet::step(
        &mut engine.core.fleet,
        &env.with(env.limits.fleet),
        fleet::Event::Start {
            placement: None,
            grants: Box::new([]),
            reply_to: ReplyTo::new(RUN),
            run: RUN,
            attempt: Token::new(attempt.raw() + 1),
            workstream: RUN.raw(),
            assignment: fleet::Assignment { turns: RUN, answered: RUN },
            kinds: fleet::Kinds::Workers,
            version: fleet::Version { charter: 1, revision: 1 },
        },
        &mut Queue::uncapped(),
    );
    assert_eq!(live_relay(&mut engine, &env, attempt), (attempt, RelaySource::Unowned));
}

fn word(number: u64) -> tasks::Word {
    tasks::Word {
        forced: false,
        number,
        from: tasks::Party::Person(1),
        kind: tasks::MessageKind::Words,
        words: b"message".as_slice().into(),
        at: Wall::EPOCH,
        hits: 1,
        eligible: true,
        each: false,
        passed: None,
    }
}

fn held_word(engine: &mut Engine, env: &Env<Limits>, attempt: Token, word: tasks::Word) -> Queue<Request> {
    let mut requests = Queue::uncapped();
    requests.push(Output::Host(HostWork::Relay { task: RUN.raw(), attempt: attempt.raw(), word }));
    let mut out = Queue::uncapped();
    engine::hosts::emit(&mut engine.core, env, requests, &mut out);
    out
}

#[test]
fn a_held_message_is_retained_until_the_journal_resumes_it() {
    let (mut engine, env, attempt) = assigned();
    let before = test_access::core(&engine).transcript_bytes();
    let word = word(19);
    let out = held_word(&mut engine, &env, attempt, word.clone());
    assert_eq!(out.len(), 1, "one held continuation");
    assert_eq!(
        test_access::core(&engine).transcript_bytes(),
        before.checked_add(7).expect("fixture word bytes"),
        "word is owned by the engine while held"
    );
    let out = step(&mut engine, &env, Event::Resume(resume_from(&out)));
    assert_eq!(test_access::core(&engine).transcript_bytes(), before, "the word now belongs to the delivery");
    for output in &out {
        if let Request::Held(Peer::Host(FIRST, Down::Message { run: RUN, attempt: actual, word: actual_word })) = output
        {
            assert_eq!((*actual, actual_word), (attempt, &word));
            return;
        }
    }
    panic!("the placed host gets the same word: {out:?}");
}

#[test]
fn an_undelivered_message_releases_its_continuation_bytes() {
    let (mut engine, env, attempt) = assigned();
    let before = test_access::core(&engine).transcript_bytes();
    let message = word(19);
    let bytes = skein_lib::length::len_u64(message.words.len());
    let out = held_word(&mut engine, &env, attempt, message);
    assert_eq!(test_access::core(&engine).transcript_bytes(), before + bytes);
    host(&mut engine, &env, FIRST, host::In::Lost);
    let out = step(&mut engine, &env, Event::Resume(resume_from(&out)));
    for output in &out {
        if let Request::Held(Peer::Host(_, Down::Message { .. })) | Request::Now(Peer::Host(_, Down::Message { .. })) =
            output
        {
            panic!("the lost host receives no message: {out:?}");
        }
    }
    assert_eq!(test_access::core(&engine).transcript_bytes(), before, "the undelivered word was dropped");
}

#[test]
fn a_turn_over_fleet_room_is_busy_and_not_retained() {
    let (mut engine, env, assignment) = stray();
    let attempt = Token::new(assignment.attempt);
    for number in 1..=env.limits.fleet.turns {
        let out = host(&mut engine, &env, FIRST, part(attempt, number));
        assert!(out.is_empty(), "the fleet has room for this stray part: {out:?}");
    }
    let before = test_access::core(&engine).transcript_bytes();
    let mut out = host(&mut engine, &env, FIRST, turn(attempt));
    let Some(Request::Held(Peer::Host(FIRST, Down::TurnBusy { run: RUN, attempt: refused, turn: 1 }))) = out.pop()
    else {
        panic!("a busy turn hand-out: {out:?}");
    };
    assert_eq!(refused, attempt);
    assert!(out.is_empty(), "over-room turn produces only busy");
    assert_eq!(test_access::core(&engine).transcript_bytes(), before, "no body was kept");
}

fn with_part(attempt: Token, part: u64) -> host::Ended {
    let mut ended = run_answer(attempt, link::Ending::Parked { work: work() }, 0, None);
    ended.part = Some((CONNECTOR, Token::new(part)));
    ended
}

fn parts(out: &Queue<Request>) -> Box<[jig_domain_contract::resources::Ask]> {
    use jig_domain_contract::{Ask, resources};
    let mut parts = Queue::uncapped();
    for output in out {
        if let Request::Ask(
            CONNECTOR,
            Ask::Resources(ask @ (resources::Ask::Left { .. } | resources::Ask::Forget { .. })),
        ) = output
        {
            parts.push(ask.clone());
        }
    }
    parts.into_boxed()
}

#[test]
fn a_live_answers_part_is_left_and_duplicate_or_stale_parts_are_forgotten() {
    use jig_domain_contract::resources::Ask;
    let (mut engine, env, attempt) = assigned();
    let out = host(&mut engine, &env, FIRST, host::In::Ended(Box::new(with_part(attempt, 1))));
    assert_eq!(*parts(&out), [Ask::Left { task: RUN.raw(), attempt: attempt.raw(), part: Token::new(1) }]);
    for (attempt, part) in [(attempt, 2), (Token::new(99), 3)] {
        let out = host(&mut engine, &env, FIRST, host::In::Ended(Box::new(with_part(attempt, part))));
        assert_eq!(*parts(&out), [Ask::Forget { part: Token::new(part) }]);
    }
}

#[test]
fn a_stray_answers_part_waits_for_adoption_even_after_link_loss() {
    use jig_domain_contract::resources::Ask;
    for lost in [false, true] {
        let (mut engine, env, assignment) = stray();
        let attempt = Token::new(assignment.attempt);
        let result = tasks::TaskResult::Report { raised: Box::new([]), words: b"kept outcome".as_slice().into() };
        let mut ended = finished(attempt, 1, result.clone());
        ended.part = Some((CONNECTOR, Token::new(9)));
        let baseline = test_access::core(&engine).fleet.transcript_bytes();
        let out = host(&mut engine, &env, FIRST, host::In::Ended(Box::new(ended)));
        assert!(parts(&out).is_empty());
        assert_eq!(test_access::core(&engine).fleet.transcript_bytes(), baseline + 12);
        if lost {
            assert!(parts(&host(&mut engine, &env, FIRST, host::In::Lost)).is_empty());
        }
        let out = adopt(&mut engine, &env, assignment);
        assert_eq!(*parts(&out), [Ask::Left { task: RUN.raw(), attempt: attempt.raw(), part: Token::new(9) }]);
        assert_eq!(ended_task(&out).phase, tasks::Phase::Ended(tasks::Ending::Done(result)));
        assert_eq!(test_access::core(&engine).fleet.transcript_bytes(), baseline);
        assert!(parts(&place(&mut engine, &env)).is_empty());
    }
}

#[test]
fn a_hosts_bound_and_cut_reach_the_committed_run_end() {
    const BOUND: Duration = Duration::from_secs(3_600);
    const CUT: &[u8] = b"Run the brief's exit tests";
    let (mut engine, env, attempt) = assigned();
    let mut ended = run_answer(attempt, link::Ending::Parked { work: work() }, 0, None);
    ended.stopped = tasks::RunStop::new(Some(tasks::RunBound::Time(BOUND)), Box::new([Box::from(CUT)]))
        .expect("bounded terminal metadata");
    let out = host(&mut engine, &env, FIRST, host::In::Ended(Box::new(ended)));
    let expected = tasks::Line::RunEnded {
        attempt: attempt.raw(),
        end: tasks::EndKind::Parked,
        spent: 0,
        bound: Some(tasks::RunBound::Time(BOUND)),
        cut: Box::new([Box::from(CUT)]),
    };
    let mut found = false;
    for request in &out {
        if let Request::Write(crate::Write::Save(Record::Tasks(tasks::Stored::Activity(row)))) = request
            && row.task == RUN.raw()
            && row.line == expected
        {
            found = true;
        }
    }
    assert!(found, "committed activity retains the host's stop metadata");
}

#[test]
fn invalid_answer_parts_change_the_fleets_reading_not_the_wire_ending() {
    let (mut engine, env, attempt) = assigned();
    while engine.core.fleet.pop_fact().is_some() {}
    let mut ended =
        finished(attempt, 1, tasks::TaskResult::Report { raised: Box::new([]), words: b"result".as_slice().into() });
    ended.invalid = true;
    drop(host(&mut engine, &env, FIRST, host::In::Ended(Box::new(ended))));
    assert_eq!(
        recorded(&engine).end,
        tasks::End::FailedWithReason {
            class: tasks::Class::Invalid,
            reason: Box::from(b"its answer's parts are past their bounds".as_slice()),
        }
    );
    engine::reclaim(&mut engine);
    let mut failed = false;
    while let Some(fact) = engine.core.fleet.pop_fact() {
        if let fleet::Fact::Answered { answer } = fact {
            assert_eq!(answer, fleet::Answer::Failed { turned: None });
            failed = true;
        }
    }
    assert!(failed, "fleet classified the fenced terminal");
}

#[test]
fn an_ended_answer_without_an_application_end_says_why() {
    let (mut engine, env, attempt) = assigned();
    let ended = run_answer(attempt, link::Ending::Ended { outcome: Box::new([]), work: work() }, 1, None);
    drop(host(&mut engine, &env, FIRST, host::In::Ended(Box::new(ended))));
    assert_eq!(
        recorded(&engine).end,
        tasks::End::FailedWithReason {
            class: tasks::Class::Invalid,
            reason: Box::from(b"it ended with no end its application read".as_slice()),
        }
    );
}

fn ask(attempt: Token, decoded: host::Asked) -> host::In {
    host::In::Ask(Box::new(host::Ask { run: RUN, attempt, number: 1, decoded }))
}

fn assert_asked(out: &Request, channel: Channel, attempt: Token, expected: link::AskAnswer) {
    let Request::Now(Peer::Host(
        at,
        Down::Link(link::LinkDown::Asked { run: RUN, attempt: from, number: 1, answer }, _),
    )) = out
    else {
        panic!("one numbered ask answer: {out:?}");
    };
    assert_eq!((*at, *from, answer), (channel, attempt, &expected));
}

#[test]
fn a_staged_ask_is_taken_up_once_and_answered_without_a_commit() {
    use jig_domain_contract::{Ask, requests};
    let (mut engine, env, attempt) = assigned();
    let input = ask(
        attempt,
        host::Asked::Staged { connector: CONNECTOR, owner: OWNER, named_tasks: Box::new([]), workspace: false },
    );
    assert_eq!(
        engine::class(&Event::Host(FIRST, ask(attempt, host::Asked::Answered(link::AskAnswer::Refused)))),
        Class::New,
    );
    let out = host(&mut engine, &env, FIRST, input).into_boxed();
    let [
        Request::Ask(
            CONNECTOR,
            Ask::Requests(requests::Ask::Asked {
                owner: OWNER,
                channel,
                run: RUN,
                attempt: from,
                number: 1,
                caller,
                ..
            }),
        ),
    ] = out.as_ref()
    else {
        panic!("one take-up and nothing yet to the host: {out:?}");
    };
    assert_eq!((*channel, *from), (FIRST.0, attempt));
    assert_eq!(caller.context.task, RUN.raw());
    assert_eq!(caller.delegation, test_access::core(&engine).tasks.delegation(RUN.raw()).unwrap());
    let answer = link::AskAnswer::Bytes(b"answer".as_slice().into());
    let input = Event::Hosting(Hosting::Asked { channel: FIRST, run: RUN, attempt, number: 1, answer: answer.clone() });
    assert_eq!(engine::class(&input), Class::Taken);
    let out = step(&mut engine, &env, input).into_boxed();
    let [answered] = out.as_ref() else { panic!("only the answer expected: {out:?}") };
    assert_asked(answered, FIRST, attempt, answer);
}

#[test]
fn a_staged_ask_from_the_wrong_channel_is_refused_and_dropped() {
    use jig_domain_contract::{Ask, requests};
    let (mut engine, env, attempt) = assigned();
    let input = ask(
        attempt,
        host::Asked::Staged { connector: CONNECTOR, owner: OWNER, named_tasks: Box::new([]), workspace: false },
    );
    let out = host(&mut engine, &env, SECOND, input).into_boxed();
    let [answered, Request::Ask(CONNECTOR, Ask::Requests(requests::Ask::Drop { owner: OWNER }))] = out.as_ref() else {
        panic!("one answer and one drop, no take-up: {out:?}");
    };
    assert_asked(answered, SECOND, attempt, link::AskAnswer::Refused);
}

#[test]
fn an_ask_answered_at_decode_is_sent_only_if_admitted() {
    let (mut engine, env, attempt) = assigned();
    let answer = link::AskAnswer::Bytes(b"answer".as_slice().into());
    for (from, expected) in [(attempt, answer.clone()), (Token::new(attempt.raw() + 1), link::AskAnswer::Refused)] {
        let out = host(&mut engine, &env, FIRST, ask(from, host::Asked::Answered(answer.clone()))).into_boxed();
        let [answered] = out.as_ref() else { panic!("only the answer expected: {out:?}") };
        assert_asked(answered, FIRST, from, expected);
    }
}
