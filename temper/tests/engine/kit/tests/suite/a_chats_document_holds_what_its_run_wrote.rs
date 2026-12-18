//! A chat's run writes its document by section; a section it replaces must be one there is.
//! A port of `root_routes.rs`'s `a_document_call_writes_the_chats_document`: the note and correction rows are
//! step tests (`temper-engine-domain`'s `document_call`), the section rules `temper-engine-domain-translate`'s.
use temper_engine_kit::{Act, Ask, CHAT, CallAnswer, DocumentAction as A, DocumentOutcome, DocumentRefusal as R};
use temper_engine_kit::{Tool, Who, deploy};

#[test]
fn a_chats_document_holds_what_its_run_wrote() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Draft the plan"));
    d.run_until_quiet();
    let call = |action, body: &str| Tool::Document { action, body: body.as_bytes().into() };
    let calls = vec![call(A::Write, "# Plan\n## One\nOld\n"), call(A::Append, "## Two\nNew"), call(A::Replace, "## X")];
    d.next(Who::Task(chat), Act::Call(calls));
    d.tell(chat, "Write it");
    d.run_until_quiet();
    let document = d.chat_document(chat).expect("the chat's document");
    assert_eq!(document.title.as_ref(), b"Plan");
    assert_eq!(String::from_utf8_lossy(&document.body), "# Plan\n## One\nOld\n\n## Two\nNew\n");
    let CallAnswer::Document(missing) = &d.called()[2].answer else { panic!("a document answer") };
    let DocumentOutcome::Refused(R::NoSection { headings, .. }) = &missing.outcome else { panic!("{missing:?}") };
    assert_eq!(headings.as_ref(), [b"One".as_slice().into(), b"Two".as_slice().into()]);
}
