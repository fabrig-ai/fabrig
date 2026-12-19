//! A chat offers by three exits, `land`, `change` and `goal`, and again by `land`: each exit keeps its newest offer
//! standing, an older offer of an exit is refused, and accepting the newer `land` lands the commit it was offered
//! at, with none of what the chat committed after it, while the other exits' offers stand.
//!
//! A port of `work/copies/multiple.rs`'s `three_exits_keep_independent_offers_and_land_the_pinned_commit`. The port
//! drops the milestone exit (its goals file, its budget refusal) and the offers' wire fields (prompts, documents,
//! saves after, goals), which the way-resolution step tests and the milestone tests check; it reads the chat's
//! offers, the refusals' words and the files in main.
use temper_engine_kit::{Act, Ask, CHAT, D, Who, deploy};

fn offer(d: &mut D, chat: u64, way: &'static str, file: (&'static str, &'static str)) {
    d.commit_files(chat, &[file]);
    d.next(Who::Charter("chat"), Act::Offer { way, title: "The chat's edit" });
    d.tell(chat, "Offer what you have");
    d.run_until_quiet();
}

#[test]
fn three_exits_keep_independent_offers_and_each_lands_its_commit() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Fix a typo in the docs").file("first.txt", "First patch"));
    d.next(Who::Charter("chat"), Act::Offer { way: "land", title: "The chat's edit" });
    d.run_until_quiet();
    offer(&mut d, chat, "change", ("second.txt", "First change"));
    offer(&mut d, chat, "goal", ("third.txt", "First goal"));
    offer(&mut d, chat, "land", ("fourth.txt", "Second patch"));
    offer(&mut d, chat, "change", ("fifth.txt", "Second change"));
    let shown: Vec<_> = d.chat_page(chat).offers.iter().map(|offer| (offer.number, offer.way.clone())).collect();
    let expected: [(u32, Box<[u8]>); 3] =
        [(3, b"goal".as_slice().into()), (4, b"land".as_slice().into()), (5, b"change".as_slice().into())];
    assert_eq!(shown, expected, "the page lists each exit's newest offer, the landing one too");
    assert_eq!(d.try_accept_offer(chat, 1), Err("the offer is superseded by offer 4".into()));
    assert_eq!(d.try_accept_offer(chat, 2), Err("the offer is superseded by offer 5".into()));
    let landing = d.try_accept_offer(chat, 4).expect("the newer land offer is accepted");
    let standing: Vec<_> = d.chat_page(chat).offers.iter().map(|offer| offer.number).collect();
    assert_eq!(standing, [3, 5], "offer 4 is accepted, the other exits' offers stand while the landing goes on");
    d.next(Who::Charter("chat"), Act::Rest); // the landing wakes the chat once it has news
    d.run_until_quiet();
    assert!(d.task(landing).done, "the landing ended done: {:?}", d.task(landing).result);
    for (file, words) in [("first.txt", "First patch"), ("fourth.txt", "Second patch")] {
        assert_eq!(d.file(b"main", file.as_bytes()).as_deref(), Some(words.as_bytes()), "{file} landed");
    }
    assert_eq!(d.file(b"main", b"fifth.txt"), None, "what the chat committed after the offer did not land");
}
