//! A held delegate is asked of its requester; moved to its person, it is the person who is asked.
//! A port of `root_routes.rs`'s `moving_a_held_delegate_rechecks_its_escalation_recipient`.
use temper_engine_kit::{Act, Ask, DIRECTED, Duration, NeedKind, Op, Who, deploy};

#[test]
fn moving_a_held_delegate_rechecks_its_escalation_recipient() {
    let mut d = deploy();
    d.add_directed_way();
    let root = d.work(&DIRECTED, Ask::words("Own the work"));
    d.next(Who::Task(root), Act::Wait);
    for _ in 0..10 {
        d.next(Who::Task(root), Act::Crash);
    }
    d.run_until_quiet();
    let call = d.delegates(root, "owner", &["Own the survey"]);
    d.call_from(root, call);
    let [held] = d.children(root)[..] else { panic!("one owner") };
    d.run_until_quiet();
    d.pass(Duration::from_secs(120));
    assert!(d.task(held).hold.is_some(), "the survey is held");
    assert!(d.needs().is_empty(), "its requester is asked, not its person");
    let (person, reason) = (d.owner(), b"Adopt the held survey".as_slice().into());
    d.try_act_as(person, Some(1), Op::Move { task: held, reason }).expect("the owner takes the task");
    let needs = d.needs();
    let [need] = &needs[..] else { panic!("its person is asked: {needs:?}") };
    assert_eq!((need.kind, need.task), (NeedKind::Escalation, held));
}
