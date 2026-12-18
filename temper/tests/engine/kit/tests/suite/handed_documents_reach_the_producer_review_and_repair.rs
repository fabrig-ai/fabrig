//! A chat's documents, handed on with its offer, reach the change's producer, its review and its repair.
//!
//! A port of `work_documents.rs`'s `handed_documents_go_to_the_producer_review_and_repair_without_corrections` and
//! `a_resolution_reads_the_same_handed_documents_as_its_producer`. The port drops the pin's row (task, commit, the
//! documents ref and its read-only item), the goal the change was made under with its corrections that are not
//! heard, and the two worlds of the original's loop: one change is reviewed, and one is repaired once CI fails its
//! head, each run told the line that says the documents are handed. The resolution's brief is built as the repair's.
use temper_engine_kit::{Act, Ask, CHAT, Who, deploy};

const HANDED: &[u8] = b"The documents you were handed are the read-only directory documents in your workspace";

#[test]
fn handed_documents_reach_the_producer_review_and_repair() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Draft the change").file("notes.md", "the change"));
    d.chat_documents(chat, "contracts.md", "One decision per change.\n");
    d.next(Who::Charter("chat"), Act::Offer { way: "change", title: "Make the change" });
    d.next(Who::Charter("chat"), Act::Rest);
    d.run_until_quiet();
    let change = d.accept_offer(chat, 1);
    d.ci_fails(change, 1);
    d.run_until_quiet();
    assert!(d.task(change).done, "the change ended done: {:?}", d.task(change).result);
    let handed = |who: Who| d.told(who).iter().filter(|words| words.starts_with(HANDED)).count();
    assert_eq!(handed(Who::Charter("implementer")), 2, "the producer and the repair are told the documents");
    assert_eq!(handed(Who::Charter("reviewer")), 1, "and the review");
    assert_eq!(handed(Who::Charter("chat")), 0, "which the chat that handed them is not told again");
}
