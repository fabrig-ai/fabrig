//! A chat started under the asking charter has no repository and its words; the proposal its run makes waits
//! for the deployment's owners, and the owner's accept makes the next revision and tells the run so.
//!
//! The carrier of the world's `asking_chat` tests `the_page_starts_the_asking_chat` (as to the run the engine
//! gives) and `an_asking_chat_started_through_ctl_proposes_and_an_owner_accepts` (as to the decision). How ctl
//! words the proposal is `temper-client-tools`'s.
use temper_engine_kit::{Act, D, Decision, Proposer, Who, chat_instructions, deploy};

#[test]
fn an_owner_accepts_an_asking_chats_proposal_and_its_run_hears_the_revision() {
    let mut d = deploy();
    let owner = d.owner();
    let chat = d.asking_chat("Let chats wait two seconds");
    let (charter, repositories) = d.first_run(chat).expect("the asking chat's run");
    let stock = temper_engine_domain_world::starting::stock_defaults();
    let asking = stock.charters.iter().find(|charter| charter.name.as_deref() == Some(b"ask-temper".as_slice()));
    assert_eq!(Some(charter), asking.map(|charter| charter.number), "the run is under the asking charter");
    assert_eq!(repositories, 0, "an asking chat names no repository");
    let before = d.settings_revision();
    let item = chat_instructions("Wait two seconds.");
    d.next(Who::Task(chat), Act::Call(vec![D::propose_settings(before, vec![item], "Give chats more time to wait")]));
    d.tell(chat, "Go");
    d.run_until_quiet();
    let [proposal] = d.proposals()[..] else { panic!("one proposal: {:?}", d.proposals()) };
    assert_eq!(d.settings_revision(), before, "a proposal changes nothing until it is decided");
    assert_eq!(d.heard_decisions(chat), [] as [String; 0]);
    d.decide_settings(owner, Proposer::Task(chat), proposal, Decision::Accept { moves: false })
        .expect("the owner decides");
    assert_eq!(d.settings_revision(), before + 1);
    assert_eq!(d.heard_decisions(chat), [format!("accepted: revision {} made", before + 1)]);
}
