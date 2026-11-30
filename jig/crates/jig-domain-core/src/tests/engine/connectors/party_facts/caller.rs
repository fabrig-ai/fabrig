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

fn make(core: &mut Core, env: &Env<Limits>, requester: tasks::Party, task: u64, funder: tasks::Funder) {
    let mut row = crate::tests::new_row(core, task, funder, None);
    row.project = LOCAL_PROJECT;
    fixtures::make_batch(core, &env.limits, requester, Box::new([row]));
}

fn calling(requester: tasks::Party) -> (Engine, Env<Limits>) {
    const RUN_SPEND: u64 = 10; // The fixture's delegated task budget also covers a run.
    let (mut engine, env) = task_facts_engine();
    let period = open_period(&mut engine.core, &env, LOCAL_PROJECT);
    let funder = match requester {
        tasks::Party::Task(parent) => {
            make(&mut engine.core, &env, tasks::Party::Person(PROJECT_OWNER), parent, period);
            tasks::Funder::Task(parent)
        }
        tasks::Party::Person(_) | tasks::Party::Deployment { .. } => period,
    };
    let task = RUN.raw();
    let attempt = ATTEMPT.raw();
    make(&mut engine.core, &env, requester, task, funder);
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
    engine.core.proofs.insert(task, RunProof::claimed(task, attempt, 1, None, fleet::HostKind::Worker)).unwrap();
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
                    reads_usage: true,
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
    engine.core.settings.tools.read = WIDE_READ;
    let wide = take_up(&mut engine, &env, FIRST_CALL);
    engine.core.settings.tools.read = READ;
    let narrow = take_up(&mut engine, &env, NEXT_CALL);
    assert_eq!(wide.tool_families, ToolFamilies { read: WIDE_READ, ..ToolFamilies::JIG });
    assert_eq!(narrow.tool_families, ToolFamilies::JIG);
}

#[test]
fn the_next_caller_carries_the_renamed_projects_name() {
    const RENAMED: &str = "Renamed project";
    let (mut engine, env) = calling(tasks::Party::Person(PROJECT_OWNER));
    let before = take_up(&mut engine, &env, FIRST_CALL);
    let mut out = Queue::uncapped();
    engine::step(
        &mut engine,
        &env,
        Event::Party(engine::party::In::Act {
            act: Box::new(ops::Act::one(
                ops::Actor::Party { reply: ReplyTo::new(OWNER), sign_in: OWNER_SESSION, key: KEY },
                ApplicationScope::Project(LOCAL_PROJECT),
                ops::Op::Rename { name: RENAMED.into() },
            )),
            carrying: None,
            models: Box::new([]),
        }),
        &mut out,
    );
    let after = take_up(&mut engine, &env, NEXT_CALL);
    assert_eq!(before.project_name.as_deref(), Some(LOCAL_NAME));
    assert_eq!(after.project_name.as_deref(), Some(RENAMED));
}
