//! A person signed in before the engine restarts is still signed in after it: their session is a stored record,
//! so a client holding its credential reads and acts as before and is never sent back to sign in.
//!
//! The engine's half of the world's `the_engine_restarted_under_a_tui_goes_offline_then_live_and_keeps_me`.
use temper_engine_kit::{Ask, MILESTONE, Op, deploy};

#[test]
fn a_sign_in_survives_an_engine_restart() {
    let mut d = deploy();
    let owner = d.owner();
    let other = d.sign_in_person("other");
    let milestone = d.work(&MILESTONE, Ask::words("Watch the fix"));
    d.restart();
    // The session is still known: the refusal is about the role it holds, not about its sign-in.
    let op = Op::ChangeSettings { against: 1, digest: [2; 32], projects: Box::new([]) };
    let why = d.try_act_as(other, None, op).expect_err("the person holds no role");
    assert!(why.contains("Role"), "the refusal names the role, not a lost sign-in: {why}");
    let stop = Op::Stop { task: milestone, reason: b"Park it".as_slice().into() };
    d.try_act_as(owner, Some(1), stop).expect("the owner's session acts after the restart");
    assert_eq!(d.owner(), owner, "the owner is the same session and party");
}
