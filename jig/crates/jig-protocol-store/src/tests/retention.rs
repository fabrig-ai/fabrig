//! Retention's rows (protocol/store/retention.md, 3–4).
use super::fixtures;
use crate::codec;
use crate::tasks_v13::Record as _;
use jig_domain_core_vocabulary::Record;
use jig_domain_tasks as t;
use skein_lib::Wall;

fn ended() -> Box<t::TaskRecord> {
    let Record::Tasks(t::Stored::Ended(row)) = fixtures::ended_task(12) else { panic!("ended fixture") };
    row
}
fn round_trip(row: &t::Stored) -> u64 {
    let limits = codec::tasks::limits(&fixtures::CORE_LIMITS.tasks).unwrap();
    let bytes = codec::tasks::encode(row, &limits, &[]).unwrap();
    assert_eq!(codec::tasks::decode(&bytes, &limits, &[]), Ok(row.clone()));
    u64::try_from(bytes.len()).unwrap()
}
#[test]
fn summaries_and_retention_rows_round_trip_with_a_1792_byte_summary_bound() {
    // retention.md, 3, and the text bounds in tasks-v13.schema.
    const SUMMARY_ROW_BYTES: u64 = 1792;
    const TEXT_BYTES: usize = 256;
    // The Row version, value tag and empty model list's count.
    const ROW_ENVELOPE_BYTES: u64 = 7;

    let mut summary = t::TaskSummary::of(&ended());
    summary.number = u64::MAX;
    summary.work = summary.number;
    summary.recipe = Some(Box::new([b's'; 32]));
    summary.kept_recipes = Some(t::WorkRecipes {
        name: Box::new([b'w'; 32]),
        source: Box::new([255; 256]),
        revision: u64::MAX,
        shown: Box::new([b'h'; 120]),
    });
    summary.requester = t::Party::Person(u64::MAX);
    summary.first_line = Box::new([b't'; TEXT_BYTES]);
    summary.first_line_cut = true;
    summary.name = Some(Box::new([b'n'; TEXT_BYTES]));
    summary.reason = Box::new([b'r'; TEXT_BYTES]);
    summary.reason_cut = true;
    summary.ending = t::SummaryEnding::Cancelled { by: t::Party::Person(u64::MAX), at: Wall::from_nanos(u64::MAX) };
    summary.flags.ended_by = t::EndedBy::Closer(t::Closer { connector: u16::MAX, code: u32::MAX });
    summary.tracked = Some(u32::MAX);
    summary.executor = t::Executor::Person(t::PersonAddress::Person(u64::MAX));
    summary.deadline = Some(Wall::from_nanos(u64::MAX));
    summary.funder = t::Funder::Pool { project: u32::MAX, person: u64::MAX, period: u64::MAX };
    for kind in [
        t::SummaryResultKind::Change { connector: u16::MAX, kind: u16::MAX, resource: u64::MAX },
        t::SummaryResultKind::Job,
        t::SummaryResultKind::Approved,
        t::SummaryResultKind::Report,
        t::SummaryResultKind::Verdict { code: u32::MAX },
        t::SummaryResultKind::NoChange,
        t::SummaryResultKind::Failed,
    ] {
        summary.result = Some(t::SummaryResult { kind, words: Box::new([b'w'; TEXT_BYTES]), words_cut: true });
        let len = round_trip(&t::Stored::Summary(Box::new(summary.clone())));
        assert!(len <= SUMMARY_ROW_BYTES, "summary is {len} bytes");
    }
    let limits = codec::tasks::limits(&fixtures::CORE_LIMITS.tasks).unwrap();
    let bound = crate::tasks_v13::TaskSummary::encoded_bound(&limits).unwrap();
    assert!(
        bound + ROW_ENVELOPE_BYTES <= SUMMARY_ROW_BYTES,
        "summary bound plus Row envelope: {bound} + {ROW_ENVELOPE_BYTES}"
    );
    for stage in [
        t::RetentionStage::Turns,
        t::RetentionStage::Record,
        t::RetentionStage::Summary,
        t::RetentionStage::Forgotten,
        t::RetentionStage::Proposal,
    ] {
        round_trip(&t::Stored::Retention(t::RetentionRow {
            stage,
            since: Wall::from_nanos(u64::MAX),
            number: u64::MAX,
        }));
    }
    for ending in [t::SummaryEnding::Done, t::SummaryEnding::Failed] {
        summary.ending = ending;
        summary.result = None;
        let len = round_trip(&t::Stored::Summary(Box::new(summary.clone())));
        assert!(len <= SUMMARY_ROW_BYTES, "summary is {len} bytes");
    }
}

#[test]
fn previous_work_root_and_summary_layouts_default_the_kept_names() {
    use skein_codec::{layout, schema};
    use skein_lib::Buffer;

    let text = jig_protocol_store_tasks::SCHEMA;
    let (before, tail) = text.split_once("\nrecord WorkStamp {").unwrap();
    let (stamp, after) = tail.split_once('\n').unwrap();
    let (fields, _) = stamp.split_once(" recipes: ").unwrap();
    let (between, end) = after
        .split_once("    work: u64 = 0 recipe: option bytes 32 = none recipes: option WorkRecipes = none\n")
        .unwrap();
    let pieces = [before, "\nrecord WorkStamp {", fields, " }\n", between, end];
    let mut length = 0;
    for piece in pieces {
        length += piece.len();
    }
    let mut previous_bytes = skein_lib::Writer::new(length);
    for piece in pieces {
        previous_bytes.put(piece.as_bytes()).unwrap();
    }
    let previous = schema::parse(&previous_bytes.finish()).unwrap();
    let current = schema::parse(text.as_bytes()).unwrap();
    let limits = codec::tasks::limits(&fixtures::CORE_LIMITS.tasks).unwrap();
    let mut root = ended();
    root.work = root.number;
    root.recipe = Some(b"start".as_slice().into());
    root.kept_recipes = Some(Box::new(t::WorkRecipes {
        name: b"review".as_slice().into(),
        shown: "Révision".as_bytes().into(),
        source: Box::new([255, 0]),
        revision: 3,
    }));
    let current_summary = t::TaskSummary::of(&root);
    round_trip(&t::Stored::Ended(root.clone()));
    let mut old_root = root.clone();
    old_root.kept_recipes = None;
    let mut old_summary = current_summary.clone();
    old_summary.work = 0;
    old_summary.recipe = None;
    old_summary.kept_recipes = None;
    for (variant, now, then) in [
        (b"ended_talk".as_slice(), t::Stored::Ended(root), t::Stored::Ended(old_root)),
        (
            b"summary".as_slice(),
            t::Stored::Summary(Box::new(current_summary)),
            t::Stored::Summary(Box::new(old_summary)),
        ),
    ] {
        let old = previous.root(b"Row", Some(variant)).unwrap();
        let new = current.root(b"Row", Some(variant)).unwrap();
        let write_previous =
            layout::Plan::between(layout::Mode::Read, &current, new, &[], &previous, old, &[]).unwrap();
        let read_previous = layout::Plan::derive(&previous, old, &[], &current, new, &[]).unwrap();
        let bytes = codec::tasks::encode(&now, &limits, &[]).unwrap();
        let capacity = u32::try_from(bytes.len()).unwrap();
        let mut scratch = layout::Workspace::new();
        let mut old_bytes = Buffer::with_capacity(capacity);
        let mut converted = Buffer::with_capacity(capacity);
        assert!(scratch.fit(&write_previous));
        write_previous.convert(&bytes, &mut old_bytes, &mut scratch).unwrap();
        assert!(scratch.fit(&read_previous));
        read_previous.convert(old_bytes.as_slice(), &mut converted, &mut scratch).unwrap();
        assert_eq!(codec::tasks::decode(converted.as_slice(), &limits, &[]), Ok(then));
    }
}
