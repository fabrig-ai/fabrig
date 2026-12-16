#![cfg(test)]
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "ordinary test fixtures generate and inspect work texts"
)]

use temper_protocol_reaches::{Class, Classes, Item, Kind, Subject};
use temper_protocol_ways::{
    Approval, CatchUp, CharterScope, Combine, DOING_BYTES, Freshness, GateCharter, GateFrom, Into, Questions,
    ResolvedLanding, Share, WayChange, WayGate, WayLlm, WayModel, WayRule, read_change, read_classes, read_doing,
    read_llm, write_change, write_classes, write_doing, write_llm,
};

// A work text from before the gate and rule members, including a path-only gate and an escaped pattern.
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
path_only = true

[[rules]]
patterns = ["docs/\"first\"\\last/**", "src/**"]
ci = false
up_to_date = true
approvals = [{ role = 42, people = 2, freshness = "exact" }]
gates = ["review"]
"#;

#[test]
fn change_record_round_trips_producer_landing_ordered_gates_and_rules() {
    let mut value = WayChange {
        into: Into::Parent,
        handed: false,
        producer: Some(GateCharter { name: b"fast-build".as_slice().into(), scope: CharterScope::Composed }),
        producer_recipe: None,
        producer_llm: None,
        producer_doing: None,
        priority: None,
        share: None,
        catch_up: CatchUp::WhenNeeded,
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
                llm: None,
                doing: None,
                advisory: false,
                freshness: Freshness::Exact,
                lens: None,
                max_verdicts: None,
            },
            WayGate {
                from: GateFrom::Defaults,
                name: b"review".as_slice().into(),
                charter: GateCharter { name: b"stock-reviewer".as_slice().into(), scope: CharterScope::Deployment },
                path_only: true,
                llm: None,
                doing: None,
                advisory: false,
                freshness: Freshness::Exact,
                lens: None,
                max_verdicts: None,
            },
        ]),
        rules: Box::new([WayRule {
            patterns: Box::new([b"docs/\"first\"\\last/**".as_slice().into(), b"src/**".as_slice().into()]),
            unless_only: false,
            ci: false,
            up_to_date: true,
            approvals: Box::new([Approval { role: 42, people: 2, freshness: Freshness::Exact }]),
            gates: Box::new([b"review".as_slice().into()]),
        }]),
    };
    assert_eq!(read_change(EXAMPLE).unwrap(), value);
    let blocking = write_change(&value);
    assert_eq!(gate_and_rule_members(&blocking), [r#"freshness = "exact""#; 2]);
    let blocking_text = core::str::from_utf8(&blocking).unwrap();
    assert_eq!(blocking_text.replace("freshness = \"exact\"\n", "").as_bytes(), EXAMPLE);
    assert_eq!(read_change(&blocking).unwrap(), value);

    value.gates[1].advisory = true;
    value.gates[1].freshness = Freshness::Clean;
    value.gates[1].lens = Some(r#"Check "café" in sql\schema"#.as_bytes().into());
    value.rules[0].unless_only = true;
    let text = write_change(&value);
    assert_eq!(
        gate_and_rule_members(&text),
        [
            r#"freshness = "exact""#,
            "advisory = true",
            r#"freshness = "clean""#,
            r#"lens = "Check \"café\" in sql\\schema""#,
            "unless_only = true",
        ],
    );
    assert_eq!(read_change(&text).unwrap(), value);
}

#[test]
fn a_recipe_word_writes_one_line_and_reads_whole() {
    const AT_BOUND: [u8; DOING_BYTES] = [b'\\'; DOING_BYTES];
    let mut escaped = br#"doing = ""#.to_vec();
    escaped.extend_from_slice(&[b'\\'; DOING_BYTES * 2]);
    escaped.extend_from_slice(b"\"\n");
    for (word, expected) in [
        (b"in review".as_slice(), b"doing = \"in review\"\n".as_slice()),
        (r#"é" \"#.as_bytes(), "doing = \"é\\\" \\\\\"\n".as_bytes()),
        (AT_BOUND.as_slice(), escaped.as_slice()),
    ] {
        let written = write_doing(word);
        assert_eq!(written.as_ref(), expected);
        assert_eq!(read_doing(expected).as_deref(), Some(word));
    }
}

#[test]
fn absent_or_invalid_recipe_words_read_as_none() {
    for text in [
        b"# no word\n".as_slice(),
        b"doing = \n",
        b"doing = 'Bad'\n",
        b"doing = ''\n",
        b"doing = 3\n",
        b"doing = '\xff'\n",
    ] {
        assert_eq!(read_doing(text), None, "{text:?}");
    }
}

#[test]
fn a_change_record_retains_each_producer_and_gate_word() {
    let mut value = read_change(EXAMPLE).expect("the legacy change text reads");
    value.producer_doing = Some(b"translating".as_slice().into());
    value.gates[0].doing = Some("relisant".as_bytes().into());
    value.gates[1].doing = Some(b"in review".as_slice().into());
    let written = write_change(&value);
    let text = str::from_utf8(&written).expect("change text is UTF-8");
    assert_eq!(
        text.lines().filter(|line| line.starts_with("doing")).collect::<Vec<_>>(),
        [r#"doing = "translating""#, r#"doing = "relisant""#, r#"doing = "in review""#]
    );
    assert_eq!(read_change(&written), Ok(value));
}

const NAMED: &str = "scope = \"project\"\n";

fn cap_recorded_review(limit: &str) -> String {
    core::str::from_utf8(EXAMPLE).unwrap().replace(NAMED, &format!("{NAMED}max_verdicts = {limit}\n"))
}

#[test]
fn a_record_round_trips_the_named_review_limit_or_its_absence() {
    let mut expected = read_change(EXAMPLE).unwrap();
    assert!(expected.gates.iter().all(|gate| gate.max_verdicts.is_none()));
    assert!(!core::str::from_utf8(&write_change(&expected)).unwrap().contains("max_verdicts"));
    for (spelling, limit) in [("1", 1), ("4294967295", u32::MAX)] {
        let with_limit = cap_recorded_review(spelling);
        expected.gates[0].max_verdicts = Some(limit);
        assert_eq!(read_change(with_limit.as_bytes()).unwrap(), expected);
        let written = write_change(&expected);
        assert_eq!(read_change(&written).unwrap(), expected);
    }
}

#[test]
fn a_record_refuses_malformed_or_misplaced_review_limits() {
    const PRODUCER: &str = "[producer]\ncharter = \"fast-build\"\nscope = \"composed\"\n";
    const DEFAULT: &str = "path_only = true\n";
    let capped = cap_recorded_review("2");
    let legacy = core::str::from_utf8(EXAMPLE).unwrap();
    let misplaced = [
        ("advisory", capped.replace(NAMED, &format!("{NAMED}advisory = true\n"))),
        ("defaults", legacy.replace(DEFAULT, &format!("{DEFAULT}max_verdicts = 2\n"))),
        ("whole branch", capped.replace(PRODUCER, "")),
        ("handed", capped.replace(PRODUCER, "handed = true\n").replace("into = \"parent\"", "into = \"base\"")),
    ];
    let malformed = ["0", "-1", "4294967296", "'2'", "2.5", "true"].map(|value| (value, cap_recorded_review(value)));
    for (case, text) in misplaced.into_iter().chain(malformed) {
        let faults = read_change(text.as_bytes()).expect_err(case);
        let [fault] = faults.as_ref() else { panic!("{case}: {faults:?}") };
        assert!(fault.why.starts_with(b"`max_verdicts`:"), "{case}: {faults:?}");
    }
}

fn branch_record() -> WayChange {
    WayChange {
        into: Into::Base,
        producer: None,
        handed: false,
        producer_recipe: None,
        producer_llm: None,
        producer_doing: None,
        priority: None,
        share: None,
        catch_up: CatchUp::WhenNeeded,
        questions: Questions::Up,
        gates: Box::new([]),
        rules: Box::new([]),
        landing: ResolvedLanding { ci: false, up_to_date: false, approvals: Box::new([]) },
    }
}

#[test]
fn branch_record_writes_only_automatic_catch_up_and_round_trips() {
    for (catch_up, expected_line) in
        [(CatchUp::AfterEachLanding, Some(r#"catch_up = "after-each-landing""#)), (CatchUp::WhenNeeded, None)]
    {
        let value = WayChange { catch_up, ..branch_record() };
        let written = write_change(&value);
        let text = core::str::from_utf8(&written).expect("TOML text");
        assert_eq!(text.lines().find(|line| line.starts_with("catch_up")), expected_line);
        assert_eq!(read_change(&written), Ok(value));
    }
}

#[test]
fn changes_with_producers_or_handed_heads_never_write_catch_up() {
    let produced = WayChange { catch_up: CatchUp::AfterEachLanding, ..read_change(EXAMPLE).unwrap() };
    let handed = WayChange { catch_up: CatchUp::AfterEachLanding, handed: true, ..branch_record() };
    for value in [produced, handed] {
        let written = write_change(&value);
        let text = core::str::from_utf8(&written).expect("TOML text");
        assert!(!text.contains("catch_up"));
        assert_eq!(read_change(&written).unwrap().catch_up, CatchUp::WhenNeeded);
    }
}

#[test]
fn change_record_retains_priority_and_share_members_only_where_set() {
    let mut value = read_change(EXAMPLE).unwrap();
    assert_eq!((&value.priority, &value.share), (&None, &None));
    let omitted = write_change(&value);
    let omitted = core::str::from_utf8(&omitted).unwrap();
    assert!(!omitted.contains("priority ="));
    assert!(!omitted.contains("[share]"));

    value.priority = Some(0);
    value.share = Some(Share {
        alone: false,
        with: Some(Box::new([b"second".as_slice().into(), b"first".as_slice().into()])),
        at_most: Some(u16::MAX),
        combine: Some(Combine::Squash),
    });
    let written = write_change(&value);
    let text = core::str::from_utf8(&written).unwrap();
    assert!(text.starts_with("into = \"parent\"\nquestions = \"none\"\npriority = 0\n"));
    assert!(text.ends_with("\n[share]\nwith = [\"second\", \"first\"]\nat_most = 65535\ncombine = \"squash\"\n"));
    assert_eq!(read_change(&written).unwrap(), value);

    value.priority = None;
    value.producer = None;
    value.share = Some(Share { alone: true, with: None, at_most: None, combine: Some(Combine::Merge) });
    let written = write_change(&value);
    let text = core::str::from_utf8(&written).unwrap();
    assert!(!text.contains("priority ="));
    assert!(text.ends_with("\n[share]\nalone = true\ncombine = \"merge\"\n"));
    assert_eq!(read_change(&written).unwrap(), value);

    value.share = Some(Share { alone: false, with: None, at_most: None, combine: None });
    let written = write_change(&value);
    assert!(written.ends_with(b"\n[share]\n"));
    assert_eq!(read_change(&written).unwrap(), value);
}

fn gate_and_rule_members(text: &[u8]) -> Vec<&str> {
    core::str::from_utf8(text)
        .unwrap()
        .lines()
        .filter(|line| ["advisory", "freshness", "lens", "unless_only"].iter().any(|key| line.starts_with(key)))
        .collect()
}

#[test]
fn model_texts_round_trip_names_and_order() {
    let models = br#"model = "gpt-6.2-sol"
effort = "high"
speed = "ultrafast"

[[sub_agents]]
model = "a\"b"
effort = "short"
speed = "standard"

[[sub_agents]]
model = "light"

[later]
model = "next"
effort = "low"
speed = "standard"

[[later.sub_agents]]
model = "later-light"
"#;
    let value = read_llm(models).unwrap();
    assert_eq!(value.later.as_ref().unwrap().sub_agents.as_ref().unwrap()[0].model.as_ref(), b"later-light");
    assert_eq!(write_llm(&value).as_ref(), models);
    assert_eq!(read_llm(&write_llm(&value)), Ok(value));

    let wanted = core::str::from_utf8(EXAMPLE).unwrap()
        .replace("scope = \"composed\"\n", "scope = \"composed\"\nmodel = \"build\"\neffort = \"medium\"\n\n[[producer.sub_agents]]\nmodel = \"helper\"\nspeed = \"standard\"\n")
        .replace("path_only = true\n", "path_only = true\nfreshness = \"exact\"\n")
        .replace("scope = \"project\"\n", "scope = \"project\"\nfreshness = \"exact\"\nspeed = \"fast\"\n\n[[gates.sub_agents]]\nmodel = \"review-helper\"\n");
    let mut change = read_change(EXAMPLE).unwrap();
    change.producer_llm = Some(
        read_llm(b"model = 'build'\neffort = 'medium'\nsub_agents = [{ model = 'helper', speed = 'standard' }]")
            .unwrap(),
    );
    change.gates[0].llm = Some(read_llm(b"speed = 'fast'\nsub_agents = [{ model = 'review-helper' }]").unwrap());
    assert_eq!(write_change(&change).as_ref(), wanted.as_bytes());
    assert_eq!(read_change(wanted.as_bytes()), Ok(change));
}

#[test]
fn model_texts_keep_empty_sub_agents_apart_from_absent() {
    for (first, later) in [("", "sub_agents = []\n"), ("sub_agents = []\n", "")] {
        let text = format!("model = \"m\"\n{first}\n[later]\nmodel = \"n\"\n{later}");
        let value = read_llm(text.as_bytes()).unwrap();
        assert_eq!(value.sub_agents.as_deref(), (!first.is_empty()).then_some([].as_slice()));
        assert_eq!(value.later.as_ref().unwrap().sub_agents.as_deref(), (!later.is_empty()).then_some([].as_slice()));
        assert_eq!(write_llm(&value).as_ref(), text.as_bytes());
        assert_eq!(read_llm(&write_llm(&value)), Ok(value));
    }
    let old_text = b"model = \"m\"\n";
    let old = read_llm(old_text).unwrap();
    assert_eq!(old.sub_agents, None);
    assert_eq!(write_llm(&old).as_ref(), old_text);
}

#[test]
fn change_record_roles_refuse_later() {
    for (scope, line) in [("composed", 7), ("project", 18)] {
        let old = format!("scope = \"{scope}\"\n");
        let text = core::str::from_utf8(EXAMPLE).unwrap().replace(&old, &format!("{old}later = {{}}\n"));
        let faults = read_change(text.as_bytes()).unwrap_err();
        assert_eq!(faults.len(), 1);
        assert_eq!(faults[0].line, line);
        assert_eq!(faults[0].why.as_ref(), b"`later`: a change's producer or gate takes one choice");
    }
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
        .replace("path_only = true\n", "")
        .replace("from = \"defaults\"\nname = \"review\"", "from = \"defaults\"\nname = \"house-review\"");
    let faults = read_change(text.as_bytes()).unwrap_err();
    assert_eq!(faults.len(), 1);
    assert_eq!(faults[0].why.as_ref(), b"`gates` names `review`, which is no resolved default gate");
    assert_eq!(faults[0].line, 30);
}

#[test]
fn path_only_gate_is_recorded_and_requires_a_default_rule() {
    let change = read_change(EXAMPLE).unwrap();
    let written = write_change(&change);
    let text = core::str::from_utf8(&written).unwrap();
    assert!(text.contains("scope = \"deployment\"\npath_only = true\n"));
    assert!(!read_change(text.replace("path_only = true\n", "").as_bytes()).unwrap().gates[1].path_only);
    assert_eq!(read_change(&written), Ok(change));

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
            act: None,
        },
        Item {
            subject: Subject::Kind(Kind::Wording),
            words: "réviser le titre".as_bytes().into(),
            class: Class::MustAsk,
            act: None,
        },
    ];
    let sparse = Classes {
        items: Box::new([
            Item { subject: Subject::Kind(Kind::Tests), words: Box::default(), class: Class::Decide, act: None },
            detail[0].clone(),
            Item { subject: Subject::Kind(Kind::Wording), words: Box::default(), class: Class::Ask, act: None },
            detail[1].clone(),
        ]),
        sets: Box::default(),
    };
    let canonical = Classes {
        items: [
            (Kind::Wording, Class::Ask),
            (Kind::Retry, Class::MustAsk),
            (Kind::Implementation, Class::MustAsk),
            (Kind::Tests, Class::Decide),
            (Kind::Dependency, Class::MustAsk),
            (Kind::Departure, Class::MustAsk),
            (Kind::Findings, Class::MustAsk),
        ]
        .into_iter()
        .map(|(kind, class)| Item { subject: Subject::Kind(kind), words: Box::default(), class, act: None })
        .chain(detail)
        .collect(),
        sets: Box::default(),
    };
    let text = r#"[reaches]
wording = "ask"
retry = "must-ask"
implementation = "must-ask"
tests = "decide"
dependency = "must-ask"
departure = "must-ask"
findings = "must-ask"

[[reaches.narrow]]
kind = "findings"
words = "\"r\" \\a routine red"
class = "decide"

[[reaches.narrow]]
kind = "wording"
words = "réviser le titre"
class = "must-ask"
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
    const CLASSES: [Class; 3] = [Class::Decide, Class::Ask, Class::MustAsk];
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
                    act: None,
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
                    act: None,
                });
            }
            let canonical = Classes { items: base.iter().chain(&narrows).cloned().collect(), sets: Box::default() };
            base.reverse();
            base.retain(|item| item.class != Class::MustAsk || rng.chance(500));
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

    fn name(rng: &mut Rng, max: u64) -> Box<[u8]> {
        (0..=rng.below(max)).map(|_| pick(rng, b"a b9\"\\")).collect()
    }

    fn word(rng: &mut Rng) -> Box<[u8]> {
        const CHARACTERS: [char; 9] = ['a', '9', ' ', '"', '\\', 'É', 'é', '界', '𐍈'];
        let bound = rng.between(1, u64::try_from(DOING_BYTES).expect("small word bound"));
        let bound = usize::try_from(bound).expect("small word bound");
        let mut word = String::new();
        while word.len() < bound {
            let character = pick(rng, &CHARACTERS);
            word.push(if character.len_utf8() <= bound.saturating_sub(word.len()) { character } else { 'x' });
        }
        word.into_bytes().into()
    }

    fn models(rng: &mut Rng) -> WayLlm {
        let model = rng.chance(500).then(|| name(rng, 128));
        let effort = rng.chance(500).then(|| name(rng, 32));
        let speed = rng.chance(500).then(|| name(rng, 32));
        let subs: Box<[_]> = (0..rng.below(9))
            .map(|n| {
                let mut model = name(rng, 128);
                model[0] = b'0'.saturating_add(u8::try_from(n).unwrap());
                WayModel {
                    model,
                    effort: rng.chance(500).then(|| name(rng, 32)),
                    speed: rng.chance(500).then(|| name(rng, 32)),
                }
            })
            .collect();
        // A role's present choice must have a key in its record.
        let written = !subs.is_empty() || (model.is_none() && effort.is_none() && speed.is_none()) || rng.chance(500);
        WayLlm { model, effort, speed, sub_agents: written.then_some(subs), later: None }
    }

    fn change(rng: &mut Rng) -> WayChange {
        let handed = rng.chance(300);
        let into = if handed { Into::Base } else { pick(rng, &[Into::Parent, Into::Base]) };
        let questions = pick(rng, &[Questions::Up, Questions::None]);
        let producer = (!handed && rng.chance(500))
            .then(|| GateCharter { name: b"a-producer".as_slice().into(), scope: pick(rng, &SCOPES) });
        let producer_llm = (producer.is_some() && rng.chance(500)).then(|| models(rng));
        let producer_doing = (producer.is_some() && rng.chance(500)).then(|| word(rng));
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
                llm: rng.chance(500).then(|| models(rng)),
                doing: rng.chance(500).then(|| word(rng)),
                advisory: rng.chance(500),
                freshness: pick(rng, &[Freshness::Exact, Freshness::Clean]),
                lens: rng.chance(500).then(|| format!("{i}: follow \"les données\" in src\\db").into_bytes().into()),
                max_verdicts: None,
            })
            .collect();
        let rules = (0..rng.below(9))
            .map(|_| WayRule {
                patterns: (0..=rng.below(36))
                    .map(|_| (0..=rng.below(80)).map(|_| pick(rng, b"a b9\"\\\x00\x7f\n")).collect())
                    .collect(),
                unless_only: rng.chance(500),
                ci: rng.chance(500),
                up_to_date: rng.chance(500),
                approvals: approvals(rng),
                gates: (0..default_count)
                    .filter(|_| rng.chance(500))
                    .map(|i| format!("gate-{i}").into_bytes().into())
                    .collect(),
            })
            .collect();
        let priority = (producer.is_some() && rng.chance(500)).then(|| u32::try_from(rng.below(1_u64 << 32)).unwrap());
        let share = rng.chance(500).then(|| share(rng));
        let catch_up = if producer.is_none() && !handed {
            pick(rng, &[CatchUp::WhenNeeded, CatchUp::AfterEachLanding])
        } else {
            CatchUp::WhenNeeded
        };
        WayChange {
            into,
            producer,
            producer_recipe: None,
            producer_llm,
            producer_doing,
            handed,
            questions,
            landing,
            gates,
            rules,
            priority,
            share,
            catch_up,
        }
    }

    fn share(rng: &mut Rng) -> Share {
        let alone = rng.chance(500);
        let with = (!alone && rng.chance(500))
            .then(|| (0..=rng.below(16)).map(|i| format!("way-{i:028}").into_bytes().into()).collect());
        let at_most = (!alone && rng.chance(500))
            .then(|| u16::try_from(rng.below(u64::from(u16::MAX)).saturating_add(1)).unwrap());
        let combine = pick(rng, &[None, Some(Combine::Merge), Some(Combine::Squash)]);
        Share { alone, with, at_most, combine }
    }

    #[test]
    fn change_values_round_trip_for_each_seed_and_at_the_text_bound() {
        // The writer's bounds allow 17 gates, each with 120 lens bytes, beside eight rules.
        const GATES: u32 = 17;
        const LENS_BYTES: usize = 120;
        for seed in 0..SEEDS {
            let mut rng = Rng::new(seed);
            let value = change(&mut rng);
            assert_eq!(read_change(&write_change(&value)), Ok(value), "seed {seed}");
            let mut choice = models(&mut rng);
            choice.later = rng.chance(500).then(|| Box::new(models(&mut rng)));
            assert_eq!(read_llm(&write_llm(&choice)), Ok(choice), "seed {seed}");
        }
        let model = vec![b'\\'; 128].into_boxed_slice();
        let effort = Some(vec![b'\\'; 32].into_boxed_slice());
        let speed = Some(vec![b'"'; 32].into_boxed_slice());
        let largest = WayLlm {
            model: Some(model.clone()),
            effort: effort.clone(),
            speed: speed.clone(),
            sub_agents: Some(
                (b'0'..b'8')
                    .map(|n| {
                        let mut name = model.clone();
                        name[0] = n;
                        WayModel { model: name, effort: effort.clone(), speed: speed.clone() }
                    })
                    .collect(),
            ),
            later: None,
        };
        let choice = WayLlm { later: Some(Box::new(largest.clone())), ..largest.clone() };
        assert_eq!(read_llm(&write_llm(&choice)), Ok(choice));

        let mut value = read_change(EXAMPLE).unwrap();
        value.producer_llm = Some(largest.clone());
        let longest_word = Box::new([b'\\'; DOING_BYTES]);
        value.producer_doing = Some(longest_word.clone());
        value.gates = (0..GATES)
            .map(|i| WayGate {
                from: if i < 8 { GateFrom::Way } else { GateFrom::Defaults },
                name: format!("gate-{i}").into_bytes().into(),
                charter: value.gates[0].charter.clone(),
                path_only: (8..16).contains(&i),
                llm: Some(largest.clone()),
                doing: Some(longest_word.clone()),
                advisory: true,
                freshness: Freshness::Clean,
                lens: Some(vec![b'"'; LENS_BYTES].into_boxed_slice()),
                max_verdicts: None,
            })
            .collect();
        let approvals: Box<[_]> =
            (0..4).map(|role| Approval { role, people: 16, freshness: Freshness::Clean }).collect();
        value.landing.approvals = approvals.clone();
        value.rules = vec![
            WayRule {
                patterns: vec![vec![0_u8; 80].into_boxed_slice(); 36].into_boxed_slice(),
                unless_only: true,
                ci: true,
                up_to_date: false,
                approvals,
                gates: value.gates[8..16].iter().map(|gate| gate.name.clone()).collect(),
            };
            8
        ]
        .into_boxed_slice();
        value.priority = Some(u32::MAX);
        value.share = Some(Share {
            alone: false,
            with: Some((0..16_u32).map(|i| format!("way-{i:028}").into_bytes().into()).collect()),
            at_most: Some(u16::MAX),
            combine: Some(Combine::Squash),
        });
        let text = write_change(&value);
        assert!(text.len() > 160_000, "escaped patterns and role choices can exceed the old record bound");
        assert_eq!(read_change(&text).expect("largest resolved text fits the read bounds"), value);
    }
}
