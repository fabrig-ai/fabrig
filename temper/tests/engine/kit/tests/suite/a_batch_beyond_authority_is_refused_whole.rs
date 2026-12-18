//! A batch with a task that may spend more than its requester may give is refused whole: no task of it is made.
//!
//! A port of `root_routes.rs`'s `a_batch_beyond_authority_is_refused_whole`, which it replaces: no task of the
//! batch is made, as the original's count of numbers taken said.
use temper_engine_kit::{Act, Ask, CallAnswer, DIRECTED, Who, deploy};

#[test]
fn a_batch_beyond_authority_is_refused_whole() {
    let mut d = deploy();
    d.add_directed_way();
    let owner = d.work(&DIRECTED, Ask::words("Own the work"));
    d.next(Who::Task(owner), Act::Wait);
    d.run_until_quiet();
    let call = d.delegates_spending(owner, "owner", &["Small", "Large"], &[1, u64::MAX]);
    let answer = d.call_from(owner, call);
    assert!(matches!(answer, CallAnswer::DelegationDenied { ref findings, .. } if !findings.is_empty()), "{answer:?}");
    assert!(d.children(owner).is_empty(), "the small task was not made either");
}
