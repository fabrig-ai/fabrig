//! A branch handed to a way that takes no code, or to a milestone, which cannot wait for the branch to land, is
//! refused in words that say what to do instead; nothing is made.
//! A way whose landing the project's rule refuses is not given up for another way: the person names the other.
//! A port of `forge_routes/work.rs`'s `pushed_diff_starts_still_refuse_a_milestone`, the stock rows of
//! `pushed_work_refuses_source_and_way_mismatches_before_admission` and
//! `pushed_work_never_falls_through_to_another_way_if_resolution_refuses`.
//!
//! The port drops the project that offers no way landing code and the one with no repository, which the ways
//! crate's `a_direct_start_takes_its_way_by_the_code_it_is_handed` and the world keep, the counts of tasks and
//! forge writes, and the start that names no way (the kit names one): it reads the refusal's words and the pulls.
use temper_engine_kit::{Ask, CHANGE, LAND as STOCK_LAND, MILESTONE, Way, deploy};

#[test]
fn a_pushed_branch_is_refused_where_the_way_takes_no_code_or_cannot_wait_for_it() {
    let mut d = deploy();
    let pushed = d.hand_in(b"docs/pushed", "docs/example.md", "Corrected");
    for (way, expected) in [
        (
            MILESTONE,
            "way `milestone` makes a milestone, which can't wait for your branch to land: offer it from a chat, or land the branch first",
        ),
        (CHANGE, "way `change` takes no code: leave out --from"),
    ] {
        let why = d.try_work(&way, Ask::words("Fix the example").from("docs/pushed", None)).expect_err("a refusal");
        assert_eq!(why, expected);
    }
    d.run_until_quiet();
    assert!(d.pulls().is_empty(), "nothing was opened for the branch");
    assert_eq!(d.tip(b"docs/pushed"), Some(pushed), "the person's branch is left as it was");
    assert_eq!(d.file(b"main", b"docs/example.md"), None);
}

const SHIP: &[u8] = b"headline = 'Ship reviewed code'\nstart = 'ship'\ntakes = ['diff']\n[tasks.ship]\nexecutor = 'change'\ninto = 'base'\nproducer = 'handed'\ngates = []\nlanding = { approvals = [{ role = 'owner', people = 16 }] }\n";
const LAND: &[u8] = b"headline = 'Land'\nstart = 'land'\ntakes = ['diff']\n[tasks.land]\nexecutor = 'change'\ninto = 'base'\nproducer = 'handed'\ngates = []\n";

#[test]
fn a_branch_refused_by_its_way_is_not_started_in_another_way() {
    let mut d = deploy();
    d.add_way(&[
        (b".temper/ways.toml", b"offer = ['ship', 'land']\n"),
        (b".temper/ways/ship.toml", SHIP),
        (b".temper/ways/land.toml", LAND),
    ]);
    d.hand_in(b"docs/pushed", "docs/example.md", "Corrected");
    let ask = || Ask::words("Fix the example").from("docs/pushed", None);
    let why = d.try_work(&Way::project("ship"), ask()).expect_err("no one can approve in ship");
    assert!(why.contains("requires 16 distinct known forge people"), "{why}");
    assert!(d.pulls().is_empty(), "nothing was started in another way");
    let land = d.try_work(&STOCK_LAND, ask()).expect("land is named");
    assert_eq!(d.task(land).recipe.as_deref(), Some(b"land".as_slice()));
}
