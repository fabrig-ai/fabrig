//! Tables for each area of the judgement (temper/docs/design/domain/forge/attention.md, 6).
#![expect(clippy::disallowed_methods, reason = "ordinary table fixtures build and inspect bounded tables")]
#![expect(clippy::disallowed_types, reason = "ordinary table fixtures collect named rows")]
#![expect(clippy::disallowed_macros, reason = "ordinary table fixtures use bounded vectors")]
mod drift;
use super::record::set_name;
use super::*;
use alloc::{vec, vec::Vec};
use temper_client_protocol_wire::v1::Record;

fn item(subject: Subject, words: &[u8], class: Class) -> Item {
    Item { subject, words: words.into(), class, act: None }
}
fn own(kind: Kind, class: Class) -> Item {
    item(Subject::Kind(kind), b"", class)
}
fn set(number: u8, patterns: &[&[u8]]) -> PathSet {
    PathSet { number, name: b"core".as_slice().into(), patterns: patterns.iter().map(|p| Box::from(*p)).collect() }
}
fn table(items: &[Item], sets: &[PathSet]) -> Classes {
    Classes { items: items.into(), sets: sets.into() }
}
fn ask(paths: &[Box<[u8]>]) -> Ask<'_> {
    Ask { kind: Kind::Wording, paths, under: 0, dial: Dial::AsSet, always: false }
}

#[test]
fn check_names_the_first_fault() {
    let base = own(Kind::Wording, Class::Ask);
    let core = set(1, &[b"src/**"]);
    let mut rows = vec![
        ("empty", Classes::default(), Ok(())),
        ("stock", Classes::stock(), Ok(())),
        ("findings", table(&[own(Kind::Findings, Class::Ask)], &[]), Ok(())),
        ("items", table(&vec![base.clone(); ITEMS + 1], &[]), Err(Refusal::Items)),
        ("sets", table(&[], &vec![core.clone(); SETS + 1]), Err(Refusal::Sets)),
        ("fixed", table(&[own(Kind::Money, Class::Ask)], &[]), Err(Refusal::Fixed { item: 1 })),
        ("wait", table(&[own(Kind::Wording, Class::Wait)], &[]), Err(Refusal::Wait { item: 1 })),
        (
            "words",
            table(&[item(Subject::Kind(Kind::Wording), &[b'a'; WORDS_BYTES + 1], Class::Ask)], &[]),
            Err(Refusal::Words { item: 1 }),
        ),
        ("no set", table(&[item(Subject::Set(1), b"", Class::Ask)], &[]), Err(Refusal::NoSet { item: 1 })),
        ("twice", table(&[base.clone(), base.clone()], &[]), Err(Refusal::Twice { item: 2 })),
        ("zero number", table(&[], &[set(0, &[b"a"])]), Err(Refusal::Number { set: 1 })),
        ("large number", table(&[], &[set(7, &[b"a"])]), Err(Refusal::Number { set: 1 })),
        ("repeated number", table(&[], &[core.clone(), core.clone()]), Err(Refusal::Number { set: 2 })),
        ("no patterns", table(&[], &[set(1, &[])]), Err(Refusal::Patterns { set: 1 })),
        ("many patterns", table(&[], &[set(1, &[b"a".as_slice(); PATTERNS + 1])]), Err(Refusal::Patterns { set: 1 })),
        ("empty pattern", table(&[], &[set(1, &[b""])]), Err(Refusal::Pattern { set: 1, pattern: 1 })),
        (
            "long pattern",
            table(&[], &[set(1, &[&[b'a'; PATTERN_BYTES + 1]])]),
            Err(Refusal::Pattern { set: 1, pattern: 1 }),
        ),
        ("bad pattern", table(&[], &[set(1, &[b"a/**b"])]), Err(Refusal::Pattern { set: 1, pattern: 1 })),
        (
            "fixed before wait and words",
            table(&[item(Subject::Kind(Kind::Money), &[b'a'; 121], Class::Wait)], &[]),
            Err(Refusal::Fixed { item: 1 }),
        ),
        (
            "first item before later fixed",
            table(&[own(Kind::Wording, Class::Wait), own(Kind::Money, Class::Decide)], &[]),
            Err(Refusal::Wait { item: 1 }),
        ),
        (
            "item before bad set",
            table(&[own(Kind::Wording, Class::Wait)], &[set(0, &[])]),
            Err(Refusal::Wait { item: 1 }),
        ),
        (
            "worded duplicates permitted",
            table(&vec![item(Subject::Kind(Kind::Wording), b"narrow", Class::Ask); 2], &[]),
            Ok(()),
        ),
    ];
    for (name, bytes) in [("empty name", Box::<[u8]>::default()), ("long name", Box::from([b'a'; NAME_BYTES + 1]))] {
        let mut bad = core.clone();
        bad.name = bytes;
        rows.push((name, table(&[], &[bad]), Err(Refusal::Name { set: 1 })));
    }
    for (name, classes, expected) in rows {
        assert_eq!(classes.check(), expected, "{name}");
    }
}

#[test]
fn patterns_prune_folders_without_matching_descendants() {
    for (pattern, folder, expected) in [
        (b"docs/*.md".as_slice(), b"docs".as_slice(), true),
        (b"docs/*.md", b"src", false),
        (b"docs/*.md", b"docs/a", false),
        (b"**/x", b"a", true),
        (b"**/x", b"a/b/c", true),
        (b"**/x", b"x", true),
        (b"a/**", b"a", true),
        (b"a/**", b"a/b", true),
        (b"a/b/c", b"a", true),
        (b"a/b/c", b"a/b", true),
        (b"a/b/c", b"a/c", false),
        (b"*/c", b"x", true),
        (b"*/c", b"x/c", false),
        (b"a/**/b/*.md", b"a/b", true),
        (b"a/**/b/*.md", b"a/x/b", true),
        (b"a/**/b/*.md", b"A/b", false),
        (b"a/b", b"", true),
        (b"a//b", b"", false),
    ] {
        assert_eq!(may_match_below(pattern, folder), expected, "{pattern:?} below {folder:?}");
    }
}

#[test]
fn patterns_match_segments() {
    for (name, pattern, path, formed, expected) in [
        ("literal", b"a/b".as_slice(), b"a/b".as_slice(), true, true),
        ("literal differs", b"a/b", b"a/c", true, false),
        ("star bytes", b"a*b", b"axyzb", true, true),
        ("star empty", b"a*b", b"ab", true, true),
        ("star stops at slash", b"a*b", b"ax/yb", true, false),
        ("stars backtrack", b"a*b*c", b"axbybzc", true, true),
        ("double start", b"**/a", b"x/y/a", true, true),
        ("double start empty", b"**/a", b"a", true, true),
        ("double middle", b"a/**/b", b"a/x/y/b", true, true),
        ("double middle empty", b"a/**/b", b"a/b", true, true),
        ("double end", b"a/**", b"a/x/y", true, true),
        ("double end empty", b"a/**", b"a", true, true),
        ("header exact", b"include/vsr.h", b"include/vsr.h", true, true),
        ("header extension", b"include/vsr.h", b"include/vsr.hh", true, false),
        ("protocol extension", b"src/protocol.*", b"src/protocol.c", true, true),
        ("protocol directory", b"src/protocol.*", b"src/protocol/x.c", true, false),
        ("protocol docs root", b"docs/protocol/**", b"docs/protocol", true, true),
        ("protocol docs descendants", b"docs/protocol/**", b"docs/protocol/a/b.md", true, true),
        ("double alone empty", b"**", b"", true, true),
        ("empty", b"", b"", false, false),
        ("empty segment", b"a//b", b"a//b", false, false),
        ("leading slash", b"/a", b"/a", false, false),
        ("trailing slash", b"a/", b"a/", false, false),
        ("embedded double", b"a**b", b"ab", false, false),
        ("triple", b"***", b"abc", false, false),
    ] {
        assert_eq!(well_formed(pattern), formed, "{name}: formed");
        assert_eq!(matches(pattern, path), expected, "{name}: matches");
    }
}

#[test]
fn stock_and_records_follow_the_way() {
    use temper_client_protocol_wire::v1;
    for classes in [
        Classes::default(),
        Classes::stock(),
        largest(),
        table(&[item(Subject::Set(6), b"keep the wire format", Class::Ask)], &[set(6, &[b"src/**", b"docs/*.md"])]),
    ] {
        assert_eq!(classes.check(), Ok(()));
        let record = classes_record(&classes).unwrap();
        assert_eq!(classes_from(&record), classes);
        let mut writer =
            skein_lib::Writer::new(usize::try_from(record.measure(&v1::CEILINGS).expect("within ceilings")).unwrap());
        record.write(&v1::CEILINGS, &mut writer).unwrap();
        assert_eq!(
            v1::ProjectClasses::decode(&v1::CEILINGS, &mut skein_lib::Reader::new(&writer.finish())).unwrap(),
            record
        );
    }
    for subject in Kind::ALL.map(Subject::Kind).into_iter().chain([Subject::Set(6)]) {
        let record = subject_record(subject);
        assert_eq!(subject_from(&record), subject);
        assert_eq!(subject_record(subject_from(&record)), record);
    }
    for (reason, good) in [
        (Reason::Kind, true),
        (Reason::Set { number: 1, name: None }, true),
        (Reason::Set { number: 6, name: None }, true),
        (Reason::Always, true),
        (Reason::Set { number: 0, name: None }, false),
        (Reason::Set { number: 7, name: None }, false),
    ] {
        let reach = Reach {
            kind: Kind::Findings,
            class: Class::MustAsk,
            reason,
            under: 20,
            sets: 63,
            matched: 33,
            dial: Dial::HandsOff,
            words: None,
        };
        for dial in [Dial::HandsOn, Dial::AsSet, Dial::HandsOff] {
            let reach = Reach { dial, ..reach };
            assert_eq!(reach_from(&reach_record(&reach)), good.then_some(reach));
        }
    }

    let expected = [
        own(Kind::Wording, Class::Decide),
        own(Kind::Retry, Class::Decide),
        own(Kind::Tests, Class::Decide),
        own(Kind::Implementation, Class::Ask),
        own(Kind::Dependency, Class::Ask),
        own(Kind::Departure, Class::Ask),
        own(Kind::Findings, Class::Ask),
        Item {
            act: Some(Act::Repair),
            ..item(Subject::Kind(Kind::Findings), b"routine repairs after landing", Class::Decide)
        },
        item(
            Subject::Kind(Kind::Implementation),
            b"a product choice: what a person sees, reads or can do",
            Class::MustAsk,
        ),
        item(
            Subject::Kind(Kind::Departure),
            b"a departure that changes what a person sees, reads or can do",
            Class::MustAsk,
        ),
    ];
    let classes = Classes::stock();
    assert_eq!(classes.items.as_ref(), expected.as_slice());
    assert!(classes.sets.is_empty());
    let names: [&[u8]; 11] = [
        b"wording",
        b"retry",
        b"implementation",
        b"tests",
        b"dependency",
        b"departure",
        b"money",
        b"irreversible",
        b"rules",
        b"other",
        b"findings",
    ];
    assert_eq!(Kind::ALL.len(), 11);
    assert_eq!(Kind::ALL.last(), Some(&Kind::Findings));
    assert!(!Kind::Findings.fixed());
    for (kind, name) in Kind::ALL.into_iter().zip(names) {
        assert_eq!(kind.name(), name);
        assert_eq!(Kind::named(name), Some(kind));
    }
    assert_eq!(Kind::named(b"unknown"), None);
    assert_eq!([Class::Decide, Class::Ask, Class::MustAsk, Class::Wait].map(Class::strictness), [0, 1, 2, 3]);
}

#[test]
fn product_choices_and_visible_departures_ask_whatever_the_dial() {
    let classes = Classes::stock();
    for (kind, under) in [(Kind::Implementation, 9), (Kind::Departure, 10)] {
        let narrowed = judge(&classes, &Ask { kind, under, dial: Dial::HandsOff, ..ask(&[]) });
        assert_eq!(narrowed.class, Class::MustAsk, "{kind:?} under item {under}");
        assert!(!narrowed.decided());
        let plain = judge(&classes, &Ask { kind, dial: Dial::HandsOff, ..ask(&[]) });
        assert_eq!(plain.class, Class::Ask, "{kind:?} under no item keeps its own class");
    }
}

#[test]
fn routine_repairs_decide_only_under_the_stock_item() {
    let classes = Classes::stock();
    let repair = judge(&classes, &Ask { kind: Kind::Findings, under: 8, ..ask(&[]) });
    let wording = judge(&classes, &ask(&[]));
    assert_eq!(repair.class, wording.class);
    assert!(repair.decided());
    assert_eq!(repair.under, 8);
    assert_eq!(repair.words.as_ref().map(skein_lib::Name::as_bytes), Some(b"routine repairs after landing".as_slice()));
    for under in [0, 7] {
        // Item 7 has no words.
        let other = judge(&classes, &Ask { kind: Kind::Findings, under, ..ask(&[]) });
        assert_eq!(other.class, Class::Ask);
        assert!(!other.decided());
        assert_eq!(other.under, 0);
        assert_eq!(other.words, None);
    }
    let approve = judge(&Classes::default(), &Ask { kind: Kind::Findings, under: 8, ..ask(&[]) });
    assert_eq!(approve.class, Class::MustAsk);
    assert!(!approve.decided());
    assert_eq!(approve.under, 0);
    assert_eq!(approve.words, None);
}

#[test]
fn stock_marks_only_the_routine_repair_item() {
    let classes = Classes::stock();
    assert_eq!(classes.acting(Act::Repair), 8);
    assert_eq!(classes.items[7].act, Some(Act::Repair));
    assert!(classes.items[..7].iter().all(|item| item.act.is_none()));
    assert_eq!(Classes::default().acting(Act::Repair), 0);
    let unmarked = table(&[own(Kind::Findings, Class::Ask)], &[]);
    assert_eq!(unmarked.acting(Act::Repair), 0);
}

#[test]
fn check_names_wrong_subject_and_duplicate_act() {
    let findings = own(Kind::Findings, Class::Ask);
    let routine = Item { act: Some(Act::Repair), ..item(Subject::Kind(Kind::Findings), b"routine", Class::Decide) };
    for (classes, expected) in [
        (table(&[findings.clone(), routine.clone()], &[]), Ok(())),
        (table(&[Item { act: Some(Act::Repair), ..findings.clone() }], &[]), Ok(())),
        (
            table(&[findings.clone(), Item { subject: Subject::Kind(Kind::Wording), ..routine.clone() }], &[]),
            Err(Refusal::ActSubject { item: 2 }),
        ),
        (
            table(&[Item { subject: Subject::Set(1), ..routine.clone() }], &[set(1, &[b"src/**"])]),
            Err(Refusal::ActSubject { item: 1 }),
        ),
        (
            table(&[findings, routine.clone(), Item { words: b"other".as_slice().into(), ..routine }], &[]),
            Err(Refusal::ActTwice { item: 3 }),
        ),
    ] {
        assert_eq!(classes.check(), expected);
    }
}

#[test]
fn a_reach_records_all_the_bytes_a_worded_item_admits() {
    let words = [u8::MAX; WORDS_BYTES]; // Words have a byte bound, not a name grammar.
    let classes = table(&[item(Subject::Kind(Kind::Wording), &words, Class::Decide)], &[]);
    assert_eq!(classes.check(), Ok(()));
    let reach = judge(&classes, &Ask { under: 1, ..ask(&[]) });
    assert_eq!(reach.words.as_ref().map(skein_lib::Name::as_bytes), Some(words.as_slice()));
    let mut record = reach_record(&reach);
    assert_eq!(record.words.as_ref(), words);
    assert_eq!(reach_from(&record), Some(reach));
    record.words = Box::default();
    assert_eq!(reach_from(&record), Some(Reach { words: None, ..reach }));
}

#[test]
fn a_reach_round_trips_its_set_name_or_defaults_to_none() {
    use temper_client_protocol_wire::v1;
    for (spelling, name) in [
        (b"schemas".as_slice(), skein_lib::Name::new(b"schemas", skein_lib::Grammar::LowercaseDigitsHyphen)),
        (b"".as_slice(), None),
        (b"9-schemas".as_slice(), None),
        (b"Bad name".as_slice(), None),
    ] {
        let reach = Reach {
            kind: Kind::Tests,
            class: Class::MustAsk,
            reason: Reason::Set { number: 2, name },
            under: 0,
            sets: 2,
            matched: 1,
            dial: Dial::HandsOff,
            words: None,
        };
        for dial in [Dial::HandsOn, Dial::AsSet, Dial::HandsOff] {
            let reach = Reach { dial, ..reach };
            let mut record = reach_record(&reach);
            assert_eq!(reach_from(&record), Some(reach));
            record.reason = v1::ReachReason::Set(v1::ReachSet { number: 2, name: spelling.into() });
            let mut writer = skein_lib::Writer::new(usize::try_from(record.measure(&v1::CEILINGS).unwrap()).unwrap());
            record.write(&v1::CEILINGS, &mut writer).unwrap();
            let decoded = v1::Reach::decode(&v1::CEILINGS, &mut skein_lib::Reader::new(&writer.finish())).unwrap();
            assert_eq!(reach_from(&decoded), Some(reach), "{spelling:?}");
        }
    }
}

#[test]
fn judgement_uses_the_strictest_subject() {
    assert_eq!(Dial::default(), Dial::AsSet);
    let paths: Box<[Box<[u8]>]> = [Box::from(b"src/a".as_slice())].into();
    let base = ask(&paths);
    let sets = [set(4, &[b"src/**", b"include/**"]), set(2, &[b"src/*"])];
    let kinds = table(&[own(Kind::Wording, Class::Decide)], &[]);
    let mut rows = Vec::new();
    // Expected: class, reason, under, touched sets, matched patterns, decided.
    for class in [Class::Decide, Class::Ask, Class::MustAsk] {
        for dial in [Dial::HandsOn, Dial::AsSet, Dial::HandsOff] {
            rows.push((
                "kind class and dial",
                table(&[own(Kind::Wording, class)], &[]),
                Ask { dial, ..base },
                (
                    class,
                    Reason::Kind,
                    0,
                    0,
                    0,
                    (class == Class::Decide && dial != Dial::HandsOn)
                        || (class == Class::Ask && dial == Dial::HandsOff),
                ),
            ));
        }
    }
    for kind in [Kind::Money, Kind::Irreversible, Kind::Rules, Kind::Other] {
        for dial in [Dial::HandsOn, Dial::AsSet, Dial::HandsOff] {
            rows.push((
                "fixed ignores unchecked item",
                table(&[own(kind, Class::Decide)], &sets),
                Ask { kind, dial, ..base },
                (Class::Wait, Reason::Kind, 0, 10, 0, false),
            ));
        }
    }
    for dial in [Dial::HandsOn, Dial::AsSet, Dial::HandsOff] {
        rows.push((
            "findings stock",
            Classes::stock(),
            Ask { kind: Kind::Findings, paths: &[], dial, ..base },
            (Class::Ask, Reason::Kind, 0, 0, 0, dial == Dial::HandsOff),
        ));
    }
    rows.extend([
        ("missing kind", Classes::default(), base, (Class::MustAsk, Reason::Kind, 0, 0, 0, false)),
        (
            "set stricter",
            table(&kinds.items, &sets[..1]),
            base,
            (Class::MustAsk, Reason::Set { number: 4, name: set_name(b"core") }, 0, 8, 1, false),
        ),
        (
            "several matched patterns",
            table(&kinds.items, &[set(4, &[b"other/**", b"src/**", b"src/*"])]),
            base,
            (Class::MustAsk, Reason::Set { number: 4, name: set_name(b"core") }, 0, 8, 6, false),
        ),
        (
            "worded set asks",
            table(&[own(Kind::Wording, Class::Decide), item(Subject::Set(4), b"safe", Class::Ask)], &sets[..1]),
            Ask { under: 2, ..base },
            (Class::Ask, Reason::Set { number: 4, name: set_name(b"core") }, 2, 8, 1, false),
        ),
        (
            "set tie lowest number",
            table(&kinds.items, &sets),
            base,
            (Class::MustAsk, Reason::Set { number: 2, name: set_name(b"core") }, 0, 10, 1, false),
        ),
        ("kind wins tie", table(&[], &sets), base, (Class::MustAsk, Reason::Kind, 0, 10, 0, false)),
        (
            "set less strict",
            table(&[own(Kind::Wording, Class::Ask), item(Subject::Set(4), b"", Class::Decide)], &sets[..1]),
            base,
            (Class::Ask, Reason::Kind, 0, 8, 0, false),
        ),
        (
            "worded kind",
            table(
                &[own(Kind::Wording, Class::MustAsk), item(Subject::Kind(Kind::Wording), b"safe", Class::Decide)],
                &[],
            ),
            Ask { under: 2, ..base },
            (Class::Decide, Reason::Kind, 2, 0, 0, true),
        ),
        (
            "worded set",
            table(&[own(Kind::Wording, Class::Decide), item(Subject::Set(4), b"safe", Class::Decide)], &sets[..1]),
            Ask { under: 2, ..base },
            (Class::Decide, Reason::Kind, 2, 8, 0, true),
        ),
        ("under own ignored", kinds.clone(), Ask { under: 1, ..base }, (Class::Decide, Reason::Kind, 0, 0, 0, true)),
        (
            "under other kind ignored",
            table(&[own(Kind::Wording, Class::Decide), item(Subject::Kind(Kind::Retry), b"safe", Class::MustAsk)], &[]),
            Ask { under: 2, ..base },
            (Class::Decide, Reason::Kind, 0, 0, 0, true),
        ),
        (
            "under untouched set ignored",
            table(
                &[own(Kind::Wording, Class::Decide), item(Subject::Set(4), b"safe", Class::Decide)],
                &[set(4, &[b"other/**"])],
            ),
            Ask { under: 2, ..base },
            (Class::Decide, Reason::Kind, 0, 0, 0, true),
        ),
        (
            "under past end ignored",
            kinds.clone(),
            Ask { under: 255, ..base },
            (Class::Decide, Reason::Kind, 0, 0, 0, true),
        ),
        (
            "always lifts decide",
            kinds.clone(),
            Ask { always: true, ..base },
            (Class::MustAsk, Reason::Always, 0, 0, 0, false),
        ),
        (
            "always lifts ask",
            table(&[own(Kind::Wording, Class::Ask)], &[]),
            Ask { always: true, dial: Dial::HandsOff, ..base },
            (Class::MustAsk, Reason::Always, 0, 0, 0, false),
        ),
        (
            "always fixed",
            kinds.clone(),
            Ask { kind: Kind::Money, always: true, ..base },
            (Class::Wait, Reason::Kind, 0, 0, 0, false),
        ),
        (
            "always existing set",
            table(&kinds.items, &sets[..1]),
            Ask { always: true, ..base },
            (Class::MustAsk, Reason::Set { number: 4, name: set_name(b"core") }, 0, 8, 1, false),
        ),
        (
            "first own item on unchecked table",
            table(&[own(Kind::Wording, Class::Ask), own(Kind::Wording, Class::Decide)], &[]),
            base,
            (Class::Ask, Reason::Kind, 0, 0, 0, false),
        ),
    ]);
    for (name, classes, ask, (class, reason, under, sets, matched, decided)) in rows {
        let reach = judge(&classes, &ask);
        let words = if under == 0 { None } else { skein_lib::Name::from_checked(b"safe") };
        assert_eq!(
            reach,
            Reach { kind: ask.kind, class, reason, under, sets, matched, dial: ask.dial, words },
            "{name}"
        );
        assert_eq!(reach.decided(), decided, "{name}: decision");
    }
}
