//! A chat offered its copy by an exit, and the project then changed that exit's recipe: the accept is refused
//! naming the change, the chat's page shows the same commit offered again under a new number that a restart keeps,
//! asking for the old number is refused as superseded, the chat hears of the new offer when it next wakes, and
//! accepting the new offer lands the commit the chat first offered under the changed recipe.
//!
//! A port of `work/copies.rs`'s `accept_refuses_the_changed_recipe_and_reoffers_the_same_checked_commit`. The port
//! drops the offer's rows (its recipe text, its prompt, its revision and its change record), the keyed replay of
//! the first refusal after a crash and the hook of the delivery: it reads the refusal's words, the chat's offers,
//! the chat's told words and main. The title's cut at sixty characters is the forge's
//! `an_offer_view_cuts_its_title_at_sixty_characters_and_serves_only_a_standing_named_offer`, the exit view's kind,
//! headline and takes the ways crate's `a_chats_exit_views_name_each_exit_by_kind_headline_and_takes_in_the_offered_order`.
use temper_engine_kit::{Act, Ask, CHAT, Who, deploy};

const LAND: &[u8] = b"headline = 'Ship'\nstart = 'accept'\ntakes = ['diff']\n[tasks.accept]\nexecutor = 'change'\nproducer = 'handed'\ninto = 'base'\ngates = []\nlanding = { ci = false }\n";
const CHAT_CHARTER: &[u8] = b"+++\nsettings = 'implementer'\n+++\nTalk the code through.\n";
const WAYS: &[u8] = b"offer = ['land']\n";

#[test]
fn a_changed_exit_recipe_refuses_the_accept_and_offers_the_same_commit_again() {
    let mut d = deploy();
    d.add_way(&[
        (b".temper/ways.toml", WAYS),
        (b".temper/ways/land.toml", LAND),
        (b".temper/charters/chat.md", CHAT_CHARTER),
    ]);
    let chat = d.work(&CHAT, Ask::words("Fix a typo in the docs").file("chat.txt", "Checked edit"));
    d.next(Who::Charter("chat"), Act::Offer { way: "land", title: "The chat's edit" });
    d.run_until_quiet();
    let old = d.chat_page(chat).offers;
    assert_eq!(old.iter().map(|offer| offer.number).collect::<Vec<_>>(), [1], "the chat offered by land");
    let edited = String::from_utf8_lossy(LAND).replace("ci = false", "ci = true");
    d.add_way(&[(b".temper/ways/land.toml", edited.as_bytes())]);
    let refused = d.try_accept_offer(chat, 1).expect_err("the exit's recipe changed since the offer");
    assert_eq!(refused, "the way land changed since the offer; offered again as offer 2");
    let again = d.chat_page(chat).offers;
    let shown: Vec<_> = again.iter().map(|offer| (offer.number, offer.way.as_ref())).collect();
    assert_eq!(shown, [(2, b"land".as_slice())]);
    assert_eq!(again[0].title, old[0].title, "the new offer is the one the chat made");
    d.restart();
    assert_eq!(d.chat_page(chat).offers, again, "the new offer stands across a restart");
    assert_eq!(
        d.try_accept_offer(chat, 1),
        Err("the offer is superseded by offer 2".into()),
        "the old number is spent"
    );
    d.next(Who::Charter("chat"), Act::Rest);
    d.tell(chat, "Go on");
    d.run_until_quiet();
    let told = d.told(Who::Charter("chat"));
    assert!(
        told.iter().any(|words| words.ends_with(b"; offer 2 stands for the same commit")),
        "the chat hears of the new offer when it wakes: {told:?}"
    );
    assert_eq!(d.file(b"main", b"chat.txt"), None, "the refusal landed nothing");
    let landing = d.accept_offer(chat, 2);
    d.next(Who::Charter("chat"), Act::Rest); // the landing wakes the chat
    d.run_until_quiet();
    assert!(d.task(landing).done, "the landing ended done: {:?}", d.task(landing).result);
    assert_eq!(d.file(b"main", b"chat.txt").as_deref(), Some(b"Checked edit".as_slice()));
}
