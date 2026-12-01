//! Waiting reads at the engine's read lane (`jig/docs/design/domain/engine/decisions.md`, 1.3).
use crate::engine::{self, Admit, Engine, Event, Peer, Request, application, party, store};
use crate::reads::{Answer, Read, Reader, Scope, Standing, Why};
use crate::tests::{loads, watch_core};
use crate::{CallKey, Limits, Timer, read_slots};
use skein_lib::{Env, Queue, ReplyTo, Time, Token, Wall};

const SIGN_IN: u64 = 10;
const FIRST: u64 = 100;
const SECOND: u64 = 101;
const THIRD: u64 = 102;
const FOURTH: u64 = 103;
const LIVE: u64 = 1;
const CALL: CallKey = CallKey { task: LIVE, attempt: 7, completion: 1, position: 0 };

fn fixture() -> (Engine, Env<Limits>) {
    let (mut core, mut limits) = watch_core();
    limits.load_slots = 2;
    core.loads = loads::Loads::new(read_slots(limits.load_slots), limits.load_slots, limits.tasks.tasks);
    let _header = core.decision_header(false);
    (Engine::from_core(core), Env { now: Time::ZERO, wall: Wall::EPOCH, limits })
}

fn ask(engine: &mut Engine, env: &Env<Limits>, task: u64) -> Queue<Request> {
    let mut out = Queue::uncapped();
    engine::step(
        engine,
        env,
        Event::Party(party::In::Read {
            reader: Reader::Party { reply: ReplyTo::new(Token::new(task)), sign_in: SIGN_IN },
            read: Read::Task { task },
        }),
        &mut out,
    );
    out
}

fn load(out: Queue<Request>, task: u64) -> Token {
    let [Request::Held(Peer::Store(store::Out::Load { load, range: store::Range::Read(range) }))] = &*out.into_boxed()
    else {
        panic!("one read load for {task}");
    };
    assert_eq!(range.scope, Scope::Task { task });
    *load
}

fn loaded(engine: &mut Engine, env: &Env<Limits>, name: Token) -> Queue<Request> {
    let mut out = Queue::uncapped();
    engine::step(
        engine,
        env,
        Event::Store(store::In::Loaded { load: name, result: store::Answer::Failed(store::Failure::Gone) }),
        &mut out,
    );
    out
}

fn advance(engine: &mut Engine, env: &Env<Limits>) -> Queue<Request> {
    let mut out = Queue::uncapped();
    engine::fire(engine, env, Timer::Advance, &mut out);
    out
}

#[test]
fn a_later_reader_cannot_overtake_a_waiting_one_between_reclaim_and_advance() {
    let (mut engine, env) = fixture();
    let first = load(ask(&mut engine, &env, FIRST), FIRST);
    let second = load(ask(&mut engine, &env, SECOND), SECOND);
    assert!(ask(&mut engine, &env, THIRD).is_empty(), "the third read waits without answering");
    assert!(engine::idle(&engine), "the waiting read cannot advance while slots are full");
    let _first_answer = loaded(&mut engine, &env, first);
    assert!(engine::idle(&engine), "a terminal charges its slot until reclaim");
    engine::reclaim(&mut engine);
    assert!(!engine::idle(&engine), "a waiting read with room owes work now");
    assert_eq!(engine::due(&engine, env.now, env.wall, Admit::Finishing), Some(Timer::Advance));
    assert_eq!(engine::next_deadline(&engine, env.now, env.wall, Admit::Finishing), Some(env.now));
    assert!(ask(&mut engine, &env, FOURTH).is_empty(), "the fourth read cannot steal the reclaimed slot");
    let _third = load(advance(&mut engine, &env), THIRD);
    assert!(engine::idle(&engine), "the fourth still waits while the third is in flight");
    let _second_answer = loaded(&mut engine, &env, second);
    engine::reclaim(&mut engine);
    let _fourth = load(advance(&mut engine, &env), FOURTH);
}

#[test]
fn a_waiting_read_by_an_old_attempt_leaves_the_room_to_the_next_reader() {
    let (mut engine, env) = fixture();
    engine.core.settings.configured_mut().tools.ask = jig_domain_authority::Tools(1);
    let first = load(ask(&mut engine, &env, FIRST), FIRST);
    let _second = load(ask(&mut engine, &env, SECOND), SECOND);
    let mut out = Queue::uncapped();
    engine::step(
        &mut engine,
        &env,
        Event::Hosting(engine::host::Hosting::Read {
            reader: Reader::Run { to: ReplyTo::new(Token::new(THIRD)), key: CALL, standing: Standing::Requester },
            read: Read::Task { task: THIRD },
        }),
        &mut out,
    );
    assert!(out.is_empty(), "the run's read waits");
    engine::step(
        &mut engine,
        &env,
        Event::Party(party::In::Read {
            reader: Reader::Application { reply: ReplyTo::new(Token::new(FOURTH)), party: 1 },
            read: Read::Task { task: FOURTH },
        }),
        &mut out,
    );
    assert!(out.is_empty(), "the application's read waits behind the run's");
    engine.core.runs.proof_mut(LIVE).expect("run proof").attempt = 8;
    let _first_answer = loaded(&mut engine, &env, first);
    engine::reclaim(&mut engine);
    let next = load(advance(&mut engine, &env), FOURTH);
    let out = loaded(&mut engine, &env, next).into_boxed();
    let [Request::Held(Peer::Application(application::Out::Read { reply, answer, .. }))] = &*out else {
        panic!("the application alone gets an answer");
    };
    assert_eq!(**answer, Answer::None(Why::Gone));
    assert_eq!(*reply, ReplyTo::new(Token::new(FOURTH)));
}

#[test]
fn stopping_answers_the_waiting_reads_busy_without_starting_them() {
    let (mut engine, env) = fixture();
    let _first = load(ask(&mut engine, &env, FIRST), FIRST);
    let _second = load(ask(&mut engine, &env, SECOND), SECOND);
    for waiting in [THIRD, FOURTH] {
        assert!(ask(&mut engine, &env, waiting).is_empty());
    }
    let mut out = Queue::uncapped();
    engine::step(&mut engine, &env, Event::Application(application::In::Stopping), &mut out);
    for waiting in [THIRD, FOURTH] {
        let Some(Request::Held(Peer::Party(party::Out::Read { reply, answer }))) = out.pop() else {
            panic!("one busy answer for each waiting read");
        };
        assert_eq!((reply.into_token().raw(), answer), (waiting, Answer::None(Why::Busy)));
    }
    let Some(Request::Held(Peer::Application(application::Out::Drained))) = out.pop() else {
        panic!("the busy answers precede drain completion: {out:?}");
    };
    assert!(out.is_empty(), "stopping starts no waiting load");
    assert!(advance(&mut engine, &env).is_empty());
}
