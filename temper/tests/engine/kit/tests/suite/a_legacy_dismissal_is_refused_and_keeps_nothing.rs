//! The fact only older rows keep is refused as a new dismissal: the person's kept facts stay as they were.
//!
//! A port of the engine side of the client world's `dismissed::a_legacy_dismiss_is_refused_on_the_wire`; the
//! wire's decoding of the request is a step test of `temper-engine-service-vocabulary`.
use temper_engine_kit::{DismissAnswer, Dismissed, PersonFact, deploy, legacy_fact};

#[test]
fn a_legacy_dismissal_is_refused_and_keeps_nothing() {
    let mut d = deploy();
    let owner = d.owner();
    let what = PersonFact::ToBegin { project: 1 };
    assert_eq!(d.dismiss(owner, what), Dismissed::Answered(DismissAnswer::Dismissed));
    assert_eq!(d.dismiss(owner, legacy_fact()), Dismissed::Answered(DismissAnswer::Refused));
    assert_eq!(d.kept_dismissals(), [(owner.party, what)]);
    let watch = d.watch_dismissals(owner);
    assert_eq!(d.dismissals_seen(watch), [what]);
}
