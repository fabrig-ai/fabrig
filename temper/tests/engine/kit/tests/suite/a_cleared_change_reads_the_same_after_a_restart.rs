//! A chat's change is cleared by a run of the after-landing tier; its requester hears the whole result, the
//! change's document keeps it, and a restart changes neither. Where the document cuts words is a limit of the
//! deployment, not of this story.
//!
//! Carries the world's `clearing::task_show_reads_a_cleared_change_before_and_after_restart`; that `task show`
//! prints the merge and the clearing words, in text and in JSON, is `temper-client-tools`'s `task_words` tests.
use temper_engine_kit::{Act, Ask, CHAT, Who, deploy_tiered};

const CLEARED: &[u8] = b"Cleared by slow run 2.";

#[test]
fn a_cleared_change_reads_the_same_after_a_restart() {
    let mut d = deploy_tiered();
    let chat = d.work(&CHAT, Ask::words("Small fix").file("file", "small fix"));
    d.next(Who::Charter("chat"), Act::Offer { way: "change", title: "Small fix" });
    d.next(Who::Charter("chat"), Act::Rest);
    d.run_until_quiet();
    let change = d.accept_offer(chat, 1);
    d.run_until_quiet();
    d.play_tier_runs();
    let whole = d.task(change).result.expect("the change has its result");
    assert!(whole.windows(CLEARED.len()).any(|at| at == CLEARED), "the result names the clearing run");
    let told = d.told(Who::Task(chat));
    assert!(
        told.iter().any(|words| words.windows(whole.len()).any(|at| at == whole.as_ref())),
        "the requester hears the whole result"
    );
    assert!(!d.task(change).result_cut, "the document holds the result");
    d.restart();
    let view = d.task(change);
    assert_eq!(view.result.as_deref(), Some(whole.as_ref()), "the result survives the restart");
    assert!(!view.result_cut, "so does its document");
}
