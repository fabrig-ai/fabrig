use crate::Owner;
use crate::phrases::{
    Form, Hole, HoleKind, HoleShape, Invalid, Language, Phrase, PhraseId, PhraseLimits, PhraseShape, Phrasebook,
    PluralClass, PluralRule, ReferenceSpan, Segment, SpanUnit, WallFormat,
};
use skein_lib::{Duration, Wall};

const ID: PhraseId = PhraseId { owner: Owner { number: 4 }, number: 1 };
const LIMITS: PhraseLimits =
    PhraseLimits { languages: 2, phrases: 2, holes: 6, segments: 60, text_bytes: 200, hole_bytes: 8 };
fn shape() -> Box<[PhraseShape]> {
    Box::new([PhraseShape {
        id: ID,
        holes: Box::new([
            HoleShape { kind: HoleKind::Number, bytes: 0 },
            HoleShape { kind: HoleKind::Name, bytes: 4 },
            HoleShape { kind: HoleKind::Amount, bytes: 0 },
            HoleShape { kind: HoleKind::Span, bytes: 0 },
            HoleShape { kind: HoleKind::Wall, bytes: 0 },
            HoleShape { kind: HoleKind::Reference, bytes: 8 },
        ]),
        plural: Some(0),
    }])
}
fn language(long: bool) -> Language {
    let forms = [PluralClass::One, PluralClass::Other].map(|class| {
        let prefix: &[u8] = if long {
            b"longer: "
        } else if class == PluralClass::One {
            b"one: "
        } else {
            b"many: "
        };
        let mut segments = skein_lib::List::with_capacity(13);
        segments.push(Segment::Text(prefix.into())).unwrap();
        let kinds =
            [HoleKind::Number, HoleKind::Name, HoleKind::Amount, HoleKind::Span, HoleKind::Wall, HoleKind::Reference];
        let indices = if long { [5, 4, 3, 2, 1, 0] } else { [0, 1, 2, 3, 4, 5] };
        for index in indices {
            segments.push(Segment::Hole { index, kind: kinds[usize::from(index)] }).unwrap();
            segments.push(Segment::Text(b" ".as_slice().into())).unwrap();
        }
        Form { class, segments: segments.into_boxed() }
    });
    Language {
        plural: PluralRule::English,
        span_unit: SpanUnit::Nanos,
        wall: WallFormat::Nanos,
        phrases: Box::new([Phrase { id: ID, forms: Box::new(forms) }]),
    }
}

#[test]
fn loading_refuses_missing_phrases_wrong_holes_and_incomplete_forms() {
    let mut missing = language(false);
    missing.phrases = Box::new([]);
    assert_eq!(Phrasebook::load(shape(), Box::new([missing]), &LIMITS).unwrap_err(), Invalid::Missing { id: ID });
    let mut wrong = language(false);
    wrong.phrases[0].forms[0].segments[1] = Segment::Hole { index: 0, kind: HoleKind::Amount };
    assert_eq!(Phrasebook::load(shape(), Box::new([wrong]), &LIMITS).unwrap_err(), Invalid::Holes { id: ID });
    let mut incomplete = language(false);
    incomplete.phrases[0].forms[0].class = PluralClass::Other;
    assert_eq!(Phrasebook::load(shape(), Box::new([incomplete]), &LIMITS).unwrap_err(), Invalid::Forms { id: ID });
    let mut duplicate = language(false);
    duplicate.phrases[0].forms[0].segments[1] = Segment::Hole { index: 1, kind: HoleKind::Name };
    assert_eq!(Phrasebook::load(shape(), Box::new([duplicate]), &LIMITS).unwrap_err(), Invalid::Holes { id: ID });
}

#[test]
fn a_language_with_a_foreign_phrase_is_refused_naming_it() {
    let foreign = PhraseId { owner: Owner { number: 4 }, number: 2 };
    let mut words = language(false);
    words.phrases[0].id = foreign;
    let shapes = shape();
    assert_eq!(words.phrases.len(), shapes.len());
    assert_eq!(Phrasebook::load(shapes, Box::new([words]), &LIMITS).unwrap_err(), Invalid::Unknown { id: foreign });
}

#[test]
fn duplicate_ids_are_refused_before_conflicting_holes_or_forms() {
    let smaller = PhraseId { owner: Owner { number: 3 }, number: 1 };
    let invalid = PhraseShape { id: smaller, holes: Box::new([]), plural: Some(9) };
    let shapes = Box::new([
        shape()[0].clone(),
        PhraseShape { id: ID, holes: Box::new([]), plural: Some(9) },
        invalid.clone(),
        invalid,
    ]);
    let limits = PhraseLimits { phrases: 4, ..LIMITS };
    assert_eq!(
        Phrasebook::load(shapes, Box::new([language(false)]), &limits).unwrap_err(),
        Invalid::Duplicate { id: smaller }
    );
    let mut words = language(false);
    words.phrases = Box::new([words.phrases[0].clone(), Phrase { id: ID, forms: Box::new([]) }]);
    assert_eq!(Phrasebook::load(shape(), Box::new([words]), &LIMITS).unwrap_err(), Invalid::Duplicate { id: ID });
}

#[test]
fn shared_declaration_order_and_independent_order_keep_every_id_bit() {
    let rows: [(PhraseId, &[u8]); 3] = [
        (PhraseId { owner: Owner { number: u32::MAX }, number: u16::MAX }, b"last"),
        (PhraseId { owner: Owner { number: 0 }, number: u16::MAX }, b"low"),
        (PhraseId { owner: Owner { number: u32::MAX }, number: 0 }, b"high"),
    ];
    let shapes = Box::new(rows.map(|(id, _)| PhraseShape { id, holes: Box::new([]), plural: None }));
    let phrases = rows.map(|(id, text)| Phrase {
        id,
        forms: Box::new([Form { class: PluralClass::Other, segments: Box::new([Segment::Text(text.into())]) }]),
    });
    let mut independent = phrases.clone();
    independent.rotate_left(1);
    let languages = [phrases, independent].map(|phrases| Language {
        plural: PluralRule::English,
        span_unit: SpanUnit::Seconds,
        wall: WallFormat::Seconds,
        phrases: Box::new(phrases),
    });
    let limits = PhraseLimits { phrases: 3, ..LIMITS };
    let book = Phrasebook::load(shapes, Box::new(languages), &limits).unwrap();
    for (id, text) in rows {
        assert_eq!(book.capacity(id), Some(u32::try_from(text.len()).unwrap()));
        for language in 0..2 {
            assert_eq!(book.say(language, id, &[]).unwrap().text.as_ref(), text);
        }
    }
    let absent = PhraseId { owner: Owner { number: u32::MAX }, number: 1 };
    assert_eq!(book.capacity(absent), None);
    assert_eq!(book.say(0, absent, &[]), Err(Invalid::Unknown { id: absent }));
}

#[test]
fn plural_selection_hole_values_and_longest_language_capacity_are_checked() {
    let book = Phrasebook::load(shape(), Box::new([language(false), language(true)]), &LIMITS).unwrap();
    let mut values = [
        Hole::Number(1),
        Hole::Name(b"name".as_slice().into()),
        Hole::Amount(3),
        Hole::Span(Duration::from_nanos(4)),
        Hole::Wall(Wall::from_nanos(5)),
        Hole::Reference { number: 9, name: b"a *chip*".as_slice().into() },
    ];
    let singular = book.say(0, ID, &values).unwrap();
    assert_eq!(singular.text.as_ref(), b"one: 1 name 3 4 5 a *chip* ");
    assert_eq!(singular.references.as_ref(), [ReferenceSpan { start: 18, end: 26, number: 9 }]);
    values[0] = Hole::Number(0);
    assert!(book.say(0, ID, &values).unwrap().text.starts_with(b"many: 0"));
    assert!(book.say(1, ID, &values).unwrap().text.starts_with(b"longer: a *chip* 5 4 3 name 0"));
    values[0] = Hole::Number(u64::MAX);
    values[2] = Hole::Amount(u64::MAX);
    values[3] = Hole::Span(Duration::from_nanos(u64::MAX));
    values[4] = Hole::Wall(Wall::from_nanos(u64::MAX));
    let longest = book.say(1, ID, &values).unwrap();
    assert_eq!(u32::try_from(longest.text.len()).unwrap(), book.capacity(ID).unwrap());
    values[1] = Hole::Name(b"long name".as_slice().into());
    assert_eq!(book.say(0, ID, &values), Err(Invalid::Values { id: ID }));
    values[1] = Hole::Amount(5);
    assert_eq!(book.say(0, ID, &values), Err(Invalid::Values { id: ID }));
    assert_eq!(book.say(2, ID, &[]), Err(Invalid::Values { id: ID }));
    clock_words();
    plural_capacity();
}

#[test]
fn a_clone_keeps_every_saying_and_capacity() {
    let wall_id = PhraseId { owner: ID.owner, number: 0 };
    let empty_id = PhraseId { owner: ID.owner, number: 2 };
    let shapes = Box::new([
        shape()[0].clone(),
        PhraseShape { id: wall_id, holes: Box::new([HoleShape { kind: HoleKind::Wall, bytes: 0 }]), plural: None },
        PhraseShape { id: empty_id, holes: Box::new([]), plural: None },
    ]);
    let languages = [false, true].map(|long| {
        let mut words = language(long);
        let [mut plural] = *Box::<[Phrase; 1]>::try_from(words.phrases).unwrap();
        let wall = Phrase {
            id: wall_id,
            forms: Box::new([Form {
                class: PluralClass::Other,
                segments: Box::new([Segment::Text(Box::new([])), Segment::Hole { index: 0, kind: HoleKind::Wall }]),
            }]),
        };
        let empty =
            Phrase { id: empty_id, forms: Box::new([Form { class: PluralClass::Other, segments: Box::new([]) }]) };
        words.phrases = if long {
            words.span_unit = SpanUnit::Seconds;
            words.wall = WallFormat::Clock;
            plural.forms.reverse();
            Box::new([empty, wall, plural])
        } else {
            Box::new([plural, wall, empty])
        };
        words
    });
    let limits = PhraseLimits { phrases: 3, ..LIMITS };
    let book = Phrasebook::load(shapes, Box::new(languages), &limits).unwrap();
    let values = [1, 2].map(|count| {
        [
            Hole::Number(count),
            Hole::Name(b"name".as_slice().into()),
            Hole::Amount(3),
            Hole::Span(Duration::from_secs(4)),
            Hole::Wall(Wall::from_nanos(3_720_000_000_000)),
            Hole::Reference { number: 9, name: b"a *chip*".as_slice().into() },
        ]
    });
    let wall = [Hole::Wall(Wall::from_nanos(3_660_000_000_000))];
    let rows = [(ID, values[0].as_slice()), (ID, values[1].as_slice()), (wall_id, wall.as_slice()), (empty_id, &[])];
    let expected =
        [0, 1].map(|language| rows.map(|(id, values)| (book.say(language, id, values).unwrap(), book.capacity(id))));
    let copy = book.clone();
    assert_eq!(copy.limits(), &limits);
    let check = |candidate: &Phrasebook| {
        for (language, sayings) in [0, 1].into_iter().zip(&expected) {
            for ((id, values), (saying, capacity)) in rows.into_iter().zip(sayings) {
                assert_eq!(candidate.say(language, id, values).as_ref(), Ok(saying), "language {language}, {id:?}");
                assert_eq!(candidate.capacity(id), *capacity);
            }
        }
    };
    check(&copy);
    drop(copy);
    check(&book);
}

fn clock_words() {
    let mut clock = language(false);
    clock.wall = WallFormat::Clock;
    clock.span_unit = SpanUnit::Seconds;
    let clock_book = Phrasebook::load(shape(), Box::new([clock]), &LIMITS).unwrap();
    let clock_values = [
        Hole::Number(1),
        Hole::Name(b"name".as_slice().into()),
        Hole::Amount(3),
        Hole::Span(Duration::from_secs(4)),
        Hole::Wall(Wall::from_nanos(3_720_000_000_000)),
        Hole::Reference { number: 9, name: b"a *chip*".as_slice().into() },
    ];
    assert_eq!(clock_book.say(0, ID, &clock_values).unwrap().text.as_ref(), b"one: 1 name 3 4 01:02 a *chip* ");
    assert_eq!(clock_book.say(1, ID, &clock_values), Err(Invalid::Language));
}

fn plural_capacity() {
    let count_shape = Box::new([PhraseShape {
        id: ID,
        holes: Box::new([HoleShape { kind: HoleKind::Number, bytes: 0 }]),
        plural: Some(0),
    }]);
    let count_language = Language {
        plural: PluralRule::English,
        span_unit: SpanUnit::Nanos,
        wall: WallFormat::Nanos,
        phrases: Box::new([Phrase {
            id: ID,
            forms: Box::new([
                Form {
                    class: PluralClass::One,
                    segments: Box::new([
                        Segment::Text(b"a very long singular prefix: ".as_slice().into()),
                        Segment::Hole { index: 0, kind: HoleKind::Number },
                    ]),
                },
                Form {
                    class: PluralClass::Other,
                    segments: Box::new([Segment::Hole { index: 0, kind: HoleKind::Number }]),
                },
            ]),
        }]),
    };
    let count_book = Phrasebook::load(count_shape, Box::new([count_language]), &LIMITS).unwrap();
    assert_eq!(
        count_book.capacity(ID),
        Some(u32::try_from(count_book.say(0, ID, &[Hole::Number(1)]).unwrap().text.len()).unwrap())
    );
}

#[test]
fn shuffled_languages_keep_owner_scoped_ids_capacities_and_whole_load_refusals() {
    let rows = ROWS;
    let shapes = shuffled_shapes();
    let limits = PhraseLimits { languages: 2, phrases: 6, holes: 0, segments: 12, text_bytes: 256, hole_bytes: 0 };
    let book = Phrasebook::load(shapes.clone(), Box::new([shuffled_language(false), shuffled_language(true)]), &limits)
        .unwrap();
    for (id, bytes) in rows {
        assert_eq!(book.say(0, id, &[]).unwrap().text.as_ref(), bytes);
        assert_eq!(book.say(1, id, &[]).unwrap().text.as_ref(), twice(bytes).as_ref());
        assert_eq!(book.capacity(id), Some(u32::try_from(bytes.len().checked_mul(2).unwrap()).unwrap()));
        assert_eq!(book.clone().say(1, id, &[]), book.say(1, id, &[]));
    }
    let absent = PhraseId { owner: Owner { number: 7 }, number: 1 };
    assert_eq!(book.capacity(absent), None);
    assert_eq!(book.say(0, absent, &[]), Err(Invalid::Unknown { id: absent }));
    let mut duplicate_shapes = shapes.clone();
    duplicate_shapes[4].id = duplicate_shapes[0].id;
    assert_eq!(
        Phrasebook::load(duplicate_shapes, Box::new([shuffled_language(false)]), &limits).unwrap_err(),
        Invalid::Duplicate { id: shapes[0].id },
    );
    let mut duplicate_language = shuffled_language(false);
    let duplicate = duplicate_language.phrases[0].id;
    duplicate_language.phrases[4].id = duplicate;
    assert_eq!(
        Phrasebook::load(shapes.clone(), Box::new([duplicate_language]), &limits).unwrap_err(),
        Invalid::Duplicate { id: duplicate },
    );
    let mut unknown_language = shuffled_language(false);
    unknown_language.phrases[4].id = absent;
    assert_eq!(
        Phrasebook::load(shapes, Box::new([unknown_language]), &limits).unwrap_err(),
        Invalid::Unknown { id: absent },
    );
}

#[test]
fn a_shuffled_declaration_load_agrees_with_sorted_input_at_the_text_limit() {
    let shapes = shuffled_shapes();
    let words = shuffled_language(false);
    let mut sorted = shapes.clone();
    sorted.sort_unstable();
    let mut ordered_words = words.clone();
    ordered_words.phrases.sort_unstable();
    let mut text_bytes = 0_u32;
    for (_, text) in ROWS {
        text_bytes = text_bytes.checked_add(u32::try_from(text.len()).unwrap()).unwrap();
    }
    let limits = PhraseLimits { phrases: 6, segments: 6, text_bytes, ..LIMITS };
    let reference = Phrasebook::load(sorted.clone(), Box::new([ordered_words.clone()]), &limits).unwrap();
    let shuffled = Phrasebook::load(shapes.clone(), Box::new([words.clone()]), &limits).unwrap();
    for (id, _) in ROWS {
        assert_eq!(shuffled.capacity(id), reference.capacity(id));
        assert_eq!(shuffled.say(0, id, &[]), reference.say(0, id, &[]));
    }
    let smaller = PhraseLimits { text_bytes: text_bytes - 1, ..limits };
    for (shapes, language) in [(shapes, words), (sorted, ordered_words)] {
        assert_eq!(Phrasebook::load(shapes, Box::new([language]), &smaller).unwrap_err(), Invalid::Limit);
    }
}

fn twice(bytes: &[u8]) -> Box<[u8]> {
    let mut writer = skein_lib::Writer::new(bytes.len().checked_mul(2).unwrap());
    writer.put(bytes).unwrap();
    writer.put(bytes).unwrap();
    writer.finish()
}

const ROWS: [(PhraseId, &[u8]); 6] = [
    (PhraseId { owner: Owner { number: 65_535 }, number: 0 }, b"other maximum".as_slice()),
    (PhraseId { owner: Owner { number: 65_536 }, number: u16::MAX }, b"kit maximum".as_slice()),
    (PhraseId { owner: Owner { number: 5 }, number: 1 }, b"side five".as_slice()),
    (PhraseId { owner: Owner { number: 6 }, number: 1 }, b"other four".as_slice()),
    (PhraseId { owner: Owner { number: 65_536 }, number: 1 }, b"kit one".as_slice()),
    (PhraseId { owner: Owner { number: 4 }, number: 1 }, b"side four".as_slice()),
];

fn shuffled_shapes() -> Box<[PhraseShape]> {
    Box::new(ROWS.map(|(id, _)| PhraseShape { id, holes: Box::new([]), plural: None }))
}

fn shuffled_language(long: bool) -> Language {
    let mut reverse = ROWS;
    reverse.reverse();
    Language {
        plural: PluralRule::English,
        span_unit: SpanUnit::Seconds,
        wall: WallFormat::Clock,
        phrases: Box::new(reverse.map(|(id, bytes)| Phrase {
            id,
            forms: Box::new([Form {
                class: PluralClass::Other,
                segments: if long {
                    Box::new([Segment::Text(twice(bytes))])
                } else {
                    Box::new([Segment::Text(bytes.into())])
                },
            }]),
        })),
    }
}

fn wall_shape(kind: HoleKind) -> Box<[PhraseShape]> {
    Box::new([PhraseShape { id: ID, holes: Box::new([HoleShape { kind, bytes: 0 }]), plural: None }])
}
fn wall_language(kind: HoleKind, wall: WallFormat) -> Language {
    Language {
        plural: PluralRule::English,
        span_unit: SpanUnit::Seconds,
        wall,
        phrases: Box::new([Phrase {
            id: ID,
            forms: Box::new([Form {
                class: PluralClass::Other,
                segments: Box::new([Segment::Hole { index: 0, kind }]),
            }]),
        }]),
    }
}
fn wall_book(kind: HoleKind, format: WallFormat) -> Phrasebook {
    Phrasebook::load(wall_shape(kind), Box::new([wall_language(kind, format)]), &LIMITS).unwrap()
}

#[test]
fn dates_and_moments_use_utc_calendar_words_in_every_wall_format() {
    let rows: &[(u64, &[u8], &[u8])] = &[
        (0, b"Jan 1", b"Jan 1, 00:00"),
        (951_847_440, b"Feb 29", b"Feb 29, 18:04"),
        (1_767_225_540, b"Dec 31", b"Dec 31, 23:59"),
        (4_107_542_400, b"Mar 1", b"Mar 1, 00:00"),
        (13_574_563_200, b"Feb 29", b"Feb 29, 00:00"),
        (1_791_828_240, b"Oct 12", b"Oct 12, 18:04"),
    ];
    for format in [WallFormat::Nanos, WallFormat::Seconds, WallFormat::Clock] {
        let date = wall_book(HoleKind::Date, format);
        let moment = wall_book(HoleKind::Moment, format);
        assert_eq!(date.capacity(ID), Some(6));
        assert_eq!(moment.capacity(ID), Some(13));
        for (seconds, date_words, moment_words) in rows {
            let wall = Wall::from_nanos(seconds.checked_mul(1_000_000_000).unwrap());
            assert_eq!(date.say(0, ID, &[Hole::Wall(wall)]).unwrap().text.as_ref(), *date_words);
            assert_eq!(moment.say(0, ID, &[Hole::Wall(wall)]).unwrap().text.as_ref(), *moment_words);
        }
        let largest = Wall::from_nanos(u64::MAX);
        assert_eq!(date.say(0, ID, &[Hole::Wall(largest)]).unwrap().text.as_ref(), b"Jul 21");
        assert_eq!(moment.say(0, ID, &[Hole::Wall(largest)]).unwrap().text.as_ref(), b"Jul 21, 23:34");
    }
}

#[test]
fn only_wall_values_fill_wall_date_and_moment_holes() {
    for kind in [HoleKind::Wall, HoleKind::Date, HoleKind::Moment] {
        let book = wall_book(kind, WallFormat::Clock);
        let said = book.say(0, ID, &[Hole::Wall(Wall::EPOCH)]).unwrap();
        assert_eq!(
            said.text.as_ref(),
            if kind == HoleKind::Wall {
                b"00:00".as_slice()
            } else if kind == HoleKind::Date {
                b"Jan 1".as_slice()
            } else {
                b"Jan 1, 00:00".as_slice()
            }
        );
        for wrong in [
            Hole::Number(0),
            Hole::Amount(0),
            Hole::Span(Duration::ZERO),
            Hole::Name(Box::new([])),
            Hole::Reference { number: 0, name: Box::new([]) },
        ] {
            assert_eq!(book.say(0, ID, &[wrong]), Err(Invalid::Values { id: ID }));
        }
        for wrong in [HoleKind::Number, HoleKind::Amount, HoleKind::Span, HoleKind::Name, HoleKind::Reference] {
            assert_eq!(
                wall_book(wrong, WallFormat::Clock).say(0, ID, &[Hole::Wall(Wall::EPOCH)]),
                Err(Invalid::Values { id: ID })
            );
        }
        for other in [HoleKind::Wall, HoleKind::Date, HoleKind::Moment] {
            if kind != other {
                assert_eq!(
                    Phrasebook::load(wall_shape(kind), Box::new([wall_language(other, WallFormat::Clock)]), &LIMITS)
                        .unwrap_err(),
                    Invalid::Holes { id: ID }
                );
            }
        }
    }
}

#[test]
fn a_wide_number_hole_measures_and_writes_the_full_count() {
    let shapes = Box::new([PhraseShape {
        id: ID,
        holes: Box::new([HoleShape { kind: HoleKind::WideNumber, bytes: 0 }]),
        plural: None,
    }]);
    let mut language = language(false);
    language.phrases = Box::new([Phrase {
        id: ID,
        forms: Box::new([Form {
            class: PluralClass::Other,
            segments: Box::new([Segment::Hole { index: 0, kind: HoleKind::WideNumber }]),
        }]),
    }]);
    let book = Phrasebook::load(shapes, Box::new([language]), &LIMITS).unwrap();
    assert_eq!(book.capacity(ID), Some(39));
    for (count, expected) in [(0, b"0".as_slice()), (u128::MAX, b"340282366920938463463374607431768211455")] {
        assert_eq!(book.say(0, ID, &[Hole::WideNumber(count)]).unwrap().text.as_ref(), expected);
    }
    assert_eq!(book.say(0, ID, &[Hole::Number(0)]), Err(Invalid::Values { id: ID }));
}
