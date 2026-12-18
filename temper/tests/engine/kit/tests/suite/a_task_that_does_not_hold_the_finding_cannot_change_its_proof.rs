//! A run that filed a finding the project's owners hold may not change its proof.
//! A port of `findings/proof.rs`'s `a_task_that_does_not_hold_the_finding_cannot_change_proof`.
use temper_engine_kit::{Act, Ask, CHAT, FindingKind::Qa, FindingProof::Person, Who, deploy, file_call};
use temper_engine_kit::{finding_refusal, proof_call};

#[test]
fn a_task_that_does_not_hold_the_finding_cannot_change_its_proof() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("File what you find"));
    d.run_until_quiet();
    let calls = vec![file_call(Qa, None, None), proof_call(1, Person, "needs a person's eye")];
    d.next(Who::Task(chat), Act::Call(calls));
    d.tell(chat, "File it");
    d.run_until_quiet();
    let refusal = finding_refusal(&d.called()[1]);
    assert_eq!(refusal.as_deref(), Some("finding 1/1 is not yours: its owner is role 0"));
}
