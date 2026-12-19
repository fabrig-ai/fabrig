//! A change amends its live producer only when the words the producer reads change.
use super::{LIVE_DELEGATE, amendment_count, live_amendment_step, live_delegate_amendment};
use crate::route::forge_route::{forge_change as change, tasks};
use jig_domain_contract::ops::{Amending, Op};
use jig_domain_core::test_access;

#[test]
fn a_live_producer_is_amended_by_new_words_and_not_by_dependencies_alone() {
    for (words_changed, amended) in [(true, 1), (false, 0)] {
        let (mut domain, env, task) = live_delegate_amendment(
            Some(change::Delegate::Produce),
            tasks::Phase::Active(tasks::Active::Idle),
            words_changed,
            &[b"Drop the file"],
        );
        let original = test_access::core(&domain.engine).tasks.task(LIVE_DELEGATE).unwrap().spec.clone();
        let decision = live_amendment_step(&mut domain, &env, task);
        assert_eq!(amendment_count(&decision.ops), amended, "words changed: {words_changed}");
        if let [Op::Amend { task: target, change: Amending::Tasks { amendment, .. }, .. }] = decision.ops.as_ref() {
            assert_eq!(*target, LIVE_DELEGATE);
            assert_eq!(
                amendment.reason,
                temper_engine_domain_forge::change_words::producer_amendment_words(
                    task,
                    1,
                    b"Drop the file",
                    env.limits.tasks.message_bytes
                )
            );
            assert_ne!(amendment.spec.as_ref().expect("the amended spec").words, original.words);
        }
        assert_eq!(
            test_access::core(&domain.engine).tasks.task(LIVE_DELEGATE).unwrap().spec,
            original,
            "admission has not happened yet"
        );
    }
}
