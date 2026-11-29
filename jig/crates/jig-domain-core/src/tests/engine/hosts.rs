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
    engine.use_host_port();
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

fn committed_claim(port: bool) -> (Engine, Env<Limits>, Assembled) {
    let (mut core, limits) = briefs::tree_with_sections(&[], tests::limits().brief);
    core.fleet = run_choice::placement_fleet(&core, &limits);
    run_choice::account(&mut core, &limits, accounts::Event::Want);
    run_choice::granted(&mut core, &limits, 1);
    let env = Env { now: Time::from_nanos(17), wall: Wall::EPOCH, limits };
    if !port {
        run_choice::host(&mut core, &limits, FIRST.0, &[b"scripted"]);
    }
    let mut engine = Engine::from_core(core);
    if port {
        engine.use_host_port();
        hello(&mut engine, &env, FIRST, 0, Box::new([]));
        host(&mut engine, &env, FIRST, host::In::Up(link::LinkUp::Logins { logins: Box::new([]) }));
    }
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
    let (mut engine, env, assembled) = committed_claim(true);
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
fn a_committed_claim_leaves_as_the_same_typed_assignment() {
    assigned();
}

#[test]
fn without_the_switch_a_placed_run_stays_a_core_held_assign() {
    let (mut engine, env, assembled) = committed_claim(false);
    let Assembled::Run { assignment, kinds, version, workstream } = assembled else { panic!("agent claim") };
    let attempt = Token::new(assignment.attempt);
    let out = step(
        &mut engine,
        &env,
        In::Core(Event::Fleet(fleet::Event::Start {
            reply_to: ReplyTo::new(RUN),
            run: RUN,
            attempt,
            workstream,
            kinds,
            version,
            placement: Some(assignment.run.placement),
            grants: assignment.grants,
            assignment: fleet::Assignment { turns: RUN, answered: RUN },
        })),
    );
    let following = place(&mut engine, &env);
    for out in out.iter().chain(&following) {
        if let Out::Core(Request::Held(held)) = out
            && let Held::Assign { channel, run: RUN, attempt: actual, .. } = **held
        {
            assert_eq!((channel, actual), (FIRST.0, attempt));
            return;
        }
    }
    panic!("the assignment is not wrapped by the disabled port");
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

fn turn(attempt: Token) -> host::In {
    host::In::Up(link::LinkUp::Turn {
        run: RUN,
        attempt,
        turn: link::Turn {
            turn: 1,
            opens_window: true,
            spent: 1,
            read: None,
            body: b"turn body".as_slice().into(),
            refused: Box::new([]),
        },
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
    let (mut engine, env, assembled) = committed_claim(true);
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
    let (mut engine, env, assignment) = stray();
    let attempt = Token::new(assignment.attempt);
    let before = engine.core().transcript_bytes();
    let waiting = host(&mut engine, &env, FIRST, turn(attempt));
    assert!(waiting.is_empty(), "the listed run's turn waits for adoption: {waiting:?}");
    assert_eq!(
        engine.core().transcript_bytes(),
        before.checked_add(9).expect("fixture body bytes"),
        "a turn received before adoption stays charged to the engine"
    );
    let request = Token::new(1);
    let problem = problem();
    let forwarded = refuse(&mut engine, &env, request, problem.clone());
    let [Out::Core(Request::Now(now))] = forwarded.as_ref() else { panic!("only the root refusal: {forwarded:?}") };
    let Now::Link(crate::LinkNow::RefusedPayload { request: got, problem: why }) = now.as_ref() else {
        panic!("unchanged root refusal: {now:?}");
    };
    assert_eq!((*got, why), (request, &problem));
    assert_eq!(
        engine.core().transcript_bytes(),
        before.checked_add(9).expect("fixture body bytes"),
        "a root continuation cannot take an engine payload under the same ordinal"
    );
    step(
        &mut engine,
        &env,
        In::Core(Event::Fleet(fleet::Event::Adopt {
            reply_to: ReplyTo::new(RUN),
            run: RUN,
            attempt,
            worker: Some(0),
            kept: 0,
            kept_part: 0,
            kind: fleet::HostKind::Worker,
            worked: false,
            holds: Box::new([]),
            grants: assignment.grants,
        })),
    );
    let out = place(&mut engine, &env);
    let mut wrote = false;
    for output in &out {
        if let Out::Write(crate::Write::Save(Record::Core(CoreRecord::Turn(row)))) = output {
            assert_eq!((row.transcript.as_ref(), row.turn), (b"turn body".as_slice(), 1));
            wrote = true;
        }
        if let Out::Held(Peer::Host(_, Down::Link(link::LinkDown::TurnKept { .. }))) = output {
            panic!("the turn acknowledgement follows durability");
        }
    }
    assert!(wrote, "kept turn write: {out:?}");
    assert_eq!(engine.core().transcript_bytes(), before, "the body has left in the write");
    let ack = step(&mut engine, &env, In::Resume(resume_from(&out)));
    for output in &ack {
        if let Out::Held(Peer::Host(
            FIRST,
            Down::Link(link::LinkDown::TurnKept { run: RUN, attempt: actual, turn: 1 }),
        )) = output
        {
            assert_eq!(*actual, attempt);
            return;
        }
    }
    panic!("held turn acknowledgement: {ack:?}");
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

#[test]
fn a_host_call_gets_its_answer_or_busy_under_the_same_name() {
    for (name, answer) in [
        (b"full".as_slice(), None),
        (
            b"ready".as_slice(),
            Some(SettledCall {
                serial: 0,
                tool: b"read".as_slice().into(),
                answer: SettledAnswer::Host { error: false, body: b"ok".as_slice().into() },
            }),
        ),
    ] {
        let (mut engine, env, attempt) = assigned();
        let out = host(
            &mut engine,
            &env,
            FIRST,
            host::In::Up(link::LinkUp::Call {
                run: RUN,
                attempt,
                contract: 1,
                call: name.into(),
                tool: b"read".as_slice().into(),
                writes: false,
                input: b"{}".as_slice().into(),
                deadline: Duration::from_secs(1),
            }),
        );
        let mut to = None;
        for output in out.into_boxed() {
            if let Out::Core(Request::Now(now)) = output
                && let Now::Call { to: target, run: RUN, attempt: actual, call } = *now
            {
                assert_eq!((actual, call.name.as_ref()), (attempt, name));
                to = Some(target);
            }
        }
        let to = to.expect("one opaque call for the root");
        let out = step(&mut engine, &env, In::Hosting(Hosting::Answered { to, answer: answer.clone() }));
        let mut answered = false;
        for output in &out {
            if let Out::Now(Peer::Host(FIRST, Down::Relayed { run: RUN, attempt: actual, call, answer: returned })) =
                output
            {
                assert_eq!((*actual, call.as_ref(), returned), (attempt, name, &answer));
                answered = true;
            }
        }
        assert!(answered, "one fenced call answer: {out:?}");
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
fn a_turn_over_host_payload_room_is_busy_and_not_retained() {
    let (mut engine, env, attempt) = assigned();
    let room = env.limits.fleet.turns.checked_add(env.limits.fleet.attempts).expect("fixture payload room");
    for number in 1..=room {
        let out = held_word(&mut engine, &env, attempt, word(u64::from(number)));
        resume_from(&out);
    }
    let before = engine.core().transcript_bytes();
    let mut out = host(&mut engine, &env, FIRST, turn(attempt));
    let Some(Out::Now(Peer::Host(FIRST, Down::TurnBusy { run: RUN, attempt: actual, turn: 1 }))) = out.pop() else {
        panic!("a busy turn hand-out");
    };
    assert_eq!(actual, attempt);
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
    let adopted = step(
        &mut engine,
        &env,
        In::Core(Event::Fleet(fleet::Event::Adopt {
            reply_to: ReplyTo::new(RUN),
            run: RUN,
            attempt,
            worker: Some(0),
            kept: 0,
            kept_part: 0,
            kind: fleet::HostKind::Worker,
            worked: false,
            holds: Box::new([]),
            grants: assignment.grants,
        })),
    );
    assert_eq!(receipts(&adopted.into_boxed()).as_ref(), &[("answered", Token::new(1))]);
    assert!(receipts(&place(&mut engine, &env).into_boxed()).is_empty(), "a fenced receipt leaves only once");
}

fn problem() -> tasks::Problem {
    tasks::Problem { task: None, why: tasks::Refusal::Attempt, blocked_by: None, recipe: None, capacity: None }
}

fn refuse(engine: &mut Engine, env: &Env<Limits>, request: Token, problem: tasks::Problem) -> Box<[Out]> {
    let mut requests = Queue::uncapped();
    requests.push(Request::Now(Box::new(Now::Link(crate::LinkNow::RefusedPayload { request, problem }))));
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
