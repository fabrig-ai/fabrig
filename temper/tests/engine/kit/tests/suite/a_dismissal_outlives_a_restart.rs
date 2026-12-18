//! A dismissal is kept: after the deployment restarts, a page of the person's that opens afterwards is given it.
//!
//! A port of the engine side of the client world's `dismissed::a_dismissal_outlives_a_restart`; what the client
//! shows of the document is a step test of `temper-client-domain` (`dismissed`).
use temper_engine_kit::{DismissAnswer, Dismissed, PersonFact, deploy};

const WHAT: PersonFact = PersonFact::ToBegin { project: 1 };

#[test]
fn a_dismissal_outlives_a_restart() {
    let mut d = deploy();
    let owner = d.owner();
    assert_eq!(d.dismiss(owner, WHAT), Dismissed::Answered(DismissAnswer::Dismissed));
    d.restart();
    let watch = d.watch_dismissals(owner);
    assert_eq!(d.dismissals_seen(watch), [WHAT]);
    assert_eq!(d.kept_dismissals(), [(owner.party, WHAT)]);
}
