//! Loaded-place admission and its transient reads, scripted by an ordinary Rust parent.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    clippy::wildcard_enum_match_arm,
    reason = "unit tests build fixtures and inspect selected child events"
)]
use super::{Harness, LIMITS, amendment, task, to};
use crate::{DependencyPlace, Event, Funder, MessageKind, Party, Problem, Refusal, Request, Spec, Status};

const ROOT: u64 = 10;
const AMENDER: u64 = 1;
const TARGET: u64 = 2;
const ANCESTOR: u64 = 3;
const DEPENDENCY: u64 = 9;
const PERSON: u64 = 9;

fn wealthy(number: u64) -> crate::New {
    let mut row = task(number, &[]);
    row.numbers.budget = 1000;
    row.authority.budget.spend = 1000;
    row
}

fn family() -> Harness {
    let mut test = Harness::new();
    test.make(vec![wealthy(ROOT)]);
    let mut parent = wealthy(AMENDER);
    parent.funder = Funder::Task(ROOT);
    test.send(Event::Make {
        reads_project: false,
        maker: None,
        places: Box::new([]),
        reply_to: to(),
        creator: Party::Task(ROOT),
        batch: Box::new([parent]),
    });
    for (requester, number) in [(AMENDER, TARGET), (AMENDER, ANCESTOR)] {
        let mut child = task(number, &[]);
        child.funder = Funder::Task(requester);
        test.send(Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: to(),
            creator: Party::Task(requester),
            batch: Box::new([child]),
        });
    }
    test
}

fn place(number: u64, requester: Party, root: u64, depth: u32, status: Status) -> DependencyPlace {
    DependencyPlace { number, project: 1, requester, root, depth, status }
}

#[test]
fn a_batch_names_an_unreachable_dependency_but_not_count_or_repeat() {
    const MEMBER: u64 = 20;
    // One more distinct identity than the configured dependency limit.
    let too_many = (0..=LIMITS.dependencies).map(u64::from).collect::<Vec<_>>();
    for (dependencies, expected) in [
        (vec![ANCESTOR, DEPENDENCY], Problem::naming(Some(MEMBER), Refusal::Dependencies, &[DEPENDENCY])),
        (too_many, Problem::new(Some(MEMBER), Refusal::Dependencies)),
        (vec![ANCESTOR, ANCESTOR], Problem::new(Some(MEMBER), Refusal::Dependencies)),
    ] {
        let mut test = family();
        test.make(vec![task(DEPENDENCY, &[])]);
        let before = test.stored.clone();
        let mut member = task(MEMBER, &dependencies);
        member.funder = Funder::Task(AMENDER);
        let out = test.send(Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: to(),
            creator: Party::Task(AMENDER),
            batch: Box::new([member]),
        });
        assert_eq!(out, vec![Request::Refused { reply_to: to(), problem: expected }]);
        assert_eq!(test.stored, before);
    }
}

#[test]
fn an_unreachable_dependency_is_named_and_count_or_repeat_refusals_name_none() {
    const UNRELATED_ROOT: u64 = 90;
    // One more distinct identity than the configured dependency limit fails the count check.
    let too_many = (0..=LIMITS.dependencies).map(u64::from).collect::<Vec<_>>();
    for (label, dependencies, expected) in [
        (
            "unreachable",
            vec![ANCESTOR, DEPENDENCY],
            Problem::naming(Some(TARGET), Refusal::Dependencies, &[DEPENDENCY]),
        ),
        ("count", too_many, Problem::new(Some(TARGET), Refusal::Dependencies)),
        ("repeat", vec![ANCESTOR, ANCESTOR], Problem::new(Some(TARGET), Refusal::Dependencies)),
    ] {
        let mut test = family();
        let mut change = amendment();
        change.dependencies = Some(dependencies.into_boxed_slice());
        let out = test.send(Event::Amend {
            reads_project: false,
            operation: crate::Amend {
                funder: None,
                task: TARGET,
                message: 1,
                stop_run: false,
                amendment: Box::new(change),
            },
            places: Box::new([place(DEPENDENCY, Party::Person(PERSON), UNRELATED_ROOT, 0, Status::Done)]),
            reply_to: to(),
            by: Party::Task(AMENDER),
        });
        let problems = out
            .iter()
            .filter_map(|request| match request {
                Request::Refused { problem, .. } => Some(problem.clone()),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(problems, vec![expected], "{label}: {out:?}");
    }
}

#[test]
#[expect(clippy::too_many_lines, reason = "one data-driven table carries every place and expected verdict")]
fn ended_dependencies_are_judged_only_on_their_places() {
    let done = place(DEPENDENCY, Party::Task(AMENDER), ROOT, 2, Status::Done);
    let refused = Some(Problem::naming(Some(TARGET), Refusal::Dependencies, &[DEPENDENCY]));
    // Each row carries evidence, current introductions and its entire expected verdict.
    for (label, by, places, references, expected) in [
        (
            "introduced",
            Party::Task(AMENDER),
            vec![place(DEPENDENCY, Party::Person(PERSON), 90, 0, Status::Done)],
            vec![DEPENDENCY],
            None,
        ),
        (
            "requester chain",
            Party::Task(AMENDER),
            vec![
                place(DEPENDENCY, Party::Task(8), ROOT, 3, Status::Done),
                place(8, Party::Task(AMENDER), ROOT, 2, Status::Done),
            ],
            vec![],
            None,
        ),
        (
            "live ancestor below",
            Party::Task(AMENDER),
            vec![place(DEPENDENCY, Party::Task(ANCESTOR), ROOT, 3, Status::Done)],
            vec![],
            None,
        ),
        (
            "above amender",
            Party::Task(AMENDER),
            vec![place(DEPENDENCY, Party::Task(AMENDER), ROOT, 0, Status::Done)],
            vec![],
            refused.clone(),
        ),
        (
            "different root",
            Party::Task(AMENDER),
            vec![place(DEPENDENCY, Party::Task(AMENDER), 90, 1, Status::Done)],
            vec![],
            refused.clone(),
        ),
        (
            "person root request",
            Party::Person(PERSON),
            vec![
                place(DEPENDENCY, Party::Task(8), 8, 1, Status::Done),
                place(8, Party::Person(PERSON), 8, 0, Status::Done),
            ],
            vec![],
            None,
        ),
        (
            "maintainer project",
            Party::Person(42),
            vec![place(DEPENDENCY, Party::Person(42), 90, 0, Status::Done)],
            vec![],
            None,
        ),
        ("another project", Party::Person(42), vec![DependencyPlace { project: 2, ..done }], vec![], refused.clone()),
        (
            "unknown names dependency",
            Party::Task(AMENDER),
            vec![],
            vec![],
            Some(Problem::new(Some(DEPENDENCY), Refusal::Unknown)),
        ),
        ("done met", Party::Task(AMENDER), vec![done], vec![], None),
        (
            "failed",
            Party::Task(AMENDER),
            vec![DependencyPlace { status: Status::Failed, ..done }],
            vec![],
            Some(Problem::naming(Some(TARGET), Refusal::DependencyEnded { how: Status::Failed }, &[DEPENDENCY])),
        ),
        (
            "cancelled",
            Party::Task(AMENDER),
            vec![DependencyPlace { status: Status::Cancelled, ..done }],
            vec![],
            Some(Problem::naming(Some(TARGET), Refusal::DependencyEnded { how: Status::Cancelled }, &[DEPENDENCY])),
        ),
    ] {
        let mut test = family();
        // An unrelated name or retained stub is never reach evidence.
        test.domain
            .stubs
            .insert(
                DEPENDENCY,
                crate::Stub { task: DEPENDENCY, phase: Status::Done, result: skein_lib::Token::new(DEPENDENCY) },
            )
            .unwrap();
        let id = *test.domain.names.get(&AMENDER).unwrap();
        test.domain.tasks.get_mut(id).unwrap().record.references = references.into_boxed_slice();
        let before = test.stored.clone();
        let rows = [ROOT, AMENDER, TARGET, ANCESTOR].map(|number| test.domain.task(number).unwrap().clone());
        let stub = *test.domain.stub(DEPENDENCY).unwrap();
        let mut change = amendment();
        change.dependencies = Some(Box::new([DEPENDENCY]));
        let out = test.send(Event::Amend {
            reads_project: false,
            operation: crate::Amend {
                funder: None,
                task: TARGET,
                message: 1,
                stop_run: false,
                amendment: Box::new(change),
            },
            places: places.into_boxed_slice(),
            reply_to: to(),
            by,
        });
        let problem = out.iter().find_map(|request| match request {
            Request::Refused { problem, .. } => Some(problem.clone()),
            _ => None,
        });
        assert_eq!(problem, expected, "{label}: {out:?}");
        if expected.is_some() {
            assert_eq!(test.stored, before, "{label}");
            assert_eq!(
                [ROOT, AMENDER, TARGET, ANCESTOR].map(|number| test.domain.task(number).unwrap().clone()),
                rows,
                "{label}"
            );
            assert_eq!(test.domain.stub(DEPENDENCY), Some(&stub), "{label}");
        } else {
            assert!(
                out.iter().any(|request| match request {
                    Request::Done { .. } => true,
                    _ => false,
                }),
                "{label}: {out:?}"
            );
            let row = test.domain.task(TARGET).unwrap();
            assert_eq!(row.dependencies.as_ref(), [DEPENDENCY], "{label}");
            assert!(row.waiting_on.is_empty(), "{label}");
            assert_eq!(row.added.as_ref(), [crate::Added { task: DEPENDENCY, at: test.env.wall, by }], "{label}");
        }
    }
}

fn amended(test: &mut Harness, by: Party, dependencies: Vec<u64>) -> Vec<Request> {
    let mut change = amendment();
    change.dependencies = Some(dependencies.into_boxed_slice());
    test.send(Event::Amend {
        reads_project: false,
        operation: crate::Amend {
            funder: None,
            task: TARGET,
            message: 1,
            stop_run: false,
            amendment: Box::new(change),
        },
        places: Box::new([]),
        reply_to: to(),
        by,
    })
}

#[test]
fn a_list_at_the_dependency_bound_is_admitted_and_each_name_is_waited_on() {
    let mut test = Harness::new();
    let names: Vec<u64> = (0..LIMITS.dependencies).map(|index| 30 + u64::from(index)).collect();
    test.make(vec![task(TARGET, &[])]);
    for number in &names {
        test.make(vec![task(*number, &[])]);
    }
    let out = amended(&mut test, Party::Person(PERSON), names.clone());
    assert!(
        out.iter().any(|request| match request {
            Request::Done { .. } => true,
            _ => false,
        }),
        "{out:?}"
    );
    let row = test.domain.task(TARGET).unwrap();
    assert_eq!(row.dependencies.as_ref(), names);
    assert_eq!(row.waiting_on.as_ref(), names);
}

#[test]
fn only_a_requesting_ancestor_may_amend_a_task_and_the_amendment_reaches_its_inbox() {
    for (label, by, allowed) in [
        ("a sibling", Party::Task(ANCESTOR), false),
        ("its requester", Party::Task(AMENDER), true),
        ("its requester's requester", Party::Task(ROOT), true),
    ] {
        let mut test = family();
        let before = test.stored.clone();
        let mut change = amendment();
        change.spec = Some(Spec {
            job: None,
            asks: false,
            words: Box::from(b"revised by ancestor".as_slice()),
            parameters: Box::new([]),
            inputs: Box::new([]),
        });
        let out = test.send(Event::Amend {
            reads_project: false,
            operation: crate::Amend {
                funder: None,
                task: TARGET,
                message: 1,
                stop_run: false,
                amendment: Box::new(change),
            },
            places: Box::new([]),
            reply_to: to(),
            by,
        });
        let row = test.domain.task(TARGET).unwrap();
        if allowed {
            let done = out.iter().any(|request| match request {
                Request::Done { .. } => true,
                _ => false,
            });
            assert!(done, "{label}: {out:?}");
            assert_eq!(row.spec.words.as_ref(), b"revised by ancestor", "{label}");
            assert_eq!(row.revisions.spec, 1, "{label}");
            let heard = row.inbox.iter().any(|word| match word.kind {
                MessageKind::Amendment { revision: 1 } => true,
                _ => false,
            });
            assert!(heard, "{label}: the amendment is a message of the target");
        } else {
            let problem = Problem::new(Some(TARGET), Refusal::Reference);
            assert_eq!(out, vec![Request::Refused { reply_to: to(), problem }], "{label}");
            assert_eq!(test.stored, before, "{label}");
        }
    }
}

#[test]
fn a_cancelled_prerequisite_holds_the_task_waiting_on_it() {
    use crate::{Cancel, Hold, Phase, Was};
    let mut test = Harness::new();
    test.make(vec![task(1, &[]), task(2, &[1]), task(3, &[])]);
    test.send(Event::Cancel {
        reply_to: to(),
        by: Party::Person(9),
        operation: Cancel { task: 1, reason: Box::new([]), grace: None, message: None },
    });
    test.send(Event::EffectsSettled { task: 1 });
    test.send(Event::Settled { task: 1 });
    assert_eq!(
        test.domain.task(2).expect("dependent stays live").phase,
        Phase::Held { was: Was::Waiting, why: Hold::Dependency(1), source: None },
        "the dependent is held on the cancelled prerequisite"
    );
    assert_eq!(test.domain.task(2).expect("dependent").dependencies.as_ref(), &[1]);
    let Phase::Active(_) = test.domain.task(3).expect("unrelated task").phase else {
        panic!("an unrelated task is not held");
    };
}
