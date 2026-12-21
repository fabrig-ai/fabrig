//! Composition from retained, submitted, gallery and deployment files.

#![expect(clippy::disallowed_methods, reason = "test lookups and assertions")]
use super::*;
use crate::way_pages::copy::tests::{
    BUILD_WORDS, CHANGE, CHANGE_PATH, REVIEW_WORDS, boxed_files, charter_bases, facts, fixture, stock_change,
};
use jig_domain_contract::{ops::Reasons, settings::CharterPart};
use jig_domain_core_vocabulary::people::Kind;
use temper_engine_step_kit::project_charters::{IMPLEMENTER, PROJECT};

const REVIEWER: &[u8] = b".temper/charters/reviewer.md";
const SECOND: &[u8] = b"second-opinion";
const SECOND_PATH: &[u8] = b".temper/ways/second-opinion.toml";
const SECOND_CHARTER: &[u8] = b".temper/charters/data-safety-reviewer.md";
const CHANGE_KEYS: &[u8] = b"offer = [\"change\"]\ndefault = \"change\"\n";
const SUBMITTED: &[u8] = b"+++\nsettings = 'reviewer'\n+++\nReview the new policy.\n";

type Files<'a> = &'a [(&'a [u8], &'a [u8])];
type Written<'a> = &'a [(&'a [u8], &'a [u8], bool)];

fn batch(offer: &[&[u8]], default: Option<&[u8]>, submitted: Files<'_>) -> WaysBatchRead {
    let mut names = List::uncapped();
    for &name in offer {
        names.push(name.into()).unwrap();
    }
    WaysBatchRead {
        project: PROJECT,
        offer: names.into_boxed(),
        default: default.map(Box::from),
        files: boxed_files(submitted),
    }
}

fn assert_written(composed: &Composed, expected: Written<'_>) {
    let written = composed.written();
    assert_eq!(written.len(), expected.len());
    for &(path, text, stock) in expected {
        let file = written.iter().find(|file| file.path.as_ref() == path).expect("expected file by path");
        assert_eq!(file.bytes.as_ref(), text, "{}", core::str::from_utf8(path).expect("fixture path"));
        assert_eq!(composed.stock(path), stock, "{}", core::str::from_utf8(path).expect("fixture path"));
    }
}

fn drawn(forge: &forge::Domain, composed: Composed) -> WaysBatchAnswer {
    let facts = facts();
    let inputs = project_ways::inputs(&facts, forge, PROJECT, Kind::Person, &[], None, None);
    draw(forge, composed, &inputs, &facts)
}

#[test]
fn a_first_batch_writes_the_stock_way_and_its_charter_bases() {
    let (forge, _) = fixture(true, Some(&[]));
    let [mut implementer, reviewer] = charter_bases();
    implementer.instructions = b"Build it.".as_slice().into();
    implementer.parts = Box::new([
        CharterPart { on: Reasons::FIRST.union(Reasons::WORDS), instructions: b"Take notes.".as_slice().into() },
        CharterPart { on: Reasons::RESULT, instructions: b"Read the result.".as_slice().into() },
    ]);
    let composed = prepare(&forge, batch(&[CHANGE], Some(CHANGE), &[])).unwrap().compose(&[implementer, reviewer]);
    assert!(composed.first());
    assert_written(
        &composed,
        &[
            (CHANGE_PATH, stock_change(), true),
            (
                IMPLEMENTER,
                b"Build it.\n\n## part, on: first, words\nTake notes.\n\n## part, on: result\nRead the result.\n",
                true,
            ),
            (REVIEWER, REVIEW_WORDS, true),
            (WAYS_TOML, CHANGE_KEYS, false),
        ],
    );
    let answer = drawn(&forge, composed);
    assert!(answer.faults.is_empty(), "{:?}", answer.faults);
    assert_landing_preview(&answer, CHANGE);
    let [exit] = answer.exits.as_ref() else { panic!("one chat exit") };
    assert_eq!(exit.name.as_ref(), CHANGE);
}

fn assert_landing_preview(answer: &WaysBatchAnswer, name: &[u8]) {
    assert_eq!(answer.past, 0);
    let [row] = answer.ways.as_ref() else { panic!("one offered way") };
    assert_eq!(row.name.as_ref(), name);
    assert!(row.faults.is_empty() && row.path.is_some(), "{row:?}");
}

#[test]
fn a_built_gallery_way_fills_but_does_not_replace_charters() {
    let entry = temper_protocol_ways::gallery().iter().find(|entry| entry.name == SECOND).unwrap();
    let [way, charter] = entry.files else { panic!("the gallery way ships its own charter") };
    let retained = [(IMPLEMENTER, BUILD_WORDS), (REVIEWER, REVIEW_WORDS)];
    let (forge, _) = fixture(true, Some(&retained));
    for (files, words, stock) in [(&[][..], charter.text, true), (&[(SECOND_CHARTER, SUBMITTED)][..], SUBMITTED, false)]
    {
        let composed = prepare(&forge, batch(&[SECOND], None, files)).unwrap().compose(&[]);
        assert_written(
            &composed,
            &[
                (SECOND_PATH, way.text, true),
                (SECOND_CHARTER, words, stock),
                (WAYS_TOML, b"offer = [\"second-opinion\"]\n", false),
            ],
        );
        let answer = drawn(&forge, composed);
        assert!(answer.faults.is_empty(), "{:?}", answer.faults);
        assert_landing_preview(&answer, SECOND);
    }
}

#[test]
fn only_changed_way_and_catalogue_bytes_are_written() {
    const BOTH: &[&[u8]] = &[CHANGE, SECOND];
    const KEPT_KEYS: &[u8] = b"offer = [\"change\", \"second-opinion\"]\ndefault = \"change\"\n";
    const AREA_PATH: &[u8] = b".temper/areas.toml";
    const AREAS: &[u8] = b"[[areas]]\nname = 'core'\nwords = 'The protocol'\n";
    let stock = stock_change();
    let edited = bytes::concat(&[stock, b"\n# Project note\n"]);
    let retained = [
        (WAYS_TOML, KEPT_KEYS),
        (CHANGE_PATH, stock),
        (SECOND_PATH, stock),
        (IMPLEMENTER, BUILD_WORDS),
        (REVIEWER, REVIEW_WORDS),
        (AREA_PATH, AREAS),
    ];
    let (forge, _) = fixture(true, Some(&retained));
    let changed = (CHANGE_PATH, edited.as_ref(), false);
    for (offer, submitted, expected) in [
        (BOTH, stock, &[][..]),
        (BOTH, edited.as_ref(), &[changed][..]),
        (&[CHANGE][..], stock, &[(WAYS_TOML, CHANGE_KEYS, false)][..]),
        (&[CHANGE][..], edited.as_ref(), &[(WAYS_TOML, CHANGE_KEYS, false), changed][..]),
    ] {
        let composed = prepare(&forge, batch(offer, Some(CHANGE), &[(CHANGE_PATH, submitted)])).unwrap().compose(&[]);
        assert!(!composed.first());
        assert_eq!(Some(composed.commit()), forge.temper_revision(PROJECT).unwrap().commit);
        assert_eq!(offers::file(&composed.revision, AREA_PATH).unwrap().bytes.as_ref(), AREAS);
        assert_written(&composed, expected);
    }
}

#[test]
fn a_missing_built_way_or_charter_is_named_without_a_path() {
    const UNBUILT: &[u8] = b"docs-fast-lane";
    const WAY: &[u8] = b"headline = 'Second opinion'\nstart = 'change'\n[tasks.change]\nexecutor = 'change'\nproducer = 'build'\n[tasks.build]\nexecutor = { agent = 'not-deployed' }\ncontract = 'change'\n";
    let (forge, _) = fixture(true, Some(&[]));
    let composed =
        prepare(&forge, batch(&[UNBUILT, SECOND], None, &[(SECOND_PATH, WAY)])).unwrap().compose(&charter_bases());
    assert_written(
        &composed,
        &[(SECOND_PATH, WAY, false), (WAYS_TOML, b"offer = [\"docs-fast-lane\", \"second-opinion\"]\n", false)],
    );
    let answer = drawn(&forge, composed);
    let one_fault = |words: &[u8]| [Box::<[u8]>::from(words)];
    assert_eq!(
        answer.faults.as_ref(),
        one_fault(
            b".temper/ways.toml:1: `offer` names `docs-fast-lane`, and `.temper/ways/docs-fast-lane.toml` is missing"
        )
    );
    let [unbuilt, submitted] = answer.ways.as_ref() else { panic!("one row per offered way") };
    assert_eq!((unbuilt.name.as_ref(), submitted.name.as_ref()), (UNBUILT, SECOND));
    assert!(unbuilt.path.is_none() && submitted.path.is_none());
    assert_eq!(
        submitted.faults.as_ref(),
        one_fault(b".temper/ways/second-opinion.toml:7: `not-deployed` has no file: .temper/charters/not-deployed.md")
    );
}

#[test]
fn a_direct_way_draws_without_a_chat_exit_even_with_an_outside_file() {
    const OUTSIDE: &[u8] = b".temper/ways/extra/hotfix.toml";
    const HOTFIX: &[u8] = b"hotfix";
    let entry = temper_protocol_ways::gallery().iter().find(|entry| entry.name == HOTFIX).unwrap();
    let [way] = entry.files else { panic!("the gallery hotfix only supplies a way") };
    let (forge, _) = fixture(true, Some(&[]));
    let bases = charter_bases();
    let submitted = [(way.path, way.text), (OUTSIDE, way.text)];
    let faults = [Box::<[u8]>::from(
        b".temper/ways/extra/hotfix.toml: a batch holds ways' and charters' files alone".as_slice(),
    )];
    for (files, expected_faults) in [(&submitted[..1], &[][..]), (&submitted[..], faults.as_slice())] {
        let composed = prepare(&forge, batch(&[HOTFIX], None, files)).unwrap().compose(&bases);
        let answer = drawn(&forge, composed);
        assert_eq!(answer.faults.as_ref(), expected_faults);
        assert_landing_preview(&answer, HOTFIX);
        assert!(answer.exits.is_empty());
    }
}

#[test]
fn an_offered_ways_whole_file_fault_refuses_only_that_path() {
    const NEXT: &[u8] = b"next";
    const NEXT_PATH: &[u8] = b".temper/ways/next.toml";
    const WHY: &[u8] = b"`goal`'s path into its parent's branch takes 33 stops; a nested path holds at most 32";
    let (forge, _) = fixture(true, Some(&[]));
    let composed = prepare(&forge, batch(&[CHANGE, NEXT], None, &[(NEXT_PATH, stock_change())]))
        .unwrap()
        .compose(&charter_bases());
    let data = facts();
    let inputs = project_ways::inputs(&data, &forge, PROJECT, Kind::Person, &[], None, None);
    let defaults = method::read_ways_toml(&offers::file(&composed.revision, WAYS_TOML).unwrap().bytes).unwrap();
    let files = forge::revision_files(&composed.revision);
    let verdict = method::Verdict {
        method: true,
        ci: false,
        faults: Box::new([method::Fault { path: NEXT_PATH.into(), line: 0, why: WHY.into() }]),
        more: 0,
        warnings: Box::default(),
    };
    let judged = Judged::new(&composed.offer, verdict, Set::with_capacity(0));
    let preview = project_ways::Preview { delivery_hook: false, facts: None };
    let (rows, _) = draw_rows(&forge, &composed.offer, Some(&defaults), files.as_slice(), &judged, &inputs, preview);
    let [change, next] = rows.as_ref() else { panic!("both offered rows") };
    assert_eq!(change.name.as_ref(), CHANGE);
    assert!(change.path.is_some() && change.faults.is_empty());
    assert!(judged.faults.is_empty());
    assert_eq!(next.name.as_ref(), NEXT);
    assert!(next.path.is_none());
    assert_eq!(next.faults.as_ref(), [bytes::concat(&[NEXT_PATH, b": ", WHY])]);
}
