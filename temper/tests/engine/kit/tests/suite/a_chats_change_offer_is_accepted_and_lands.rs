//! A chat offers its copy by the `change` exit; its person accepts the offer, and the change it starts lands the
//! copy's file in main.
//!
//! A port of `work/copies/delegate.rs`'s `stock_handover_keeps_the_party_funded_work_and_answer_across_restart`.
//! The port drops the party pool's reservation, the work's record (its parameters, handed documents, way policy and
//! requester) and the copy's rows, the second offer and the restart: it reads the offer as the chat's page shows it,
//! and the change's page and the file in main once it landed.
use temper_engine_kit::{Act, Ask, CHAT, Offer, Who, deploy};

#[test]
fn a_chats_change_offer_is_accepted_and_lands() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Fix a typo in the docs").file("docs.md", "fixed"));
    d.next(Who::Charter("chat"), Act::Offer { way: "change", title: "Fix the typo" });
    d.next(Who::Charter("chat"), Act::Rest); // the change wakes the chat once it has news
    d.run_until_quiet();
    let offers = d.chat_page(chat).offers;
    let expected = Offer { number: 1, way: b"change".as_slice().into(), title: b"Fix the typo".as_slice().into() };
    assert_eq!(offers, [expected], "the chat's page shows its offer");
    assert_eq!(d.file(b"main", b"docs.md"), None, "the offer lands nothing by itself");
    let change = d.accept_offer(chat, 1);
    d.run_until_quiet();
    assert!(d.task(change).done, "the change ended done: {:?}", d.task(change).result);
    assert_eq!(d.file(b"main", b"docs.md").as_deref(), Some(b"fixed".as_slice()));
}
