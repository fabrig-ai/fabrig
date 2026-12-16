//! The project and settings facts sent with a staged call.
use super::*;
use crate::engine::host::{self, Channel, Hosting};
use jig_domain_fleet as fleet;
use jig_domain_link as link;
use skein_lib::Duration;

const CHANNEL: Channel = Channel(Token::new(7));
const ATTEMPT: Token = Token::new(FRESH_CALL.attempt);
const PARENT: u64 = 1;
const RUN: Token = Token::new(2);
const FIRST_CALL: u32 = 1;
const NEXT_CALL: u32 = 2;

fn local_task(core: &Core, task: u64, funder: tasks::Funder) -> tasks::New {
    let mut row = crate::tests::new_row(core, task, funder, None);
    row.project = LOCAL_PROJECT;
    row
}

fn calling(requester: tasks::Party) -> (Engine, Env<Limits>) {
    hosted_calling(requester, tasks::Flags::PLAIN)
}

fn calling_chat() -> (Engine, Env<Limits>) {
    hosted_calling(
        tasks::Party::Person(PROJECT_OWNER),
        tasks::Flags { conversation: true, ended_by: tasks::EndedBy::Requester, ..tasks::Flags::PLAIN },
    )
}

fn hosted_calling(requester: tasks::Party, flags: tasks::Flags) -> (Engine, Env<Limits>) {
    const RUN_SPEND: u64 = 10; // The fixture's delegated task budget also covers a run.
    let (mut engine, env, _) = local_project_engine(Box::new([]));
    let period = open_period(&mut engine.core, &env, LOCAL_PROJECT);
    let funder = match requester {
        tasks::Party::Task(parent) => {
            let row = local_task(&engine.core, parent, period);
            fixtures::make_batch(&mut engine.core, &env.limits, tasks::Party::Person(PROJECT_OWNER), Box::new([row]));
            tasks::Funder::Task(parent)
        }
        tasks::Party::Person(_) | tasks::Party::Deployment { .. } => period,
    };
    let task = RUN.raw();
    let attempt = ATTEMPT.raw();
    let mut row = local_task(&engine.core, task, funder);
    row.flags = flags;
    fixtures::make_batch(&mut engine.core, &env.limits, requester, Box::new([row]));
    for event in [
        tasks::Event::Prepare { reply_to: ReplyTo::new(OWNER), task },
        tasks::Event::Claim {
            reply_to: ReplyTo::new(OWNER),
            task,
            attempt,
            budget: RUN_SPEND,
            account: None,
            sources: None,
            fresh: None,
            session_end: None,
            resumed: false,
            writes: Box::new([]),
            reasons: tasks::Reasons::FIRST,
            offered: tasks::Reasons::ALL,
        },
    ] {
        crate::tests::send_task(&mut engine.core, &env.limits, event);
    }
    engine.core.runs.seed_proof(task, RunProof::claimed(task, attempt, 1, None, fleet::HostKind::Worker));
    let mut out = Queue::uncapped();
    engine::step(
        &mut engine,
        &env,
        Event::Host(
            CHANNEL,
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
                    hosting: Box::new([link::Hosting { run: RUN, attempt: ATTEMPT, phase: link::Phase::Active }]),
                },
            },
        ),
        &mut out,
    );
    crate::tests::step_core_for_test(
        &mut engine,
        &env,
        CoreEvent::Fleet(fleet::Event::Adopt {
            reply_to: ReplyTo::new(RUN),
            run: RUN,
            attempt: ATTEMPT,
            worker: Some(0),
            kept: 0,
            kept_part: 0,
            job: None,
            kept_output: 0,
            kind: fleet::HostKind::Worker,
            worked: false,
            holds: Box::new([]),
            grants: Box::new([]),
        }),
        &mut out,
    );
    (engine, env)
}

fn take_up(engine: &mut Engine, env: &Env<Limits>, position: u32) -> Box<requests::Caller> {
    let mut out = Queue::uncapped();
    engine::step(
        engine,
        env,
        Event::Host(
            CHANNEL,
            host::In::Call(Box::new(host::Call {
                run: RUN,
                attempt: ATTEMPT,
                name: position.to_be_bytes().into(),
                tool: b"message".as_slice().into(),
                input: Box::new([]),
                writes: false,
                deadline: Duration::from_secs(1),
                decoded: host::Decoded::Staged {
                    completion: 1,
                    position,
                    connector: DECLARER,
                    owner: OWNER,
                    recorded: false,
                    checks: Box::new([]),
                    named_tasks: Box::new([]),
                    answers: None,
                },
            })),
        ),
        &mut out,
    );
    let Some(Request::Ask(DECLARER, contract::Ask::Requests(requests::Ask::Call { caller, to, .. }))) = out.pop()
    else {
        panic!("the hosted call is taken up: {out:?}");
    };
    engine::step(engine, env, Event::Hosting(Hosting::Answered { to, answer: None }), &mut out);
    engine::reclaim(engine);
    caller
}

fn take_up_ask(engine: &mut Engine, env: &Env<Limits>, number: u64) -> Box<requests::Caller> {
    let mut out = Queue::uncapped();
    engine::step(
        engine,
        env,
        Event::Host(
            CHANNEL,
            host::In::Ask(Box::new(host::Ask {
                run: RUN,
                attempt: ATTEMPT,
                number,
                decoded: host::Asked::Staged {
                    connector: DECLARER,
                    owner: OWNER,
                    named_tasks: Box::new([]),
                    workspace: false,
                },
            })),
        ),
        &mut out,
    );
    let Some(Request::Ask(DECLARER, contract::Ask::Requests(requests::Ask::Asked { caller, .. }))) = out.pop() else {
        panic!("the hosted ask is taken up: {out:?}");
    };
    engine::step(
        engine,
        env,
        Event::Hosting(Hosting::Asked {
            channel: CHANNEL,
            run: RUN,
            attempt: ATTEMPT,
            number,
            answer: link::AskAnswer::Refused,
        }),
        &mut out,
    );
    caller
}

fn begin_deletion(engine: &mut Engine, env: &Env<Limits>) {
    crate::admission::deletion::begin(
        &mut engine.core,
        env,
        &mut Queue::uncapped(),
        &mut Queue::uncapped(),
        OWNER,
        LOCAL_PROJECT,
        Some(env.limits.tasks.grace),
    )
    .expect("the deployment can delete the live chat's project");
    let chat = engine.core.tasks.task(RUN.raw()).expect("the chat is still live");
    assert!(chat.grace.is_some(), "the chat has time to finish");
}

#[test]
fn calls_carry_project_openness_during_the_deletion_grace() {
    let (mut engine, env) = calling_chat();
    assert!(take_up(&mut engine, &env, FIRST_CALL).project_open);
    begin_deletion(&mut engine, &env);
    assert!(!take_up(&mut engine, &env, NEXT_CALL).project_open);
}

#[test]
fn asks_carry_project_openness_during_the_deletion_grace() {
    const FIRST_ASK: u64 = 1;
    const NEXT_ASK: u64 = 2;
    let (mut engine, env) = calling_chat();
    assert!(take_up_ask(&mut engine, &env, FIRST_ASK).project_open);
    begin_deletion(&mut engine, &env);
    assert!(!take_up_ask(&mut engine, &env, NEXT_ASK).project_open);
}

#[test]
fn a_caller_carries_the_requesting_owners_creating_offer() {
    const TREE_TASKS: u32 = 1;
    const OWNER_SPEND: u64 = 500; // The fixture's project role and unopened pool both offer this amount.
    let (mut engine, mut env) = calling(tasks::Party::Person(PROJECT_OWNER));
    env.limits.tasks.tree_tasks = TREE_TASKS;
    let mut offer = crate::tests::authority_value(
        OWNER_SPEND,
        Box::new([authority::Executor::Charter(1), authority::Executor::Procedure(1)]),
    );
    offer.delegation.tasks = TREE_TASKS;
    assert_eq!(take_up(&mut engine, &env, FIRST_CALL).creating_offer.as_deref(), Some(&Ok(offer)));
}

#[test]
fn a_caller_carries_the_refusal_for_an_outside_requester() {
    let (mut engine, env) = calling(tasks::Party::Person(PERSON));
    assert_eq!(
        take_up(&mut engine, &env, FIRST_CALL).creating_offer.as_deref(),
        Some(&Err(people::Refusal::Role { held: None }))
    );
}

#[test]
fn a_caller_has_no_creating_offer_without_a_person() {
    for requester in [tasks::Party::Task(PARENT), tasks::Party::Deployment { project: LOCAL_PROJECT }] {
        let (mut engine, env) = calling(requester);
        assert!(take_up(&mut engine, &env, FIRST_CALL).creating_offer.is_none(), "{requester:?}");
    }
}

#[test]
fn the_next_caller_carries_the_changed_read_mask() {
    use crate::ToolFamilies;
    const READ: authority::Tools = ToolFamilies::JIG.read;
    const WIDE_READ: authority::Tools = authority::Tools(READ.0 | ToolFamilies::JIG.recall.0);
    let (mut engine, env) = calling(tasks::Party::Person(PROJECT_OWNER));
    // Tool-family assignments have no live settings-item edit. Edit the fixture's settings value itself.
    engine.core.settings.configured_mut().tools.read = WIDE_READ;
    let wide = take_up(&mut engine, &env, FIRST_CALL);
    engine.core.settings.configured_mut().tools.read = READ;
    let narrow = take_up(&mut engine, &env, NEXT_CALL);
    assert_eq!(wide.tool_families, ToolFamilies { read: WIDE_READ, ..ToolFamilies::JIG });
    assert_eq!(narrow.tool_families, ToolFamilies::JIG);
}
