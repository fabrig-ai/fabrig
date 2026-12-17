//! Judgments of rows taken as held (jig/docs/design/protocol/store/layouts.md, 5.3).
use super::{FAMILY, SET, assert_counts, counting};
use crate::{
    Converts, HeldLayout, HeldLayouts, Job, JobLayout, JobSpecRoot, KeptFamily, Layouts, OwnerSet, OwnerSets,
    Unplanned, ValueType,
};
use skein_codec::{
    layout::{Mode, Underived, Why},
    schema::{self, Span},
};
use skein_lib::List;

const CORE: &str = "jig-store-core";
const OLD: &str = "family jig-store-core 6\nrecord Payload { count: u32 }\nenum Entry { deployment: Payload, terminal: Payload }\nversioned record Row { value: Entry }";
const REQUIRED: &str = "family jig-store-core 6\nrecord Payload { count: u32 extra: u32 }\nenum Entry { deployment: Payload, terminal: Payload }\nversioned record Row { value: Entry }";
const DEFAULTED: &str = "family jig-store-core 6\nrecord Payload { count: u32 extra: u32 = 0 }\nenum Entry { deployment: Payload, terminal: Payload }\nversioned record Row { value: Entry }";
const MALFORMED: &str = "not a schema";
const MAP: u16 = 0;
const LOG: u16 = 5;
const SPEC: u16 = 1;
const UNKNOWN: u16 = 99;
const SPEC_FAMILY: KeptFamily = KeptFamily { job_spec: Some(JobSpecRoot { number: SPEC, root: "Growing" }), ..FAMILY };
const CORE_FAMILY: KeptFamily = KeptFamily {
    name: CORE,
    current: REQUIRED,
    keys: &[],
    types: &[
        ValueType { number: MAP, root: "Row", variant: Some("deployment"), keys: &[] },
        ValueType { number: LOG, root: "Row", variant: Some("terminal"), keys: &[] },
    ],
    ..FAMILY
};
const DEFAULT_SETS: OwnerSets = OwnerSets {
    sets: &[OwnerSet { families: &[KeptFamily { current: DEFAULTED, ..CORE_FAMILY }, SPEC_FAMILY], ..SET }],
};
const REQUIRED_SETS: OwnerSets = OwnerSets { sets: &[OwnerSet { families: &[CORE_FAMILY], ..SET }] };
const MALFORMED_SETS: OwnerSets =
    OwnerSets { sets: &[OwnerSet { families: &[KeptFamily { current: MALFORMED, ..CORE_FAMILY }], ..SET }] };

const HOLDER: &str = "family fixture-holder 1\nversioned record Row { data: bytes 64 holds fixture-child Child }";
const CHILD: &str = "family fixture-child 1\nversioned record Child { count: u32 }";
const CHILD_REQUIRED: &str = "family fixture-child 1\nversioned record Child { count: u32 extra: u32 }";
const CHILD_DEFAULTED: &str = "family fixture-child 1\nversioned record Child { count: u32 extra: u32 = 0 }";
const HOLDER_FAMILY: KeptFamily = KeptFamily {
    name: "fixture-holder",
    current: HOLDER,
    types: &[ValueType { number: MAP, root: "Row", variant: None, keys: &[] }],
    ..CORE_FAMILY
};
const CHILD_FAMILY: KeptFamily =
    KeptFamily { name: "fixture-child", current: CHILD_REQUIRED, types: &[], ..CORE_FAMILY };
const HELD_REQUIRED_SETS: OwnerSets =
    OwnerSets { sets: &[OwnerSet { families: &[HOLDER_FAMILY, CHILD_FAMILY], ..SET }] };
const HELD_DEFAULT_SETS: OwnerSets = OwnerSets {
    sets: &[OwnerSet { families: &[HOLDER_FAMILY, KeptFamily { current: CHILD_DEFAULTED, ..CHILD_FAMILY }], ..SET }],
};

const NO_DEFAULT: Unplanned = Unplanned::Underived(Underived {
    why: Why::NoDefault,
    decl: Span { start: 31, end: 38 },       // Payload
    part: Some(Span { start: 52, end: 57 }), // extra
    old: false,
});
const HELD_NO_DEFAULT: Unplanned = Unplanned::Underived(Underived {
    why: Why::NoDefault,
    decl: Span { start: 40, end: 45 },       // Child
    part: Some(Span { start: 59, end: 64 }), // extra
    old: false,
});

struct Case {
    family: &'static str,
    number: u16,
    kept: JobLayout,
    verdict: Result<HeldLayout, Unplanned>,
}

fn map(text: &str, verdict: Result<HeldLayout, Unplanned>) -> Case {
    case(CORE, MAP, "Row", Some("deployment"), text, &[], verdict)
}

fn log(verdict: Result<HeldLayout, Unplanned>) -> Case {
    case(CORE, LOG, "Row", Some("terminal"), OLD, &[], verdict)
}

fn spec(held: &[&str], verdict: Result<HeldLayout, Unplanned>) -> Case {
    case(FAMILY.name, SPEC, "Growing", None, FAMILY.current, held, verdict)
}

fn holder(held: &str, verdict: Result<HeldLayout, Unplanned>) -> Case {
    case(HOLDER_FAMILY.name, MAP, "Row", None, HOLDER, &[held], verdict)
}

fn case(
    family: &'static str,
    number: u16,
    root: &str,
    variant: Option<&str>,
    text: &str,
    held: &[&str],
    verdict: Result<HeldLayout, Unplanned>,
) -> Case {
    let mut held_texts = List::uncapped();
    for text in held {
        held_texts.push(Box::from(text.as_bytes())).expect("fixture held texts");
    }
    let kept = JobLayout {
        root: root.into(),
        variant: match variant {
            Some(variant) => Some(variant.into()),
            None => None,
        },
        text: text.as_bytes().into(),
        held: held_texts.into_boxed(),
        mode: Mode::Read,
    };
    Case { family, number, kept, verdict }
}

fn fingerprint(variant: &[u8]) -> Layouts {
    let old = schema::parse(OLD.as_bytes()).expect("kept schema");
    let root = old.root(b"Row", Some(variant)).expect("kept root");
    Layouts::One(old.layout(root, &[]).expect("kept layout").digest())
}

fn job(name: &'static str, value_type: u16, from: Layouts) -> Job {
    Job { name, keys: &[], converts: Some(Converts { family: CORE, value_type, from }), counts: &[] }
}

#[expect(clippy::disallowed_methods, reason = "fixture sets carry fingerprints computed from the kept schema")]
fn jobs(map: Layouts, log: Layouts) -> OwnerSets {
    let jobs = Box::leak(Box::new([job("map-job", MAP, map), job("log-job", LOG, log)]));
    OwnerSets { sets: Box::leak(Box::new([OwnerSet { families: &[CORE_FAMILY], jobs, ..SET }])) }
}

fn cases() -> [(OwnerSets, Box<[Case]>); 8] {
    use HeldLayout::{Converted, Planned};
    use Unplanned::{Text, Undeclared};
    [
        (
            DEFAULT_SETS,
            Box::from([
                map(DEFAULTED, Ok(Planned)),
                map(OLD, Ok(Planned)),
                spec(&[CHILD], Err(Text)),
                spec(&[], Ok(Planned)),
            ]),
        ),
        (REQUIRED_SETS, Box::from([map(OLD, Err(NO_DEFAULT))])),
        (
            jobs(fingerprint(b"deployment"), fingerprint(b"terminal")),
            Box::from([map(OLD, Ok(Converted { job: "map-job" })), log(Err(NO_DEFAULT))]),
        ),
        (jobs(Layouts::One([0; 32]), fingerprint(b"terminal")), Box::from([map(OLD, Err(NO_DEFAULT))])),
        (
            jobs(Layouts::Unplanned, Layouts::Unplanned),
            Box::from([
                map(MALFORMED, Err(Text)),
                map(OLD, Ok(Converted { job: "map-job" })),
                map(MALFORMED, Err(Text)),
                log(Err(NO_DEFAULT)),
            ]),
        ),
        (HELD_REQUIRED_SETS, Box::from([holder(CHILD, Err(HELD_NO_DEFAULT))])),
        (HELD_DEFAULT_SETS, Box::from([holder(MALFORMED, Err(Text)), holder(CHILD, Ok(Planned))])),
        (MALFORMED_SETS, Box::from([map(OLD, Err(Text)), Case { number: UNKNOWN, ..map(OLD, Err(Undeclared)) }])),
    ]
}

#[test]
fn rows_taken_as_held_keep_their_verdicts() {
    for (sets, rows) in cases() {
        let mut forward = HeldLayouts::new(&sets);
        for (index, row) in rows.iter().enumerate() {
            assert_verdict(&mut forward, index, row, "forward");
        }
        let mut reverse = HeldLayouts::new(&sets);
        for (index, row) in rows.iter().enumerate().rev() {
            assert_verdict(&mut reverse, index, row, "reverse");
        }
        for (index, row) in rows.iter().enumerate() {
            assert_verdict(&mut HeldLayouts::new(&sets), index, row, "fresh");
        }
    }
}

fn assert_verdict(judge: &mut HeldLayouts, index: usize, row: &Case, order: &str) {
    assert_eq!(
        judge.judge(row.family, row.number, &row.kept),
        row.verdict,
        "{order} row {index}: {} type {} root {} variant {:?}",
        row.family,
        row.number,
        row.kept.root,
        row.kept.variant,
    );
}

#[test]
fn a_judge_parses_each_text_once_across_rows() {
    use HeldLayout::Planned;
    const SETS: OwnerSets = OwnerSets {
        sets: &[OwnerSet {
            families: &[
                KeptFamily { current: DEFAULTED, ..CORE_FAMILY },
                HOLDER_FAMILY,
                KeptFamily { current: CHILD_DEFAULTED, ..CHILD_FAMILY },
            ],
            ..SET
        }],
    };
    const REPEATS: u32 = 32;
    let rows = [
        map(DEFAULTED, Ok(Planned)),
        map(OLD, Ok(Planned)),
        log(Ok(Planned)),
        holder(CHILD, Ok(Planned)),
        holder(CHILD_DEFAULTED, Ok(Planned)),
    ];
    counting::reset();
    let mut judge = HeldLayouts::new(&SETS);
    for _ in 0..REPEATS {
        for (index, row) in rows.iter().enumerate() {
            assert_verdict(&mut judge, index, row, "repeated");
        }
    }
    assert_counts(&[DEFAULTED, HOLDER, CHILD_DEFAULTED, OLD, CHILD], 5);
}

#[test]
fn a_judge_given_schemas_parses_only_the_texts_they_lack() {
    use HeldLayout::Planned;
    static PREPARED: std::sync::OnceLock<Box<[schema::Schema]>> = std::sync::OnceLock::new();
    const SETS: OwnerSets = OwnerSets {
        sets: &[OwnerSet {
            families: &[
                KeptFamily { current: DEFAULTED, ..CORE_FAMILY },
                HOLDER_FAMILY,
                KeptFamily { current: CHILD_DEFAULTED, ..CHILD_FAMILY },
            ],
            ..SET
        }],
    };
    let rows = [
        map(DEFAULTED, Ok(Planned)),
        map(OLD, Ok(Planned)),
        log(Ok(Planned)),
        holder(CHILD, Ok(Planned)),
        holder(CHILD_DEFAULTED, Ok(Planned)),
        holder(MALFORMED, Err(Unplanned::Text)),
    ];
    let prepared = PREPARED.get_or_init(|| schema::prepare(&[DEFAULTED, HOLDER, CHILD_DEFAULTED, OLD]));
    counting::reset();
    let mut judge = HeldLayouts::with_prepared(&SETS, prepared);
    for (index, row) in rows.iter().enumerate() {
        assert_verdict(&mut judge, index, row, "prepared");
    }
    // CHILD is no supplied schema's text, and MALFORMED is no text at all: each is parsed, as without them.
    assert_counts(&[CHILD, MALFORMED], 5);
}
