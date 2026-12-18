//! A change asked while a deployment's live tasks are at their limit waits for room, its page idle with no
//! producer, and starts its producer, and lands, once another change's end frees room.
//! A port of `reviews.rs`'s `beta_at_an_eight_task_limit_waits_for_room_then_starts_its_producer`.
//!
//! The port drops the refused admission's fact, the room the task waits on and its untouched authority: it reads
//! the page's phase and the tasks each change made, and the file in main. Its limit is five live tasks, not
//! eight: the stock's changes take no chat's task, and the two before it each keep their change and their
//! pending review live.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, CHANGE, Who, deploy_with};

#[test]
fn a_change_waits_for_room_at_its_task_limit_then_starts() {
    let mut d = deploy_with(|limits| limits.tasks = Some(5));
    d.next(Who::Charter("reviewer"), Act::Wait);
    let large = d.work(&CHANGE, Ask::words("Large change remains pending").file("large.md", "large"));
    d.run_until_quiet();
    d.next(Who::Charter("reviewer"), Act::Wait);
    let alpha = d.work(&CHANGE, Ask::words("Add independent alpha note").file("alpha.md", "alpha"));
    d.run_until_quiet();
    let beta = d.work(&CHANGE, Ask::words("Add independent beta note").file("beta.md", "beta"));
    d.run_until_quiet();
    assert_eq!(d.children(alpha).len(), 2, "alpha's producer and its pending review: {:?}", d.children(alpha));
    assert!(d.children(beta).is_empty(), "beta has no producer yet");
    let waiting = d.task(beta).phase;
    assert!(matches!(waiting, PhaseLine::Active(_)), "beta is live, idle: {waiting:?}");
    assert_eq!(d.file(b"main", b"beta.md"), None);
    d.cancel(large);
    d.run_until_quiet();
    assert_eq!(d.children(beta).len(), 2, "beta's producer and its review: {:?}", d.children(beta));
    let view = d.task(beta);
    assert!(view.done && view.hold.is_none(), "beta went on and landed: {view:?}");
    assert_eq!(d.file(b"main", b"beta.md").as_deref(), Some(b"beta".as_slice()));
}
