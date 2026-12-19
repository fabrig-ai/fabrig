//! A chat offered its copy by the `land` exit, and the project then offers other exits, or none: the chat's page
//! lists the exits that remain, the accept is refused naming them, and the offer stands as it was, with no work
//! made.
//!
//! A port of `work/copies.rs`'s `accept_refuses_a_missing_exit_even_when_another_landing_way_is_offered`. The port
//! drops the copy's rows (its kept offer and its next number): it reads the page's exits and offers, the refusal's
//! words and main. The story `a_removed_exit_refuses_the_accept_and_the_offer_stands` has the delegate exit's
//! removal; the ways crate's `a_delivery_names_one_of_the_chats_current_exits_in_the_offered_order` has the exits'
//! words for a delivery.
use temper_engine_kit::{Act, Ask, CHAT, Who, deploy};

const SHIP: &[u8] = b"headline = 'Ship it'\nstart = 'accept'\ntakes = ['diff']\n[tasks.accept]\nexecutor = 'change'\nproducer = 'handed'\ninto = 'base'\ngates = []\nlanding = { ci = false, up_to_date = false }\n";
const DELIVER: &[u8] =
    b"headline = 'Get it done'\nstart = 'goal'\n[tasks.goal]\nexecutor = { agent = 'careful' }\ntracked = true\n";
const CAREFUL: &[u8] = b"+++\nsettings = 'implementer'\n+++\nRead the brief, then name the risk.\n";

#[test]
fn a_removed_exit_leaves_the_chat_naming_the_exits_that_remain() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Fix a typo in the docs").file("chat.txt", "Checked edit"));
    d.next(Who::Charter("chat"), Act::Offer { way: "land", title: "The chat's edit" });
    d.run_until_quiet();
    let standing = d.chat_page(chat).offers;
    assert_eq!(standing.len(), 1, "the chat's offer stands");
    for (offer, exits, why) in [
        (
            b"offer = ['ship']\n".as_slice(),
            vec![Box::<[u8]>::from(b"ship".as_slice())],
            "land is no longer an exit; the exits are ship",
        ),
        (b"offer = ['deliver']\n", Vec::new(), "land is no longer an exit; the exits are "),
    ] {
        d.add_way(&[
            (b".temper/ways.toml", offer),
            (b".temper/ways/ship.toml", SHIP),
            (b".temper/ways/deliver.toml", DELIVER),
            (b".temper/charters/careful.md", CAREFUL),
        ]);
        assert_eq!(d.exits(chat), exits, "the page lists the exits the project offers");
        assert_eq!(d.try_accept_offer(chat, 1), Err(why.into()), "the accept is refused naming them");
        assert_eq!(d.chat_page(chat).offers, standing, "the offer stands as it was kept");
    }
    d.run_until_quiet();
    assert_eq!(d.file(b"main", b"chat.txt"), None, "nothing landed");
}
