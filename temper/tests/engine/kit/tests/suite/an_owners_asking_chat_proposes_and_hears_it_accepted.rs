//! An owner's asking chat proposes new words for the stock chat; nothing changes until the owner accepts, and the
//! chat's run then hears the revision made.
//! A port of `configuring.rs`'s `an_owners_asking_chat_proposes_and_hears_it_accepted`; the tool's shape and its
//! JSON answers are step tests of `temper-engine-domain-translate`.
use temper_engine_kit::{Act, D, Decision, Who, chat_instructions, deploy};

#[test]
fn an_owners_asking_chat_proposes_and_hears_it_accepted() {
    let mut d = deploy();
    let revision = d.settings_revision();
    let item = chat_instructions("Pushes early and reports the result");
    d.next(Who::Charter("ask-temper"), Act::Call(vec![D::propose_settings(revision, vec![item], "Push early")]));
    let chat = d.asking_chat("Explain how our work runs");
    let proposals = d.proposals();
    let [proposal] = proposals.as_slice() else { panic!("one proposal: {proposals:?}") };
    assert_eq!(d.settings_revision(), revision, "a proposal alone changes no settings");
    d.decide_settings(chat, *proposal, Decision::Accept { moves: false });
    assert_eq!(d.settings_revision(), revision + 1);
    assert_eq!(d.heard_decisions(chat), [format!("accepted: revision {} made", revision + 1)]);
}
