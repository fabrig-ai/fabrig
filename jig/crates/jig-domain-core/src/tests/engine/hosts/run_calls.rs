use super::*;
use crate::documents::{Document, Run, Watched};
use crate::engine::{party, store};
use crate::reads::{Read, Standing, TaskTextField};
use jig_domain_contract::Ask;
use jig_domain_views::CallIdentity;

const WATCH: Token = Token::new(30);
const TOOL: &[u8] = b"read_task";
const INPUT: &[u8] = br#"{"task":19177}"#;

fn document(out: &Queue<Request>) -> Option<&Run> {
    for request in out {
        if let Request::Held(Peer::Party(party::Out::Delivery { watcher: WATCH, document, .. })) = request {
            let Document::Run(run) = document.as_ref() else { panic!("run document") };
            return Some(run);
        }
    }
    None
}

fn watched() -> (Engine, Env<Limits>, Token) {
    let (engine, env, assembled) = committed_claim_with_calls(0, false, 2);
    let (mut engine, mut env, attempt) = assign(engine, env, assembled);
    env.wall = Wall::from_nanos(10);
    let identity = engine.core.people.identity(1).expect("run owner").clone();
    let signed = step(
        &mut engine,
        &env,
        Event::Party(party::In::SignIn { until: None, held: None, reply_to: ReplyTo::new(WATCH), identity }),
    );
    let mut sign_in = None;
    for request in &signed {
        if let Request::Held(Peer::Party(party::Out::Reply {
            reply: jig_domain_people::Reply::SignedIn { sign_in: session, .. },
            ..
        })) = request
        {
            sign_in = Some(*session);
        }
    }
    let sign_in = sign_in.expect("run owner signed in");
    let out = step(
        &mut engine,
        &env,
        Event::Party(party::In::Watch {
            watcher: WATCH,
            sign_in,
            subject: Watched::Run { task: RUN.raw() },
            window: tests::window(),
        }),
    );
    let Some(run) = document(&out) else { panic!("initial run document: {out:?}") };
    assert_eq!(run.attempt, Some(attempt.raw()));
    assert!(run.call.is_none());
    assert!(run.background.is_empty(), "a host that tells none leaves the run empty");
    assert!(taken(&mut engine, &env).is_empty());
    (engine, env, attempt)
}

fn taken(engine: &mut Engine, env: &Env<Limits>) -> Queue<Request> {
    step(engine, env, Event::Party(party::In::Delivered { watcher: WATCH }))
}

fn read(attempt: Token, position: u32, name: &[u8]) -> host::In {
    host::In::Call(Box::new(host::Call {
        run: RUN,
        attempt,
        name: name.into(),
        tool: TOOL.into(),
        input: INPUT.into(),
        writes: false,
        deadline: DEADLINE,
        decoded: host::Decoded::Read {
            completion: 2,
            position,
            standing: Standing::Itself,
            read: Read::RelatedTaskText { task: 19177, field: TaskTextField::Specification, from: 0, room: 80 },
        },
    }))
}

fn pending_load(out: &Queue<Request>) -> Token {
    for request in out {
        if let Request::Held(Peer::Store(store::Out::Load { load, range: store::Range::Read(_) })) = request {
            return *load;
        }
    }
    panic!("the read is waiting on the store: {out:?}")
}

fn call_identity(attempt: Token, id: &[u8]) -> CallIdentity {
    CallIdentity { owner: attempt, sequence: 2, retry: 0, id: id.into() }
}

#[test]
fn a_host_read_is_named_while_its_load_is_pending() {
    let (mut engine, env, attempt) = watched();
    let out = host(&mut engine, &env, FIRST, read(attempt, 1, b"provider name"));
    pending_load(&out);
    let made = document(&out).expect("updated run document").call.as_ref().expect("the pending host read is named");
    assert_eq!(made.identity, call_identity(attempt, b"1"));
    assert_eq!((made.tool.as_ref(), made.input.as_ref(), made.cut, made.began), (TOOL, INPUT, false, Some(env.wall)));
}

fn load_answer(engine: &mut Engine, env: &Env<Limits>, load: Token) -> ReplyTo {
    let out = step(
        engine,
        env,
        Event::Store(store::In::Loaded { load, result: store::Answer::Failed(store::Failure::Gone) }),
    );
    assert!(document(&out).is_none(), "a load result has yet to become the host answer");
    for output in out.into_boxed() {
        if let Request::Now(Peer::Hosting(Assemble::Read { to, .. })) = output {
            return to;
        }
    }
    panic!("the store result reaches the read renderer")
}

fn read_answer(engine: &mut Engine, env: &Env<Limits>, to: ReplyTo, name: &[u8]) -> Queue<Request> {
    let out =
        step(engine, env, Event::Hosting(Hosting::Answered { to, answer: Some(terminal(true, b"unknown task")) }));
    let mut relayed = false;
    for output in &out {
        if let Request::Now(Peer::Host(FIRST, Down::Relayed { call, .. })) = output {
            assert_eq!(call.as_ref(), name);
            relayed = true;
        }
    }
    assert!(relayed, "the answer leaves for the host");
    out
}

#[test]
fn a_committed_turn_keeps_the_call_and_its_start_until_the_host_answer() {
    let (mut engine, mut env, attempt) = watched();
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
                bytes: b"writing".as_slice().into(),
            },
        }),
    );
    assert!(snapshot(&engine, &env).writing.is_some(), "there is provisional text to commit");
    let began = env.wall;
    let pending = host(&mut engine, &env, FIRST, read(attempt, 1, b"pending"));
    let load = pending_load(&pending);
    assert_eq!(document(&pending).unwrap().call.as_ref().unwrap().began, Some(began));
    assert!(taken(&mut engine, &env).is_empty());

    env.wall = Wall::from_nanos(began.as_nanos() + Duration::from_secs(3).as_nanos());
    let turn = host(&mut engine, &env, FIRST, turn(attempt));
    let resume = resume_from(&turn);
    let mut kept = step(&mut engine, &env, Event::Resume(resume));
    engine::finish(&mut engine, &env, &mut kept);
    let run = snapshot(&engine, &env);
    assert_eq!(run.committed_turn, 1);
    assert!(run.writing.is_none());
    assert_eq!(run.call, document(&pending).unwrap().call);
    if document(&turn).or(document(&kept)).is_some() {
        assert!(taken(&mut engine, &env).is_empty());
    }

    let to = load_answer(&mut engine, &env, load);
    let answered = read_answer(&mut engine, &env, to, b"pending");
    let run = document(&answered).expect("the answer clears the call in the next document");
    assert_eq!(run.committed_turn, 1);
    assert!(run.call.is_none());
}

#[test]
fn an_older_calls_answer_does_not_clear_the_latest_call() {
    let (mut engine, mut env, attempt) = watched();
    let first = host(&mut engine, &env, FIRST, read(attempt, 1, b"first"));
    let load_first = pending_load(&first);
    assert_eq!(document(&first).unwrap().call.as_ref().unwrap().identity, call_identity(attempt, b"1"));
    assert!(taken(&mut engine, &env).is_empty());

    env.wall = Wall::from_nanos(20);
    let second = host(&mut engine, &env, FIRST, read(attempt, 2, b"second"));
    let load_second = pending_load(&second);
    let made = document(&second).unwrap().call.as_ref().unwrap();
    assert_eq!(made.identity, call_identity(attempt, b"2"));
    assert_eq!(made.began, Some(env.wall));

    let to = load_answer(&mut engine, &env, load_first);
    let answered = read_answer(&mut engine, &env, to, b"first");
    assert!(document(&answered).is_none());
    assert!(taken(&mut engine, &env).is_empty(), "the older answer did not dirty the document");
    assert_eq!(snapshot(&engine, &env).call.as_ref(), Some(made));

    let to = load_answer(&mut engine, &env, load_second);
    let answered = read_answer(&mut engine, &env, to, b"second");
    assert!(document(&answered).expect("the latest answer changes the document").call.is_none());
}

fn snapshot(engine: &Engine, env: &Env<Limits>) -> Run {
    let Document::Run(run) = crate::documents::make(
        test_access::core(engine),
        &env.limits,
        1,
        &crate::documents::Subject::Run { task: RUN.raw() },
        &tests::window(),
        env.wall,
    )
    .unwrap() else {
        panic!("run document")
    };
    run
}

#[test]
fn decode_answers_record_replays_and_fleet_refusals_do_not_name_calls() {
    let (mut engine, env, attempt) = watched();
    let staged = host(&mut engine, &env, FIRST, staged(attempt, b"before replay"));
    let begun = document(&staged).expect("fresh connector take-up names its call");
    assert_eq!(
        begun.call.as_ref().unwrap().identity,
        CallIdentity { owner: attempt, sequence: 1, retry: 0, id: b"0".as_slice().into() }
    );
    assert!(taken(&mut engine, &env).is_empty());
    let mut call_reply = None;
    for output in staged.into_boxed() {
        if let Request::Ask(CONNECTOR, Ask::Requests(jig_domain_contract::requests::Ask::Call { to, key, .. })) = output
        {
            call_reply = Some((to, key));
        }
    }
    let (to, key) = call_reply.expect("connector took up the fresh call");
    let to = retain_part(&mut engine, &env, to, key);
    let rendered =
        step(&mut engine, &env, Event::Hosting(Hosting::Rendered { to, key, call: terminal(false, b"stored") }));
    assert!(document(&rendered).is_none());
    assert!(snapshot(&engine, &env).call.is_some(), "the rendered bytes await the journal before the answer leaves");
    let answered = step(&mut engine, &env, Event::Resume(resume_from(&rendered)));
    assert!(document(&answered).unwrap().call.is_none());
    assert!(taken(&mut engine, &env).is_empty());
    engine::reclaim(&mut engine);

    for (input, name, from_record, body) in [
        (
            call(attempt, b"decode", false, host::Decoded::Answered(terminal(false, b"decoded").answer)),
            b"decode".as_slice(),
            false,
            b"decoded".as_slice(),
        ),
        (super::staged(attempt, b"replay"), b"replay", true, b"stored"),
        (read(Token::new(attempt.raw() + 1), 1, b"stale"), b"stale", false, b"unavailable"),
    ] {
        let tapped = host(&mut engine, &env, FIRST, input);
        assert!(document(&tapped).is_none(), "{name:?} never began");
        let answer = if from_record { step(&mut engine, &env, Event::Resume(resume_from(&tapped))) } else { tapped };
        assert!(document(&answer).is_none());
        let mut relayed = false;
        for output in &answer {
            if let Request::Now(Peer::Host(FIRST, Down::Relayed { call, answer: Some(answer), .. })) = output {
                assert_eq!(call.as_ref(), name);
                let SettledAnswer::Host { body: shown, .. } = &answer.answer else { panic!("host answer") };
                assert_eq!(shown.as_ref(), body);
                relayed = true;
            }
        }
        assert!(relayed);
        assert!(snapshot(&engine, &env).call.is_none());
        engine::reclaim(&mut engine);
    }
}

#[test]
fn a_host_call_keeps_only_the_input_prefix_within_the_allowance() {
    let (mut engine, mut env, attempt) = watched();
    env.limits.views.text_bytes = 16;
    let out = host(&mut engine, &env, FIRST, read(attempt, 10, b"pending"));
    pending_load(&out);
    let made = document(&out).unwrap().call.as_ref().unwrap();
    assert_eq!(made.identity, call_identity(attempt, b"10"));
    assert_eq!((made.tool.as_ref(), made.input.as_ref(), made.cut), (TOOL, br#"{"tas"#.as_slice(), true));
}

fn background(
    engine: &mut Engine,
    env: &Env<Limits>,
    at: Channel,
    attempt: Token,
    change: link::BackgroundChange,
) -> Queue<Request> {
    host(engine, env, at, host::In::Up(link::LinkUp::Background { run: RUN, attempt, change }))
}

#[test]
fn a_background_begin_and_end_change_the_run_document_without_storing_anything() {
    let (mut engine, mut env, attempt) = watched();
    let number = 19;
    let description = Some(Box::from(b"Run the exit tests".as_slice()));
    env.wall = Wall::from_nanos(49);
    let begun = background(
        &mut engine,
        &env,
        FIRST,
        attempt,
        link::BackgroundChange::Begun { number, description: description.clone() },
    );
    let run = document(&begun).expect("start changes the watched run");
    assert_eq!(run.background.as_slice(), &[jig_domain_views::Background { description, began: env.wall }]);
    assert_volatile(&begun);
    assert!(taken(&mut engine, &env).is_empty());

    let foreign = background(&mut engine, &env, SECOND, attempt, link::BackgroundChange::Ended { number });
    assert!(document(&foreign).is_none());
    assert_eq!(snapshot(&engine, &env).background, run.background);

    let ended = background(&mut engine, &env, FIRST, attempt, link::BackgroundChange::Ended { number });
    assert!(document(&ended).expect("end changes the watched run").background.is_empty());
    assert_volatile(&ended);
}

fn assert_volatile(out: &Queue<Request>) {
    for request in out {
        if let Request::Write(_) = request {
            panic!("a background report is never written");
        }
    }
}

#[test]
fn a_lost_host_clears_background_while_the_same_attempt_is_adrift() {
    let (mut engine, env, attempt) = watched();
    let begun =
        background(&mut engine, &env, FIRST, attempt, link::BackgroundChange::Begun { number: 9, description: None });
    assert_eq!(document(&begun).unwrap().background.len(), 1);
    assert!(taken(&mut engine, &env).is_empty());

    let mut lost = host(&mut engine, &env, FIRST, host::In::Lost);
    assert!(snapshot(&engine, &env).background.is_empty(), "loss clears the view before delivery: {lost:?}");
    // Finish the fixture's pending projection before the decision releases watch marks.
    for _ in 0..env.limits.routes {
        if !engine.core.finish_owed() {
            break;
        }
        engine::finish(&mut engine, &env, &mut lost);
    }
    let Some(after) = document(&lost) else { panic!("host loss changes the watched run: {lost:?}") };
    assert_eq!(after.attempt, Some(attempt.raw()), "the attempt is still in its reconnect grace");
    assert!(after.background.is_empty());
}
