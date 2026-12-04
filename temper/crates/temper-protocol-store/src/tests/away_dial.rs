//! The Away layouts are rewritten in place (temper/docs/design/protocol/store-versions.md, 1).
use super::{
    dev_layouts::DEV,
    fixtures::{self, layouts},
};
use crate::{jobs, keys, records};
use jig_protocol_store::{JobAnswer, JobPage, JobRefusal, JobRoom, JobRow, JobWrite};
use skein_codec::schema::{self, Shape};
use skein_lib::{List, Writer};
use temper_engine_domain_forge_vocabulary::{Dial, DialPosition, Key, Stored};

pub(super) const JOB: &str = "away-dial";

pub(super) const fn previous_type(ty: jig_protocol_store::ValueType) -> jig_protocol_store::ValueType {
    if ty.number == 33 { jig_protocol_store::ValueType { variant: Some("away"), ..ty } } else { ty }
}

const OLD_AWAY: &str =
    "record Away { party: u64 project: u32 since: u64 until: option u64 landed: u64 off: option u64 main: u64 = 0 }";

fn previous_binary_text() -> Box<str> {
    layouts::BINARY
        .replace("record Dial { party: u64 project: u32 position: ReachDial }", OLD_AWAY)
        .replace("dial was away: Dial,", "away: Away,")
        .into_boxed_str()
}

pub(super) fn away_row(text: &str, party: u64, project: u32, until: Option<u64>, off: Option<u64>) -> JobRow {
    let schema = schema::parse(text.as_bytes()).unwrap();
    let away = schema.root(b"Row", Some(b"away")).unwrap().variant.unwrap();
    let Shape::Enum { first, .. } = schema.declaration(schema.find(b"Value").unwrap()).shape else {
        panic!("Value enum")
    };
    let tag = u8::try_from(away.index().checked_sub(first.index()).unwrap()).unwrap();
    let main = text.contains(OLD_AWAY);
    let mut bytes = 33_usize; // version, variant, required fields and option tags
    for present in [until.is_some(), off.is_some(), main] {
        if present {
            bytes = bytes.checked_add(8).unwrap();
        }
    }
    let mut writer = Writer::new(bytes);
    writer.put(&schema.version().to_be_bytes()).unwrap();
    writer.put(&[tag]).unwrap();
    writer.put(&party.to_be_bytes()).unwrap();
    writer.put(&project.to_be_bytes()).unwrap();
    writer.put(&123_u64.to_be_bytes()).unwrap(); // since
    option(&mut writer, until);
    writer.put(&99_u64.to_be_bytes()).unwrap(); // landed
    option(&mut writer, off);
    // Dev's text predates the main count.
    if main {
        writer.put(&77_u64.to_be_bytes()).unwrap();
    }
    let key = keys::encode(&Key::Dial { party, project }, u32::MAX).unwrap();
    JobRow { key, value: writer.finish() }
}

fn option(writer: &mut Writer, value: Option<u64>) {
    writer.put(&[u8::from(value.is_some())]).unwrap();
    if let Some(value) = value {
        writer.put(&value.to_be_bytes()).unwrap();
    }
}

fn convert(input: &JobPage) -> Result<JobAnswer, JobRefusal> {
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    jobs::page(JOB, input, &jobs::Present::default(), &bounds)
}

#[test]
fn away_dial_rewrites_dev_and_previous_binary_rows_at_the_same_key() {
    let bounds = crate::bounds(&fixtures::LIMITS, fixtures::LIMITS.client.op_bytes).unwrap();
    let previous = previous_binary_text();
    let cases = [
        (7, 9, None, None, DialPosition::HandsOff),
        (7, 10, Some(0), None, DialPosition::AsSet),
        (8, 2, Some(u64::MAX), None, DialPosition::AsSet),
        (8, 3, None, Some(123), DialPosition::AsSet),
        (8, 4, Some(900), Some(123), DialPosition::AsSet),
    ];
    for text in [DEV, previous.as_ref()] {
        let mut rows = List::with_capacity(u32::try_from(cases.len()).unwrap());
        for (party, project, until, off, _) in cases {
            rows.push(away_row(text, party, project, until, off)).unwrap();
        }
        let mut input = JobPage {
            rows: rows.into_boxed(),
            end: true,
            layout: Some(layouts::layout(text, "away")),
            room: JobRoom { writes: 16, bytes: 4096 },
        };
        let answer = convert(&input).unwrap();
        assert_eq!(answer.through, None);
        assert_eq!(&*answer.counts, &[1]);
        assert_eq!(answer.writes.len(), cases.len());
        for ((write, old), (party, project, _, _, position)) in answer.writes.iter().zip(&input.rows).zip(cases) {
            let JobWrite::Put { key, value } = write else { panic!("same-key rewrite") };
            assert_eq!(key, &old.key);
            assert_eq!(records::row(key, value, &bounds), Ok(Stored::Dial(Dial { party, project, position })));
        }
        let bad = &mut input.rows[1];
        bad.value = bad.value[..bad.value.len().checked_sub(1).unwrap()].into();
        let key = bad.key.clone();
        assert_eq!(convert(&input).unwrap_err().key, Some(key));
    }
}

#[test]
fn away_dial_pages_count_only_the_rows_that_fit() {
    let mut input = JobPage {
        rows: Box::new([away_row(DEV, 1, 2, None, Some(123)), away_row(DEV, 1, 3, None, None)]),
        end: true,
        layout: Some(layouts::layout(DEV, "away")),
        room: JobRoom { writes: 16, bytes: 4096 },
    };
    let full = convert(&input).unwrap();
    let one = full.writes[0].bytes();
    for room in [JobRoom { writes: 1, bytes: 4096 }, JobRoom { writes: 16, bytes: one }] {
        input.room = room;
        let answer = convert(&input).unwrap();
        assert_eq!(answer.writes.len(), 1);
        assert_eq!(answer.through.as_ref(), Some(&input.rows[0].key));
        assert_eq!(&*answer.counts, &[0]);
    }
    input.room = JobRoom { writes: 1, bytes: one - 1 };
    assert_eq!(convert(&input).unwrap_err().key.as_ref(), Some(&input.rows[0].key));
}
