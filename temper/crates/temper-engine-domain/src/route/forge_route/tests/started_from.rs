use super::{change_start_fixture, restore_forge};
use crate::route::forge_route::{producer_started_from, start_change};
use temper_engine_domain_forge::Stored;
use temper_engine_domain_forge_change::{Delegate, Early, Repair, StartedFrom};

const FIRST: StartedFrom = StartedFrom { task: 41, head: [1; 32] };
const SECOND: StartedFrom = StartedFrom { task: 40, head: [2; 32] };

/// Only a producer that started from dependencies' heads marks them, in the order it started from them: the step
/// that holds the change's dependencies refuses an amendment dropping any of them.
#[test]
fn a_producer_marks_the_dependencies_it_started_from_in_order() {
    let (mut domain, mut env, context) = change_start_fixture();
    env.limits.tasks.dependencies = 2;
    assert!(start_change(&mut domain, &env, &context));
    let row = domain.forge.change(context.task).unwrap().clone();
    for (early, kind, marked) in [
        (Early::None, Delegate::Produce, &[][..]),
        (Early::Started(Box::new([])), Delegate::Produce, &[]),
        (Early::Started(Box::new([FIRST])), Delegate::Produce, &[41]),
        (Early::Started(Box::new([FIRST, SECOND])), Delegate::Produce, &[41, 40]),
        (Early::Started(Box::new([SECOND, FIRST])), Delegate::Produce, &[40, 41]),
        (Early::Spent(Box::new([FIRST, SECOND])), Delegate::Produce, &[]),
        (Early::Started(Box::new([FIRST, SECOND])), Delegate::Repair(Repair::Ci), &[]),
    ] {
        let mut early_row = row.clone();
        early_row.change.early = early.clone();
        restore_forge(&mut domain, &env, Stored::Change(Box::new(early_row)));
        assert_eq!(
            producer_started_from(&domain, &env, context.task, &kind).as_ref(),
            marked,
            "{early:?} marks for {kind:?}"
        );
    }
}
