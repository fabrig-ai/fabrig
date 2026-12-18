//! The project's owner chooses the proof of a finding its filer does not hold.
//! A port of `findings/proof.rs`'s `a_project_owner_may_choose_proof_for_another_holder`.
use temper_engine_kit::{Act, Ask, CHAT, FindingKind::Qa, FindingProof::Person, FindingProof::Test};
use temper_engine_kit::{Who, deploy, file_call, show_call, shown_proof};

#[test]
fn a_project_owner_chooses_the_proof_for_another_holder() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("File what you find"));
    d.run_until_quiet();
    d.next(Who::Task(chat), Act::Call(vec![file_call(Qa, None, None), show_call(1)]));
    d.tell(chat, "File it");
    d.run_until_quiet();
    assert_eq!(shown_proof(&d.called()[1]), (Test, None));
    assert_eq!(d.choose_proof(1, Person, "needs a person's eye"), Ok(()));
    d.next(Who::Task(chat), Act::Call(vec![show_call(1)]));
    d.tell(chat, "Show it");
    d.run_until_quiet();
    assert_eq!(shown_proof(&d.called()[2]), (Person, Some("needs a person's eye".into())));
}
