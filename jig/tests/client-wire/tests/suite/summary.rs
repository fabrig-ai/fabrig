//! The whole census has no window on the wire (jig/docs/design/domain/engine/views.md, 7).

use jig_client_protocol_wire::{self as w, Record as _};
use skein_lib::{Buffer, List, Reader};

#[test]
fn a_whole_project_summary_round_trips_every_group_kind() {
    let value = w::ProjectSummary {
        names: List::from_boxed(Box::new([
            w::SummaryName { name: b"implementer".as_slice().into(), count: 8 },
            w::SummaryName { name: b"job".as_slice().into(), count: 2 },
        ])),
        queued: 5,
        idle: 3,
        groups: List::from_boxed(Box::new([
            w::SummaryGroup {
                held: false,
                on: w::SummaryOn::Whom(w::SummaryWhom { value: w::Whom::Person(w::WhomPerson { value: 17 }) }),
                count: 1,
                oldest: 17_000_000_135,
            },
            w::SummaryGroup {
                held: false,
                on: w::SummaryOn::Whom(w::SummaryWhom { value: w::Whom::Role(w::WhomRole { project: 6, role: 27 }) }),
                count: 2,
                oldest: 20_000_000_001,
            },
            w::SummaryGroup { held: false, on: w::SummaryOn::SignOff, count: 3, oldest: 51 },
            w::SummaryGroup { held: true, on: w::SummaryOn::Other, count: 4, oldest: 75 },
        ])),
    };
    let bytes = value.encode(&w::CEILINGS).expect("whole summary encodes");
    // The two counts follow the list of two names (4 + 19 + 11 bytes).
    assert_eq!(&bytes[34..42], &[0, 0, 0, 5, 0, 0, 0, 3]);
    assert_eq!(w::ProjectSummary::decode(&w::CEILINGS, &mut Reader::new(&bytes)), Ok(value));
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
