use super::revisions::{Harness, LIMITS, task, to};
use crate::{Event, HoldKind, Holding, Name, Party, Refusal, ResourceKind, Taken};

const HOLDER: u64 = 1;
const REQUESTER: u64 = 2;
const WAITER: u64 = 3;
const OTHER: u64 = 4;
const CONNECTOR: u16 = 1;
const KIND: u16 = 1;

fn holding() -> Holding {
    Holding::Write {
        resource: Name { connector: CONNECTOR, path: Box::new([Box::new([1])]) },
        kind: KIND,
        idle_bound: None,
    }
}

#[test]
fn a_holders_added_dependency_cannot_circle_through_a_delegates_queue() {
    let mut test = Harness::new();
    test.send(Event::Kinds {
        connector: CONNECTOR,
        kinds: Box::new([ResourceKind { kind: KIND, hold: HoldKind::Exclusive { taken: Taken::Waits } }]),
    });
    let mut holder = task(HOLDER, &[]);
    holder.holdings = Box::new([holding()]);
    test.make([holder, task(REQUESTER, &[])].into());
    let mut waiter = task(WAITER, &[]);
    waiter.holdings = Box::new([holding()]);
    test.send(Event::Make {
        reads_project: false,
        maker: None,
        places: Box::new([]),
        reply_to: to(),
        creator: Party::Task(REQUESTER),
        batch: Box::new([waiter]),
    });
    let problem =
        crate::waits::check_added(&test.domain, &crate::compound::Staged::new(0), &LIMITS, HOLDER, &[REQUESTER])
            .expect_err("circle");
    assert_eq!(problem.why, Refusal::Circle { cut: false });
    assert_eq!(problem.blocked_by.as_deref(), Some([HOLDER, REQUESTER, WAITER].as_slice()));
}

#[test]
fn a_pool_only_propagates_stuckness_at_its_slot_threshold() {
    let mut test = Harness::new();
    test.send(Event::Kinds {
        connector: CONNECTOR,
        kinds: Box::new([ResourceKind { kind: KIND, hold: HoldKind::Pooled { taken: Taken::Waits } }]),
    });
    let Holding::Write { resource: pool, .. } = holding() else { unreachable!() };
    test.send(Event::Slots { pool: pool.clone(), slots: 2 });
    let pooled = Holding::Slot { pool, kind: KIND };
    let mut holder = task(HOLDER, &[]);
    holder.holdings = Box::new([pooled.clone()]);
    let mut other = task(OTHER, &[]);
    other.holdings = Box::new([pooled.clone()]);
    test.make([holder, task(REQUESTER, &[]), other].into());
    let mut waiter = task(WAITER, &[]);
    waiter.holdings = Box::new([pooled]);
    test.send(Event::Make {
        reads_project: false,
        maker: None,
        places: Box::new([]),
        reply_to: to(),
        creator: Party::Task(REQUESTER),
        batch: Box::new([waiter]),
    });
    assert_eq!(
        crate::waits::check_added(&test.domain, &crate::compound::Staged::new(0), &LIMITS, HOLDER, &[REQUESTER]),
        Ok(())
    );
    let other = &mut crate::domain::task_mut(&mut test.domain, OTHER).expect("other holder").record;
    other.dependencies = Box::new([HOLDER]);
    other.waiting_on = Box::new([HOLDER]);
    let mut out = skein_lib::Queue::uncapped();
    crate::domain::publish(&mut test.domain, &test.env, OTHER, &mut out);
    let problem =
        crate::waits::check_added(&test.domain, &crate::compound::Staged::new(0), &LIMITS, HOLDER, &[REQUESTER])
            .expect_err("both slots stuck");
    assert_eq!(problem.blocked_by.as_deref(), Some([HOLDER, REQUESTER, WAITER, OTHER].as_slice()));
}

#[test]
fn an_ending_dependency_starts_its_dependent_unless_it_failed_or_was_cancelled() {
    use super::closer_funds::start;
    use crate::{Cancel, Contract, End, Hold, Phase, TaskResult, Verdict};
    let finished = |result| End::Finished { result, cancel_delegates: false };
    for (label, ending, held) in [
        ("a report", Some(finished(TaskResult::Report { raised: Box::new([]), words: Box::new([1]) })), false),
        (
            "a negative verdict",
            Some(finished(TaskResult::Verdict {
                raised: Box::new([]),
                code: 0,
                fields: Box::new([]),
                words: Box::new([1]),
            })),
            false,
        ),
        ("a failure", Some(finished(TaskResult::Failure { reason: Box::new([1]) })), true),
        ("a cancel", None, true),
    ] {
        let mut test = Harness::new();
        let mut dependency = task(HOLDER, &[]);
        if label == "a negative verdict" {
            dependency.contract = Contract::Verdict {
                choices: Box::new([Verdict { code: 0, words: 32, followups: 0, fields: Box::new([]) }]),
            };
        }
        test.make([dependency, task(WAITER, &[HOLDER])].into());
        assert_eq!(test.domain.task(WAITER).expect("dependent").waiting_on.as_ref(), [HOLDER], "{label}");
        if let Some(end) = ending {
            start(&mut test, HOLDER, 3);
            let attempt = test.domain.task(HOLDER).expect("dependency").attempt;
            test.send(Event::Activation {
                reads_project: false,
                reply_to: to(),
                task: HOLDER,
                attempt,
                end,
                saved: None,
                cause: crate::Cause::Priced { cumulative: 0 },
                stopped: crate::RunStop::empty(),
            });
        } else {
            test.send(Event::Cancel {
                reply_to: to(),
                by: Party::Person(9),
                operation: Cancel { task: HOLDER, reason: Box::new([1]), grace: None, message: None },
            });
        }
        let mut out = skein_lib::Queue::uncapped();
        crate::fire(&mut test.domain, &test.env, &mut out);
        test.send(Event::EffectsSettled { task: HOLDER });
        test.send(Event::Settled { task: HOLDER });
        let dependent = test.domain.task(WAITER).expect("dependent remains live");
        assert!(dependent.waiting_on.is_empty(), "{label}: {:?}", dependent.phase);
        let mut held_by_it = false;
        if let Phase::Held { why: Hold::Dependency(HOLDER), .. } = dependent.phase {
            held_by_it = true;
        }
        assert_eq!(held_by_it, held, "{label}: {:?}", dependent.phase);
    }
}
