//! Refusals travel inside whole task documents; wrappers add no framing.
use crate as w;
use crate::Record as _;
use skein_lib::{Reader, Writer};

#[test]
fn refused_task_documents_reject_truncated_or_unknown_nested_tags() {
    let limits = super::fixtures::limits();
    // Outer refusal, hello arm, worker kind, receipt time, reserved-channel cause.
    let wait_bytes = [3, 0, 0, 42, 0, 0, 0, 0, 0, 0, 0, 1, 0];
    let wait = w::TaskRunWait::decode(&limits, &mut Reader::new(&wait_bytes)).expect("hello wait");
    assert_eq!(
        wait.measure(&crate::CEILINGS).expect("bounded fixture"),
        13,
        "one-field records have no separate header"
    );
    let mut parts = super::fixtures::task(&limits);
    parts.run_wait = Some(wait);
    parts.lineage = skein_lib::List::with_capacity(1);
    parts.lineage.push(77).expect("one ancestor");
    let record = parts;
    let mut out = Writer::new(skein_lib::length::usize_of(record.measure(&crate::CEILINGS).expect("bounded fixture")));
    record.write(&crate::CEILINGS, &mut out).expect("measured writer");
    let bytes = out.finish();
    let mut reader = Reader::new(&bytes);
    assert_eq!(w::Task::decode(&limits, &mut reader), Ok(record));
    assert_eq!(reader.remaining(), 0);
    // After the wait: two empty list counts, zero work, two absent recipe options,
    // an empty received list, a zero received count, and absent output and charter mark options.
    let tail = [0; 4 + 4 + 8 + 1 + 1 + 4 + 4 + 1 + 1];
    let offset = bytes.len() - wait_bytes.len() - tail.len();
    let wait_end = offset + wait_bytes.len();
    assert_eq!(&bytes[offset..wait_end], wait_bytes);
    assert_eq!(&bytes[wait_end..], tail);
    for end in offset..bytes.len() {
        assert_eq!(
            w::Task::decode(&limits, &mut Reader::new(&bytes[..end])).expect_err("truncated refusal").reason,
            skein_codec::Reason::Short
        );
    }
    for tag in [0, 1, 2, 11, 12] {
        let mut invalid = bytes.clone();
        invalid[offset + tag] = 255;
        assert_eq!(
            w::Task::decode(&limits, &mut Reader::new(&invalid)).expect_err("unknown nested tag").reason,
            skein_codec::Reason::Tag
        );
    }
    // Bound validation still applies before a refusal-bearing document is admitted.
    let smaller = w::Limits { task_lineage: 0, ..limits };
    assert_eq!(
        w::Task::decode(&smaller, &mut Reader::new(&bytes)).expect_err("receiver lineage bound").reason,
        skein_codec::Reason::Bound
    );
}
