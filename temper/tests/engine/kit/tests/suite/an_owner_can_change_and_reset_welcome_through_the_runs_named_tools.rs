//! An owner's asking chat changes whether the welcome is shown, then resets it to the deployment's default.
//! The tools' JSON, the review's items and a value that does not decode are the step tests of the translation and
//! the forge.
use temper_engine_kit::{Act, D, Decision, Proposer, Who, deploy, welcome_item};

#[test]
fn an_owner_can_change_and_reset_welcome_through_the_runs_named_tools() {
    let mut d = deploy();
    let shown = d.welcome_shown();
    let revision = d.settings_revision();
    d.next(
        Who::Charter("ask-temper"),
        Act::Call(vec![D::propose_settings(revision, vec![welcome_item(Some(!shown))], "Welcome")]),
    );
    let chat = d.asking_chat("Change the welcome");
    let owner = d.owner();
    assert_eq!(d.welcome_shown(), shown, "a proposal changes nothing");
    let [proposal] = d.proposals()[..] else { panic!("one proposal") };
    d.decide_settings(owner, Proposer::Task(chat), proposal, Decision::Accept { moves: false })
        .expect("the owner accepts");
    assert_eq!(d.settings_revision(), revision + 1);
    assert_eq!(d.welcome_shown(), !shown, "accepted, the welcome is changed");
    d.next(
        Who::Charter("ask-temper"),
        Act::Call(vec![D::propose_settings(revision + 1, vec![welcome_item(None)], "Reset")]),
    );
    d.tell(chat, "Reset it");
    d.run_until_quiet();
    let [_, reset] = d.proposals()[..] else { panic!("a second proposal") };
    d.decide_settings(owner, Proposer::Task(chat), reset, Decision::Accept { moves: false })
        .expect("the owner accepts the reset");
    assert_eq!(d.settings_revision(), revision + 2);
    assert_eq!(d.welcome_shown(), shown, "reset, the welcome is the default again");
}
