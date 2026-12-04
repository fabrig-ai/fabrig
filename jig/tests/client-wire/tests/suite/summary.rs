//! The whole census has no window on the wire (jig/docs/design/domain/engine/views.md, 7).

use jig_client_protocol_wire::{self as w, Record as _};
use skein_lib::{Buffer, List, Reader};

const PREVIOUS_SUMMARY: &str =
    "record ProjectSummary { names: list 266304 SummaryName queued: u32 idle: u32 groups: list 266304 SummaryGroup }";

#[test]
fn a_whole_project_summary_round_trips_every_phase_count() {
    // List length, then name length, name bytes and count, before each mark.
    const FIRST_MARK_AT: usize = 4 + 4 + 11 + 4;
    const SECOND_MARK_AT: usize = FIRST_MARK_AT + 1 + 4 + 6 + 4;
    const COUNTS_AT: usize = 4 + 20 + 15 + 12;
    let value = w::ProjectSummary {
        names: List::from_boxed(Box::new([
            w::SummaryName { name: b"implementer".as_slice().into(), count: 8, mark: 4 },
            w::SummaryName { name: b"review".as_slice().into(), count: 3, mark: 1 },
            w::SummaryName { name: b"job".as_slice().into(), count: 2, mark: 0 },
        ])),
        queued: 5,
        idle: 3,
        waiting: 7,
        closing: 9,
        paused: 11,
        stuck: 13,
    };
    let bytes = value.encode(&w::CEILINGS).expect("whole summary encodes");
    assert_eq!((bytes[FIRST_MARK_AT], bytes[SECOND_MARK_AT]), (4, 1));
    assert_eq!(&bytes[COUNTS_AT..], &[0, 0, 0, 5, 0, 0, 0, 3, 0, 0, 0, 7, 0, 0, 0, 9, 0, 0, 0, 11, 0, 0, 0, 13]);
    assert_eq!(w::ProjectSummary::decode(&w::CEILINGS, &mut Reader::new(&bytes)), Ok(value));
}

fn previous_summary_schema() -> String {
    let current = w::CLIENT_SCHEMA
        .lines()
        .find(|line| line.starts_with("record ProjectSummary {"))
        .expect("project summary declaration");
    w::CLIENT_SCHEMA.replacen(current, PREVIOUS_SUMMARY, 1)
}

fn read_previous_summary(previous: &str, old: &[u8], expected: w::ProjectSummary) {
    let previous = skein_codec::schema::parse(previous.as_bytes()).expect("previous client layout");
    let current = skein_codec::schema::parse(w::CLIENT_SCHEMA.as_bytes()).expect("current client layout");
    let plan = skein_codec::layout::Plan::between(
        skein_codec::layout::Mode::Read,
        &previous,
        previous.root(b"DeliveryValue", None).expect("previous root"),
        &[],
        &current,
        current.root(b"DeliveryValue", None).expect("current root"),
        &[],
    )
    .expect("the summary derives in Read mode");
    let expected = w::DeliveryValue::Summary(expected);
    let bytes = expected.encode(&w::CEILINGS).expect("current summary encodes");
    let mut work = skein_codec::layout::Workspace::new();
    assert!(work.fit(&plan));
    let mut output = Buffer::with_capacity(u32::try_from(bytes.len()).expect("fixture fits the buffer"));
    plan.convert(old, &mut output, &mut work).expect("previous summary translates");
    assert_eq!(output.as_slice(), bytes.as_ref(), "only the new layout's fields remain");
    assert_eq!(w::DeliveryValue::decode(&w::CEILINGS, &mut Reader::new(output.as_slice())), Ok(expected));
}

#[test]
fn prior_summary_groups_are_skipped_without_guessing_phase_counts() {
    let old: &[u8] = &[
        13, // DeliveryValue.summary
        0, 0, 0, 2, // two names
        0, 0, 0, 1, b'a', 0, 0, 0, 6, 4, // name, count, mark
        0, 0, 0, 3, b'j', b'o', b'b', 0, 0, 0, 2, 0, // name, count, mark
        0, 0, 0, 1, // queued
        0, 0, 0, 3, // idle
        0, 0, 0, 2, // two groups
        0, 1, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 51, // waiting on sign-off
        1, 2, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 75, // held on other
    ];
    read_previous_summary(
        &previous_summary_schema(),
        old,
        w::ProjectSummary {
            names: List::from_boxed(Box::new([
                w::SummaryName { name: b"a".as_slice().into(), count: 6, mark: 4 },
                w::SummaryName { name: b"job".as_slice().into(), count: 2, mark: 0 },
            ])),
            queued: 1,
            idle: 3,
            waiting: 0,
            closing: 0,
            paused: 0,
            stuck: 0,
        },
    );
}

#[test]
fn each_name_from_the_unmarked_summary_layout_defaults_to_zero() {
    let prior = previous_summary_schema();
    let current_name =
        prior.lines().find(|line| line.starts_with("record SummaryName {")).expect("summary name declaration");
    let previous = prior.replacen(current_name, "record SummaryName { name: bytes 32 count: u32 }", 1);
    let old: &[u8] = &[
        13, // DeliveryValue.summary
        0, 0, 0, 2, // two names
        0, 0, 0, 1, b'a', 0, 0, 0, 6, // name and count
        0, 0, 0, 3, b'j', b'o', b'b', 0, 0, 0, 2, // name and count
        0, 0, 0, 1, // queued
        0, 0, 0, 3, // idle
        0, 0, 0, 0, // no groups
    ];
    read_previous_summary(
        &previous,
        old,
        w::ProjectSummary {
            names: List::from_boxed(Box::new([
                w::SummaryName { name: b"a".as_slice().into(), count: 6, mark: 0 },
                w::SummaryName { name: b"job".as_slice().into(), count: 2, mark: 0 },
            ])),
            queued: 1,
            idle: 3,
            waiting: 0,
            closing: 0,
            paused: 0,
            stuck: 0,
        },
    );
}

#[test]
fn adding_summary_leaves_the_previous_subject_and_delivery_layouts_readable() {
    let previous = w::CLIENT_SCHEMA
        .lines()
        .filter(|line| {
            ![
                "record SubjectSummary",
                "record SummaryName",
                "record SummaryWhom",
                "enum SummaryOn",
                "record SummaryGroup",
                "record ProjectSummary",
            ]
            .iter()
            .any(|prefix| line.starts_with(prefix))
        })
        .collect::<Vec<_>>()
        .join("\n")
        .replace(", summary: SubjectSummary", "")
        .replace(", summary: ProjectSummary", "");
    let previous = skein_codec::schema::parse(previous.as_bytes()).expect("previous client layout");
    let current = skein_codec::schema::parse(w::CLIENT_SCHEMA.as_bytes()).expect("current client layout");
    let subject = w::Subject::Terminal(w::SubjectTerminal { terminal: 7 }).encode(&w::CEILINGS).unwrap();
    let delivery = w::DeliveryValue::Terminal(w::Terminal { login: None }).encode(&w::CEILINGS).unwrap();
    for (name, old, new) in [
        (b"Subject".as_slice(), &[10, 0, 0, 0, 0, 0, 0, 0, 7][..], subject.as_ref()),
        (b"DeliveryValue".as_slice(), &[12, 0][..], delivery.as_ref()),
    ] {
        let plan = skein_codec::layout::Plan::derive(
            &previous,
            previous.root(name, None).expect("previous root"),
            &[],
            &current,
            current.root(name, None).expect("current root"),
            &[],
        )
        .expect("variant additions derive");
        let mut work = skein_codec::layout::Workspace::new();
        assert!(work.fit(&plan));
        let mut output = Buffer::with_capacity(u32::try_from(old.len()).unwrap());
        plan.convert(old, &mut output, &mut work).expect("previous tag still translates");
        assert_eq!(output.as_slice(), old, "previous variants keep their tags");
        assert_eq!(output.as_slice(), new);
    }
}
