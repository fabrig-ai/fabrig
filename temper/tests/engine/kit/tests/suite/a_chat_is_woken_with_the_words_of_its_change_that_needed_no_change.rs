//! A chat whose accepted change finds nothing to change hears the change's words: the change ends done, holds
//! nothing, asks nothing of the person and lands nothing.
//!
//! A port of `producer_failure.rs`'s `a_stock_chat_reports_its_delegates_no_change_conclusion`. The port drops the
//! stock charter's instructions, which the world's `b2_tree.rs` and the system world's chat keep, and the chat's
//! relayed reply: it reads the words the chat's second run was handed, the change's page and main.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, CHAT, Who, deploy};

const WORDS: &str = "the repository has no search UI: it is a table-printing command-line program; no files changed";

#[test]
fn a_chat_is_woken_with_the_words_of_its_change_that_needed_no_change() {
    let mut d = deploy();
    let tip = d.tip(b"main");
    let chat = d.work(&CHAT, Ask::words("Fix the widget's empty search state"));
    d.next(Who::Charter("chat"), Act::Offer { way: "change", title: "Fix the empty search state" });
    d.next(Who::Charter("chat"), Act::Rest); // the change wakes the chat once it has news
    d.run_until_quiet();
    let change = d.accept_offer(chat, 1);
    d.next(Who::Task(change), Act::NoChange(WORDS));
    d.run_until_quiet();
    let view = d.task(change);
    assert!(matches!(view.phase, PhaseLine::Ended), "the change ended: {:?}", view.phase);
    assert!(view.done, "the change ended done: {:?}", view.result);
    assert_eq!(view.hold, None);
    assert!(d.needs().iter().all(|need| need.task != change), "nothing is asked of the person");
    assert_eq!(d.tip(b"main"), tip, "main did not move");
    let heard = d.results_heard(chat);
    assert!(
        heard.iter().any(|heard| heard.from == change && heard.words.as_ref() == WORDS.as_bytes()),
        "the chat was handed the change's words: {heard:?}"
    );
    d.close();
}
