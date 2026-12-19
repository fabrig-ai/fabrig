//! Maintainer admission for tracking and priority amendments.
use super::*;

const PRIORITY_PARTY: u64 = 1;
const PRIORITY_PROJECT: u32 = 1;
const PRIORITY_TASK: u64 = 1;
const POLICY_ROLE: u32 = 4;
const TRACK_MESSAGE: u64 = 8;
const TRACK_REQUEST: u64 = 9;

fn track(core: &mut Core, limits: &Limits) {
    change_spec(core, limits, Some(tasks::Tracking::Tracked { priority: 1 }));
}

fn change_spec(core: &mut Core, limits: &Limits, tracked: Option<tasks::Tracking>) {
    let mut spec = core.tasks.task(PRIORITY_TASK).expect("task fixture").spec.clone();
    spec.words = b"changed specification".as_slice().into();
    send_task(
        core,
        limits,
        tasks::Event::Amend {
            reads_project: false,
            operation: tasks::Amend {
                funder: None,
                task: PRIORITY_TASK,
                message: TRACK_MESSAGE,
                stop_run: false,
                amendment: Box::new(tasks::Amendment { tracked, spec: Some(spec), ..fixtures::unchanged(b"track") }),
            },
            places: Box::new([]),
            reply_to: ReplyTo::new(Token::new(TRACK_REQUEST)),
            by: tasks::Party::Person(PRIORITY_PARTY),
        },
    );
}

pub(super) fn permit_role(core: &mut Core, limits: &mut Limits, number: u32) {
    limits.authority.roles = 2;
    let mut policy = core.authority.policy(PRIORITY_PROJECT).expect("project policy").clone();
    let mut role = policy.roles[0].clone();
    role.number = number;
    policy.roles = Box::new([policy.roles[0].clone(), role]);
    core.authority = authority::Domain::new(core.authority.rules().clone(), limits.authority).expect("two roles");
    let mut out = Queue::uncapped();
    authority::step(&mut core.authority, authority::Event::Policy { project: PRIORITY_PROJECT, policy }, &mut out);
    assert_eq!(out.pop(), Some(authority::PolicyFact::Added { project: PRIORITY_PROJECT }));
}

#[test]
fn a_member_amending_a_priority_is_refused_as_not_a_maintainer() {
    let (mut core, mut limits) = core();
    make_task(&mut core, &limits, PRIORITY_TASK);
    track(&mut core, &limits);
    permit_role(&mut core, &mut limits, people::Role::Member.number());
    let change = tasks::Amendment {
        tracked: Some(tasks::Tracking::Tracked { priority: 2 }),
        ..fixtures::unchanged(b"priority")
    };
    assert_eq!(
        core.amend_admit(
            compound::PartyTask {
                person: PRIORITY_PARTY,
                role: Some(people::Role::Member),
                project: PRIORITY_PROJECT,
                task: PRIORITY_TASK
            },
            &change,
            limits.tasks.depth,
            &limits.tasks
        ),
        Err(people::Refusal::Role { held: Some(people::Role::Member) })
    );
}

#[test]
fn a_policy_role_amending_tracked_is_refused() {
    let (mut core, mut limits) = core();
    make_task(&mut core, &limits, PRIORITY_TASK);
    permit_role(&mut core, &mut limits, POLICY_ROLE);
    let change =
        tasks::Amendment { tracked: Some(tasks::Tracking::Tracked { priority: 2 }), ..fixtures::unchanged(b"tracked") };
    assert_eq!(
        core.amend_admit(
            compound::PartyTask {
                person: PRIORITY_PARTY,
                role: Some(people::Role::Policy { role: POLICY_ROLE }),
                project: PRIORITY_PROJECT,
                task: PRIORITY_TASK
            },
            &change,
            limits.tasks.depth,
            &limits.tasks
        ),
        Err(people::Refusal::Role { held: Some(people::Role::Policy { role: POLICY_ROLE }) })
    );
}

#[test]
fn a_priority_names_no_revision_only_where_the_task_is_already_a_goal() {
    for (label, tracked_before, tracking, revision, expected) in [
        ("a goal's priority", true, tasks::Tracking::Tracked { priority: 2 }, 0, Ok(())),
        ("tracking a plain task, naming no revision", false, tasks::Tracking::Tracked { priority: 2 }, 0, Err(1_u64)),
        ("tracking a plain task at its revision", false, tasks::Tracking::Tracked { priority: 2 }, 1, Ok(())),
        ("untracking a goal, naming no revision", true, tasks::Tracking::Untracked, 0, Err(1_u64)),
        ("untracking a goal at its revision", true, tasks::Tracking::Untracked, 1, Ok(())),
    ] {
        let (mut core, limits) = core();
        make_task(&mut core, &limits, PRIORITY_TASK);
        let tracking_before = tracked_before.then_some(tasks::Tracking::Tracked { priority: 1 });
        change_spec(&mut core, &limits, tracking_before);
        let row = core.tasks.task(PRIORITY_TASK).expect("task fixture");
        assert_eq!((row.tracked.is_some(), row.revisions.spec), (tracked_before, 1), "{label}");
        let change = tasks::Amendment { tracked: Some(tracking), ..fixtures::unchanged(b"priority") };
        let moved = Err(people::Refusal::Moved { now: people::Moved::Spec { revision: 1 } });
        let expected = expected.or(moved);
        assert_eq!(core.party_amend_revision(PRIORITY_TASK, revision, &change), expected, "{label}");
    }
}
