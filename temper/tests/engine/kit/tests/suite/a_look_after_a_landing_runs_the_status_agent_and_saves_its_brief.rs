//! A person's look after a landing starts the project's status agent, and the status document shows its brief and
//! when it was written.
//! A port of `status.rs`'s `a_look_after_a_landing_runs_the_agent_and_saves_its_brief`.
//!
//! The port drops the words the run was given (its change's title, no milestones or roles): those are the
//! procedure's own words, which `temper-engine-domain-procedures`' status tests and `temper-engine-domain-forge`'s
//! decide. The story keeps what a person sees: the document before and after, its points, its purposes and its time.
use temper_engine_kit::{Ask, CHANGE, deploy};

#[test]
fn a_look_after_a_landing_runs_the_status_agent_and_saves_its_brief() {
    let mut d = deploy();
    let owner = d.owner();
    d.enable_status_agent(owner).expect("the owner turns the agent on");
    d.look();
    assert_eq!(d.status(owner).written, None, "the first look writes nothing");
    d.work(&CHANGE, Ask::words("Small fix"));
    assert_eq!(d.status(owner).points, Vec::<String>::new(), "nothing is written before the next sitting");
    d.next_sitting();
    let status = d.status(owner);
    assert_eq!(status.points, ["The widget fix has landed.", "The review passed and the branch is ready."]);
    assert_eq!(status.purposes, [("Widgets".to_owned(), vec![812])]);
    assert_eq!((status.landed, status.main), (1, 1));
    assert!(status.written.is_some(), "the document says when it was written");
    assert!(!status.writing, "the run ended");
}
