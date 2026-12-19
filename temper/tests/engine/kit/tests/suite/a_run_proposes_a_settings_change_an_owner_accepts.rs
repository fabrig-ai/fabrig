//! A run proposes a settings change; the owner accepts it and the settings move to a new revision.
//!
//! Carries the proposing and the acceptance of `settings.rs`'s `a_run_reads_the_settings_and_proposes_a_change_an_owner_accepts`,
//! which stays for the rest: the settings read's text and its saving no row, the proposal's text, the review
//! document and the next run's inbox line.
use jig_domain_core::settings::{Edit, Item, Setting, Value};
use temper_engine_kit::{Act, Ask, CHAT, CallAnswer, Decision, Proposer, Tool, Who, deploy};

#[test]
fn a_run_proposes_a_settings_change_an_owner_accepts() {
    let mut d = deploy();
    let Some(Value::Rules(mut rules)) = d.setting(Setting::Rules).value else { panic!("the rules have a value") };
    rules.minimum_run_spend += 1;
    let spend = rules.minimum_run_spend;
    let against = d.settings_revision();
    let chat = d.work(&CHAT, Ask::words("Raise the least a run spends"));
    d.run_until_quiet();
    let propose = Tool::ProposeSettings {
        against,
        items: Box::new([Item { setting: Setting::Rules, edit: Edit::Set(Value::Rules(rules)) }]),
        reason: b"room for small runs".as_slice().into(),
        kinds: Box::new([]),
        more: false,
    };
    d.next(Who::Task(chat), Act::Call(vec![propose]));
    d.next(Who::Task(chat), Act::Wait); // the run that wakes for the proposal waits for the owner
    d.tell(chat, "Propose it");
    d.run_until_quiet();
    let CallAnswer::Proposed { proposal, .. } = d.called()[0].answer else { panic!("{:?}", d.called()) };
    assert_eq!(d.settings_revision(), against, "a proposal changes nothing");
    let owner = d.owner();
    d.decide_settings(owner, Proposer::Task(chat), proposal, Decision::Accept { moves: false })
        .expect("the owner accepts");
    assert_eq!(d.settings_revision(), against + 1);
    let Some(Value::Rules(rules)) = d.setting(Setting::Rules).value else { panic!("the rules have a value") };
    assert_eq!(rules.minimum_run_spend, spend);
}
