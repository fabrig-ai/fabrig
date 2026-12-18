//! A change waiting on CI under a rule that asks it lands at once the home's landing file changes to a rule that
//! asks neither CI nor an update.
//! A port of `settings/kinds.rs`'s `a_landing_rule_changed_reaches_the_next_merge`.
//!
//! The port drops the stock rules' requirements and the forge's writes. It keeps what a person sees: the pull
//! waits with no CI verdict, and merges after the rule changes, without a CI pass.
use temper_engine_kit::{Ask, CHANGE, deploy};

fn rule(asks: bool) -> String {
    format!(
        "format = 1\n[[rules]]\npattern = {{ segments = ['branch'], last = 'open', value = '' }}\n\
         enforce = true\nci = {asks}\nup_to_date = {asks}\npull_request = true\n"
    )
}

#[test]
fn a_landing_rule_changed_reaches_the_next_merge() {
    let mut d = deploy();
    d.add_way(&[(b".temper/landing.toml", rule(true).as_bytes())]);
    let change = d.work(&CHANGE, Ask::words("Add a file").file("file", "the change"));
    d.ci_queued(change);
    d.run_until("the change has its pull", |d| !d.pulls().is_empty());
    d.run_until_quiet();
    assert!(!d.task(change).done, "the rule waits for CI, which has no verdict");
    d.add_way(&[(b".temper/landing.toml", rule(false).as_bytes())]);
    d.run_until_quiet();
    assert!(d.task(change).done, "the next merge is under the new rule: {:?}", d.task(change).phase);
    assert!(d.pulls()[0].merged.is_some(), "the pull merged with no CI pass");
    d.close();
}
