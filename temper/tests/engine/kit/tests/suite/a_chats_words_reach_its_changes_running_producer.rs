//! A chat's words to its change reach the change's running producer once, as the requester's, and start no run.
//!
//! A port of `producer_words.rs`'s `route_none_passes_its_requesters_words_too`. The port drops the reply the
//! chat is told, which no page shows: what it says is the forge vocabulary's `relay_words`, and that every
//! words act passes then tells in order is the change crate's `passing`. A person's words to the producer are
//! `a_persons_words_reach_the_changes_running_producer`.
use temper_engine_kit::{Act, Ask, CHAT, Steer, Who, deploy};

const WORDS: &str = "Go on: 3541 landed";

#[test]
fn a_chats_words_reach_its_changes_running_producer() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Add CSV export").file("export.csv", "a,b"));
    d.next(Who::Charter("chat"), Act::Offer { way: "change", title: "Export the table as CSV" });
    d.next(Who::Charter("implementer"), Act::Wait);
    d.run_until_quiet();
    let change = d.accept_offer(chat, 1);
    d.run_until_quiet();
    let [producer] = d.children(change)[..] else { panic!("the change's producer") };
    let passed = format!("From task {chat}, your change's requester:\n\n{WORDS}");
    let heard = |d: &temper_engine_kit::D| {
        d.told(Who::Task(producer)).iter().filter(|words| words.as_ref() == passed.as_bytes()).count()
    };
    assert_eq!(heard(&d), 0, "nothing was said yet");
    d.next(Who::Charter("chat"), Act::Steer(vec![Steer::Tell { task: change, words: WORDS }]));
    d.tell(chat, "Say the news");
    d.run_until_quiet();
    assert_eq!(heard(&d), 1, "the running producer was handed the words once");
    assert_eq!(d.runs(producer), 1, "the words started no run of its own");
}
