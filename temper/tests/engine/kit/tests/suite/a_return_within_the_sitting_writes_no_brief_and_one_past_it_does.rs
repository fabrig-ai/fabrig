//! A look inside the sitting of the last one writes no brief, even with a landing since; the first look past the
//! sitting starts the status run and the document shows its brief.
//! A port of the engine side of `status.rs`'s `a_plans_project_has_its_brief_on_a_return_past_the_sitting`.
//!
//! The port drops the person's plan that pays the run, which `temper-engine-domain-world`'s
//! `a_stock_project_with_its_owners_pool_open_writes_its_brief` tells, and Home's mode on the return, which
//! `temper-client-domain`'s `home_mode_is_taken_on_the_first_status_of_each_entry` tells.
use temper_engine_kit::{Ask, CHANGE, Duration, deploy};

#[test]
fn a_return_within_the_sitting_writes_no_brief_and_one_past_it_does() {
    let mut d = deploy();
    let owner = d.owner();
    d.enable_status_agent(owner).expect("the owner turns the agent on");
    d.look();
    d.work(&CHANGE, Ask::words("Small fix"));
    d.pass(Duration::from_secs(29 * 60));
    d.look();
    let within = d.status(owner);
    assert_eq!((within.written, within.writing), (None, false), "29 minutes is the same sitting: no run");
    assert_eq!((within.landed, within.main), (1, 1), "the landing is counted all the same");
    d.pass(Duration::from_secs(31 * 60));
    d.look();
    let past = d.status(owner);
    assert!(past.written.is_some(), "the look past the sitting writes the brief");
    assert_eq!(past.points.len(), 2);
    assert!(!past.writing, "the run ended");
}
