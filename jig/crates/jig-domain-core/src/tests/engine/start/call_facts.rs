//! The run facts a connector sees through the engine ports after restoration.
use super::{
    CoreRecord, Event, Peer, Record, Request, Resume, SEED, World, config, empty_declarations, environment,
    live_rows_with_tasks, tasks,
};
use crate::engine::host::{self, Assemble, Channel};
use crate::test_access;
use crate::{CoreEvent, RunProof, ToolFamilies};
use jig_domain_contract::{Ask, Connector, requests};
use jig_domain_fleet as fleet;
use jig_domain_link as link;
use jig_domain_people as people;
use skein_lib::{Duration, List, Token};

const CALLS: Connector = Connector(8);
const PROJECT: u32 = 1;
const OWNER: u64 = 2;
const MEMBER: u64 = 4;
const ASK: u64 = ToolFamilies::JIG.ask.0;
const READ: u64 = ToolFamilies::JIG.read.0;
const RUNS: [(u64, u64, tasks::Tools); 2] = [(1, 7, tasks::Tools(ASK | READ)), (2, 8, tasks::Tools(READ))];

fn claimed_world() -> World {
    claimed_world_with_delegate(None)
}

fn claimed_world_with_delegate(contract: Option<tasks::Contract>) -> World {
    let mut env = environment();
    env.limits.tasks.tasks = 4;
    env.limits.tasks.project_tasks = 4;
    env.limits.tasks.charters = 2;
    env.limits.people.people = 3;
    env.limits.fleet.workers = 2;
    env.limits.fleet.slots = 2;
    let mut config = config(SEED);
    config.defaults.charters[0].policy.tools = RUNS[0].2;
    let mut other = config.defaults.charters[0].clone();
    other.number = 2;
    other.policy.tools = RUNS[1].2;
    config.defaults.charters = Box::new([config.defaults.charters[0].clone(), other]);
    let delegate = match contract {
        Some(contract) => Some((2, contract)),
        None => None,
    };
    let rows = live_rows_with_tasks(&env, config.clone(), &[(2, tasks::Executor::Agent { charter: 2 })], delegate);
    let room = u32::try_from(rows.len()).unwrap().checked_add(5).unwrap();
    let mut store = List::with_capacity(room);
    for mut row in rows {
        if let Record::Core(CoreRecord::Deployment(header)) = &mut row {
            header.runs = RUNS[1].1;
            header.people = MEMBER;
        }
        if let Record::Tasks(tasks::Stored::Live(task)) = &mut row {
            for (number, attempt, _) in RUNS {
                if task.number == number {
                    task.attempt = attempt;
                    task.phase = tasks::Phase::Active(tasks::Active::Claimed { attempt });
                    task.settings.run = Some(task.settings.task);
                    store
                        .push(Record::Core(CoreRecord::RunProof(RunProof::claimed(
                            number,
                            attempt,
                            attempt,
                            None,
                            fleet::HostKind::Worker,
                        ))))
                        .unwrap();
                }
            }
        }
        store.push(row).unwrap();
    }
    for number in [OWNER, MEMBER] {
        let identity = people::Identity {
            key: people::IdentityKey { provider: 0, subject: number.to_be_bytes().into() },
            login: Box::new([]),
            name: Box::new([]),
        };
        store.push(Record::People(people::Stored::Person { number, identity })).unwrap();
    }
    store
        .push(Record::People(people::Stored::Roles {
            project: PROJECT,
            holdings: Box::new([owner(), people::Holding { person: MEMBER, role: people::Role::Member }]),
        }))
        .unwrap();
    let mut world = World::with_env(env, store.into_boxed(), 8);
    let declarations = empty_declarations(&config);
    world.engine = crate::Engine::new(config, &declarations, &world.env.limits).unwrap();
    world.reach_loaded_restore();
    world.reach_sweep();
    world.page();
    world.switch();
    world
}

fn owner() -> people::Holding {
    people::Holding { person: OWNER, role: people::Role::Owner }
}

fn channel(task: u64) -> Channel {
    Channel(Token::new(task.checked_add(10).unwrap()))
}

fn workers(world: &mut World) {
    for (task, attempt, _) in RUNS {
        world.step(Event::Host(
            channel(task),
            host::In::Hello {
                worker: u32::try_from(task.checked_sub(1).unwrap()).unwrap(),
                hello: link::Hello {
                    fresh: false,
                    application: Box::new([]),
                    reads_usage: true,
                    models: false,
                    slots: 1,
                    stop_bound: Duration::ZERO,
                    bounds: super::fixtures::bounds(),
                    workstreams: Box::new([]),
                    jobs: Box::new([]),
                    hosting: Box::new([link::Hosting {
                        run: Token::new(task),
                        attempt: Token::new(attempt),
                        phase: link::Phase::Active,
                    }]),
                },
            },
        ));
        assert!(
            test_access::core(&world.engine).fleet.owns_attempt(channel(task).0, Token::new(task), Token::new(attempt)),
            "worker adopts its claim: {:?}",
            world.out
        );
        world.out.clear();
    }
}

fn call(task: u64, attempt: u64, position: u32) -> Event {
    Event::Host(
        channel(task),
        host::In::Call(Box::new(host::Call {
            run: Token::new(task),
            attempt: Token::new(attempt),
            name: position.to_be_bytes().into(),
            tool: b"settings".as_slice().into(),
            input: Box::new([]),
            writes: false,
            deadline: Duration::from_secs(1),
            decoded: host::Decoded::Staged {
                completion: 1,
                position,
                connector: CALLS,
                owner: Token::new(1),
                recorded: false,
                checks: Box::new([]),
                named_tasks: Box::new([]),
                answers: None,
            },
        })),
    )
}

fn caller(world: &mut World, task: u64, attempt: u64, position: u32) -> Box<requests::Caller> {
    world.step(call(task, attempt, position));
    let Some(Request::Ask(CALLS, Ask::Requests(requests::Ask::Call { to, key, caller, .. }))) = world.out.pop() else {
        panic!("one connector take-up for task {task}: {:?}", world.out);
    };
    assert_eq!((key.task, key.attempt), (task, attempt));
    world.step(Event::Hosting(host::Hosting::Answered { to, answer: None }));
    world.out.clear();
    crate::engine::reclaim(&mut world.engine);
    caller
}

fn restored_notices(world: &mut World) -> List<(u64, u64, tasks::Tools)> {
    world.phase(crate::start::Phase::AdoptRuns);
    let mut proofs = List::with_capacity(2);
    while let Some(Request::Now(Peer::Hosting(Assemble::ProofRestored { .. }))) = world.out.iter().next() {
        let Some(Request::Now(Peer::Hosting(Assemble::ProofRestored { task, attempt, tools, .. }))) = world.out.pop()
        else {
            panic!("the inspected proof notice");
        };
        proofs.push((task, attempt, tools)).expect("one notice per restored proof");
    }
    proofs
}

fn open(world: &mut World, resume: Resume) -> List<(u64, u64, tasks::Tools)> {
    world.step(Event::Resume(resume));
    let proofs = restored_notices(world);
    world.opened_after_adopt();
    workers(world);
    proofs
}

#[test]
fn a_call_carries_its_own_charters_tool_families() {
    let mut world = claimed_world();
    let resume = world.continuation();
    open(&mut world, resume);
    for (task, attempt, expected) in RUNS {
        let taken = caller(&mut world, task, attempt, 1);
        assert_eq!(taken.tools, expected, "task {task}");
    }
}

#[test]
fn each_restored_proof_reaches_the_root_before_any_call() {
    let mut world = claimed_world();
    let resume = world.continuation();
    world.step(call(RUNS[0].0, RUNS[0].1, 1));
    let [
        Request::Now(Peer::Host(_, host::Down::Relayed { .. })),
        Request::Ask(CALLS, Ask::Requests(requests::Ask::Drop { .. })),
    ] = world.out.into_boxed().as_ref()
    else {
        panic!("the early call is refused, not routed to the connector");
    };
    world.out = skein_lib::Queue::uncapped();
    assert_eq!(open(&mut world, resume).as_slice(), &RUNS);
    let _caller = caller(&mut world, RUNS[0].0, RUNS[0].1, 1);
}

#[test]
fn restored_proofs_name_the_live_tasks_project_requester_executor_and_contract() {
    let change = tasks::Contract::Change { connector: 1, kind: 2, words: 32, choices: Box::new([]) };
    let mut world = claimed_world_with_delegate(Some(change.clone()));
    let resume = world.continuation();
    world.step(Event::Resume(resume));
    world.phase(crate::start::Phase::AdoptRuns);
    for ((task, attempt, tools), (requester, executor, contract)) in RUNS.into_iter().zip([
        (tasks::Party::Person(1), tasks::Executor::Agent { charter: 1 }, tasks::Contract::Report { words: 64 }),
        (tasks::Party::Task(1), tasks::Executor::Agent { charter: 2 }, change),
    ]) {
        let Some(Request::Now(Peer::Hosting(Assemble::ProofRestored {
            task: restored,
            attempt: fence,
            tools: families,
            project,
            requester: by,
            executor: executes,
            contract: result,
        }))) = world.out.pop()
        else {
            panic!("one restoration notice for task {task}: {:?}", world.out);
        };
        assert_eq!((restored, fence, families), (task, attempt, tools));
        assert_eq!((project, by, executes, result), (PROJECT, requester, executor, contract));
    }
    world.opened_after_adopt();
}

fn roster_facts(caller: &requests::Caller) -> List<(u64, people::Kind, people::Role)> {
    assert_eq!(caller.roster.scope, PROJECT);
    let mut facts = List::with_capacity(2);
    for member in &caller.roster.members {
        facts.push((member.number, member.kind, member.role)).expect("bounded fixture roster");
    }
    facts
}

#[test]
fn a_call_carries_its_projects_roster_after_each_roles_save() {
    let mut world = claimed_world();
    let resume = world.continuation();
    open(&mut world, resume);
    let (task, attempt, _) = RUNS[0];
    let expected_owner = (OWNER, people::Kind::Person, people::Role::Owner);
    let expected_member = (MEMBER, people::Kind::Person, people::Role::Member);
    assert_eq!(roster_facts(&caller(&mut world, task, attempt, 1)).as_slice(), &[expected_owner, expected_member]);
    crate::tests::step_core_for_test(
        &mut world.engine,
        &world.env,
        CoreEvent::People(people::Event::Roles { project: PROJECT, holdings: Box::new([owner()]) }),
        &mut world.out,
    );
    let mut saved = None;
    while let Some(out) = world.out.pop() {
        if let Request::Write(crate::Write::Save(Record::People(people::Stored::Roles {
            project: PROJECT,
            holdings,
        }))) = out
        {
            assert!(saved.replace(holdings).is_none());
        }
    }
    assert_eq!(saved.unwrap().as_ref(), &[owner()]);
    assert_eq!(roster_facts(&caller(&mut world, task, attempt, 2)).as_slice(), &[expected_owner]);
}
