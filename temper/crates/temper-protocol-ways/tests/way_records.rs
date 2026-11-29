#![cfg(test)]
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "ordinary test fixtures generate and inspect work texts"
)]

use temper_protocol_reaches::{Class, Classes, Item, Kind, Subject};
use temper_protocol_ways::{
    Approval, CharterScope, Freshness, GateCharter, GateFrom, Into, Questions, ResolvedLanding, WayChange, WayGate,
    WayRule, read_change, read_classes, write_change, write_classes,
};

// Frozen work text, including the two distinct review names and an escaped pattern.
const EXAMPLE: &[u8] = br#"into = "parent"
questions = "none"

[producer]
charter = "fast-build"
scope = "composed"

[landing]
ci = true
up_to_date = false
approvals = [{ role = 0, people = 16, freshness = "clean" }]

[[gates]]
from = "way"
name = "review"
charter = "reviewer"
scope = "project"

[[gates]]
from = "defaults"
name = "review"
charter = "stock-reviewer"
scope = "deployment"

[[rules]]
patterns = ["docs/\"first\"\\last/**", "src/**"]
ci = false
up_to_date = true
approvals = [{ role = 42, people = 2, freshness = "exact" }]
gates = ["review"]
"#;

#[test]
fn change_record_round_trips_producer_landing_ordered_gates_and_rules() {
    let value = WayChange {
        into: Into::Parent,
        handed: false,
        producer: Some(GateCharter { name: b"fast-build".as_slice().into(), scope: CharterScope::Composed }),
        questions: Questions::None,
        landing: ResolvedLanding {
            ci: true,
            up_to_date: false,
            approvals: Box::new([Approval { role: 0, people: 16, freshness: Freshness::Clean }]),
        },
        gates: Box::new([
            WayGate {
                from: GateFrom::Way,
                name: b"review".as_slice().into(),
                charter: GateCharter { name: b"reviewer".as_slice().into(), scope: CharterScope::Project },
                path_only: false,
            },
            WayGate {
                from: GateFrom::Defaults,
                name: b"review".as_slice().into(),
                charter: GateCharter { name: b"stock-reviewer".as_slice().into(), scope: CharterScope::Deployment },
                path_only: false,
            },
        ]),
        rules: Box::new([WayRule {
            patterns: Box::new([b"docs/\"first\"\\last/**".as_slice().into(), b"src/**".as_slice().into()]),
            ci: false,
            up_to_date: true,
            approvals: Box::new([Approval { role: 42, people: 2, freshness: Freshness::Exact }]),
            gates: Box::new([b"review".as_slice().into()]),
        }]),
    };
    assert_eq!(read_change(EXAMPLE).unwrap(), value);
    assert_eq!(write_change(&value).as_ref(), EXAMPLE);
    let branch = WayChange {
        into: Into::Base,
        producer: None,
        handed: false,
        questions: Questions::Up,
        gates: Box::new([]),
        rules: Box::new([]),
        landing: ResolvedLanding { ci: false, up_to_date: false, approvals: Box::new([]) },
    };
    assert_eq!(read_change(&write_change(&branch)).unwrap(), branch);
}

#[test]
fn handed_change_round_trips_without_a_producer() {
    let bare = b"into = \"base\"\nquestions = \"up\"\ngates = []\nrules = []\n";
    let landing = b"\n[landing]\nci = true\nup_to_date = true\napprovals = []\n";
    let old = [bare.as_slice(), landing].concat();
    let mut value = read_change(&old).unwrap();
    assert!(!value.handed);
    value.handed = true;
    assert!(value.producer.is_none());
    let text = write_change(&value);
    assert_eq!(text.as_ref(), [bare.as_slice(), b"handed = true\n", landing].concat());
    assert_eq!(read_change(&text), Ok(value));
    let conflict = [b"handed = true\n".as_slice(), EXAMPLE].concat();
    let faults = read_change(&conflict).unwrap_err();
    assert!(faults.iter().any(|fault| fault.why.as_ref() == b"`producer`: a handed change has no producer charter"));
}

#[test]
fn record_rules_require_gates_from_defaults_even_when_way_names_match() {
    let text = core::str::from_utf8(EXAMPLE)
        .unwrap()
        .replace("from = \"defaults\"\nname = \"review\"", "from = \"defaults\"\nname = \"house-review\"");
    let faults = read_change(text.as_bytes()).unwrap_err();
    assert_eq!(faults.len(), 1);
    assert_eq!(faults[0].why.as_ref(), b"`gates` names `review`, which is no resolved default gate");
    assert_eq!(faults[0].line, 30);
}

#[test]
fn path_only_gate_is_recorded_and_requires_a_default_rule() {
    let mut change = read_change(EXAMPLE).unwrap();
    assert!(!change.gates[1].path_only, "an omitted flag reads as false");
    change.gates[1].path_only = true;
    let text = write_change(&change);
    let text = core::str::from_utf8(&text).unwrap();
    assert!(text.contains("scope = \"deployment\"\npath_only = true\n"));
    assert_eq!(read_change(text.as_bytes()), Ok(change));

    for (old, new, expected) in [
        (
            "scope = \"project\"",
            "scope = \"project\"\npath_only = false",
            "`path_only` is only for a defaults gate: `review`",
        ),
        ("gates = [\"review\"]", "gates = []", "`path_only` gate `review` is not named by any rule"),
    ] {
        let faults = read_change(text.replace(old, new).as_bytes()).unwrap_err();
        assert_eq!(faults.len(), 1);
        assert_eq!(faults[0].why.as_ref(), expected.as_bytes());
    }
}

#[test]
fn classes_record_canonicalizes_sparse_kinds_before_ordered_narrows() {
    let detail = [
        Item {
            subject: Subject::Kind(Kind::Findings),
            words: b"\"r\" \\a routine red".as_slice().into(),
            class: Class::Decide,
        },
        Item {
            subject: Subject::Kind(Kind::Wording),
            words: "réviser le titre".as_bytes().into(),
            class: Class::AskAway,
        },
    ];
    let sparse = Classes {
        items: Box::new([
            Item { subject: Subject::Kind(Kind::Tests), words: Box::default(), class: Class::Decide },
            detail[0].clone(),
            Item { subject: Subject::Kind(Kind::Wording), words: Box::default(), class: Class::Ask },
            detail[1].clone(),
        ]),
        sets: Box::default(),
    };
    let canonical = Classes {
        items: [
            (Kind::Wording, Class::Ask),
            (Kind::Retry, Class::AskAway),
            (Kind::Implementation, Class::AskAway),
            (Kind::Tests, Class::Decide),
            (Kind::Dependency, Class::AskAway),
            (Kind::Departure, Class::AskAway),
            (Kind::Findings, Class::AskAway),
        ]
        .into_iter()
        .map(|(kind, class)| Item { subject: Subject::Kind(kind), words: Box::default(), class })
        .chain(detail)
        .collect(),
        sets: Box::default(),
    };
    let text = r#"[reaches]
wording = "ask"
retry = "ask-away"
implementation = "ask-away"
tests = "decide"
dependency = "ask-away"
departure = "ask-away"
findings = "ask-away"

[[reaches.narrow]]
kind = "findings"
words = "\"r\" \\a routine red"
class = "decide"

[[reaches.narrow]]
kind = "wording"
words = "réviser le titre"
class = "ask-away"
"#
    .as_bytes();
    assert_eq!(write_classes(&sparse).as_ref(), text);
    assert_eq!(read_classes(text).unwrap(), canonical);
    assert_eq!(read_classes(&write_classes(&canonical)).unwrap(), canonical);
}

mod fuzzy {
    use super::*;
    use skein_lib::Rng;
    use temper_protocol_reaches::{ITEMS, WORDS_BYTES};

    const SEEDS: u64 = 128;
    const KINDS: [Kind; 7] = [
        Kind::Wording,
        Kind::Retry,
        Kind::Implementation,
        Kind::Tests,
        Kind::Dependency,
        Kind::Departure,
        Kind::Findings,
    ];
    const CLASSES: [Class; 3] = [Class::Decide, Class::Ask, Class::AskAway];
    const SCOPES: [CharterScope; 3] = [CharterScope::Project, CharterScope::Deployment, CharterScope::Composed];

    fn pick<T: Copy>(rng: &mut Rng, values: &[T]) -> T {
        let len = u64::try_from(values.len()).expect("small choices");
        *values.get(usize::try_from(rng.below(len)).expect("a choice index")).expect("an in-bounds choice")
    }

    #[test]
    fn classes_canonical_and_sparse_values_round_trip_for_each_seed() {
        for seed in 0..SEEDS {
            let mut rng = Rng::new(seed);
            let mut base: Vec<_> = KINDS
                .into_iter()
                .map(|kind| Item {
                    subject: Subject::Kind(kind),
                    words: Box::default(),
                    class: pick(&mut rng, &CLASSES),
                })
                .collect();
            let mut narrows = Vec::new();
            let room = ITEMS - KINDS.len();
            for _ in 0..rng.below(u64::try_from(room + 1).unwrap()) {
                let words = (0..=rng.below(u64::try_from(WORDS_BYTES).unwrap()))
                    .map(|_| pick(&mut rng, b"ab 9!*\"\\_"))
                    .collect();
                narrows.push(Item {
                    subject: Subject::Kind(pick(&mut rng, &KINDS)),
                    words,
                    class: pick(&mut rng, &CLASSES),
                });
            }
            let canonical = Classes { items: base.iter().chain(&narrows).cloned().collect(), sets: Box::default() };
            base.reverse();
            base.retain(|item| item.class != Class::AskAway || rng.chance(500));
            let sparse = Classes { items: base.into_iter().chain(narrows).collect(), sets: Box::default() };
            assert_eq!(read_classes(&write_classes(&canonical)), Ok(canonical.clone()), "canonical seed {seed}");
            assert_eq!(read_classes(&write_classes(&sparse)), Ok(canonical), "sparse seed {seed}");
        }
    }

    fn approvals(rng: &mut Rng) -> Box<[Approval]> {
        let first = u32::try_from(rng.below(u64::from(u32::MAX - 4))).expect("room for four distinct roles");
        (0..u32::try_from(rng.below(5)).expect("up to four approvals"))
            .map(|i| Approval {
                role: first.saturating_add(i),
                people: u32::try_from(1_u64.saturating_add(rng.below(16))).expect("1 to 16 people"),
                freshness: pick(rng, &[Freshness::Exact, Freshness::Clean]),
            })
            .collect()
    }

    fn change(rng: &mut Rng) -> WayChange {
        let handed = rng.chance(300);
        let into = if handed { Into::Base } else { pick(rng, &[Into::Parent, Into::Base]) };
        let questions = pick(rng, &[Questions::Up, Questions::None]);
        let producer = (!handed && rng.chance(500))
            .then(|| GateCharter { name: b"a-producer".as_slice().into(), scope: pick(rng, &SCOPES) });
        let landing = ResolvedLanding { ci: rng.chance(500), up_to_date: rng.chance(500), approvals: approvals(rng) };
        let default_count = rng.below(9);
        let gates = (0..rng.below(9))
            .map(|i| (i, GateFrom::Way))
            .chain((0..default_count).map(|i| (i, GateFrom::Defaults)))
            .map(|(i, from)| WayGate {
                from,
                name: format!("gate-{i}").into_bytes().into(),
                charter: GateCharter { name: format!("a-charter-{i}").into_bytes().into(), scope: pick(rng, &SCOPES) },
                path_only: false,
            })
            .collect();
        let rules = (0..rng.below(9))
            .map(|_| WayRule {
                patterns: (0..=rng.below(36))
                    .map(|_| (0..=rng.below(80)).map(|_| pick(rng, b"a b9\"\\\x00\x7f\n")).collect())
                    .collect(),
                ci: rng.chance(500),
                up_to_date: rng.chance(500),
                approvals: approvals(rng),
                gates: (0..default_count)
                    .filter(|_| rng.chance(500))
                    .map(|i| format!("gate-{i}").into_bytes().into())
                    .collect(),
            })
            .collect();
        WayChange { into, producer, handed, questions, landing, gates, rules }
    }

    #[test]
    fn change_values_round_trip_for_each_seed_and_at_the_text_bound() {
        for seed in 0..SEEDS {
            let value = change(&mut Rng::new(seed));
            assert_eq!(read_change(&write_change(&value)), Ok(value), "seed {seed}");
        }
        let mut value = change(&mut Rng::new(1));
        value.rules = vec![
            WayRule {
                patterns: vec![vec![0_u8; 80].into_boxed_slice(); 36].into_boxed_slice(),
                ci: true,
                up_to_date: false,
                approvals: Box::default(),
                gates: Box::default(),
            };
            8
        ]
        .into_boxed_slice();
        let text = write_change(&value);
        assert!(text.len() > 65_536, "escaped resolved patterns can exceed the file bound");
        assert_eq!(read_change(&text), Ok(value));
    }
}
