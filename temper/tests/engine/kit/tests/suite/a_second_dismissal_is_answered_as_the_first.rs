//! A fact dismissed again is answered as it was the first time, and the root keeps one row of it.
//!
//! A port of the engine side of the client world's `dismissed::a_second_dismissal_is_answered_as_the_first`.
use temper_engine_kit::{DismissAnswer, Dismissed, PersonFact, deploy};

#[test]
fn a_second_dismissal_is_answered_as_the_first() {
    let mut d = deploy();
    let owner = d.owner();
    let what = PersonFact::ToBegin { project: 1 };
    assert_eq!(d.dismiss(owner, what), Dismissed::Answered(DismissAnswer::Dismissed));
    assert_eq!(d.kept_dismissals(), [(owner.party, what)]);
    assert_eq!(d.dismiss(owner, what), Dismissed::Answered(DismissAnswer::Dismissed));
    assert_eq!(d.kept_dismissals(), [(owner.party, what)], "the row is kept once");
}
