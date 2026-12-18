//! A person with no role in the project is refused a dismissal before it reaches the forge, and nothing is kept.
//!
//! A port of the engine side of the client world's `dismissed::a_party_with_no_role_is_refused`; the refusal's
//! words are a step test of `temper-client-domain`.
use temper_engine_kit::{Dismissed, PersonFact, deploy};

#[test]
fn a_party_with_no_role_is_refused_a_dismissal() {
    let mut d = deploy();
    let stranger = d.sign_in_person("stranger");
    let what = PersonFact::ToBegin { project: 1 };
    assert_eq!(d.dismiss(stranger, what), Dismissed::RoleRefused { held: None });
    assert_eq!(d.kept_dismissals(), []);
}
