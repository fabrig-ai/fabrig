//! A run that files a proof other than its kind's default must say why.
//! A port of `findings/proof.rs`'s `filing_a_departure_requires_a_why`.
use temper_engine_kit::{
    Act, Ask, CHAT, FindingKind::Qa, FindingProof::Person, Who, deploy, file_call, finding_refusal,
};

#[test]
fn filing_a_departure_requires_a_why() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("File what you find"));
    d.run_until_quiet();
    let calls = vec![file_call(Qa, Some(Person), None), file_call(Qa, Some(Person), Some("needs a person's eye"))];
    d.next(Who::Task(chat), Act::Call(calls));
    d.tell(chat, "File it");
    d.run_until_quiet();
    let called = d.called();
    assert_eq!(finding_refusal(&called[0]).as_deref(), Some("a proof other than qa's default takes a why"));
    assert_eq!(finding_refusal(&called[1]), None, "with its why, the departure is filed");
}
