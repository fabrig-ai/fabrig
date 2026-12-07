use super::*;
use jig_domain_core::{AtBound, Bound, WaitKind, test_access};
use jig_domain_people::{self as people, Role};
use skein_lib::{Queue, bytes};
use temper_engine_domain_forge as forge;

fn restore_watcher(domain: &mut Domain, env: &Env<Limits>) {
    crate::tests::restore_people(
        domain,
        env,
        [
            people::Stored::Person {
                number: FOLLOW_OWNER,
                identity: people::Identity { key: forge::user_key(1, 7), login: Box::new([]), name: Box::new([]) },
            },
            people::Stored::Person {
                number: OTHER_MEMBER,
                identity: people::Identity { key: forge::user_key(1, 8), login: Box::new([]), name: Box::new([]) },
            },
            people::Stored::Roles {
                project: FOLLOW_PROJECT,
                holdings: Box::new([
                    people::Holding { person: FOLLOW_OWNER, role: Role::Owner },
                    people::Holding { person: OTHER_MEMBER, role: Role::Maintainer },
                ]),
            },
        ],
        None,
    );
}

const FOLLOW_PROJECT: u32 = 1;
const FOLLOW_NUMBER: u32 = 1;
const FOLLOW_OWNER: u64 = 1;
const OTHER_MEMBER: u64 = 2;
const ROLE_OWNER: u64 = 21;
const CANCELLER: u64 = 22;
const FOLLOW_CHANGE: u64 = 23;
const SECOND_CHANGE: u64 = 24;
const AFTER: [u8; 32] = [3; 32];
const SECOND_AFTER: [u8; 32] = [4; 32];
const CANCELLED: &[u8] = b"needs another port";
const FIRST_END: Wall = Wall::from_nanos(10);
const SECOND_END: Wall = Wall::from_nanos(20);

fn queued(after: [u8; 32], change: u64) -> forge::FollowEntry {
    forge::FollowEntry {
        before: [0; 32],
        after,
        pull: None,
        commits: Box::new([]),
        more_commits: 0,
        files: None,
        more_files: 0,
        change: Some(change),
        state: forge::FollowState::Producing,
        word: true,
        remake: false,
        notice_owed: false,
    }
}

fn keep_follow(domain: &mut Domain, env: &Env<Limits>, row: forge::FollowRow) -> Queue<forge::Request> {
    let mut out = Queue::uncapped();
    forge::step(&mut domain.forge, &crate::translate::environment_forge(env), forge::Event::Follow { row }, &mut out);
    out
}

fn end_follow_change(domain: &mut Domain, env: &Env<Limits>, task: u64, change: u64) -> Queue<forge::Request> {
    use crate::route::forge_route::follow_route;
    use jig_domain_tasks as tasks;
    let mut saved = test_access::core(&domain.engine).tasks.task(task).expect("test task").clone();
    saved.number = change;
    saved.requester = tasks::Party::Task(task);
    saved.ended_at = Some(env.wall);
    saved.phase = tasks::Phase::Ended(tasks::Ending::Cancelled {
        by: tasks::Party::Task(CANCELLER),
        at: env.wall,
        reason: bytes::concat(&[CANCELLED, b"\na second line"]),
        result: None,
    });
    follow_route::saved(domain, &jig_domain_core::Record::Tasks(tasks::Stored::Ended(Box::new(saved))));
    let Some(crate::Work::Forge(forge::Event::Follow { row })) = domain.work.pop() else {
        panic!("the change's cancellation keeps the new follow state");
    };
    keep_follow(domain, env, row)
}

fn ended_follow(owner: settings::FollowOwner, two: bool) -> (Domain, Env<Limits>, u64, Queue<forge::Request>) {
    use crate::route::forge_route::tests::follows_waits::follow_fixture;
    let (mut domain, mut env, task) = follow_fixture(owner);
    restore_watcher(&mut domain, &env);
    let mut row = domain.forge.follow_row(FOLLOW_PROJECT, FOLLOW_NUMBER).expect("configured follow").clone();
    row.task = Some(task);
    let mut queue = List::with_capacity(2);
    queue.push(queued(AFTER, FOLLOW_CHANGE)).unwrap();
    if two {
        queue.push(queued(SECOND_AFTER, SECOND_CHANGE)).unwrap();
    }
    row.queue = queue.into_boxed();
    drop(keep_follow(&mut domain, &env, row));
    env.wall = FIRST_END;
    let requests = end_follow_change(&mut domain, &env, task, FOLLOW_CHANGE);
    (domain, env, task, requests)
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test selects the reported follow wait")]
fn a_follow_need_names_the_cancelled_change_and_owner_wait() {
    use jig_domain_core::{ReportedBound, WaitObject};
    use temper_client_protocol_wire::waits::FOLLOW_OWNER as OWNER_STEP;
    let (mut domain, env, task, requests) = ended_follow(settings::FollowOwner::Person(FOLLOW_OWNER), false);
    let reported = requests
        .iter()
        .find_map(|request| {
            let forge::Request::Waits { task: reported, waits } = request else { return None };
            (*reported == task).then_some(waits).and_then(|waits| {
                waits.iter().find(|wait| {
                    let WaitObject::Procedure { step, .. } = wait.object else { return false };
                    step == OWNER_STEP
                })
            })
        })
        .expect("step 403 owner wait");
    let bound = Wall::from_nanos(FIRST_END.as_nanos() + env.limits.waits.sign_off.as_nanos());
    assert_eq!(reported.bound, ReportedBound::At { at: bound, then: AtBound::Overdue });
    assert_eq!(
        fixture_document(&mut domain, &env, FOLLOW_OWNER).follows.as_ref(),
        &[FollowNeed {
            project: FOLLOW_PROJECT,
            follow: FOLLOW_NUMBER,
            task: Some(task),
            title: "follow 1: org/repo main → org/repo release".as_bytes().into(),
            after: AFTER,
            change: Some(FOLLOW_CHANGE),
            words: CANCELLED.into(),
            others: 0,
            since: reported.since,
            bound,
        }]
    );
}

#[test]
fn a_second_end_updates_only_the_follow_needs_count() {
    let (mut domain, mut env, task, _) = ended_follow(settings::FollowOwner::Person(FOLLOW_OWNER), true);
    let mut first = fixture_document(&mut domain, &env, FOLLOW_OWNER).follows;
    first.first_mut().expect("first owner ask").others = 1;
    env.wall = SECOND_END;
    drop(end_follow_change(&mut domain, &env, task, SECOND_CHANGE));
    assert_eq!(fixture_document(&mut domain, &env, FOLLOW_OWNER).follows, first);
}

#[test]
fn a_follow_need_belongs_only_to_its_person_owner() {
    let (mut domain, env, _, _) = ended_follow(settings::FollowOwner::Person(FOLLOW_OWNER), false);
    assert!(fixture_document(&mut domain, &env, OTHER_MEMBER).follows.is_empty());
}

#[test]
fn a_kept_skip_hides_the_need_before_the_step_applies_it() {
    let (mut domain, env, _, _) = ended_follow(settings::FollowOwner::Person(FOLLOW_OWNER), false);
    let act = forge::FollowAct::Skip { after: AFTER, reason: b"not required".as_slice().into() };
    domain.forge.follow_act(FOLLOW_PROJECT, FOLLOW_NUMBER, act).expect("skip can be kept");
    assert!(fixture_document(&mut domain, &env, FOLLOW_OWNER).follows.is_empty());
}

#[test]
fn stopped_and_role_owned_follows_do_not_ask_people() {
    for (owner, stop) in
        [(settings::FollowOwner::Task(ROLE_OWNER), false), (settings::FollowOwner::Person(FOLLOW_OWNER), true)]
    {
        let (mut domain, env, task, _) = ended_follow(owner, false);
        if stop {
            let mut row = domain.forge.follow_task(task).expect("follow to stop").clone();
            row.stopped = Some(b"no longer watching".as_slice().into());
            drop(keep_follow(&mut domain, &env, row));
        }
        assert!(fixture_document(&mut domain, &env, FOLLOW_OWNER).follows.is_empty());
    }
}

#[test]
fn a_person_owned_follow_does_not_owe_a_role_notice() {
    let (domain, _, task, _) = ended_follow(settings::FollowOwner::Person(FOLLOW_OWNER), false);
    let entry = domain.forge.follow_task(task).unwrap().queue.first().unwrap();
    assert!(!entry.notice_owed);
}

const SIGN_OFF_FLOOR_NS: u64 = 10;
// jig-test-profile's sign-off figure is 24 hours, in nanoseconds.
const SIGN_OFF_NS: u64 = 86_400_000_000_000;

fn idle_approval() -> (Domain, Env<Limits>, u64) {
    use jig_domain_tasks as tasks;
    let executor = tasks::Executor::Procedure { connector: 0, code: 1 };
    let (domain, env, task) = crate::tests::live_task(None, executor);
    let core = test_access::core(&domain.engine);
    let mut change = core.tasks.task(task).unwrap().clone();
    change.phase = tasks::Phase::Active(tasks::Active::Idle);
    let funding = *core.tasks.funding(change.funder).unwrap();
    let records = [
        crate::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ledger(funding))),
        crate::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(Box::new(change)))),
    ];
    let (domain, env) =
        crate::tests::resume_fixture::root_with_records(crate::tests::resume_fixture::config(7), &env.limits, &records);
    (domain, env, task)
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test selects the listed sign-off wait")]
fn approval_bound_matches_the_cores_floored_sign_off_wait() {
    use jig_domain_contract::{Connector, Up, procedures};
    use jig_domain_core::{Reported, ReportedBound, WaitObject};
    for (ready, expected) in [(7, SIGN_OFF_FLOOR_NS + SIGN_OFF_NS), (18, 18 + SIGN_OFF_NS)] {
        let (mut domain, mut env, task) = idle_approval();
        test_access::core_mut(&mut domain.engine)
            .set_wait_floor(WaitKind::SignOff, Wall::from_nanos(SIGN_OFF_FLOOR_NS));
        env.wall = Wall::from_nanos(ready.max(SIGN_OFF_FLOOR_NS));
        let waits = List::from_boxed(Box::new([Reported {
            kind: WaitKind::SignOff,
            object: WaitObject::Procedure { step: 1, things: List::with_capacity(0) },
            since: Wall::from_nanos(ready),
            bound: ReportedBound::Figure(AtBound::Overdue),
        }]));
        let mut routed = Queue::uncapped();
        jig_domain_core::engine::step(
            &mut domain.engine,
            &crate::limits::environment_core(&env),
            jig_domain_core::Event::Connector(Connector(0), Up::Procedures(procedures::Up::Waits { task, waits })),
            &mut routed,
        );
        let mut decision = crate::Decision::decide(&mut domain.journal, &env.limits.journal);
        crate::route::route_engine_requests(&mut domain, &env, &mut decision, routed);
        let expected = Wall::from_nanos(expected);
        let listed = test_access::core(&domain.engine).waits(task);
        let sign_off = listed.own.iter().find(|wait| wait.kind == WaitKind::SignOff).expect("listed sign-off wait");
        assert_eq!(sign_off.bound, Bound::At { at: expected, then: AtBound::Overdue });
        assert_eq!(sign_off_bound(&domain, task), Some(expected));
    }
}

#[test]
fn approval_without_a_reported_sign_off_has_no_bound() {
    let (domain, _, task) = idle_approval();
    assert_eq!(sign_off_bound(&domain, task), None);
}

#[test]
fn stock_needs_only_ask_person_owners_and_keep_the_first_eight_projects() {
    use crate::route::ways::tests::{BAD_METHOD, METHOD_COMMIT, repository, restore_home};
    use crate::tests::resume_fixture;
    use jig_domain_contract::{ops::Role, settings::Member};
    const PROJECTS: u32 = 9;
    const SINCE: Wall = Wall::from_nanos(42);
    let mut limits = resume_fixture::limits();
    limits.forge.repositories = PROJECTS;
    limits.forge.client.repositories = PROJECTS;
    limits.forge.judge_projects = PROJECTS;
    let (mut domain, mut env) = resume_fixture::root_with_config_and_limits(resume_fixture::config(7), &limits);
    env.wall = SINCE;
    domain.forge.restore_begin(env.wall);
    let mut rosters = List::with_capacity(PROJECTS);
    for project in 1..=PROJECTS {
        let name = skein_lib::Decimal::of(u64::from(project));
        let mut home = repository(true, project, name.as_bytes());
        home.project = project;
        restore_home(&mut domain, &env, home, Some(BAD_METHOD));
        rosters
            .push(Roster {
                scope: project,
                members: Box::new(
                    [
                        (1, PartyKind::Person, Role::Owner),
                        (2, PartyKind::Person, Role::Maintainer),
                        (3, PartyKind::Service, Role::Owner),
                    ]
                    .map(|(number, kind, role)| Member {
                        number,
                        kind,
                        role,
                        identity: forge::user_key(1, number),
                    }),
                ),
            })
            .expect("one roster per project");
    }
    let mut requests = Queue::uncapped();
    forge::step(
        &mut domain.forge,
        &env.with(env.limits.forge),
        forge::Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic },
        &mut requests,
    );
    let mut decision = crate::Decision::decide(&mut domain.journal, &env.limits.journal);
    let owner = document(&mut domain, &env, &mut decision, 1, rosters.as_slice(), &[]);
    assert_eq!(owner.stock.len(), 8);
    for (row, project) in owner.stock.iter().zip(1..=8) {
        let InForce::Stock(cause) = domain.forge.temper_in_force(project) else { panic!("faulting method") };
        assert_eq!((row.project, row.commit, &row.words, row.since), (project, METHOD_COMMIT, &cause.words, SINCE));
    }
    for party in [2, 3, 4] {
        assert!(
            document(&mut domain, &env, &mut decision, party, rosters.as_slice(), &[]).stock.is_empty(),
            "party {party}"
        );
    }
    crate::tests::accept_step(&mut domain, &env, decision);
}

fn fixture_document(domain: &mut Domain, env: &Env<Limits>, party: u64) -> Approvals {
    let mut decision = crate::Decision::decide(&mut domain.journal, &env.limits.journal);
    let roster = test_access::project_roster(&domain.engine, FOLLOW_PROJECT);
    let document = document(domain, env, &mut decision, party, &[roster], &[]);
    crate::tests::accept_step(domain, env, decision);
    document
}
