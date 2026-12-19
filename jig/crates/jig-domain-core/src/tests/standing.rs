//! A roster decision transfers a leaver's standing work and its questions together.
use crate::tests::*;
use jig_domain_contract::requests::ApplicationScope;

const PROJECT: u32 = 1;
const ANN: u64 = 2;
const BOB: u64 = 4;
const CY: u64 = 5;
const ANN_SESSION: u64 = 9;
const CY_SESSION: u64 = 11;
const STANDING: u64 = 10;
const QUESTION_TASK: u64 = 11;
const ORDINARY: u64 = 12;
const ROLE_TASK: u64 = 13;
const OTHERS_TASK: u64 = 14;
const QUESTION: u64 = 20;
const FIRST_PERIOD: u64 = 1;
const NEXT_PERIOD: u64 = 2;
const PERIOD_BUDGET: u64 = 1000; // The period budget of the tree fixture.
const TASK_BUDGET: u64 = 100; // The root budget of new_row.
const BOB_POOL: u64 = TASK_BUDGET; // Bob reserves one root budget at a time.
const OWNERS: [people::Holding; 2] = [owner(CY), owner(ANN)];
const REPLY: ReplyTo = ReplyTo::new(Token::new(100));

const fn owner(person: u64) -> people::Holding {
    people::Holding { person, role: people::Role::Owner }
}

const fn pool(person: u64, period: u64) -> tasks::Funder {
    tasks::Funder::Pool { project: PROJECT, person, period }
}

fn cast() -> (Core, Limits) {
    let (mut core, mut limits) = tree_core();
    admit_person_reports(&mut limits);
    // Both owners and Bob hold the project together before its roster changes.
    limits.people.people = 3;
    limits.people.sign_ins = 3;
    limits.people.holdings = 3;
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.people };
    core.people =
        people::Domain::new(&limits.people, Box::new([]), core.settings.configured().deployment_provider, Box::new([]));
    core.people.start_restore(Wall::EPOCH);
    finish_people(&mut core.people, &env);
    let mut out = Queue::uncapped();
    for (person, sign_in, name) in [(ANN, ANN_SESSION, b"Ann"), (BOB, 10, b"Bob"), (CY, CY_SESSION, b"Cy ")] {
        people::step(
            &mut core.people,
            &env,
            people::Event::SignedIn {
                reply_to: REPLY,
                until: None,
                held: None,
                person,
                sign_in,
                identity: people::Identity {
                    key: people::IdentityKey { provider: 0, subject: name.as_slice().into() },
                    login: name.as_slice().into(),
                    name: name.as_slice().into(),
                },
                kind: people::Kind::Person,
            },
            &mut out,
        );
    }
    drop(deployment_roles(
        &mut core,
        &limits,
        &[owner(CY), people::Holding { person: BOB, role: people::Role::Member }, owner(ANN)],
    ));
    // The retry can hold both periods, two old pools, a standing renewal and Ann's new pool.
    limits.tasks.funders = 6;
    core.tasks = fixtures::fresh_tasks(&core, &limits);
    send_task(&mut core, &limits, tasks::Event::Check);
    send_task(&mut core, &limits, tasks::Event::Restored);
    send_task(
        &mut core,
        &limits,
        tasks::Event::OpenPeriod { reply_to: REPLY, project: PROJECT, period: FIRST_PERIOD, budget: PERIOD_BUDGET },
    );
    carve(&mut core, &limits, BOB, BOB_POOL);
    (core, limits)
}

fn carve(core: &mut Core, limits: &Limits, person: u64, budget: u64) {
    send_task(
        core,
        limits,
        tasks::Event::CarvePool { reply_to: REPLY, project: PROJECT, person, period: FIRST_PERIOD, budget },
    );
}

fn deployment_roles(core: &mut Core, limits: &Limits, holdings: &[people::Holding]) -> Box<[Output]> {
    watch_outputs(core, limits, CoreEvent::People(people::Event::Roles { project: PROJECT, holdings: holdings.into() }))
}

fn owner_removes_bob(core: &mut Core, limits: &Limits, sign_in: u64, key: u8) -> Box<[Output]> {
    saves_roles(core, limits, sign_in, key, OWNERS.into())
}

fn saves_roles(
    core: &mut Core,
    limits: &Limits,
    sign_in: u64,
    key: u8,
    roster: Box<[people::Holding]>,
) -> Box<[Output]> {
    let intent = people::PartyIntent::one(ApplicationScope::Project(PROJECT), ops::Op::SetRoles { holdings: roster });
    let out = watch_outputs(
        core,
        limits,
        CoreEvent::Act {
            act: Box::new(ops::Act {
                by: ops::Actor::Party { reply: REPLY, sign_in, key: [key; 16] },
                scope: intent.scope,
                ops: intent.ops,
                compound: intent.compound,
            }),
            carrying: None,
            models: Box::new([]),
        },
    );
    core.reclaim();
    for output in &out {
        if let Output::Port(Request::Held(Peer::Party(crate::engine::party::Out::Reply {
            reply: people::Reply::Outcome(people::Outcome::RolesSet { project: PROJECT }),
            ..
        }))) = output
        {
            return out;
        }
    }
    panic!("the saver gets the normal roles outcome: {out:?}")
}

fn create_root(core: &mut Core, limits: &Limits, number: u64, ending: tasks::EndedBy) {
    let mut task = new_row(core, number, pool(BOB, FIRST_PERIOD), None);
    task.flags.ended_by = ending;
    fixtures::make_batch(core, limits, tasks::Party::Person(BOB), Box::new([task]));
}

fn with_person_task(core: &mut Core, limits: &Limits) {
    person_task(core, limits, QUESTION_TASK, tasks::PersonAddress::Person(BOB));
}

fn person_task(core: &mut Core, limits: &Limits, number: u64, address: tasks::PersonAddress) {
    let mut task = new_row(core, number, tasks::Funder::Task(STANDING), None);
    task.executor = tasks::Executor::Person(address);
    task.contract = tasks::Contract::Report { words: tasks::REPORT_FLOOR };
    let out = watch_outputs(
        core,
        limits,
        CoreEvent::Tasks(tasks::Event::Make {
            reads_project: false,
            reply_to: REPLY,
            creator: tasks::Party::Task(STANDING),
            maker: None,
            places: Box::new([]),
            batch: Box::new([task]),
        }),
    );
    assert!(saved_task(&out, number).is_some(), "Bob's task {number} was made: {out:?}");
}

fn question(core: &mut Core, limits: &Limits) {
    core.counters.deployment.messages = QUESTION;
    drop(watch_outputs(
        core,
        limits,
        CoreEvent::Tasks(tasks::Event::PersonQuestion {
            reply_to: REPLY,
            project: PROJECT,
            task: STANDING,
            person: BOB,
            word: tasks::Word {
                forced: false,
                each: false,
                number: QUESTION,
                from: tasks::Party::Task(QUESTION_TASK),
                kind: tasks::MessageKind::Question,
                words: b"Can you confirm?".as_slice().into(),
                at: Wall::EPOCH,
                hits: 1,
                eligible: true,
                passed: None,
            },
        }),
    ));
}

fn live(core: &Core, task: u64) -> tasks::TaskRecord {
    let Some(row) = core.tasks.task(task) else { panic!("live task {task}") };
    row.clone()
}

fn saved_task(out: &[Output], task: u64) -> Option<&tasks::TaskRecord> {
    for output in out.iter().rev() {
        if let Output::Port(Request::Write(Write::Save(Record::Tasks(tasks::Stored::Live(row))))) = output
            && row.number == task
        {
            return Some(row.as_ref());
        }
    }
    None
}

fn saved_roles(out: &[Output]) -> bool {
    for output in out {
        if let Output::Port(Request::Write(Write::Save(Record::People(people::Stored::Roles {
            project: PROJECT,
            ..
        })))) = output
        {
            return true;
        }
    }
    false
}

fn inbox_has(core: &Core, person: u64, task: u64, kind: people::EntryKind) -> bool {
    let entries = core.people.inbox_needs(person).expect("signed-in person");
    for entry in entries {
        if entry.task == task && entry.kind == kind {
            return true;
        }
    }
    false
}

fn moved(out: &[Output], core: &Core, person: u64, period: u64) {
    let task = saved_task(out, STANDING).expect("the same decision writes the move");
    let funder = pool(person, period);
    assert_eq!((task.requester, task.funder), (tasks::Party::Person(person), funder));
    assert_eq!(core.tasks.funding(funder).expect("new requester's pool").numbers.reserved, TASK_BUDGET);
}

#[test]
fn the_owners_roster_decision_moves_standing_and_its_questions() {
    let (mut core, limits) = cast();
    create_root(&mut core, &limits, STANDING, tasks::EndedBy::Standing);
    with_person_task(&mut core, &limits);
    question(&mut core, &limits);
    let out = owner_removes_bob(&mut core, &limits, ANN_SESSION, 1);
    assert!(saved_roles(&out));
    moved(&out, &core, ANN, FIRST_PERIOD);
    assert_eq!(core.tasks.funding(pool(BOB, FIRST_PERIOD)).expect("Bob's pool").numbers.reserved, 0);
    assert_eq!(
        saved_task(&out, QUESTION_TASK).expect("question task saved").executor(),
        tasks::Executor::Person(tasks::PersonAddress::Person(ANN))
    );
    for (task, kind) in
        [(STANDING, people::EntryKind::Question { message: QUESTION }), (QUESTION_TASK, people::EntryKind::PersonTask)]
    {
        assert!(inbox_has(&core, ANN, task, kind), "Ann now has {kind:?}");
        assert!(!inbox_has(&core, BOB, task, kind), "Bob no longer has {kind:?}");
    }
}

#[test]
fn a_leavers_other_work_stays_as_it_was() {
    let (mut core, limits) = cast();
    send_task(
        &mut core,
        &limits,
        tasks::Event::ResizePool {
            reply_to: REPLY,
            project: PROJECT,
            person: BOB,
            period: FIRST_PERIOD,
            budget: 2 * TASK_BUDGET,
        },
    );
    create_root(&mut core, &limits, STANDING, tasks::EndedBy::Standing);
    create_root(&mut core, &limits, ORDINARY, tasks::EndedBy::Result);
    person_task(&mut core, &limits, ROLE_TASK, tasks::PersonAddress::Role(0));
    person_task(&mut core, &limits, OTHERS_TASK, tasks::PersonAddress::Person(CY));
    let addressed = [ROLE_TASK, OTHERS_TASK].map(|task| (task, live(&core, task)));
    let ordinary = live(&core, ORDINARY);
    let out = owner_removes_bob(&mut core, &limits, ANN_SESSION, 1);
    moved(&out, &core, ANN, FIRST_PERIOD);
    for (task, before) in addressed {
        let after = live(&core, task);
        assert_eq!(after.executor(), before.executor(), "task {task} keeps its address");
        assert_eq!(after.revisions.person, before.revisions.person, "task {task} is not re-addressed");
    }
    assert!(saved_task(&out, ORDINARY).is_none(), "an ordinary task is not saved in the move");
    assert_eq!(live(&core, ORDINARY), ordinary, "an ordinary task stays as it was");
    assert_eq!(core.tasks.funding(pool(BOB, FIRST_PERIOD)).expect("Bob's pool").numbers.reserved, TASK_BUDGET);
}

#[test]
fn the_owner_who_saves_takes_precedence_over_the_lowest() {
    let (mut core, limits) = cast();
    create_root(&mut core, &limits, STANDING, tasks::EndedBy::Standing);
    let out = owner_removes_bob(&mut core, &limits, CY_SESSION, 1);
    moved(&out, &core, CY, FIRST_PERIOD);
}

#[test]
fn a_save_whose_asker_left_uses_the_lowest_numbered_owner() {
    let (mut core, limits) = cast();
    create_root(&mut core, &limits, STANDING, tasks::EndedBy::Standing);
    with_person_task(&mut core, &limits);
    question(&mut core, &limits);
    let out = saves_roles(&mut core, &limits, CY_SESSION, 1, Box::new([owner(ANN)]));
    assert_eq!(core.people.role(CY, PROJECT), None, "the asker left");
    moved(&out, &core, ANN, FIRST_PERIOD);
    assert!(inbox_has(&core, ANN, STANDING, people::EntryKind::Question { message: QUESTION }));
    assert!(inbox_has(&core, ANN, QUESTION_TASK, people::EntryKind::PersonTask));
}

#[test]
fn the_deployments_roster_uses_the_lowest_numbered_owner() {
    let (mut core, limits) = cast();
    create_root(&mut core, &limits, STANDING, tasks::EndedBy::Standing);
    let out = deployment_roles(&mut core, &limits, &OWNERS);
    moved(&out, &core, ANN, FIRST_PERIOD);
}

#[test]
fn a_roster_without_an_owner_does_not_move_standing() {
    let (mut core, limits) = cast();
    create_root(&mut core, &limits, STANDING, tasks::EndedBy::Standing);
    carve(&mut core, &limits, CY, TASK_BUDGET); // The remaining member could fund it but is not an owner.
    let out = deployment_roles(&mut core, &limits, &[people::Holding { person: CY, role: people::Role::Member }]);
    assert!(saved_roles(&out));
    assert!(saved_task(&out, STANDING).is_none());
    assert_eq!(core.tasks.task(STANDING).expect("unmoved task").requester, tasks::Party::Person(BOB));
}

#[test]
fn changing_a_members_role_does_not_move_their_standing() {
    let (mut core, limits) = cast();
    create_root(&mut core, &limits, STANDING, tasks::EndedBy::Standing);
    let out = deployment_roles(
        &mut core,
        &limits,
        &[owner(ANN), people::Holding { person: BOB, role: people::Role::Observer }],
    );
    assert!(saved_roles(&out));
    assert!(saved_task(&out, STANDING).is_none());
    assert_eq!(core.tasks.task(STANDING).expect("unmoved task").requester, tasks::Party::Person(BOB));
}

#[test]
fn only_live_tasks_ended_by_standing_move() {
    let (mut core, limits) = cast();
    create_root(&mut core, &limits, STANDING, tasks::EndedBy::Standing);
    end_standing(&mut core, &limits);
    create_root(&mut core, &limits, ORDINARY, tasks::EndedBy::Result);
    let out = deployment_roles(&mut core, &limits, &OWNERS);
    assert!(saved_roles(&out));
    assert!(saved_task(&out, STANDING).is_none());
    assert!(saved_task(&out, ORDINARY).is_none());
}

fn end_standing(core: &mut Core, limits: &Limits) {
    let out = watch_outputs(
        core,
        limits,
        CoreEvent::Tasks(tasks::Event::Cancel {
            reply_to: REPLY,
            by: tasks::Party::Person(BOB),
            operation: tasks::Cancel {
                task: STANDING,
                reason: b"Finished standing".as_slice().into(),
                grace: None,
                message: None,
            },
        }),
    );
    for output in &out {
        if let Output::Port(Request::Write(Write::Save(Record::Tasks(tasks::Stored::Ended(row))))) = output
            && row.number == STANDING
        {
            return;
        }
    }
    panic!("standing task ended: {out:?}");
}

fn refused() -> (Core, Limits) {
    let (mut core, limits) = cast();
    create_root(&mut core, &limits, STANDING, tasks::EndedBy::Standing);
    with_person_task(&mut core, &limits);
    carve(&mut core, &limits, ANN, 0); // No room to reserve a positive task budget.
    let task = core.tasks.task(STANDING).expect("Bob's standing task").clone();
    let question = core.tasks.task(QUESTION_TASK).expect("Bob's question task").clone();
    let out = owner_removes_bob(&mut core, &limits, ANN_SESSION, 1);
    assert!(saved_roles(&out));
    assert_eq!(core.people.role(BOB, PROJECT), None);
    assert!(saved_task(&out, STANDING).is_none());
    assert!(saved_task(&out, QUESTION_TASK).is_none());
    assert_eq!(core.tasks.task(STANDING), Some(&task));
    assert_eq!(core.tasks.task(QUESTION_TASK), Some(&question));
    (core, limits)
}

#[test]
fn a_refused_move_retries_in_the_next_period() {
    let (mut core, limits) = refused();
    let out = watch_outputs(
        &mut core,
        &limits,
        CoreEvent::Application(application::In::Period {
            project: PROJECT,
            period: NEXT_PERIOD,
            budget: PERIOD_BUDGET,
            next: None,
        }),
    );
    moved(&out, &core, ANN, NEXT_PERIOD);
    let reserved = match core.tasks.funding(pool(BOB, FIRST_PERIOD)) {
        Some(ledger) => ledger.numbers.reserved,
        None => 0,
    };
    assert_eq!(reserved, 0, "Bob's first period pool holds nothing");
}

#[test]
fn a_refused_move_retries_once_on_the_next_roles_save() {
    let (mut core, limits) = refused();
    send_task(
        &mut core,
        &limits,
        tasks::Event::ResizePool {
            reply_to: REPLY,
            project: PROJECT,
            person: ANN,
            period: FIRST_PERIOD,
            budget: TASK_BUDGET,
        },
    );
    let out = owner_removes_bob(&mut core, &limits, ANN_SESSION, 2);
    moved(&out, &core, ANN, FIRST_PERIOD);
    let again = owner_removes_bob(&mut core, &limits, ANN_SESSION, 3);
    assert!(saved_task(&again, STANDING).is_none());
    assert!(saved_task(&again, QUESTION_TASK).is_none());
}
