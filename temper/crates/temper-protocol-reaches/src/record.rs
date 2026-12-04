//! The table and reach records (temper/docs/design/protocol/configuration/settings-kinds.md, 1).
use crate::{
    Act, Class, Classes, ITEMS, Item, Kind, NAME_BYTES, PATTERN_BYTES, PATTERNS, PathSet, Reach, SETS, Subject,
    WORDS_BYTES, generated::client_wire as maps,
};
use alloc::boxed::Box;
use skein_lib::{Grammar, List, Name, bytes};
use temper_client_protocol_wire::v1;
use v1::Record;

/// Every record decodes to a table; `Classes::check` judges it.
#[must_use]
pub fn classes_from(record: &v1::ProjectClasses) -> Classes {
    maps::project_classes_to_domain(record.clone())
}

/// None where the table passes a record's bound.
#[must_use]
pub fn classes_record(classes: &Classes) -> Option<v1::ProjectClasses> {
    let record = maps::project_classes_to_record(classes).ok()?;
    record.measure(&v1::CEILINGS).ok()?;
    Some(record)
}

#[must_use]
pub fn subject_from(record: &v1::ClassSubject) -> Subject {
    match record {
        v1::ClassSubject::Kind(held) => Subject::Kind(maps::reach_kind_to_domain(held.kind.clone())),
        v1::ClassSubject::Set(held) => Subject::Set(held.number),
    }
}

#[must_use]
pub fn subject_record(subject: Subject) -> v1::ClassSubject {
    match subject {
        Subject::Kind(kind) => v1::ClassSubject::Kind(v1::ReachKindOf { kind: maps::reach_kind_to_record(&kind) }),
        Subject::Set(number) => v1::ClassSubject::Set(v1::ReachSet { number, name: Box::default() }),
    }
}

/// A stored subject carries only a number, even when its payload also serves a reach.
#[must_use]
pub fn class_subject_to_record(subject: &Subject) -> v1::ClassSubject {
    subject_record(*subject)
}

#[must_use]
#[expect(clippy::needless_pass_by_value, reason = "generated maps move their decoded input")]
pub fn class_subject_to_domain(record: v1::ClassSubject) -> Subject {
    subject_from(&record)
}

/// None for a reason naming set 0 or a set past `SETS`.
#[must_use]
pub fn reach_from(record: &v1::Reach) -> Option<Reach> {
    if let v1::ReachReason::Set(set) = &record.reason
        && (set.number == 0 || usize::from(set.number) > SETS)
    {
        return None;
    }
    Some(maps::reach_to_domain(record.clone()))
}

#[must_use]
pub fn reach_record(reach: &Reach) -> v1::Reach {
    maps::reach_to_record(reach)
}

/// The wire and store share the same empty default for an item's words.
#[must_use]
pub fn reach_words_to_record(value: &Option<Name<WORDS_BYTES>>) -> Box<[u8]> {
    match value {
        Some(words) => bytes::copy_of(words.as_bytes()),
        None => Box::default(),
    }
}

#[must_use]
#[expect(clippy::needless_pass_by_value, reason = "the generated maps move decoded fields")]
pub fn reach_words_to_domain(value: Box<[u8]>) -> Option<Name<WORDS_BYTES>> {
    if value.is_empty() { None } else { Name::from_checked(&value) }
}

/// A reach names a set as `.temper/ways.toml` does.
pub(crate) fn set_name(value: &[u8]) -> Option<Name<32>> {
    if !value.first()?.is_ascii_lowercase() {
        return None;
    }
    Name::new(value, Grammar::LowercaseDigitsHyphen)
}

/// The wire and store share the same spelling and empty default.
#[must_use]
pub fn set_name_to_record(value: &Option<Name<32>>) -> Box<[u8]> {
    match value {
        Some(name) => bytes::copy_of(name.as_bytes()),
        None => Box::default(),
    }
}

#[must_use]
#[expect(clippy::needless_pass_by_value, reason = "the generated maps move decoded fields")]
pub fn set_name_to_domain(value: Box<[u8]>) -> Option<Name<32>> {
    set_name(&value)
}

/// A checked table full at every record bound.
#[must_use]
pub fn largest() -> Classes {
    let mut items = List::with_capacity(u32::try_from(ITEMS).expect("fixed item bound"));
    for index in 0..ITEMS {
        let (subject, act) = if index == 0 {
            (Subject::Kind(Kind::Findings), Some(Act::Repair))
        } else {
            (Subject::Set(u8::try_from(SETS).expect("fixed set bound")), None)
        };
        items
            .push(Item { subject, words: Box::new([u8::MAX; WORDS_BYTES]), class: Class::MustAsk, act })
            .expect("bounded items");
    }
    let mut sets = List::with_capacity(u32::try_from(SETS).expect("fixed set bound"));
    for number in 1..=SETS {
        let mut patterns = List::with_capacity(u32::try_from(PATTERNS).expect("fixed pattern bound"));
        for _ in 0..PATTERNS {
            patterns.push(Box::<[u8]>::from([u8::MAX; PATTERN_BYTES])).expect("bounded patterns");
        }
        sets.push(PathSet {
            number: u8::try_from(number).expect("bounded set number"),
            name: Box::new([u8::MAX; NAME_BYTES]),
            patterns: patterns.into_boxed(),
        })
        .expect("bounded sets");
    }
    Classes { items: items.into_boxed(), sets: sets.into_boxed() }
}
