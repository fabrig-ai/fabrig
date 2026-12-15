//! Change-role choices (temper/docs/design/domain/ways/README.md, 3).
use super::{Offers, core, filter_change_choice, tasks};
use skein_lib::{List, Name};
use tasks::{LlmChoice, LlmLater, ModelEffort, Models};

const MAIN: u8 = 0;
const ALTERNATIVE: u8 = 1;
const HOLE: u8 = 2;
const PAST_CATALOGUE: u8 = 3;
const CATALOGUE_ROWS: usize = 3; // Two configured models and the hole.
const HIGH: u8 = 1; // Last of m0's two efforts.
const PAST_EFFORTS: u8 = 2;
const ONLY_MAIN: Models = Models::Named(0b01);
const BOTH: Models = Models::Named(0b11);
const PRIMARY: ModelEffort = pick(MAIN, Some(HIGH));
const SECONDARY: ModelEffort = pick(ALTERNATIVE, None);

const fn pick(model: u8, effort: Option<u8>) -> ModelEffort {
    ModelEffort { model, effort, speed: None }
}

fn speed(name: &[u8]) -> Name<32> {
    Name::from_checked(name).expect("bounded speed name")
}

fn values() -> (core::Charter, [core::Model; CATALOGUE_ROWS]) {
    let mut charter = jig_test_profile::start_values::charter();
    let m0 = core::Model {
        name: b"m0".as_slice().into(),
        efforts: Box::new([b"low".as_slice().into(), b"high".as_slice().into()]),
        ..charter.policy.model.clone()
    };
    let m1 = core::Model { name: b"m1".as_slice().into(), ..charter.policy.model };
    let fast = core::Speed {
        name: b"fast".as_slice().into(),
        also: Box::new([b"quick".as_slice().into()]),
        input_price: 1,
        cached_price: 1,
        cache_write_price: None,
        output_price: 1,
    };
    charter.policy.resume = false;
    charter.policy.model = m0.clone();
    // The supplied charter, not the catalogue row, declares m1's speed.
    charter.policy.alternatives = Box::new([core::Model { speeds: Box::new([fast]), ..m1.clone() }]);
    (charter, [m0, m1, core::Model::hole()])
}

fn choice(main: ModelEffort) -> LlmChoice {
    LlmChoice { account: None, main: Some(main), subagents: Some(Box::default()), later: None }
}

fn later(main: ModelEffort) -> LlmLater {
    LlmLater { main: Some(main), subagents: Some(Box::default()) }
}

#[test]
fn unoffered_change_choices_are_dropped_with_their_notice() {
    let (charter, catalogue) = values();
    let mut main_only = charter.clone();
    main_only.policy.alternatives = Box::default();
    let mut resumes = charter.clone();
    resumes.policy.resume = true;
    let mut full = Offers::new();
    full.push(&charter);
    let mut simple = Offers::new();
    simple.push(&main_only);
    let mut resuming = Offers::new();
    resuming.push(&resumes);
    let cases = [
        (
            "past catalogue",
            full.view().get(charter.number),
            Models::ALL,
            choice(pick(PAST_CATALOGUE, None)),
            b"Ignored producer llm: model 3 is not offered by its charter or authority.".as_slice(),
        ),
        (
            "hole, even with an effort named",
            full.view().get(charter.number),
            Models::ALL,
            choice(pick(HOLE, Some(HIGH))),
            b"Ignored producer llm: model 2 is not offered by its charter or authority.",
        ),
        (
            "effort index past the declaration",
            full.view().get(charter.number),
            Models::ALL,
            choice(pick(MAIN, Some(PAST_EFFORTS))),
            b"Ignored producer llm: effort for model m0 is not offered by its charter or authority.",
        ),
        (
            "missing required effort",
            full.view().get(charter.number),
            Models::ALL,
            choice(pick(MAIN, None)),
            b"Ignored producer llm: effort for model m0 is not offered by its charter or authority.",
        ),
        (
            "model outside the charter",
            simple.view().get(charter.number),
            Models::ALL,
            choice(SECONDARY),
            b"Ignored producer llm: model m1 is not offered by its charter or authority.",
        ),
        (
            "missing charter",
            None,
            Models::ALL,
            choice(PRIMARY),
            b"Ignored producer llm: model m0 is not offered by its charter or authority.",
        ),
        (
            "speed alias instead of a declared name",
            full.view().get(charter.number),
            Models::ALL,
            choice(ModelEffort { speed: Some(speed(b"quick")), ..SECONDARY }),
            b"Ignored producer llm: speed for model m1 is not offered by its charter or authority.",
        ),
        (
            "sub-agent outside the authority",
            full.view().get(charter.number),
            ONLY_MAIN,
            LlmChoice { subagents: Some(Box::new([SECONDARY])), ..choice(PRIMARY) },
            b"Ignored producer llm: model m1 is not offered by its charter or authority.",
        ),
        (
            "repeated sub-agent, before checking its effort",
            full.view().get(charter.number),
            Models::ALL,
            LlmChoice { subagents: Some(Box::new([SECONDARY, pick(ALTERNATIVE, Some(HIGH))])), ..choice(PRIMARY) },
            b"Ignored producer llm: choice for model m1 is not offered by its charter or authority.",
        ),
        (
            "later on a charter that resumes",
            resuming.view().get(charter.number),
            Models::ALL,
            LlmChoice { later: Some(later(SECONDARY)), ..choice(PRIMARY) },
            b"Ignored producer llm: model m1 is not offered by its charter or authority.",
        ),
        (
            "later still checks the model's effort",
            full.view().get(charter.number),
            Models::ALL,
            LlmChoice { later: Some(later(pick(ALTERNATIVE, Some(HIGH)))), ..choice(PRIMARY) },
            b"Ignored producer llm: effort for model m1 is not offered by its charter or authority.",
        ),
    ];
    for (case, charter, models, named, words) in cases {
        let mut selected = Some(named);
        let mut ignored = List::with_capacity(1);
        filter_change_choice(charter, &catalogue, models, b"producer", &mut selected, &mut ignored);
        assert_eq!(selected, None, "{case}");
        assert_eq!(ignored.as_slice(), &[Box::from(words)], "{case}");
    }
}

#[test]
fn offered_change_choice_keeps_main_subagent_and_later() {
    let (charter, catalogue) = values();
    let offered = LlmChoice {
        account: None,
        main: Some(ModelEffort { speed: Some(speed(tasks::STANDARD_SPEED)), ..PRIMARY }),
        subagents: Some(Box::new([ModelEffort { speed: Some(speed(b"fast")), ..SECONDARY }])),
        later: Some(later(PRIMARY)),
    };
    let mut selected = Some(offered.clone());
    let mut ignored = List::with_capacity(1);
    let mut kept = Offers::new();
    kept.push(&charter);
    filter_change_choice(kept.view().get(charter.number), &catalogue, BOTH, b"review", &mut selected, &mut ignored);
    assert_eq!(selected, Some(offered));
    assert!(ignored.is_empty());
}
