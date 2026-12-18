//! A card whose proposal has ended (replaced by a later one, say) offers no Accept: pressing it opens no
//! confirmation and sends nothing to jig.
use super::fixtures::acts as f;
use crate::pages::Act;
use jig_client::contract::{self as c, ActKind, ObjectKey};

const PROPOSAL: ObjectKey = ObjectKey::Proposal(f::PROPOSAL);

#[test]
fn an_accept_pressed_on_an_ended_card_is_dropped_before_jig() {
    let ended = c::ReadValue::Ended(Box::new(c::Ended {
        key: PROPOSAL,
        value: c::EndedValue::Proposal(c::ProposalHistory {
            reason: c::DocumentText::complete(
                c::Text::new(b"Wait three seconds instead".as_slice().into(), u32::MAX).expect("reason"),
            ),
            number: f::PROPOSAL.number,
            proposer: f::TASK,
            as_holder: true,
            state: c::ProposalHistoryState::Withdrawn,
            action: c::RetainedAction::Settings(c::RetainedActionSettings {
                projects: skein_lib::List::with_capacity(0),
                against: 1,
                items: skein_lib::List::with_capacity(0),
                made: None,
            }),
        }),
        at: None,
        by: None,
    }));
    let mut pages = f::pages(PROPOSAL, ended);
    for act in [ActKind::Accept, ActKind::Reject] {
        assert_eq!(f::sent(&mut f::act(&mut pages, f::decide(PROPOSAL, act))).len(), 0, "{act:?}");
        assert!(pages.confirmation().is_none(), "{act:?} opened a confirmation");
    }
    assert_eq!(f::sent(&mut f::act(&mut pages, Act::Confirm)).len(), 0);
}
