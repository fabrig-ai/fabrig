//! A run files a finding and its proof is the one it named, or its kind's default.
//! A port of `findings/proof.rs`'s `filing_records_and_shows_the_named_or_default_proof`; the kind and proof
//! matrix is `temper-engine-domain-forge`'s step test (`findings::proof`).
use temper_engine_kit::{Act, Ask, CHAT, FindingKind::Qa, FindingProof::Person, FindingProof::Test};
use temper_engine_kit::{Who, deploy, file_call, shown_proof, show_call};

#[test]
fn filing_shows_the_named_or_default_proof() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("File what you find"));
    d.run_until_quiet();
    let calls = vec![
        file_call(Qa, None, None),
        file_call(Qa, Some(Person), Some("needs a person's eye")),
        show_call(1),
        show_call(2),
    ];
    d.next(Who::Task(chat), Act::Call(calls));
    d.tell(chat, "File them");
    d.run_until_quiet();
    let called = d.called();
    assert_eq!(shown_proof(&called[2]), (Test, None), "the default of a qa finding");
    assert_eq!(shown_proof(&called[3]), (Person, Some("needs a person's eye".into())), "the named proof, and why");
}
