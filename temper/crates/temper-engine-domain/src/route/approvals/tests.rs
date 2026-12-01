#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "ordinary tests construct and inspect bounded approval people"
)]
use super::*;
use alloc::vec::Vec;
use jig_domain_core::{AtBound, test_access};
use jig_domain_people as people;
use skein_lib::{Queue, Wall};

fn fixture_roster(domain: &Domain, scope: u32) -> jig_domain_contract::settings::Roster {
    use jig_domain_contract::settings::{Member, PartyKind, Roster};
    let mut members = List::uncapped();
    let people = &test_access::core(&domain.engine).people;
    for member in people.project_members(scope).unwrap_or_default() {
        let identity = people.identity(member.person).unwrap();
        let kind = match people.kind(member.person).unwrap() {
            people::Kind::Person => PartyKind::Person,
            people::Kind::Service => PartyKind::Service,
        };
        members
            .push(Member { number: member.person, role: member.role, kind, identity: identity.key.clone() })
            .unwrap();
    }
    Roster { scope, members: members.into_boxed() }
}

fn fixture_members(domain: &Domain) -> List<Member> {
    let mut members = List::uncapped();
    let people = &test_access::core(&domain.engine).people;
    for member in people.project_members(1).unwrap_or_default() {
        let identity = people.identity(member.person).unwrap();
        members
            .push(Member {
                party: member.person,
                kind: people.kind(member.person).unwrap(),
                role: member.role,
                login: jig_domain_core::documents::Text { bytes: identity.login.clone(), cut: false },
                name: jig_domain_core::documents::Text { bytes: identity.name.clone(), cut: false },
            })
            .unwrap();
    }
    members
}

fn fixture_row(domain: &Domain, wait: &forge::ApprovalWait, party: u64) -> Option<ApprovalRow> {
    let members = fixture_members(domain);
    let signers = members
        .iter()
        .map(|member| Signer {
            project: wait.project,
            person: member.party,
            login: member.login.bytes.clone(),
            name: member.name.bytes.clone(),
        })
        .collect::<Vec<_>>();
    row(domain, wait, party, &fixture_roster(domain, wait.project), &members, &signers)
}

fn fixture(role: Option<Role>, known: bool) -> (Domain, Env<Limits>) {
    let (mut domain, env) = crate::tests::resume_fixture::root();
    restore_watcher(&mut domain, &env, role, known);
    (domain, env)
}

fn restore_watcher(domain: &mut Domain, env: &Env<Limits>, role: Option<Role>, known: bool) {
    let mut holdings = List::with_capacity(2);
    if let Some(role) = role {
        holdings.push(people::Holding { person: 1, role }).unwrap();
    }
    // A second maintainer keeps a one-person approval possible even when the watcher has no account.
    holdings.push(people::Holding { person: 2, role: Role::Maintainer }).unwrap();
    crate::tests::restore_people(
        domain,
        env,
        [
            people::Stored::Person {
                number: 1,
                identity: people::Identity {
                    key: forge::user_key(if known { 1 } else { 3 }, 7),
                    login: Box::new([]),
                    name: Box::new([]),
                },
            },
            people::Stored::Person {
                number: 2,
                identity: people::Identity { key: forge::user_key(1, 8), login: Box::new([]), name: Box::new([]) },
            },
            people::Stored::Roles { project: 1, holdings: holdings.into_boxed() },
        ],
        None,
    );
}

pub(crate) fn approval(role: u32, required: u32, counted: bool) -> forge::ShortApproval {
    forge::ShortApproval {
        scope: 1,
        rule: 9,
        role,
        required,
        sets: 0,
        counted: if counted {
            Box::new([forge::Reviewer {
                at: Wall::from_nanos(0),
                person: 1,
                role,
                head: [1; 32],
                verdict: skein_forge::api::Verdict::Approve,
            }])
        } else {
            Box::new([])
        },
    }
}

pub(crate) fn wait(short: Box<[forge::ShortApproval]>) -> forge::ApprovalWait {
    forge::ApprovalWait {
        task: 99,
        project: 1,
        forge: 1,
        owner: b"org".as_slice().into(),
        name: b"repo".as_slice().into(),
        pull: 4,
        title: b"Change".as_slice().into(),
        since: Wall::from_nanos(6),
        whole: true,
        size: None,
        short,
    }
}

const SIGN_OFF_FLOOR_NS: u64 = 10;
// jig-test-profile's sign-off figure is 24 hours, in nanoseconds.
const SIGN_OFF_NS: u64 = 86_400_000_000_000;

fn idle_approval() -> (Domain, Env<Limits>, forge::ApprovalWait) {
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
    let (mut domain, env) =
        crate::tests::resume_fixture::root_with_records(crate::tests::resume_fixture::config(7), &env.limits, &records);
    restore_watcher(&mut domain, &env, Some(Role::Maintainer), true);
    let mut waiting = wait(Box::new([approval(1, 1, false)]));
    waiting.task = task;
    (domain, env, waiting)
}

#[test]
fn approval_bound_matches_the_cores_floored_sign_off_wait() {
    use jig_domain_contract::{Connector, Up, procedures};
    use jig_domain_core::{Bound, Reported, ReportedBound, WaitKind, WaitObject};
    for (ready, expected) in [(7, SIGN_OFF_FLOOR_NS + SIGN_OFF_NS), (18, 18 + SIGN_OFF_NS)] {
        let (mut domain, mut env, waiting) = idle_approval();
        let task = waiting.task;
        test_access::core_mut(&mut domain.engine)
            .set_wait_floor(WaitKind::SignOff, Wall::from_nanos(SIGN_OFF_FLOOR_NS));
        env.wall = Wall::from_nanos(ready.max(SIGN_OFF_FLOOR_NS));
        let waits = List::from_boxed(Box::new([Reported {
            kind: WaitKind::SignOff,
            object: WaitObject::Procedure { step: 1, things: List::with_capacity(0) },
            since: Wall::from_nanos(ready),
            bound: ReportedBound::Figure(AtBound::Overdue),
        }]));
        let mut out = Queue::uncapped();
        jig_domain_core::engine::step(
            &mut domain.engine,
            &crate::limits::environment_core(&env),
            jig_domain_core::Event::Connector(Connector(0), Up::Procedures(procedures::Up::Waits { task, waits })),
            &mut out,
        );
        while let Some(output) = out.pop() {
            if let jig_domain_core::Request::Ask(
                Connector(0),
                jig_domain_contract::Ask::Procedures(procedures::Ask::WaitsChanged { task, waits }),
            ) = output
            {
                domain.forge.keep_procedure_waits(task, &waits);
            }
        }
        let expected = Wall::from_nanos(expected);
        let listed = test_access::core(&domain.engine).waits(task);
        let sign_off = listed.own.iter().find(|wait| wait.kind == WaitKind::SignOff).expect("listed sign-off wait");
        assert_eq!(sign_off.bound, Bound::At { at: expected, then: AtBound::Overdue });
        assert_eq!(fixture_row(&domain, &waiting, 1).unwrap().bound, Some(expected));
    }
}

#[test]
fn approval_without_a_reported_sign_off_has_no_bound() {
    let (domain, _, waiting) = idle_approval();
    assert_eq!(fixture_row(&domain, &waiting, 1).unwrap().bound, None);
}

#[test]
fn a_watcher_sees_the_waits_of_their_role_and_whether_their_review_counts() {
    use Role::{Maintainer, Member, Owner};
    use YourReview::{Counts, NoAccount, OtherRole, TooFew};
    for (role, known, short, expected) in [
        (Some(Maintainer), true, Box::<[forge::ShortApproval]>::from([approval(1, 1, false)]), Some((1, Counts))),
        (Some(Maintainer), false, Box::new([approval(1, 1, false)]), Some((1, NoAccount))),
        (Some(Maintainer), false, Box::new([approval(1, 2, false)]), Some((1, TooFew))),
        (Some(Owner), true, Box::new([approval(1, 1, false)]), Some((1, OtherRole))),
        (Some(Owner), true, Box::new([approval(1, 1, false), approval(0, 1, false)]), Some((0, Counts))),
        (Some(Member), true, Box::new([approval(1, 1, false)]), None),
        (None, true, Box::new([approval(1, 1, false)]), None),
        (Some(Maintainer), true, Box::new([approval(1, 2, true)]), None),
    ] {
        let (domain, _) = fixture(role, known);
        let row = fixture_row(&domain, &wait(short), 1);
        let actual = match &row {
            Some(row) => Some((row.role, row.yours)),
            None => None,
        };
        assert_eq!(actual, expected, "role {role:?}, known {known}");
        if let Some(row) = row {
            assert_eq!(row.goal, None);
        }
    }
    for tracked in [None, Some(1)] {
        let (domain, env, task) =
            crate::tests::live_task(tracked, jig_domain_tasks::Executor::Procedure { connector: 0, code: 1 });
        let parent = test_access::core(&domain.engine).tasks.task(task).unwrap().clone();
        let mut child = parent.clone();
        child.number = task + 1;
        child.depth = 1;
        child.requester = jig_domain_tasks::Party::Task(task);
        child.tracked = None;
        let funding = *test_access::core(&domain.engine).tasks.funding(parent.funder).unwrap();
        let child_task = child.number;
        let records = [
            crate::Record::Core(jig_domain_core::Record::Tasks(jig_domain_tasks::Stored::Ledger(funding))),
            crate::Record::Core(jig_domain_core::Record::Tasks(jig_domain_tasks::Stored::Live(Box::new(parent)))),
            crate::Record::Core(jig_domain_core::Record::Tasks(jig_domain_tasks::Stored::Live(Box::new(child)))),
        ];
        // The application reads as the watcher, whose role must exist in the project's policy.
        let mut config = crate::tests::resume_fixture::config(7);
        let policy = &mut config.core.seed_projects.first_mut().unwrap().policy.policy;
        let owner = policy.roles.first().unwrap().clone();
        let mut maintainer = owner.clone();
        maintainer.number = Maintainer.number();
        policy.roles = Box::new([owner, maintainer]);
        let mut limits = env.limits;
        limits.authority.roles = 2;
        limits.documents.roles = 2;
        let (mut domain, env) = crate::tests::resume_fixture::root_with_records(config, &limits, &records);
        let (mut people, _) = fixture(Some(Maintainer), true);
        ::core::mem::swap(
            &mut test_access::core_mut(&mut domain.engine).people,
            &mut test_access::core_mut(&mut people.engine).people,
        );
        let mut wait = wait(Box::new([approval(1, 1, false)]));
        wait.task = child_task;
        let expected = match tracked {
            Some(_) => Some(task),
            None => None,
        };
        let mut row = fixture_row(&domain, &wait, 1).unwrap();
        let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
        link_goal(&mut domain, &env, &mut decision, 1, &mut row);
        assert_eq!(row.goal, expected);
    }
}

#[test]
fn approval_sets_take_the_projects_names_in_number_order() {
    use temper_protocol_reaches::{Classes, PathSet};
    let (mut domain, env) = fixture(Some(Role::Maintainer), true);
    let classes = Classes {
        items: Box::new([]),
        sets: Box::new([
            PathSet { number: 3, name: b"C".as_slice().into(), patterns: Box::new([b"c/**".as_slice().into()]) },
            PathSet {
                number: 1,
                name: b"vsr's protocol core".as_slice().into(),
                patterns: Box::new([b"src/**".as_slice().into()]),
            },
        ]),
    };
    domain.forge.keep_settings(
        &env.with(env.limits.forge),
        1,
        None,
        &[settings::Asked {
            kind: 8,
            scope: 1,
            number: 1,
            edit: settings::Edit::Set(settings::SizedValue { value: settings::Value::Classes(classes), size: 128 }),
        }],
        &mut Queue::uncapped(),
    );
    for (sets, expected) in [
        (1, [(1, "vsr's protocol core")].as_slice()),
        (0, [].as_slice()),
        (0b1101, [(1, "vsr's protocol core"), (3, "C"), (4, "")].as_slice()),
    ] {
        let mut approval = approval(1, 1, false);
        approval.sets = sets;
        let row = fixture_row(&domain, &wait(Box::new([approval])), 1).unwrap();
        assert_eq!(row.sets.len(), expected.len());
        let mut bytes = size_of::<ApprovalRow>() + 13 + 2 * size_of::<ApprovalPerson>();
        for (set, (number, name)) in row.sets.iter().zip(expected) {
            assert_eq!((set.number, set.name.as_ref()), (*number, name.as_bytes()));
            bytes += size_of::<ApprovalSet>() + name.len();
        }
        let document = Approvals { rows: Box::new([row]), more: 0, follows: Box::new([]) };
        assert_eq!(document.owned_bytes(), bytes);
    }
}

#[test]
fn approvals_fit_one_delivery_and_count_the_rows_past_it() {
    let (domain, mut env) = fixture(Some(Role::Maintainer), true);
    let size = u32::try_from(
        size_of::<ApprovalRow>()
            + 2 * usize::try_from(env.limits.forge.name_bytes).unwrap()
            + forge::LOGGED_TITLE_BYTES
            + 6 * (size_of::<ApprovalSet>() + 40)
            + 16 * (size_of::<ApprovalPerson>() + 64),
    )
    .unwrap();
    env.limits.journal.result_bytes = 0;
    for (bytes, bound) in [(size - 1, 0), (size, 1), (size * 2 - 1, 1), (size * 2, 2), (size * 40, 32)] {
        env.limits.journal.transcript_bytes = bytes;
        assert_eq!(crate::room::approval_rows(&env.limits, 0), bound);
        let mut rows = List::with_capacity(35);
        for task in 0..35 {
            let mut row = fixture_row(&domain, &wait(Box::new([approval(1, 1, false)])), 1).unwrap();
            row.task = task;
            row.signed = (1..=8).map(|person| ApprovalPerson { person, name: Box::new([b's'; 64]) }).collect();
            row.can_sign = (9..=16).map(|person| ApprovalPerson { person, name: Box::new([b'c'; 64]) }).collect();
            let bytes = Approvals { rows: Box::new([row.clone()]), more: 0, follows: Box::new([]) }.owned_bytes();
            assert_eq!(bytes, size_of::<ApprovalRow>() + 13 + 16 * (size_of::<ApprovalPerson>() + 64));
            rows.push(row).unwrap();
        }
        let document = cut(rows.into_boxed(), bound);
        assert_eq!(document.rows.len(), usize::try_from(bound).unwrap());
        assert_eq!(document.more, 35 - bound);
        for (row, task) in document.rows.iter().zip(0..u64::from(bound)) {
            assert_eq!(row.task, task);
        }
        assert!(document.owned_bytes() <= usize::try_from(bytes).unwrap());
    }
    let mut domain = domain;
    let roster = fixture_roster(&domain, 1);
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    assert!(document(&mut domain, &env, &mut decision, 1, &[roster], &[]).rows.is_empty());
}

pub(crate) fn members_fixture(members: &[(u64, Role, bool, &str, &str)]) -> (Domain, Env<Limits>) {
    let (mut domain, mut env) = crate::tests::resume_fixture::root();
    env.limits.people.people = 32;
    env.limits.people.holdings = 32;
    env.limits.people.identity_bytes = 128;
    test_access::core_mut(&mut domain.engine).people =
        people::Domain::new(&env.limits.people, Box::new([]), 1, Box::new([]));
    test_access::core_mut(&mut domain.engine).people.start_restore(env.wall);
    let mut holdings = List::uncapped();
    let mut out = Queue::uncapped();
    for &(person, role, account, name, login) in members {
        holdings.push(people::Holding { person, role }).unwrap();
        people::step(
            &mut test_access::core_mut(&mut domain.engine).people,
            &env.with(env.limits.people),
            people::Event::Restore {
                record: people::Stored::Person {
                    number: person,
                    identity: people::Identity {
                        key: forge::user_key(if account { 1 } else { 3 }, person.saturating_add(10)),
                        name: name.as_bytes().into(),
                        login: login.as_bytes().into(),
                    },
                },
            },
            &mut out,
        );
    }
    people::step(
        &mut test_access::core_mut(&mut domain.engine).people,
        &env.with(env.limits.people),
        people::Event::Restore { record: people::Stored::Roles { project: 1, holdings: holdings.into_boxed() } },
        &mut out,
    );
    assert!(test_access::core_mut(&mut domain.engine).people.start_link());
    test_access::core_mut(&mut domain.engine).people.start_sweep();
    assert!(test_access::core_mut(&mut domain.engine).people.start_complete(&env.with(env.limits.people)));
    (domain, env)
}

pub(crate) fn counted(people: &[u64], role: u32) -> Box<[forge::Reviewer]> {
    people
        .iter()
        .map(|&person| forge::Reviewer {
            person,
            role,
            head: [1; 32],
            verdict: skein_forge::api::Verdict::Approve,
            at: Wall::from_nanos(0),
        })
        .collect()
}

#[test]
fn a_partial_approval_names_signers_and_only_eligible_people_with_the_watcher_first() {
    let (domain, _) = members_fixture(&[
        (1, Role::Member, true, "Sam", "sam"),
        (2, Role::Member, true, "Kit", "kit"),
        (3, Role::Member, true, "Ann", "ann"),
        (4, Role::Member, false, "Lee", "lee"),
        (5, Role::Maintainer, true, "Pat", "pat"),
        (6, Role::Owner, true, "Owner", "owner"),
    ]);
    let mut approval = approval(2, 2, false);
    approval.counted = counted(&[1], 2);
    let wait = wait(Box::new([approval]));
    let row = fixture_row(&domain, &wait, 3).unwrap();
    assert_eq!(row.signed.as_ref(), &[ApprovalPerson { person: 1, name: b"Sam".as_slice().into() }]);
    assert_eq!(
        row.can_sign.as_ref(),
        &[
            ApprovalPerson { person: 3, name: b"Ann".as_slice().into() },
            ApprovalPerson { person: 2, name: b"Kit".as_slice().into() },
        ]
    );
    assert_eq!((row.can_sign_more, row.yours), (0, YourReview::Counts));
    assert!(fixture_row(&domain, &wait, 1).is_none(), "already counted watcher has no row");
    assert!(fixture_row(&domain, &wait, 5).is_none(), "another role has no row");
    let owner = fixture_row(&domain, &wait, 6).unwrap();
    assert_eq!(owner.yours, YourReview::OtherRole);
    assert!(!owner.can_sign.iter().any(|person| person.person == 6));
}

#[test]
fn approval_people_are_bounded_named_by_login_and_cut_on_a_character_boundary() {
    let long = "é".repeat(35);
    let members: Vec<_> = (1..=12).map(|person| (person, Role::Member, true, long.as_str(), "login")).collect();
    let (domain, _) = members_fixture(&members);
    let mut short = approval(2, 12, false);
    short.counted = counted(&(1..=10).collect::<Vec<_>>(), 2);
    let row = fixture_row(&domain, &wait(Box::new([short])), 12).unwrap();
    assert_eq!((row.signed.len(), row.counted), (8, 10));
    assert_eq!(row.signed.iter().map(|p| p.person).collect::<Vec<_>>(), (1..=8).collect::<Vec<_>>());
    for person in row.signed.iter().chain(row.can_sign.iter()) {
        assert_eq!(person.name.len(), 64);
        assert_eq!(core::str::from_utf8(&person.name).unwrap(), "é".repeat(32));
    }
    let row = fixture_row(&domain, &wait(Box::new([approval(2, 13, false)])), 12).unwrap();
    assert_eq!(row.yours, YourReview::TooFew);
    assert_eq!(row.can_sign.iter().map(|p| p.person).collect::<Vec<_>>(), [12, 1, 2, 3, 4, 5, 6, 7]);
    assert_eq!(row.can_sign_more, 4);
    let (domain, _) = members_fixture(&[(1, Role::Member, true, "", "login")]);
    assert_eq!(person(&fixture_members(&domain), 1).name.as_ref(), b"login");
    assert!(person(&fixture_members(&domain), 99).name.is_empty());
}

pub(crate) fn row_for(domain: &Domain, wait: &forge::ApprovalWait, watcher: u64) -> Option<ApprovalRow> {
    fixture_row(domain, wait, watcher)
}

#[test]
fn approval_rows_narrow_each_size_count_and_mark_any_cut() {
    use skein_forge::api::Size;
    let (domain, _) = fixture(Some(Role::Maintainer), true);
    let max = u64::from(u32::MAX);
    for (size, expected) in [
        (None, None),
        (
            Some(Size { files: 4, additions: 142, deletions: 18 }),
            Some(ApprovalSize { files: 4, additions: 142, deletions: 18, cut: false }),
        ),
        (
            Some(Size { files: max, additions: max, deletions: max }),
            Some(ApprovalSize { files: u32::MAX, additions: u32::MAX, deletions: u32::MAX, cut: false }),
        ),
        (
            Some(Size { files: 5_000_000_000, additions: 142, deletions: 18 }),
            Some(ApprovalSize { files: u32::MAX, additions: 142, deletions: 18, cut: true }),
        ),
        (
            Some(Size { files: 4, additions: max + 1, deletions: 18 }),
            Some(ApprovalSize { files: 4, additions: u32::MAX, deletions: 18, cut: true }),
        ),
        (
            Some(Size { files: 4, additions: 142, deletions: max + 1 }),
            Some(ApprovalSize { files: 4, additions: 142, deletions: u32::MAX, cut: true }),
        ),
        (
            Some(Size { files: max + 1, additions: u64::MAX, deletions: u64::MAX }),
            Some(ApprovalSize { files: u32::MAX, additions: u32::MAX, deletions: u32::MAX, cut: true }),
        ),
    ] {
        let mut wait = wait(Box::new([approval(1, 1, false)]));
        wait.size = size;
        assert_eq!(fixture_row(&domain, &wait, 1).unwrap().size, expected, "{size:?}");
    }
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
    restore_watcher(&mut domain, &env, Some(Role::Owner), true);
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
fn a_follow_need_names_the_cancelled_change_and_owner_wait() {
    use jig_domain_core::{ReportedBound, WaitObject};
    use temper_client_protocol_wire::waits::FOLLOW_OWNER as OWNER_STEP;
    let (domain, env, task, requests) = ended_follow(settings::FollowOwner::Person(FOLLOW_OWNER), false);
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
    let bound = Wall::from_nanos(FIRST_END.as_nanos() + SIGN_OFF_NS);
    assert_eq!(reported.bound, ReportedBound::At { at: bound, then: AtBound::Overdue });
    assert_eq!(
        follow_needs(&domain, &env, FOLLOW_OWNER).0.as_ref(),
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
    let mut first = follow_needs(&domain, &env, FOLLOW_OWNER).0;
    first.first_mut().expect("first owner ask").others = 1;
    env.wall = SECOND_END;
    drop(end_follow_change(&mut domain, &env, task, SECOND_CHANGE));
    assert_eq!(follow_needs(&domain, &env, FOLLOW_OWNER).0, first);
}

#[test]
fn a_follow_need_belongs_only_to_its_person_owner() {
    let (domain, env, _, _) = ended_follow(settings::FollowOwner::Person(FOLLOW_OWNER), false);
    assert!(follow_needs(&domain, &env, OTHER_MEMBER).0.is_empty());
}

#[test]
fn a_kept_skip_hides_the_need_before_the_step_applies_it() {
    let (mut domain, env, _, _) = ended_follow(settings::FollowOwner::Person(FOLLOW_OWNER), false);
    let act = forge::FollowAct::Skip { after: AFTER, reason: b"not required".as_slice().into() };
    domain.forge.follow_act(FOLLOW_PROJECT, FOLLOW_NUMBER, act).expect("skip can be kept");
    assert!(follow_needs(&domain, &env, FOLLOW_OWNER).0.is_empty());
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
        assert!(follow_needs(&domain, &env, FOLLOW_OWNER).0.is_empty());
    }
}

#[test]
fn a_person_owned_follow_does_not_owe_a_role_notice() {
    let (domain, _, task, _) = ended_follow(settings::FollowOwner::Person(FOLLOW_OWNER), false);
    let entry = domain.forge.follow_task(task).unwrap().queue.first().unwrap();
    assert!(!entry.notice_owed);
}
