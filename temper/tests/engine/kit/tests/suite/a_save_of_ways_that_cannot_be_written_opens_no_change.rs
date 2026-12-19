//! A person's save of ways that cannot be written is refused in the words of its faults and opens nothing: a batch
//! with a fault the preview names, a batch that changes no file, a person whose role may not change the ways, ways
//! whose landing no one can approve, and a home the forge will not show.
//! A port of `written.rs`'s `a_bad_batch_keeps_the_previews_fault_and_an_equal_batch_opens_nothing`,
//! `an_unresolvable_diff_way_is_refused_not_replaced`, `a_missing_home_and_an_unread_home_are_refused_whole`
//! (its unread home) and `a_read_only_role_cannot_admit_the_change`.
//!
//! The port drops the repeat of a refused key and the count of the world's stored application rows, which the
//! forge crate's `a_refused_save_keeps_no_store_row_and_answers_its_key_with_the_same_faults` keeps, the project
//! with no home repository, which the reporting crate's `a_batch_over_no_home_or_an_unread_home_is_refused_whole`
//! keeps, and the world's read of `.temper` at the unread home's tip, which `deploy_unread` waits for.
use temper_engine_kit::{D, NeedKind, Role, deploy_unread, deploy_writing_with};

/// The ways the home offers once the first write lands: the stock's `land` takes the code a write job commits.
const OFFER: &[&str] = &["land", "change"];
const CHANGE_PATH: &str = ".temper/ways/change.toml";
const SHIP: &str = "headline = 'Ship reviewed code'\nstart = 'ship'\ntakes = ['diff']\n[tasks.ship]\nexecutor = 'change'\ninto = 'base'\nproducer = 'handed'\ngates = []\nlanding = { approvals = [{ role = 'owner', people = 16 }] }\n";
const LAND: &str = "headline = 'Land'\nstart = 'land'\ntakes = ['diff']\n[tasks.land]\nexecutor = 'change'\ninto = 'base'\nproducer = 'handed'\ngates = []\n";

/// A refused save opened no change and no pull.
fn assert_opens_nothing(d: &mut D, (live, pulls): (usize, usize)) {
    d.run_until_quiet();
    assert_eq!((d.live_tasks(), d.pulls().len()), (live, pulls), "no change was opened");
}

fn held(d: &D) -> (usize, usize) {
    (d.live_tasks(), d.pulls().len())
}

#[test]
fn a_save_of_ways_that_cannot_be_written_opens_no_change() {
    let mut d = deploy_writing_with(|limits| limits.collaborator_roles = true);
    let owner = d.owner();
    let reader = d.sign_in_person("reader");
    d.set_roles(owner, &[(owner, Role::Owner), (reader, Role::Observer)]).expect("the roster");
    // The first write lands, so that the home has ways of its own for the saves below to change.
    let first = d.write_ways(OFFER, Some("change"), &[]);
    d.run_until_quiet();
    let needs = d.needs();
    let need = needs.iter().find(|need| need.task != first && need.kind == NeedKind::Card).expect("the sign-off");
    d.sign_off(owner, need).expect("the owner signs off");
    d.run_until_quiet();
    assert!(d.task(first).done, "the first write landed");
    let live = held(&d);

    // A batch with faults: the save's refusal is the preview's faults, the offered way's before the batch's.
    let files = [(CHANGE_PATH, "not TOML"), (".temper/ci.toml", "outside")];
    let preview = d.preview_ways(OFFER, Some("change"), &files.map(|(path, text)| (path, text.as_bytes())));
    let [land, change] = preview.ways.as_slice() else { panic!("two ways offered: {preview:?}") };
    assert_eq!(land.faults, Vec::<String>::new(), "the landing way has no fault");
    let expected: Vec<_> = change.faults.iter().chain(&preview.faults).cloned().collect();
    assert_eq!(expected.len(), 2, "a fault in the way and one outside it: {preview:?}");
    assert_eq!(d.try_write_ways(OFFER, Some("change"), &files), Err(expected));
    assert_opens_nothing(&mut d, live);

    // A batch that offers what is offered and changes no file.
    let equal = d.try_write_ways(OFFER, Some("change"), &[]);
    assert_eq!(equal, Err(vec![".temper/: the batch changes no file".to_string()]));
    assert_opens_nothing(&mut d, live);

    // A person whose role may only read cannot change the ways: the owner's save of the same batch is opened.
    let stock = d.file(b"main", CHANGE_PATH.as_bytes()).expect("the ways the first write landed");
    let note = [String::from_utf8_lossy(&stock).into_owned(), "\n# Project note\n".to_string()].concat();
    let edit = [(CHANGE_PATH, note.as_str())];
    let refused = d.try_write_ways_as(reader, OFFER, Some("change"), &edit);
    assert!(refused.is_err(), "an observer saved ways: {refused:?}");
    assert_opens_nothing(&mut d, live);
    let opened = d.try_write_ways(OFFER, Some("change"), &edit).expect("the owner saves the same batch");
    d.run_until_quiet();
    let live = held(&d);

    // Ways whose first landing way no one can approve: the save is refused, not given to another way.
    d.add_way(&[
        (b".temper/ways.toml", b"offer = ['ship', 'land']\n"),
        (b".temper/ways/ship.toml", SHIP.as_bytes()),
        (b".temper/ways/land.toml", LAND.as_bytes()),
    ]);
    let refused = d.try_write_ways(&["land", "ship"], None, &[]).expect_err("no one can approve in ship");
    let [why] = refused.as_slice() else { panic!("one refusal: {refused:?}") };
    assert!(why.contains("requires 16 distinct known forge people"), "{why}");
    assert_opens_nothing(&mut d, live);
    let marked = d.ways().writing.map(|writing| writing.task);
    assert_eq!(marked, Some(opened), "the page marks the change that was opened, not a refused save");

    // A home the forge will not show: nothing is written over a tree no one has read.
    let mut unread = deploy_unread();
    let live = held(&unread);
    let refused = unread.try_write_ways(OFFER, Some("change"), &[]);
    assert_eq!(refused, Err(vec![".temper/: the home's tree isn't read yet".to_string()]));
    assert_opens_nothing(&mut unread, live);
}
