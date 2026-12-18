//! A dismissal, of a skipped step or of a goal started from a chat, is in the document every page of the person's
//! watches, and not in another person's.
//!
//! A port of the engine side of the client world's `dismissed::a_dismissal_reaches_every_client_of_the_person` and
//! `a_goal_from_reaches_another_client_of_the_party`.
use temper_engine_kit::{DismissAnswer, Dismissed, PersonFact, Role, deploy};

#[test]
fn a_dismissal_reaches_every_page_of_its_person_and_no_other() {
    let mut d = deploy();
    let owner = d.owner();
    let member = d.sign_in_person("member");
    d.give_role(member, Role::Member);
    let (here, there, theirs) = (d.watch_dismissals(owner), d.watch_dismissals(owner), d.watch_dismissals(member));
    for watch in [here, there, theirs] {
        assert_eq!(d.dismissals_seen(watch), [], "nothing is dismissed yet");
    }
    let skipped = PersonFact::ToBegin { project: 1 };
    let started = PersonFact::GoalFrom { project: 1, chat: 7, goal: 11, at: 0 };
    for what in [skipped, started] {
        assert_eq!(d.dismiss(owner, what), Dismissed::Answered(DismissAnswer::Dismissed));
    }
    for watch in [here, there] {
        let mut seen = d.dismissals_seen(watch);
        seen.sort_by_key(|fact| matches!(fact, PersonFact::GoalFrom { .. }));
        assert_eq!(seen, [skipped, started]);
    }
    assert_eq!(d.dismissals_seen(theirs), [], "another person's page is not given them");
}
