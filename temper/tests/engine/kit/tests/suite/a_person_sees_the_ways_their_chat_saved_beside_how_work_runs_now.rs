//! A `view` block of a chat's saved copy draws the way the chat added or changed, and says in one line why a way is
//! not drawn; the chat's person reads it, no other person does, and a closed chat's way is no longer shown.
//!
//! Carries the world's `work/copies/ways.rs` tests `a_saved_copy_view_draws_new_and_stock_ways_and_reuses_the_
//! tree_until_the_next_save` and `a_copy_view_uses_task_visibility_then_refuses_closed_and_live_tasks_without_
//! copies`. What each reader of a saved copy's tree sees is `a_saved_copys_ways_are_read_the_same_through_a_view_
//! and_through_read_ways`'s, in `temper-engine-domain-reporting`; that a head is read once is the root's, in
//! `a_saved_head_is_read_once_for_its_view_its_read_and_its_take_until_the_copy_moves`.
use temper_engine_kit::{Act, Ask, CHAT, GOAL, Viewed, Who, deploy};

const OFFER: &str = "offer = ['land', 'ship']";
const SHIP: &str = "line = 'Ship a checked patch.'\nheadline = 'Land it'\nstart = 'accept'\ntakes = ['diff']\n[tasks.accept]\nexecutor = 'change'\nproducer = 'handed'\ninto = 'base'\nbudget = 1.05\ngates = []\nlanding = { ci = false, up_to_date = false }\n";

#[test]
fn a_person_sees_the_ways_their_chat_saved_beside_how_work_runs_now() {
    let mut d = deploy();
    let owner = d.owner();
    let chat =
        d.work(&CHAT, Ask::words("Add a way").file(".temper/ways.toml", OFFER).file(".temper/ways/ship.toml", SHIP));
    d.next(Who::Charter("chat"), Act::Offer { way: "land", title: "A way to ship" });
    d.next(Who::Charter("chat"), Act::Rest);
    d.run_until_quiet();

    let ship = d.view_way(owner, &format!("way ship t{chat}"));
    let Ok(Viewed::Way { name, line, current, stops }) = ship else { panic!("the saved way is drawn: {ship:?}") };
    assert_eq!((name.as_str(), line.as_str(), current), ("ship", "Ship a checked patch.", false));
    assert!(stops > 0, "the way's path is drawn");
    let land = d.view_way(owner, &format!("way land t{chat}"));
    assert!(
        matches!(land, Ok(Viewed::Way { current: true, .. })),
        "a way the copy leaves as it was is current: {land:?}"
    );
    let missing = d.view_way(owner, &format!("way missing t{chat}"));
    let words = format!("chat {chat}'s copy offers no way missing; its ways: land, ship");
    assert_eq!(missing, Ok(Viewed::NotDrawn(words)));
    let own = d.view_way(owner, "way ship");
    assert!(matches!(own, Ok(Viewed::NotDrawn(_))), "the project's own ways do not offer it yet: {own:?}");

    let outside = d.sign_in_person("outside");
    assert!(d.view_way(outside, &format!("way ship t{chat}")).is_err(), "another person cannot read the chat's way");
    let ordinary = d.work(&GOAL, Ask::words("Work that is no chat"));
    assert_eq!(
        d.view_way(owner, &format!("way land t{ordinary}")),
        Ok(Viewed::NotDrawn(format!("task {ordinary} holds no copy"))),
    );

    d.cancel(chat);
    d.run_until_quiet();
    assert_eq!(
        d.view_way(owner, &format!("way ship t{chat}")),
        Ok(Viewed::NotDrawn(format!("chat {chat} is closed; How work runs shows what landed"))),
    );
}
