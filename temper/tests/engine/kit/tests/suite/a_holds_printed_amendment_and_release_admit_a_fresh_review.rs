//! A change held at its task limit prints the amendment that grants two more tasks and the release that follows
//! it; the amendment widens only the tasks, and the release admits a fresh review without resetting the count.
//! A port of `hold_commands.rs`'s `a_printed_tasks_amendment_and_release_admit_a_fresh_review`.
//!
//! The port drops the ctl run of the printed commands: `temper-client-tools`' `a_changes_authority_hold_offers_commands_ctl_takes`
//! parses them, and the story takes the printed number to the amendment as the kit makes it.
use temper_engine_kit::{Act, Allow, Ask, CHANGE, Who, deploy};

#[test]
fn a_holds_printed_amendment_and_release_admit_a_fresh_review() {
    let mut d = deploy();
    for reason in ["cannot read the pull", "cannot judge the diff", "still cannot read", "cannot read again", "no"] {
        d.next(Who::Charter("reviewer"), Act::Fail(reason));
    }
    let change = d.work(&CHANGE, Ask::words("Small fix").file("fix.md", "fixed"));
    d.allow(change, Allow { tasks: Some(6), ..Allow::default() });
    d.run_until_quiet();
    d.release(change);
    d.run_until_quiet();
    let words = String::from_utf8_lossy(&d.task(change).hold.expect("the change is held")).into_owned();
    let made = d.children(change).len();
    assert_eq!(made, 6, "a producer and five reviews: {words}");
    let amend = words.split_once("grant more tasks: task amend ").expect("the amendment is printed").1;
    assert!(amend.starts_with(&format!("{change} --rev ")), "it names the change and its revision: {amend}");
    let printed = amend.split_once(" --tasks ").expect("the new allowance").1;
    let tasks: u32 = printed.split(' ').next().expect("a number").parse().expect("the allowance");
    assert!(tasks > 6, "the amendment grants more than the six made: {tasks}");
    let (_, release) = amend.split_once("then release it: ").expect("the release is printed");
    assert!(release.starts_with(&format!("task release {change} --hold ")), "{release}");
    d.allow(change, Allow { tasks: Some(tasks), ..Allow::default() });
    d.release(change);
    d.run_until_quiet();
    assert_eq!(d.children(change).len(), made + 1, "a fresh review is admitted: {:?}", d.children(change));
    assert!(d.task(change).hold.is_none(), "the change is no longer held");
}
