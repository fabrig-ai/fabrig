//! Decoded requests carry fresh connector facts at take-up.
use super::*;
use jig_domain_contract::{Ask, requests};

fn staged_call(attempt: Token, named_tasks: Box<[u64]>) -> host::In {
    call(
        attempt,
        b"facts",
        false,
        host::Decoded::Staged {
            completion: 1,
            position: 0,
            connector: CONNECTOR,
            owner: OWNER,
            recorded: false,
            checks: Box::new([]),
            named_tasks,
        },
    )
}

#[test]
fn a_call_names_live_and_unknown_tasks_in_order() {
    const LIVE: u64 = 5;
    const UNKNOWN: u64 = 9;
    let (mut engine, mut env, attempt) = assigned();
    env.limits.tasks.references = 2;
    let row = tests::new_row(&engine.core, LIVE, tasks::Funder::Task(1), None);
    fixtures::make_batch(&mut engine.core, &env.limits, tasks::Party::Task(1), Box::new([row]));
    let expected = engine.core.tasks.run_context(LIVE).expect("named live task");
    let out = host(&mut engine, &env, FIRST, staged_call(attempt, Box::new([LIVE, UNKNOWN]))).into_boxed();
    let [Request::Ask(CONNECTOR, Ask::Requests(requests::Ask::Call { named_tasks, .. }))] = out.as_ref() else {
        panic!("one connector take-up: {out:?}");
    };
    assert_eq!(
        named_tasks.as_ref(),
        &[
            requests::NamedTask { task: LIVE, context: Some(expected) },
            requests::NamedTask { task: UNKNOWN, context: None },
        ]
    );
}

#[test]
fn an_oversized_call_task_list_is_refused_and_dropped() {
    const NO_REFERENCES: u32 = 0;
    const ONE_REFERENCE: u32 = 1;
    const UNKNOWN: u64 = 9;
    for (references, tasks) in
        [(NO_REFERENCES, [RUN.raw()].as_slice()), (ONE_REFERENCE, [RUN.raw(), UNKNOWN].as_slice())]
    {
        let (mut engine, mut env, attempt) = assigned();
        env.limits.tasks.references = references;
        let out = host(&mut engine, &env, FIRST, staged_call(attempt, tasks.into())).into_boxed();
        let [
            Request::Ask(CONNECTOR, Ask::Requests(requests::Ask::Drop { owner: OWNER })),
            Request::Now(Peer::Host(
                FIRST,
                Down::Relayed {
                    answer: Some(SettledCall { answer: SettledAnswer::Host { error: true, body }, .. }),
                    ..
                },
            )),
        ] = out.as_ref()
        else {
            panic!("oversized staged call must not be taken up with {references} references: {out:?}");
        };
        assert_eq!(body.as_ref(), b"too many named tasks");
    }
}

#[test]
fn a_decoded_ask_names_the_live_task_at_take_up() {
    let (mut engine, env, attempt) = assigned();
    let input =
        ask(attempt, host::Asked::Staged { connector: CONNECTOR, owner: OWNER, named_tasks: Box::new([RUN.raw()]) });
    let out = host(&mut engine, &env, FIRST, input).into_boxed();
    let [Request::Ask(CONNECTOR, Ask::Requests(requests::Ask::Asked { named_tasks, caller, .. }))] = out.as_ref()
    else {
        panic!("one take-up: {out:?}");
    };
    assert_eq!(named_tasks.as_ref(), &[requests::NamedTask { task: RUN.raw(), context: Some(caller.context.clone()) }]);
}

#[test]
fn the_caller_gets_its_projects_tail_priority() {
    for (tracked, other, expected) in [(None, None, 0), (Some(0), Some(4), 5), (Some(0), Some(u32::MAX), u32::MAX)] {
        let (mut engine, env, attempt) = assigned();
        let mut root = engine.core.tasks.task(1).expect("caller's project root").clone();
        let mut caller = engine.core.tasks.task(RUN.raw()).expect("caller").clone();
        let third = engine.core.tasks.task(3).expect("third task").clone();
        let fourth = engine.core.tasks.task(4).expect("fourth task").clone();
        root.tracked = other;
        caller.tracked = tracked;
        fixtures::restore(&mut engine.core, &env.limits, Box::new([root, caller, third, fourth]));
        let out = host(&mut engine, &env, FIRST, staged_call(attempt, Box::new([]))).into_boxed();
        let [Request::Ask(CONNECTOR, Ask::Requests(requests::Ask::Call { caller, .. }))] = out.as_ref() else {
            panic!("one connector take-up: {out:?}");
        };
        assert_eq!(caller.tail_priority, expected, "priorities {tracked:?} and {other:?}");
    }
}
