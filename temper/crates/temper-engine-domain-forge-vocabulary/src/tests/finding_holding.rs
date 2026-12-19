use crate::{FindingHolding, HoldingState, findings::ownership_words};
use jig_domain_contract::topics::HoldingNews;
use skein_lib::Wall;

const SINCE: Wall = Wall::from_nanos(5);
const DUE: Wall = Wall::from_nanos(9);
const HEARD_AT: Wall = Wall::from_nanos(20);

fn holding(state: HoldingState, due: Option<Wall>, raised: bool) -> FindingHolding {
    FindingHolding { generation: 1, holder: Some(7), since: SINCE, state, due, raised, heard: None }
}

#[test]
fn a_fence_hearing_an_unheard_holding_ends_its_signals_and_its_raise() {
    let heard = HoldingState::Heard { attempt: 3, at: HEARD_AT };
    // (the holding before, whether the news changed it, the holding after)
    for (before, changed, after) in [
        (holding(HoldingState::Delivered, Some(DUE), false), true, holding(heard.clone(), None, false)),
        (holding(HoldingState::Delivered, None, true), true, holding(heard.clone(), None, false)),
        (holding(HoldingState::Blocked, Some(DUE), false), true, holding(heard.clone(), None, false)),
        (holding(heard.clone(), None, false), false, holding(heard.clone(), None, false)),
        (holding(HoldingState::Settled, None, false), false, holding(HoldingState::Settled, None, false)),
    ] {
        let mut kept = before.clone();
        assert_eq!(kept.notice(HoldingNews::Heard { attempt: 3, at: HEARD_AT }), changed, "{before:?}");
        assert_eq!(kept, after, "{before:?}");
    }
}

#[test]
#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::default_numeric_fallback,
    reason = "the test builds its numbers and expected words with growable containers"
)]
fn ownership_news_names_every_number_it_fits_and_cuts_at_a_whole_number_with_the_omitted_count() {
    let all: Vec<u32> = (1..=40).collect();
    let cut = (1..=22).map(|number| number.to_string()).collect::<Vec<_>>().join(", ");
    for (numbers, limit, expected) in [
        (&[1_u32][..], 128, "Findings on project 1 are yours now: 1".to_owned()),
        (&[1, 2][..], 128, "Findings on project 1 are yours now: 1, 2".to_owned()),
        (&all[..], 128, format!("Findings on project 1 are yours now: {cut}, and 18 more")),
    ] {
        let words = ownership_words(1, numbers, limit);
        assert_eq!(words.as_ref(), expected.as_bytes(), "{} numbers in {limit} bytes", numbers.len());
        assert!(words.len() <= usize::try_from(limit).expect("bound"));
    }
}
