//! Hosts send records and receive held decisions through the engine's port.
use super::{environment, fixtures};
use crate::{
    CoreRecord, Event, Held, Limits, Now, Record, Request, SettledAnswer, SettledCall,
    engine::{
        self, Engine, In, Out, Peer, Resume,
        host::{self, Assembled, Channel, Down, Ending, Hosting, Job},
    },
    tests::{
        self,
        runs::{briefs, run_choice},
    },
};
use core::hash::{BuildHasher, BuildHasherDefault};
use jig_domain_accounts as accounts;
use jig_domain_fleet as fleet;
use jig_domain_link as link;
use jig_domain_tasks as tasks;
use skein_lib::{Duration, Env, Journal, Queue, ReplyTo, Time, Token, Wall};
use std::hash::DefaultHasher;

const FIRST: Channel = Channel(Token::new(7));
const SECOND: Channel = Channel(Token::new(8));
const RUN: Token = Token::new(2);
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
    fixtures::open_core(engine.core_mut(), &env);
    (engine, env)
}

fn step(engine: &mut Engine, env: &Env<Limits>, input: In) -> Queue<Out> {
    let mut out = Queue::uncapped();
    engine::step(engine, env, input, &mut out);
    out
}

fn host(engine: &mut Engine, env: &Env<Limits>, channel: Channel, input: host::In) -> Queue<Out> {
    step(engine, env, In::Host(channel, input))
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
                reads_usage: true,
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
        if let Out::Held(Peer::Host(_, Down::Refuse { .. })) = output {
            panic!("fixture host: {out:?}");
        }
    }
}

fn place(engine: &mut Engine, env: &Env<Limits>) -> Queue<Out> {
    let requests = crate::resume_fleet(engine.core_mut(), env);
    let mut out = Queue::uncapped();
    engine::append(engine, env, requests, &mut out);
    out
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
    for view in engine.core().fleet.host_views().into_boxed() {
        if view.channel == FIRST.0 {
            return Some(view);
        }
    }
    None
}

fn committed_claim() -> (Engine, Env<Limits>, Assembled) {
    let (mut core, limits) = briefs::tree_with_sections(&[], tests::limits().brief);
    core.fleet = run_choice::placement_fleet(&core, &limits);
    run_choice::account(&mut core, &limits, accounts::Event::Want);
    run_choice::granted(&mut core, &limits, 1);
    let env = Env { now: Time::from_nanos(17), wall: Wall::EPOCH, limits };
    let mut engine = Engine::from_core(core);
    hello(&mut engine, &env, FIRST, 0, Box::new([]));
    host(&mut engine, &env, FIRST, host::In::Up(link::LinkUp::Logins { logins: Box::new([]) }));
    let mut journal = Journal::uncapped(32, 0);
    let mut decision = journal.decide();
    for out in briefs::finish_index(&mut engine, &env, RUN.raw()) {
        match out {
            Out::Write(write) => decision.push_write(write),
            Out::Core(Request::Held(held)) => {
                if let Held::Claimed(claimed) = *held {
                    decision.push_held(claimed);
                }
            }
            Out::Core(Request::Ask { .. } | Request::ProjectMade { .. } | Request::Now(_) | Request::Write(_))
            | Out::Ask(..)
            | Out::Held(_)
            | Out::Now(_) => {}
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
    let crate::ClaimedRun::Agent { assignment, kinds, version, .. } = claimed.run else { panic!("an agent claim") };
    assert_eq!(claimed.task, RUN.raw());
    (engine, env, Assembled::Run { assignment, workstream: RUN.raw(), kinds, version })
}

fn assigned() -> (Engine, Env<Limits>, Token) {
    let (mut engine, env, assembled) = committed_claim();
    let Assembled::Run { assignment, .. } = &assembled else { panic!("an agent claim") };
    let attempt = Token::new(assignment.attempt);
    let hash = BuildHasherDefault::<DefaultHasher>::default();
    let expected = hash.hash_one(assignment);
    let out = step(&mut engine, &env, In::Hosting(Hosting::Assembled(assembled)));
    let following = place(&mut engine, &env);
    for output in out.iter().chain(&following) {
        if let Out::Held(Peer::Host(FIRST, Down::Assign(actual))) = output {
            assert_eq!(hash.hash_one(actual), expected, "the assignment is unchanged");
            return (engine, env, attempt);
        }
    }
    panic!("the fleet offers the held assignment");
}

#[test]
fn a_committed_claim_leaves_as_the_same_assignment() {
    assigned();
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
    let out = step(&mut engine, &env, In::Hosting(Hosting::Assembled(Assembled::Job(Box::new(job.clone())))));
    let initial = place(&mut engine, &env);
    let first = check_job(&out, &initial, &job);
    let out = host(
        &mut engine,
        &env,
        first,
        host::In::Up(link::LinkUp::JobAnswer {
            run: RUN,
            attempt: Token::new(job.attempt),
            answer: link::JobEnding::Refused(link::JobRefusal::Busy),
        }),
    );
    let retry = place(&mut engine, &env);
    let second = check_job(&out, &retry, &job);
    assert_ne!(first, second, "the retry must not use the refusing host");
}

fn check_job(out: &Queue<Out>, following: &Queue<Out>, expected: &Job) -> Channel {
    for out in out.iter().chain(following) {
        if let Out::Held(Peer::Host(channel, Down::AssignJob(job))) = out {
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

fn resume_from(out: &Queue<Out>) -> Resume {
    for out in out {
        if let Out::Held(Peer::Resume(resume)) = out {
            return *resume;
        }
    }
    panic!("a held continuation: {out:?}");
}

fn stray() -> (Engine, Env<Limits>, crate::Assignment) {
    let (mut engine, env, assembled) = committed_claim();
    let Assembled::Run { assignment, .. } = assembled else { panic!("a durable claim") };
    let attempt = Token::new(assignment.attempt);
    // The fleet has restarted; its worker lists the durable claim before adoption.
    engine.core_mut().fleet = run_choice::placement_fleet(engine.core(), &env.limits);
    let hello_out = host(
        &mut engine,
        &env,
        FIRST,
        host::In::Hello {
            worker: 0,
            hello: link::Hello {
                fresh: false,
                reads_usage: true,
                jobs: Box::new([]),
                bounds: fixtures::bounds(),
                slots: 1,
                stop_bound: Duration::ZERO,
                workstreams: Box::new([]),
                hosting: Box::new([link::Hosting { run: RUN, attempt, phase: link::Phase::Active }]),
            },
        },
    );
    let attempts = engine.core().fleet.attempt_views().into_boxed();
    let [reported] = attempts.as_ref() else { panic!("the worker lists one stray: {hello_out:?} {attempts:?}") };
    assert_eq!((reported.run, reported.attempt, reported.state), (RUN, attempt, fleet::AttemptState::Stray));
    (engine, env, *assignment)
}

#[test]
fn a_turn_writes_its_body_before_its_held_acknowledgement() {
    let (mut engine, env, attempt) = assigned();
    let before = engine.core().transcript_bytes();
    let out = host(&mut engine, &env, FIRST, turn(attempt));
    let mut journal = Journal::uncapped(32, 0);
    let mut decision = journal.decide();
    let mut saw_turn = false;
    for output in out.into_boxed() {
        match output {
            Out::Write(write) => {
                if let crate::Write::Save(Record::Core(CoreRecord::Turn(row))) = &write {
                    assert_eq!((row.transcript.as_ref(), row.turn), (TURN_BODY, 1));
                    saw_turn = true;
                }
                decision.push_write(write);
            }
            Out::Held(Peer::Resume(resume)) => decision.push_held(resume),
            Out::Held(Peer::Host(_, Down::Link(link::LinkDown::TurnKept { .. })))
            | Out::Now(Peer::Host(_, Down::Link(link::LinkDown::TurnKept { .. }))) => {
                panic!("the turn acknowledgement follows durability");
            }
            Out::Core(_) | Out::Ask(..) | Out::Held(_) | Out::Now(_) => {}
        }
    }
    assert!(saw_turn, "the live turn and its body reach the write in the input decision");
    assert_eq!(engine.core().transcript_bytes(), before, "the body has left in the write");
    journal.accept(decision);
    let mut released = Queue::uncapped();
    journal.release(&mut released);
    assert!(released.is_empty(), "the turn is not durable yet");
    let commit = journal.commit().expect("the turn has writes");
    journal.committed(commit.number);
    journal.release(&mut released);
    let resume = released.pop().expect("commit releases the turn acknowledgement continuation");
    let ack = step(&mut engine, &env, In::Resume(resume));
    for output in &ack {
        if let Out::Held(Peer::Host(FIRST, Down::Link(link::LinkDown::TurnKept { run: RUN, attempt: kept, turn: 1 }))) =
            output
        {
            assert_eq!(*kept, attempt);
            return;
        }
    }
    panic!("held turn acknowledgement: {ack:?}");
}

fn adopt(engine: &mut Engine, env: &Env<Limits>, assignment: crate::Assignment) -> Queue<Out> {
    step(
        engine,
        env,
        In::Core(Event::Fleet(fleet::Event::Adopt {
            reply_to: ReplyTo::new(RUN),
            run: RUN,
            attempt: Token::new(assignment.attempt),
            worker: Some(0),
            kept: 0,
            kept_part: 0,
            kind: fleet::HostKind::Worker,
            worked: false,
            holds: Box::new([]),
            grants: assignment.grants,
        })),
    )
}

fn stray_with_turn_and_part() -> (Engine, Env<Limits>, crate::Assignment, u64) {
    let (mut engine, env, assignment) = stray();
    let attempt = Token::new(assignment.attempt);
    let before = engine.core().transcript_bytes();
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
    assert_eq!(engine.core().transcript_bytes(), before + turn_bytes + part_bytes);
    adopt(&mut engine, &env, assignment);
    let turn_out = place(&mut engine, &env);
    let mut turn_saved = None;
    for output in &turn_out {
        if let Out::Write(crate::Write::Save(Record::Core(CoreRecord::Turn(row)))) = output {
            turn_saved = Some(row.transcript.as_ref());
        }
    }
    assert_eq!(turn_saved, Some(TURN_BODY), "adoption hands the turn on: {turn_out:?}");
    assert_eq!(engine.core().transcript_bytes(), before + part_bytes, "only the stray part is still held");
    let part_out = place(&mut engine, &env);
    let mut part_saved = None;
    for output in &part_out {
        if let Out::Write(crate::Write::Save(Record::Core(CoreRecord::Part(row)))) = output {
            part_saved = Some(row.body.as_ref());
        }
    }
    assert_eq!(part_saved, Some(PART_BODY), "adoption hands the part on: {part_out:?}");
    assert_eq!(engine.core().fleet.transcript_bytes(), 0, "the fleet has handed both bodies on");
    assert_eq!(engine.core().transcript_bytes(), before + part_bytes, "only the saved resume part counts now");
    step(&mut engine, &env, In::Resume(resume_from(&turn_out)));
    step(&mut engine, &env, In::Resume(resume_from(&part_out)));
    host(&mut engine, &env, FIRST, numbered_turn(attempt, 2, None));
    assert_eq!(engine.core().transcript_bytes(), before, "the following admitted turn retires the saved part");
}

#[test]
fn fencing_a_stray_releases_its_turn_and_part_without_writes() {
    let (mut engine, env, assignment, before) = stray_with_turn_and_part();
    let attempt = Token::new(assignment.attempt);
    let bytes = skein_lib::length::len_u64(TURN_BODY.len() + PART_BODY.len());
    assert_eq!(engine.core().transcript_bytes(), before + bytes);
    let fenced = step(&mut engine, &env, In::Core(Event::Fleet(fleet::Event::Cancel { run: RUN, attempt })));
    let turn = place(&mut engine, &env);
    let part = place(&mut engine, &env);
    for out in [&fenced, &turn, &part] {
        no_piece_writes(out);
    }
    assert_eq!(engine.core().transcript_bytes(), before, "the fence released both bodies");
}

fn no_piece_writes(out: &Queue<Out>) {
    for output in out {
        if let Out::Write(crate::Write::Save(Record::Core(CoreRecord::Turn(_) | CoreRecord::Part(_)))) = output {
            panic!("a discarded piece cannot reach a write: {output:?}");
        }
    }
}

#[test]
fn read_task_and_stop_refusals_return_busy_without_retaining_turns() {
    for (number, read, stopping) in [(1, Some(Token::new(99)), false), (2, None, false), (1, None, true)] {
        let (mut engine, env, attempt) = assigned();
        if stopping {
            step(&mut engine, &env, In::Core(Event::Stopping));
        }
        let before = engine.core().transcript_bytes();
        let out = host(&mut engine, &env, FIRST, numbered_turn(attempt, number, read));
        let mut busy = None;
        for output in &out {
            if let Out::Held(Peer::Host(FIRST, Down::TurnBusy { run: RUN, attempt, turn })) = output {
                busy = Some((*attempt, *turn));
            }
        }
        assert_eq!(busy, Some((attempt, number)), "the refused turn gets busy: {out:?}");
        no_piece_writes(&out);
        assert_eq!(engine.core().transcript_bytes(), before, "no refused body was retained");
        assert_eq!(engine.core().fleet.turns(), 0, "busy releases the admission");
    }
}

fn ending(attempt: Token, ending: link::Ending) -> host::In {
    host::In::Up(link::LinkUp::Answer {
        run: RUN,
        attempt,
        answer: link::RunAnswer { read: None, refused: Box::new([]), turns: 0, spent: 0, ending },
    })
}

#[test]
fn a_parked_host_gets_an_ack_only_after_its_reading_returns() {
    let (mut engine, env, attempt) = assigned();
    let out = host(
        &mut engine,
        &env,
        FIRST,
        ending(attempt, link::Ending::Parked { work: link::Work { left: None, saved: None } }),
    );
    let mut payload = None;
    for output in &out {
        if let Out::Now(Peer::Host(
            FIRST,
            Down::Answer {
                payload: token,
                run: RUN,
                attempt: actual,
                end: Some(tasks::End::Parked),
                receipt: None,
                ..
            },
        )) = output
        {
            assert_eq!(*actual, attempt);
            payload = Some(*token);
        }
    }
    let payload = payload.expect("the engine reads the parked ending");
    let wrong = host(&mut engine, &env, SECOND, parked(payload));
    assert!(wrong.is_empty(), "another channel cannot read the handed-out answer");
    let out = host(&mut engine, &env, FIRST, parked(payload));
    let mut ended = false;
    for output in &out {
        if let Out::Write(crate::Write::Save(Record::Core(CoreRecord::RunProof(proof)))) = output
            && proof.terminal.is_some()
        {
            ended = true;
        }
    }
    assert!(ended, "a durable terminal follows the reading: {out:?}");
    let ack = step(&mut engine, &env, In::Resume(resume_from(&out)));
    for output in &ack {
        if let Out::Held(Peer::Host(FIRST, Down::Link(link::LinkDown::Acknowledge { run: RUN, attempt: actual }))) =
            output
        {
            assert_eq!(*actual, attempt);
            return;
        }
    }
    panic!("held terminal acknowledgement: {ack:?}");
}

fn parked(payload: Token) -> host::In {
    host::In::Answer { payload, end: tasks::End::Parked, saved: None, invalid_saved: false }
}

#[test]
fn a_finished_run_hands_out_the_opaque_outcome() {
    let (mut engine, env, attempt) = assigned();
    let out = host(
        &mut engine,
        &env,
        FIRST,
        ending(
            attempt,
            link::Ending::Ended { outcome: b"result".as_slice().into(), work: link::Work { left: None, saved: None } },
        ),
    );
    for output in &out {
        if let Out::Now(Peer::Host(
            FIRST,
            Down::Answer { run: RUN, attempt: actual, ending: Ending::Run(ending), end: None, .. },
        )) = output
            && let link::Ending::Ended { outcome, .. } = ending.as_ref()
        {
            assert_eq!((*actual, outcome.as_ref()), (attempt, b"result".as_slice()));
            return;
        }
    }
    panic!("only the protocol reads a finished run: {out:?}");
}

const CONNECTOR: jig_domain_contract::Connector = jig_domain_contract::Connector(8);
const OWNER: Token = Token::new(56);
const DEADLINE: Duration = Duration::from_secs(30);

fn call(attempt: Token, name: &[u8], writes: bool, decoded: host::Decoded) -> host::In {
    host::In::Call(Box::new(host::Call {
        run: RUN,
        attempt,
        name: name.into(),
        tool: b"message".as_slice().into(),
        writes,
        deadline: DEADLINE,
        decoded,
    }))
}

fn staged(attempt: Token, name: &[u8]) -> host::In {
    call(attempt, name, false, host::Decoded::Staged { completion: 1, position: 0, connector: CONNECTOR, owner: OWNER })
}

fn call_key(attempt: Token) -> crate::CallKey {
    crate::CallKey { task: RUN.raw(), attempt: attempt.raw(), completion: 1, position: 0 }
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
            host::Decoded::Action {
                completion: 1,
                position: 0,
                action: crate::NamedAction::Message {
                    target: 1,
                    kind: tasks::MessageKind::Words,
                    words: b"hello".as_slice().into(),
                },
            },
        ),
    );
    let mut journal = Journal::uncapped(32, 0);
    let mut decision = journal.decide();
    let mut writes = 0_u32;
    for output in out.into_boxed() {
        match output {
            Out::Write(write) => {
                if let crate::Write::Save(Record::Core(CoreRecord::Call(record))) = &write {
                    assert_eq!(record.key, key);
                    let crate::CallPart::Sent { .. } = record.part else { panic!("sent: {:?}", record.part) };
                    writes += 1;
                }
                decision.push_write(write);
            }
            Out::Core(Request::Held(held)) => {
                if let Held::CallAnswer { to, key: decided, .. } = *held {
                    assert_eq!(decided, key);
                    decision.push_held(to);
                }
            }
            Out::Now(Peer::Host(_, Down::Relayed { .. })) | Out::Held(Peer::Host(_, Down::Relayed { .. })) => {
                panic!("no relay before the decision commits")
            }
            Out::Core(_) | Out::Ask(..) | Out::Held(_) | Out::Now(_) => {}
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
    let out = step(&mut engine, &env, In::Hosting(Hosting::Answered { to, answer: Some(expected.clone()) }));
    let [Out::Held(Peer::Host(FIRST, Down::Relayed { run: RUN, attempt: actual, call, answer }))] = &*out.into_boxed()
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
    let before = engine.core().transcript_bytes();
    let call = terminal(false, b"ok");
    let bytes = call.owned_bytes().expect("bounded answer");
    let input = In::Hosting(Hosting::Rendered { to, key, call: call.clone() });
    assert!(!input.new_work());
    let mut out = step(&mut engine, &env, input);
    let Some(Out::Write(write @ Write::Save(Record::Core(CoreRecord::Call(_))))) = out.pop() else {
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
    let Some(Out::Held(Peer::Resume(resume))) = out.pop() else { panic!("the relay waits for a resume") };
    assert!(out.is_empty(), "the root has no settlement output or early relay");
    assert_eq!(engine.core().transcript_bytes(), before.checked_add(bytes).unwrap());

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
    let out = step(&mut engine, &env, In::Resume(resume)).into_boxed();
    let [Out::Now(Peer::Host(FIRST, Down::Relayed { run: RUN, attempt: actual, call, answer }))] = out.as_ref() else {
        panic!("one relayed answer: {out:?}");
    };
    assert_eq!((*actual, call.as_ref(), answer.as_ref()), (attempt, b"opaque name".as_slice(), Some(&expected)));
    assert_eq!(engine.core().transcript_bytes(), before);
    assert!(step(&mut engine, &env, In::Resume(resume)).is_empty(), "a resume is consumed once");
}

fn admit_staged(engine: &mut Engine, env: &Env<Limits>, attempt: Token, name: &[u8]) -> (ReplyTo, crate::CallKey) {
    let mut out = host(engine, env, FIRST, staged(attempt, name));
    let Some(Out::Ask(
        CONNECTOR,
        jig_domain_contract::Ask::Requests(jig_domain_contract::requests::Ask::Call { to, key, .. }),
    )) = out.pop()
    else {
        panic!("one staged call admitted");
    };
    assert!(out.is_empty());
    (to, key)
}

fn retain_part(engine: &mut Engine, env: &Env<Limits>, to: ReplyTo, key: crate::CallKey) -> ReplyTo {
    let out = step(engine, env, In::Core(Event::NamedAnswer { to, key, part: crate::CallPart::Unavailable }));
    for output in out.into_boxed() {
        if let Out::Core(Request::Held(held)) = output
            && let Held::CallAnswer { to, key: decided, .. } = *held
        {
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
            engine.core_mut().counters.deployment.calls = u64::MAX;
        }
        let right = to.into_token();
        let mut out = step(
            &mut engine,
            &env,
            In::Hosting(Hosting::Rendered { to: ReplyTo::new(right), key, call: call.clone() }),
        );
        let Some(Out::Core(Request::Now(refused))) = out.pop() else { panic!("one settlement refusal: {name:?}") };
        let Now::SettledCallRefused { to, key: refused_key, name: refused_name, tool } = *refused else {
            panic!("settlement refusal address")
        };
        let token = to.into_token();
        assert_eq!((token, refused_key, refused_name.as_ref(), &tool), (right, key, name, &call.tool));
        assert!(out.is_empty(), "a refusal writes nothing and holds nothing");
        assert!(!engine.core().call_settled.contains_key(&key));

        let refusal = terminal(true, b"busy");
        let out = step(
            &mut engine,
            &env,
            In::Hosting(Hosting::Answered { to: ReplyTo::new(token), answer: Some(refusal.clone()) }),
        )
        .into_boxed();
        let [Out::Now(Peer::Host(FIRST, Down::Relayed { run: RUN, attempt: actual, call, answer }))] = out.as_ref()
        else {
            panic!("the root can still answer the original call: {out:?}");
        };
        assert_eq!((*actual, call.as_ref(), answer.as_ref()), (attempt, name, Some(&refusal)));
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
        Out::Ask(
            CONNECTOR,
            jig_domain_contract::Ask::Requests(jig_domain_contract::requests::Ask::Call {
                owner: OWNER,
                key,
                deadline,
                ..
            }),
        ),
    ] = out.as_ref()
    else {
        panic!("one take-up, no drop: {out:?}")
    };
    assert_eq!((*key, deadline.as_nanos()), (call_key(attempt), env.wall.as_nanos() + DEADLINE.as_nanos()));
}

fn assert_refused(engine: &mut Engine, env: &Env<Limits>, attempt: Token, name: &[u8], expected: Option<SettledCall>) {
    let out = host(engine, env, FIRST, staged(attempt, name)).into_boxed();
    let [
        Out::Now(Peer::Host(FIRST, Down::Relayed { run: RUN, attempt: actual, call, answer })),
        Out::Ask(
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
fn a_staged_call_beyond_the_call_room_is_busy_and_dropped() {
    let (mut engine, env, attempt) = assigned();
    for n in 0..env.limits.fleet.calls {
        let out = host(&mut engine, &env, FIRST, staged(attempt, &n.to_be_bytes())).into_boxed();
        let [Out::Ask(CONNECTOR, jig_domain_contract::Ask::Requests(jig_domain_contract::requests::Ask::Call { .. }))] =
            out.as_ref()
        else {
            panic!("one admitted call: {out:?}")
        };
    }
    assert_refused(&mut engine, &env, attempt, b"n1", None);
}

#[test]
fn a_staged_call_while_stopping_is_busy_and_dropped() {
    let (mut engine, env, attempt) = assigned();
    step(&mut engine, &env, In::Core(Event::Stopping));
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
        let [Out::Now(Peer::Host(FIRST, Down::Relayed { run: RUN, attempt: actual, call, answer }))] = out.as_ref()
        else {
            panic!("one answer, no commit: {out:?}")
        };
        assert_eq!((*actual, call.as_ref(), answer.as_ref()), (attempt, b"n1".as_slice(), Some(&expected)));
    }
}

fn word(number: u64) -> tasks::Word {
    tasks::Word {
        number,
        from: tasks::Party::Person(1),
        kind: tasks::MessageKind::Words,
        words: b"message".as_slice().into(),
        at: Wall::EPOCH,
        hits: 1,
        eligible: true,
    }
}

fn held_word(engine: &mut Engine, env: &Env<Limits>, attempt: Token, word: tasks::Word) -> Queue<Out> {
    let mut requests = Queue::uncapped();
    requests.push(Request::Held(Box::new(Held::Relay {
        task: RUN.raw(),
        attempt: attempt.raw(),
        previous: None,
        word,
    })));
    let mut out = Queue::uncapped();
    engine::append(engine, env, requests, &mut out);
    out
}

#[test]
fn a_held_message_is_retained_until_the_journal_resumes_it() {
    let (mut engine, env, attempt) = assigned();
    let before = engine.core().transcript_bytes();
    let word = word(19);
    let out = held_word(&mut engine, &env, attempt, word.clone());
    assert_eq!(out.len(), 1, "one held continuation");
    assert_eq!(
        engine.core().transcript_bytes(),
        before.checked_add(7).expect("fixture word bytes"),
        "word is owned by the engine while held"
    );
    let out = step(&mut engine, &env, In::Resume(resume_from(&out)));
    assert_eq!(engine.core().transcript_bytes(), before, "the word now belongs to the delivery");
    for output in &out {
        if let Out::Held(Peer::Host(FIRST, Down::Message { run: RUN, attempt: actual, word: actual_word })) = output {
            assert_eq!((*actual, actual_word), (attempt, &word));
            return;
        }
    }
    panic!("the placed host gets the same word: {out:?}");
}

#[test]
fn an_undelivered_message_releases_its_continuation_bytes() {
    let (mut engine, env, attempt) = assigned();
    let before = engine.core().transcript_bytes();
    let message = word(19);
    let bytes = skein_lib::length::len_u64(message.words.len());
    let out = held_word(&mut engine, &env, attempt, message);
    assert_eq!(engine.core().transcript_bytes(), before + bytes);
    host(&mut engine, &env, FIRST, host::In::Lost);
    let out = step(&mut engine, &env, In::Resume(resume_from(&out)));
    for output in &out {
        if let Out::Held(Peer::Host(_, Down::Message { .. })) | Out::Now(Peer::Host(_, Down::Message { .. })) = output {
            panic!("the lost host receives no message: {out:?}");
        }
    }
    assert_eq!(engine.core().transcript_bytes(), before, "the undelivered word was dropped");
}

#[test]
fn a_turn_over_fleet_room_is_busy_and_not_retained() {
    let (mut engine, env, assignment) = stray();
    let attempt = Token::new(assignment.attempt);
    for number in 1..=env.limits.fleet.turns {
        let out = host(&mut engine, &env, FIRST, part(attempt, number));
        assert!(out.is_empty(), "the fleet has room for this stray part: {out:?}");
    }
    let before = engine.core().transcript_bytes();
    let mut out = host(&mut engine, &env, FIRST, turn(attempt));
    let Some(Out::Held(Peer::Host(FIRST, Down::TurnBusy { run: RUN, attempt: refused, turn: 1 }))) = out.pop() else {
        panic!("a busy turn hand-out: {out:?}");
    };
    assert_eq!(refused, attempt);
    assert!(out.is_empty(), "over-room turn produces only busy");
    assert_eq!(engine.core().transcript_bytes(), before, "no body was kept");
}

fn receipted(attempt: Token, id: u64, invalid: bool) -> host::In {
    let host::In::Up(up) = ending(
        attempt,
        link::Ending::Ended { outcome: b"result".as_slice().into(), work: link::Work { left: None, saved: None } },
    ) else {
        unreachable!("wire answer")
    };
    host::In::Receipted { up, receipt: Token::new(id), invalid }
}

fn receipts(out: &[Out]) -> Box<[(&'static str, Token)]> {
    let mut found = Queue::uncapped();
    for output in out {
        if let Out::Now(Peer::Host(FIRST, Down::Answer { receipt: Some(id), .. })) = output {
            found.push(("answered", *id));
        }
        if let Out::Now(Peer::Host(FIRST, Down::Dropped { receipt })) = output {
            found.push(("dropped", *receipt));
        }
    }
    found.into_boxed()
}

fn assert_no_answer(out: &[Out]) {
    for output in out {
        if let Out::Now(Peer::Host(_, Down::Answer { .. })) = output {
            panic!("discarded answer was handed out: {output:?}");
        }
    }
}

#[test]
fn the_fenced_answer_returns_its_receipt_and_not_the_duplicates_or_stale_ones() {
    let (mut engine, env, assignment) = stray();
    let attempt = Token::new(assignment.attempt);
    let pending = host(&mut engine, &env, FIRST, receipted(attempt, 1, false));
    assert!(receipts(&pending.into_boxed()).is_empty(), "a stray answer waits for adoption");
    for (attempt, id) in [(attempt, 2), (Token::new(99), 3)] {
        let out = host(&mut engine, &env, FIRST, receipted(attempt, id, false)).into_boxed();
        assert_eq!(receipts(&out).as_ref(), &[("dropped", Token::new(id))]);
        assert_no_answer(&out);
    }
    let adopted = adopt(&mut engine, &env, assignment);
    assert_eq!(receipts(&adopted.into_boxed()).as_ref(), &[("answered", Token::new(1))]);
    assert!(receipts(&place(&mut engine, &env).into_boxed()).is_empty(), "a fenced receipt leaves only once");
}

fn problem() -> tasks::Problem {
    tasks::Problem { task: None, why: tasks::Refusal::Attempt, blocked_by: None, recipe: None, capacity: None }
}

fn refuse(engine: &mut Engine, env: &Env<Limits>, request: Token, problem: tasks::Problem) -> Box<[Out]> {
    let mut requests = Queue::uncapped();
    requests.push(Request::Now(Box::new(Now::Host(crate::host_work::HostWork::RefusedPayload { request, problem }))));
    let mut out = Queue::uncapped();
    engine::append(engine, env, requests, &mut out);
    out.into_boxed()
}

#[test]
fn an_unfenced_answer_returns_its_receipt_once_on_refusal_or_link_loss() {
    for loss in [false, true] {
        let (mut engine, env, assignment) = stray();
        let attempt = Token::new(assignment.attempt);
        let out = host(&mut engine, &env, FIRST, receipted(attempt, 9, false));
        assert!(out.is_empty(), "the answer waits for adoption");
        // The first answer is the first retained payload in the host namespace.
        let payload = Token::tagged(15, 1).unwrap();
        let out = if loss {
            host(&mut engine, &env, FIRST, host::In::Lost).into_boxed()
        } else {
            refuse(&mut engine, &env, payload, problem())
        };
        assert_eq!(receipts(&out).as_ref(), &[("dropped", Token::new(9))]);
        assert_no_answer(&out);
        let after = host(&mut engine, &env, FIRST, host::In::Lost);
        assert!(receipts(&after.into_boxed()).is_empty(), "a second disposal cannot return the receipt again");
    }
}

#[test]
fn invalid_answer_parts_change_the_fleets_reading_not_the_wire_ending() {
    let (mut engine, env, attempt) = assigned();
    for _ in 0..env.limits.fleet.facts {
        let _pending = engine.core_mut().fleet.pop_fact();
    }
    let out = host(&mut engine, &env, FIRST, receipted(attempt, 1, true)).into_boxed();
    assert_eq!(receipts(&out).as_ref(), &[("answered", Token::new(1))]);
    let mut opaque = false;
    for output in &out {
        if let Out::Now(Peer::Host(FIRST, Down::Answer { ending: Ending::Run(ending), end: None, .. })) = output
            && let link::Ending::Ended { .. } = ending.as_ref()
        {
            opaque = true;
        }
    }
    assert!(opaque, "the original wire terminal is handed out");
    let mut failed = false;
    for _ in 0..env.limits.fleet.facts {
        let Some(fact) = engine.core_mut().fleet.pop_fact() else { break };
        if let fleet::Fact::Answered { answer } = fact {
            assert_eq!(answer, fleet::Answer::Failed { turned: None });
            failed = true;
        }
    }
    assert!(failed, "fleet classified the fenced terminal");
}

#[test]
fn a_receipted_non_answer_steps_and_immediately_returns_its_receipt() {
    let (mut engine, env) = fresh(Box::new([]));
    hello(&mut engine, &env, FIRST, 0, Box::new([]));
    let out = host(
        &mut engine,
        &env,
        FIRST,
        host::In::Receipted { up: link::LinkUp::Draining, receipt: Token::new(1), invalid: true },
    )
    .into_boxed();
    assert_eq!(receipts(&out).as_ref(), &[("dropped", Token::new(1))]);
    assert!(first_view(&engine).unwrap().draining, "the link record still drains its host");
}

fn ask(attempt: Token, decoded: host::Asked) -> host::In {
    host::In::Ask(Box::new(host::Ask { run: RUN, attempt, number: 1, decoded }))
}

fn assert_asked(out: &Out, channel: Channel, attempt: Token, expected: link::AskAnswer) {
    let Out::Now(Peer::Host(at, Down::Link(link::LinkDown::Asked { run: RUN, attempt: from, number: 1, answer }))) =
        out
    else {
        panic!("one numbered ask answer: {out:?}");
    };
    assert_eq!((*at, *from, answer), (channel, attempt, &expected));
}

#[test]
fn a_staged_ask_is_taken_up_once_and_answered_without_a_commit() {
    use jig_domain_contract::{Ask, requests};
    let (mut engine, env, attempt) = assigned();
    let input = ask(attempt, host::Asked::Staged { connector: CONNECTOR, owner: OWNER });
    assert!(In::Host(FIRST, ask(attempt, host::Asked::Answered(link::AskAnswer::Refused))).new_work());
    let out = host(&mut engine, &env, FIRST, input).into_boxed();
    let [
        Out::Ask(
            CONNECTOR,
            Ask::Requests(requests::Ask::Asked { owner: OWNER, channel, run: RUN, attempt: from, number: 1 }),
        ),
    ] = out.as_ref()
    else {
        panic!("one take-up and nothing yet to the host: {out:?}");
    };
    assert_eq!((*channel, *from), (FIRST.0, attempt));
    let answer = link::AskAnswer::Bytes(b"answer".as_slice().into());
    let input = In::Hosting(Hosting::Asked { channel: FIRST, run: RUN, attempt, number: 1, answer: answer.clone() });
    assert!(!input.new_work());
    let out = step(&mut engine, &env, input).into_boxed();
    let [answered] = out.as_ref() else { panic!("only the answer expected: {out:?}") };
    assert_asked(answered, FIRST, attempt, answer);
}

#[test]
fn a_staged_ask_from_the_wrong_channel_is_refused_and_dropped() {
    use jig_domain_contract::{Ask, requests};
    let (mut engine, env, attempt) = assigned();
    let input = ask(attempt, host::Asked::Staged { connector: CONNECTOR, owner: OWNER });
    let out = host(&mut engine, &env, SECOND, input).into_boxed();
    let [answered, Out::Ask(CONNECTOR, Ask::Requests(requests::Ask::Drop { owner: OWNER }))] = out.as_ref() else {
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
