//! A chat's goal offer stands while its project changes the way: an accept of an offer whose way was edited is
//! refused and the same work is offered again under a new number, the old number is superseded, a way that is no
//! longer an exit is refused with the exits that remain and offered again nowhere, and the way's name returning as
//! an exit with a different start is a changed recipe, offered again. No work starts until the person accepts the
//! offer that stands.
//!
//! Carries the world's `work/copies/delegate.rs` test `a_delegate_offer_reoffers_only_if_its_name_is_still_an_exit`.
//! The port drops the offers' stored rows (the commit, title and body kept, the digest and the next offer number):
//! it reads the words of each refusal, the offers on the chat's page and the work beneath the chat.
use temper_engine_kit::{Act, Ask, CHAT, Offer, Who, deploy};

const WAYS: &[u8] = b".temper/ways.toml";
const DELIVER: &[u8] = b".temper/ways/deliver.toml";
const LAND: &[u8] = b".temper/ways/land.toml";
const GOAL: &str = "takes = ['words']\nheadline = 'Get it done'\nstart = 'goal'\n[tasks.goal]\nexecutor = { agent = 'goal' }\ntracked = true\n";
const LANDING: &[u8] = b"headline = 'Land it'\nstart = 'accept'\ntakes = ['diff']\n[tasks.accept]\nexecutor = 'change'\nproducer = 'handed'\ninto = 'base'\nbudget = 1.05\ngates = []\n";
const CHAT_WORDS: &[u8] = b"+++\nsettings = 'chat'\n+++\nRead the brief, then name the risk.\n";
const GOAL_WORDS: &[u8] = b"+++\nsettings = 'goal'\n+++\nGet it done.\n";

fn offered(number: u32) -> Offer {
    Offer { number, way: b"deliver".as_slice().into(), title: b"Proposed goal".as_slice().into() }
}

#[test]
fn a_goal_offer_is_refused_and_offered_again_only_while_its_name_is_an_exit() {
    let mut d = deploy();
    d.add_way(&[
        (WAYS, b"offer = ['deliver']"),
        (DELIVER, GOAL.as_bytes()),
        (b".temper/charters/chat.md", CHAT_WORDS),
        (b".temper/charters/goal.md", GOAL_WORDS),
    ]);
    let chat = d.work(&CHAT, Ask::words("Fix a typo in the docs").file("chat.txt", "Checked edit"));
    d.next(Who::Charter("chat"), Act::Offer { way: "deliver", title: "Proposed goal" });
    d.run_until_quiet();
    assert_eq!(d.chat_page(chat).offers, [offered(1)]);

    // The way is edited: its recipe changed since the offer.
    let changed = GOAL.replace("tracked = true", "tracked = true\nbudget = 12.5");
    d.add_way(&[(DELIVER, changed.as_bytes())]);
    let refusal = d.try_accept_offer(chat, 1).expect_err("the recipe changed");
    assert_eq!(refusal, "the way deliver changed since the offer; offered again as offer 2");
    assert_eq!(d.chat_page(chat).offers, [offered(2)], "the same work stands under a new number");
    assert_eq!(d.try_accept_offer(chat, 1), Err("the offer is superseded by offer 2".into()));

    // The way is no longer an exit: nothing takes its place.
    d.add_way(&[(WAYS, b"offer = ['land']"), (LAND, LANDING)]);
    let refusal = d.try_accept_offer(chat, 2).expect_err("the way is not an exit");
    assert_eq!(refusal, "deliver is no longer an exit; the exits are land");
    assert_eq!(d.chat_page(chat).offers, [offered(2)], "the refused offer stands as it was");

    // Its name is an exit again, with a different start: a changed recipe, not a removal.
    d.add_way(&[(WAYS, b"offer = ['deliver']"), (DELIVER, LANDING)]);
    let refusal = d.try_accept_offer(chat, 2).expect_err("the recipe changed again");
    assert_eq!(refusal, "the way deliver changed since the offer; offered again as offer 3");
    assert_eq!(d.chat_page(chat).offers, [offered(3)]);
    assert_eq!(d.children(chat), [] as [u64; 0], "no refusal started work");
    d.run_until_quiet();
    assert_eq!(d.file(b"main", b"chat.txt"), None, "nothing landed");
}
