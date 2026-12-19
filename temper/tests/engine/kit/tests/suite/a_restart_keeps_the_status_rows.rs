//! A restart of the deployment keeps the status rows: the document reads as before, and the next sitting goes on
//! from the kept counts.
//! A port of the engine side of `status.rs`'s `a_restart_keeps_the_rows`.
//!
//! The port drops the Skip dismissal and the fresh Home's words, which need the client joined: the world keeps
//! `a_restart_keeps_the_rows` for them.
use temper_engine_kit::{Ask, CHANGE, deploy};

#[test]
fn a_restart_keeps_the_status_rows() {
    let mut d = deploy();
    let owner = d.owner();
    d.enable_status_agent(owner).expect("the owner turns the agent on");
    d.look();
    d.work(&CHANGE, Ask::words("Small fix"));
    d.next_sitting();
    let status = d.status(owner);
    assert_eq!((status.landed, status.seen), (1, 0));
    assert!(status.written.is_some());
    d.restart();
    assert_eq!(d.status(owner), status, "the brief and the person's sitting survive the restart");
    d.next_sitting();
    let after = d.status(owner);
    assert_eq!((after.landed, after.seen), (1, 1), "the kept row counts the landing as seen");
    assert!(after.previous > status.previous);
}
