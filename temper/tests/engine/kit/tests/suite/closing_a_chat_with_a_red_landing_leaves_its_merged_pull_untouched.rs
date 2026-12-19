//! A chat's change landed and its tier found it red. Its person cancels the change and closes the chat: the change
//! ends not cleared, the chat ends, the change's branch is gone, and the merged pull on the forge is as it was, with
//! no comment, no closing and no reopening.
//! Carries the world's `closing_a_chat_with_a_red_landing_leaves_the_merged_pull_untouched`.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, CHAT, Duration, FAILING, Who, deploy_tiered};

#[test]
fn closing_a_chat_with_a_red_landing_leaves_its_merged_pull_untouched() {
    let mut d = deploy_tiered();
    let chat = d.work(&CHAT, Ask::words("Add tests").file("failures", FAILING));
    d.next(Who::Charter("chat"), Act::Offer { way: "change", title: "Add tests" });
    d.next(Who::Charter("chat"), Act::Rest);
    d.run_until_quiet();
    let change = d.accept_offer(chat, 1);
    d.run_until_quiet();
    d.play_tier_runs();
    assert_eq!(d.tier_lines(change), ["slow run 2 · owns 2 tests: suite.alpha, suite.beta"], "the landing is red");
    assert!(!d.task(change).done, "a red landing keeps its change open");
    let pulls = d.pulls();
    let [pull] = &pulls[..] else { panic!("one pull") };
    let comments = d.comments_on(pull.number);
    let branch = d.branch_of(change).expect("the change's branch");
    assert!(d.file(&branch, b"failures").is_some(), "its branch is still there");

    d.close_chat(chat, Duration::ZERO);
    d.run_until_quiet();
    d.cancel(change);
    d.run_until_quiet();
    assert!(matches!(d.task(chat).phase, PhaseLine::Ended), "closing ended the chat");
    let view = d.task(change);
    assert!(matches!(view.phase, PhaseLine::Ended) && !view.done, "the change ended cancelled, not done");
    assert_eq!(d.file(&branch, b"failures"), None, "its branch is deleted");
    assert_eq!(d.pulls(), pulls, "the merged pull is as it was");
    assert_eq!(d.comments_on(pull.number), comments, "nothing was said on it");
}
