//! A first repository the owned forge made at set up is left unadopted, even once the forge is connected; the
//! first-home request of a new project adopts it when it names it, and refuses a repository the forge did not make.
use temper_engine_kit::{AdoptionRefusal, ApplicationOutcome, Connection, SetUpAnswer, deploy};

#[test]
fn a_first_repository_made_at_set_up_is_adopted_only_by_the_first_home_request_that_names_it() {
    let mut d = deploy();
    let forge = d.owned_box_forge(None, false);
    assert_eq!(d.set_up_first(forge, "work", "hello", false, false), SetUpAnswer::SettingUp);
    assert!(matches!(d.forge(forge).connection, Connection::Connected { .. }));
    assert!(d.forgejo_has("work/hello"));
    assert!(!d.is_adopted(forge, "work/hello"), "the made repository waits for its person");
    let (_, outcome) = d.adopt_first_made(forge, "work", "other");
    assert_eq!(outcome, ApplicationOutcome::ForgeRefused(AdoptionRefusal::NotFound), "only the one made is theirs");
    assert!(!d.is_adopted(forge, "work/hello"));
    let (project, outcome) = d.adopt_first_made(forge, "work", "hello");
    assert!(matches!(outcome, ApplicationOutcome::Adopted(_)), "adopted: {outcome:?}");
    assert_eq!(d.adopted_into(forge, "work/hello"), [project]);
}
