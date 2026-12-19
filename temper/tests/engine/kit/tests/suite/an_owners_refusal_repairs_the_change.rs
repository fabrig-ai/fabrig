//! An owner who refuses the ask for a change's landing sends it back: a repair runs with the owner's words, and
//! the repaired head is asked anew. A maintainer cannot take the ask.
//! A port of `owner_ask.rs`'s `a_maintainer_cannot_take_the_ask_and_the_owners_refusal_repairs`.
//!
//! The port drops the exact brief of the repair (the kit reads what the producer was told) and the round of
//! forge reads: the maintainer is refused the ask, the owner's refusal reaches the repair's producer in the
//! owner's words, and the new head's ask is the one that lands the change.
use temper_engine_kit::{Ask, CHANGE, Role, Who, deploy_with};

const CI: &str = ".temper/ci.toml";
const WORDS: &str = "Retain the gate for releases, please.";

#[test]
fn an_owners_refusal_repairs_the_change() {
    let mut d = deploy_with(|limits| limits.collaborator_roles = true);
    let owner = d.owner();
    let sam = d.sign_in_person("sam");
    d.set_roles(owner, &[(owner, Role::Owner), (sam, Role::Maintainer)]).expect("the owner sets the roster");
    let change = d.work(&CHANGE, Ask::words("Small fix").file(CI, "format = 1\n# Keep the landing gates.\n"));
    d.run_until_quiet();
    let needs = d.needs();
    let [ask] = needs.as_slice() else { panic!("one ask in Needs you: {needs:?}") };
    assert!(d.take_ask(sam, ask).is_err(), "a maintainer cannot take the ask");
    d.refuse_sign_off(ask, WORDS);
    d.run_until_quiet();
    let told = d.told(Who::Charter("implementer"));
    assert!(
        told.iter().any(|words| String::from_utf8_lossy(words).contains(WORDS)),
        "the repair is told the owner's words: {:?}",
        told.iter().map(|words| String::from_utf8_lossy(words).into_owned()).collect::<Vec<_>>()
    );
    let needs = d.needs();
    let [renewed] = needs.as_slice() else { panic!("the repaired head is asked anew: {needs:?}") };
    assert_ne!(renewed.task, ask.task);
    assert!(!d.task(change).done, "the change waits for the new ask");
    d.sign_off(owner, renewed).expect("the owner signs off the renewed ask");
    assert!(d.task(change).done, "the change landed on the new ask: {:?}", d.task(change).phase);
    d.close();
}
