//! A project holds its home beside the repositories adopted after it: a second repository is adopted without the
//! home, and a third asking to be the home is refused; adopting the second again keeps one record of it.
use temper_engine_kit::{AdoptionRefusal, ApplicationOutcome, deploy};

#[test]
fn a_second_repository_joins_its_project_beside_the_home_which_another_cannot_take() {
    let mut d = deploy();
    let root = d.forgejo_user("root", true);
    let ann = d.forgejo_user("ann", false);
    for name in ["app", "second", "third"] {
        d.forgejo_repository(ann, name);
    }
    let token = d.forgejo_token(root, "admin");
    let forge = d.connect_managed(&token, None);
    let project = d.project_named("ann-app");
    let outcome = d.adopt_forgejo_into(forge, project, "ann", "app", true);
    assert!(matches!(outcome, ApplicationOutcome::Adopted(_)), "{outcome:?}");
    let outcome = d.adopt_forgejo_into(forge, project, "ann", "second", false);
    assert!(matches!(outcome, ApplicationOutcome::Adopted(_)), "{outcome:?}");
    assert_eq!((d.adopted_into(forge, "ann/app"), d.adopted_into(forge, "ann/second")), (vec![project], vec![project]));
    let refused = d.adopt_forgejo_into(forge, project, "ann", "third", true);
    assert_eq!(refused, ApplicationOutcome::ForgeRefused(AdoptionRefusal::HomeHeld));
    assert!(!d.is_adopted(forge, "ann/third"));
    let again = d.adopt_forgejo_into(forge, project, "ann", "second", false);
    assert!(matches!(again, ApplicationOutcome::Adopted(_)), "{again:?}");
    assert_eq!(d.adopted_into(forge, "ann/second"), [project], "adopting it again keeps one record");
}
