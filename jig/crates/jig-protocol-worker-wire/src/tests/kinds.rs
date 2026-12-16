//! The schema owns numbers, directions and records (protocol/channel/wires.md, 4).
use crate::{KINDS, Kind};
use skein_channel::Direction;
use skein_codec::schema::{Shape, VariantIx};

#[test]
fn prepared_tables_equal_the_separate_schema_and_statement() {
    let limits = super::fixtures::LIMITS;
    let prepared = skein_codec::schema::prepare(&crate::TEXTS);
    let (schema, spoken) = crate::schema_and_spoken(&limits, &prepared).expect("prepared tables");
    assert_eq!(crate::schema_and_spoken(&limits, &[]), Ok((schema.clone(), spoken.clone())));
    assert_eq!(schema, crate::schema(&limits).expect("separate schema"));
    assert_eq!(spoken, crate::spoken(&[]));
}

#[test]
fn prepared_texts_do_not_skip_kind_bounds() {
    let prepared = skein_codec::schema::prepare(&crate::TEXTS);
    let limits = crate::v22::Limits { turn_body: u32::MAX, ..super::fixtures::LIMITS };
    for schemas in [&[][..], &*prepared] {
        assert_eq!(crate::schema_and_spoken(&limits, schemas).err(), Some(crate::Overflow::Body));
    }
}

fn record(kind: Kind) -> &'static [u8] {
    match kind {
        Kind::Part => b"Part",
        Kind::Guides => b"Guides",
        Kind::PartKept => b"PartKept",
        Kind::PartBusy => b"PartBusy",
        Kind::Output => b"Output",
        Kind::OutputKept => b"OutputKept",
        Kind::OutputBusy => b"OutputBusy",
        Kind::Pause => b"Pause",
        Kind::Paused => b"Paused",
        Kind::Ask => b"Ask",
        Kind::Asked => b"Asked",
        Kind::Restarting => b"Restarting",
        Kind::Figures => b"Figures",
        Kind::Hello => b"Hello",
        Kind::Turn => b"Turn",
        Kind::Call => b"Call",
        Kind::Model => b"Model",
        Kind::ModelGiven => b"ModelGiven",
        Kind::Answer => b"Answer",
        Kind::Fact => b"Fact",
        Kind::Unauthorized => b"Unauthorized",
        Kind::Usage => b"Usage",
        Kind::UsageRead => b"UsageRead",
        Kind::ReadUsage => b"ReadUsage",
        Kind::Limited => b"Limited",
        Kind::AccountRefused => b"AccountRefused",
        Kind::Logins => b"Logins",
        Kind::SignedOut => b"SignedOut",
        Kind::ListRead => b"ListRead",
        Kind::Draining => b"Draining",
        Kind::JobAnswer => b"JobAnswer",
        Kind::Assignment => b"Assignment",
        Kind::Message => b"Inbound",
        Kind::Relayed => b"Relayed",
        Kind::TurnKept => b"TurnKept",
        Kind::TurnBusy => b"TurnBusy",
        Kind::Acknowledge => b"Acknowledge",
        Kind::Cancel => b"Cancel",
        Kind::Grant => b"Granted",
        Kind::Sources => b"Sources",
        Kind::Check => b"Check",
        Kind::SignOut => b"SignOut",
        Kind::Job => b"Job",
        Kind::ReadList => b"ReadList",
    }
}

#[test]
fn kinds_follow_every_schema_variant() {
    let schema = skein_codec::schema::parse(crate::SCHEMA.as_bytes()).expect("current schema");
    let mut seen = 0;
    for (name, base, direction) in [
        (b"FromWorker".as_slice(), 0x0100_u16, Direction::FromInitiator),
        (b"FromEngine".as_slice(), 0x0180_u16, Direction::FromResponder),
    ] {
        let at = schema.find(name).expect("kinds enumeration");
        let Shape::Enum { first, count } = schema.declaration(at).shape else { panic!("kinds are an enumeration") };
        for tag in 0..count {
            let variant = schema.variant(VariantIx::new(first.index().checked_add(tag).expect("bounded variants")));
            let number = base.checked_add(u16::try_from(tag).expect("variant tag fits")).expect("kind fits");
            let mut rule = None;
            for candidate in KINDS {
                if candidate.kind == number {
                    assert!(rule.is_none(), "one rule per kind");
                    rule = Some(candidate);
                }
            }
            let rule = rule.expect("each variant has a rule");
            assert_eq!(rule.direction, direction, "{number:#06x}");
            let declaration = schema.declaration(variant.record.expect("each kind holds a record"));
            assert_eq!(schema.spelled(declaration.name), record(rule.body), "{number:#06x}");
            seen += 1;
        }
    }
    assert_eq!(seen, KINDS.len(), "every rule has a variant");
}

#[test]
fn guides_round_trip_with_an_independent_byte_bound() {
    use crate::{Record, v22};
    use skein_lib::Reader;
    let limits = v22::Limits { ask_bytes_bytes: 1, ..v22::CEILINGS };
    let guide_limits = crate::sizes::guides(&limits);
    let record = v22::Guides { task: 7, attempt: 2, bytes: v22::AskBytes { bytes: Box::from([1, 2, 3, 4]) } };
    let bytes = record.encode(&guide_limits).unwrap();
    assert_eq!(v22::Guides::decode(&guide_limits, &mut Reader::new(&bytes)).unwrap(), record);
    assert!(record.measure(&limits).is_err(), "the ask-answer bound would be too small");
}
