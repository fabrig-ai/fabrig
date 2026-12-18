//! A run proposes a settings change and the owner rejects it: the settings stay at their revision.
use jig_domain_core::settings::{Edit, Item, Setting, Value};
use temper_engine_kit::{Act, Ask, CHAT, CallAnswer, Tool, Who, deploy};

#[test]
fn an_owner_rejects_a_settings_proposal_and_nothing_changes() {
    let mut d = deploy();
    let Some(Value::Template(mut template)) = d.read_setting(Setting::Template(1)).value else { panic!("a template") };
    template.shown = b"Renamed".as_slice().into();
    let against = d.settings_revision();
    let chat = d.work(&CHAT, Ask::words("Raise the least a run spends"));
    d.run_until_quiet();
    let propose = Tool::ProposeSettings {
        against,
        items: Box::new([Item { setting: Setting::Template(1), edit: Edit::Set(Value::Template(template)) }]),
        reason: b"room for small runs".as_slice().into(),
        kinds: Box::new([]),
        more: false,
    };
    d.next(Who::Task(chat), Act::Call(vec![propose]));
    d.next(Who::Task(chat), Act::Wait); // the run that wakes for the proposal waits for the owner
    d.tell(chat, "Propose it");
    d.run_until_quiet();
    let CallAnswer::Proposed { proposal, .. } = d.called()[0].answer else { panic!("{:?}", d.called()) };
    d.reject_settings_proposal(chat, proposal, "not now");
    assert_eq!(d.settings_revision(), against);
}
