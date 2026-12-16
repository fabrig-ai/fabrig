use super::fixtures;
use crate::translate::pages;
use jig_client_protocol_wire as w;
use jig_client_protocol_wire::Record as _;
use jig_domain_core_vocabulary::reads;

fn activity(read: &reads::Page, limits: &w::Limits) -> Result<w::ReadValue, w::Problem> {
    pages::page(
        &fixtures::models(),
        &reads::Read::Activity { task: 7, before: None },
        read,
        &crate::Private::none(),
        limits,
    )
}
#[test]
fn a_heard_job_result_does_not_refuse_the_activity_read() {
    use jig_client_domain::contract as c;
    use jig_domain_tasks as t;
    use skein_lib::{List, Reader, Wall};
    for bytes in [b"".as_slice(), b"job bytes", &[0, 255, 7]] {
        let mut exchange = fixtures::read_exchange();
        let limits = exchange.env.limits.wire;
        let read = w::Read::Activity(w::ReadActivity { task: 7, before: None });
        let (owner, reply, _) = exchange.read(&read);
        let word = t::Word {
            forced: false,
            number: 19,
            from: t::Party::Task(11),
            kind: t::MessageKind::Result(t::ResultKind::Job),
            words: bytes.into(),
            at: Wall::from_nanos(23),
            hits: 2,
            eligible: true,
            each: false,
            passed: None,
        };
        let mut rows = List::with_capacity(3);
        for (position, line) in [
            (3, t::Line::RunBegan { attempt: 13, why: t::Why::Made, resumed: false, fresh: None }),
            (2, t::Line::Heard(word)),
            (
                1,
                t::Line::Words {
                    message: 17,
                    by: t::Party::Person(5),
                    kind: t::MessageKind::Words,
                    words: Box::from(b"hello".as_slice()),
                },
            ),
        ] {
            rows.push(reads::PageRow::Activity {
                line: t::ActivityLine { task: 7, position, at: Wall::from_nanos(29), line },
                turn: None,
            })
            .unwrap();
        }
        exchange.release_read(reply, reads::Answer::Page(Box::new(fixtures::page(rows))));
        let w::ReadAnswer::Value(answer) = exchange.read_answer(owner) else {
            panic!("served activity, not malformed")
        };
        let w::ReadValue::Activity(page) =
            w::ReadValue::decode(&limits, &mut Reader::new(answer.record.as_ref())).unwrap()
        else {
            panic!("activity")
        };
        let mut pieces = Reader::new(page.rows.as_ref());
        let mut wire_rows = List::with_capacity(3);
        while let Some(piece) = skein_codec::piece::split(&mut pieces).unwrap() {
            wire_rows.push(w::DecodedActivityLine::decode(&limits, &mut Reader::new(&piece)).unwrap()).unwrap();
        }
        assert_eq!(wire_rows.len(), 3);
        let w::Activity::Heard(heard) = &wire_rows.get(1).unwrap().source.line else { panic!("heard") };
        let w::MessageKind::Result(result) = &heard.value.kind else { panic!("result") };
        assert_eq!((&result.value), &w::WordResult::Job);
        assert_eq!(heard.value.words.as_ref(), b"");
        let client = jig_client_domain::Limits { rows: 3, ..*fixtures::client_limits().client() };
        let client = jig_client_protocol_link::Limits::new(client, 4).unwrap();
        let page = jig_client_protocol_link::translate::pages::activity_page(page, &client).unwrap();
        assert_eq!(page.rows.len(), 3);
        assert!(page.cut);
        for (row, (position, line)) in page.rows.iter().zip([
            (3, c::Activity::RunBegan { attempt: 13, why: c::RunWhy::Made, resumed: false, fresh: None }),
            (
                2,
                c::Activity::Heard(c::Word {
                    number: 19,
                    from: c::Requester::Task(11),
                    kind: c::MessageKind::Result(c::WordResult::Job),
                    words: c::Text::new(Box::new([]), 0).unwrap(),
                    at: Wall::from_nanos(23),
                    hits: 2,
                    eligible: true,
                }),
            ),
            (
                1,
                c::Activity::Words {
                    message: 17,
                    by: c::Requester::Person(5),
                    kind: c::MessageKind::Words,
                    words: c::Text::new(Box::from(b"hello".as_slice()), 5).unwrap(),
                },
            ),
        ]) {
            assert_eq!(*row.source, c::ActivityLine { task: 7, position, at: Wall::from_nanos(29), line });
            assert!(row.decoded.is_none());
        }
    }
}

#[test]
fn job_results_cross_word_lines_and_question_answers_without_bytes() {
    use jig_domain_tasks as t;
    use skein_lib::{Reader, Wall, Writer};
    let limits = fixtures::wire_limits();
    for bytes in [b"".as_slice(), b"job bytes", &[0, 255, 7]] {
        let word = t::Word {
            forced: false,
            number: 19,
            from: t::Party::Task(11),
            kind: t::MessageKind::Result(t::ResultKind::Job),
            words: bytes.into(),
            at: Wall::from_nanos(23),
            hits: 2,
            eligible: true,
            each: false,
            passed: None,
        };
        for line in [
            t::Line::Words { message: 19, by: word.from, kind: word.kind.clone(), words: word.words.clone() },
            t::Line::Heard(word.clone()),
            t::Line::Notified { recipient: t::Party::Task(7), word },
        ] {
            let source = t::ActivityLine { task: 7, position: 2, at: Wall::from_nanos(29), line };
            let answer = crate::translate::objects::question_answer::answer(&source).unwrap();
            assert_eq!(crate::translate::activity::line(&source).unwrap(), answer);
            let mut out = Writer::new(
                usize::try_from(answer.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
            );
            answer.write(&jig_client_protocol_wire::CEILINGS, &mut out).unwrap();
            let decoded = w::ActivityLine::decode(&limits, &mut Reader::new(&out.finish())).unwrap();
            assert_eq!(decoded, answer);
            let (kind, words) = match &decoded.line {
                w::Activity::Words(row) => ((&row.kind), row.words.as_ref()),
                w::Activity::Heard(row) => ((&row.value.kind), row.value.words.as_ref()),
                w::Activity::Notified(row) => ((&row.word.kind), row.word.words.as_ref()),
                other @ (w::Activity::RunBegan(_)
                | w::Activity::RunEnded(_)
                | w::Activity::Turn(_)
                | w::Activity::Decided(_)
                | w::Activity::Milestone(_)
                | w::Activity::Kept(_)
                | w::Activity::Stood(_)
                | w::Activity::SessionEnded(_)
                | w::Activity::TalkOpened(_)
                | w::Activity::TalkEnded(_)
                | w::Activity::NowWritten(_)) => panic!("word carrier: {other:?}"),
            };
            let w::MessageKind::Result(result) = kind else { panic!("result") };
            assert_eq!((&result.value), &w::WordResult::Job);
            assert_eq!(words, b"");
            assert_eq!((decoded.task, decoded.position, decoded.at), (7, 2, 29));
        }
    }
}

#[test]
fn an_activity_page_carries_each_turn_s_bytes() {
    let limits = fixtures::wire_limits();
    let source = fixtures::activity_page();
    assert_eq!(
        activity(&source, &limits),
        Ok(w::ReadValue::Activity(jig_client_test_records::carried_activity_page(&crate::cursor_v2::LAYOUT)))
    );
    for withheld in [false, true] {
        let source = fixtures::private_activity(withheld);
        let w::ReadValue::Activity(page) = pages::page(
            &fixtures::models(),
            &reads::Read::Activity { task: 7, before: None },
            &source,
            &fixtures::private(),
            &limits,
        )
        .unwrap() else {
            panic!("activity page")
        };
        let bytes = skein_codec::piece::split(&mut skein_lib::Reader::new(page.rows.as_ref())).unwrap().unwrap();
        let line = w::DecodedActivityLine::decode(&limits, &mut skein_lib::Reader::new(&bytes)).unwrap();
        let archive = line.decoded.as_ref().unwrap();
        let w::TurnBytes::Carried(turn) = &archive.turn else { panic!("carried projection") };
        assert_eq!(turn.bytes.as_ref(), fixtures::private_transcript(withheld).as_ref(), "withheld {withheld}");
        assert_eq!(
            (archive.task, archive.name.attempt, archive.name.number, archive.cumulative, archive.read, archive.at),
            (7, 31, 37, 19, Some(0), 23)
        );
    }
    for (label, limits, path) in [
        ("turn bytes", w::Limits { turn_carried_bytes: 2, ..limits }, w::paths::TURN_CARRIED_BYTES),
        ("page pieces", w::Limits { activity_page_rows: 0, ..limits }, w::paths::ACTIVITY_PAGE_ROWS),
        ("opaque cursor", w::Limits { cursor_value: 1, ..limits }, w::paths::CURSOR_VALUE),
    ] {
        assert_eq!(activity(&source, &limits), Err(w::Problem { path, reason: skein_codec::Reason::Bound }), "{label}");
    }
}
#[test]
fn activity_reserves_whole_ordinary_rows_and_cursors_before_summary_bytes() {
    let answer = |summary, withheld, limits: w::Limits| {
        let mut page = fixtures::activity_page();
        page.before = Some(reads::Cursor::Store { scope: reads::Scope::Activity { task: 7 }, after: None });
        let reads::PageRow::Activity { turn, .. } = page.rows.get_mut(0).unwrap() else { panic!("first turn") };
        let record = fixtures::summary_turn(summary, false);
        *turn = Some(if withheld { reads::PageTurn::Withheld(record) } else { reads::PageTurn::Carried(record) });
        let mut exchange = fixtures::read_exchange();
        exchange.env.limits.wire = limits;
        let (owner, reply, _) = exchange.read(&w::Read::Activity(w::ReadActivity { task: 7, before: None }));
        exchange.release_read(reply, reads::Answer::Page(Box::new(page)));
        exchange.read_answer(owner)
    };
    let w::ReadAnswer::Value(ordinary) = answer(false, false, w::CEILINGS) else { panic!("ordinary page") };
    let ordinary_turn = u32::try_from(fixtures::summary_turn(false, false).transcript.len()).unwrap();
    let rich_turn = u32::try_from(fixtures::summary_turn(true, false).transcript.len()).unwrap();
    let owned = u32::try_from(ordinary.record.len()).unwrap();
    assert!(rich_turn > ordinary_turn);
    for (limits, withheld) in [
        (w::Limits { turn_carried_bytes: ordinary_turn, ..w::CEILINGS }, false),
        (w::Limits { owned_record: owned, ..w::CEILINGS }, false),
        (w::Limits { turn_carried_bytes: ordinary_turn, owned_record: owned, ..w::CEILINGS }, true),
    ] {
        assert_eq!(answer(true, withheld, limits), w::ReadAnswer::Value(ordinary.clone()));
    }
    let richer = w::Limits { owned_record: owned + rich_turn - ordinary_turn, ..w::CEILINGS };
    let w::ReadAnswer::Value(display) = answer(true, false, richer) else { panic!("richer reply fits exactly") };
    assert_eq!(u32::try_from(display.record.len()).unwrap(), richer.owned_record);
    assert!(skein_lib::bytes::find(&display.record, fixtures::SUMMARY_MARKER).is_some());
    let too_small = w::Limits { owned_record: owned - 1, ..w::CEILINGS };
    assert_eq!(answer(true, false, too_small), fixtures::read_none(w::ReadNone::Malformed));
}

#[test]
fn a_turn_past_the_page_crosses_as_its_size() {
    let limits = fixtures::wire_limits();
    let source = fixtures::oversized_turn_page();
    assert_eq!(
        activity(&source, &limits),
        Ok(w::ReadValue::Activity(jig_client_test_records::oversized_activity_page()))
    );
}
#[test]
fn a_history_page_keeps_changes_attempts_holds_cut_and_cursors() {
    let limits = fixtures::wire_limits();
    let mut source = fixtures::history_page();
    for (cut, subtree) in [(true, false), (false, true)] {
        source.cut = cut;
        source.before = Some(reads::Cursor::Store {
            scope: reads::Scope::History { task: 7, subtree },
            after: Some(reads::Position::Owner(jig_domain_core_vocabulary::Key::Tasks(
                jig_domain_tasks::Key::History { task: 7, revision: 19 },
            ))),
        });
        source.next = Some(reads::Cursor::Store {
            scope: reads::Scope::History { task: 7, subtree },
            after: Some(reads::Position::Owner(jig_domain_core_vocabulary::Key::Tasks(jig_domain_tasks::Key::Hold {
                task: 7,
                position: 31,
            }))),
        });
        let w::ReadValue::History(page) = pages::page(
            &fixtures::models(),
            &reads::Read::History { task: 7, subtree, from: None },
            &source,
            &crate::Private::none(),
            &limits,
        )
        .unwrap() else {
            panic!("history")
        };
        assert_eq!(page.cut, cut);
        assert_eq!(crate::translate::cursor::decode(page.before.as_ref().unwrap().value.as_ref()), source.before);
        assert_eq!(crate::translate::cursor::decode(page.after.as_ref().unwrap().value.as_ref()), source.next);
        let mut pieces = skein_lib::Reader::new(page.rows.as_ref());
        let change = skein_codec::piece::split(&mut pieces).unwrap().unwrap();
        let w::HistoryRow::Change(_) = w::HistoryRow::decode(&limits, &mut skein_lib::Reader::new(&change)).unwrap()
        else {
            panic!("change before hold")
        };
        let attempt = skein_codec::piece::split(&mut pieces).unwrap().unwrap();
        let w::HistoryRow::Attempt(attempt) =
            w::HistoryRow::decode(&limits, &mut skein_lib::Reader::new(&attempt)).unwrap()
        else {
            panic!("attempt after change")
        };
        assert_eq!((attempt.value.task, attempt.value.attempt), (7, 2));
        assert_eq!((attempt.value.claimed, attempt.value.started, attempt.value.ended), (Some(14), Some(15), Some(19)));
        assert_eq!(attempt.value.end, Some(w::RunEnd::Finished));
        assert_eq!(attempt.value.phases, Some(3));
        let hold = skein_codec::piece::split(&mut pieces).unwrap().unwrap();
        let w::HistoryRow::Hold(hold) = w::HistoryRow::decode(&limits, &mut skein_lib::Reader::new(&hold)).unwrap()
        else {
            panic!("hold after attempt")
        };
        assert_eq!((hold.value.task, hold.value.position, hold.value.at), (7, 31, 37));
        assert_eq!((&hold.value.before), &w::PriorPhase::Waiting);
        assert_eq!((&hold.value.why), &w::HoldCategory::Deadline);
        assert!(skein_codec::piece::split(&mut pieces).unwrap().is_none());
    }
}
#[test]
fn an_inbox_page_keeps_its_two_groups_apart() {
    let limits = fixtures::wire_limits();
    let needs = fixtures::inbox_page(false);
    let updates = fixtures::inbox_page(true);
    let records = jig_client_test_records::selected_inbox_pages();
    let overdue = jig_client_domain::contract::waits::Bound::At {
        at: skein_lib::Wall::from_nanos(57),
        then: jig_client_domain::contract::AtBound::Overdue,
    };
    for (group, source, record, bound) in [
        (reads::Group::Needs, &needs, records[0].clone(), Some(overdue)),
        (reads::Group::Updates, &updates, records[1].clone(), None),
    ] {
        let read = reads::Read::Inbox { group, filter: reads::Filter { project: None, goal: None }, from: None };
        let w::ReadValue::Inbox(encoded) =
            pages::page(&fixtures::models(), &read, source, &crate::Private::none(), &limits).unwrap()
        else {
            panic!("inbox page")
        };
        assert_eq!(encoded, record, "{group:?}");
        let bytes = encoded.encode(&limits).unwrap();
        let row = w::InboxPage::decode(&limits, &mut skein_lib::Reader::new(&bytes)).unwrap();
        let page = jig_client_protocol_link::translate::pages::inbox_page(row, &fixtures::client_limits()).unwrap();
        assert_eq!(page.rows.get(0).unwrap().bound, bound, "{group:?}");
    }
}
#[test]
fn a_notes_page_becomes_its_record() {
    let limits = fixtures::wire_limits();
    let source = fixtures::notes_page();
    let read = reads::Read::Notes { project: 13, from: None };
    assert_eq!(
        pages::page(&fixtures::models(), &read, &source, &crate::Private::none(), &limits),
        Ok(w::ReadValue::Notes(jig_client_test_records::scoped_notes_page()))
    );
}

#[test]
fn kept_lines_and_met_notices_cross_both_client_translations() {
    use jig_client_domain::contract as c;
    use jig_domain_tasks as t;
    use skein_lib::{List, Reader, Wall, Writer};
    let limits = fixtures::wire_limits();
    for (removed, question) in [(false, None), (true, Some(29))] {
        let mut rows = List::with_capacity(2);
        for (position, line) in [
            (13, t::Line::Kept { attempt: 3, pending: Box::new([19, 23]), question }),
            (
                11,
                t::Line::Heard(t::Word {
                    forced: false,
                    number: 17,
                    from: t::Party::Task(29),
                    kind: t::MessageKind::Met { dependency: 19, removed },
                    words: Box::new([]),
                    at: Wall::from_nanos(31),
                    hits: 1,
                    eligible: true,
                    each: false,
                    passed: None,
                }),
            ),
        ] {
            rows.push(reads::PageRow::Activity {
                line: t::ActivityLine { task: 7, position, at: Wall::from_nanos(37), line },
                turn: None,
            })
            .unwrap();
        }
        let w::ReadValue::Activity(record) = activity(&fixtures::page(rows), &limits).unwrap() else {
            panic!("activity page");
        };
        let mut out = Writer::new(
            usize::try_from(record.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
        );
        record.write(&jig_client_protocol_wire::CEILINGS, &mut out).unwrap();
        let bytes = out.finish();
        let record = w::ActivityPage::decode(&limits, &mut Reader::new(&bytes)).unwrap();
        let actual =
            jig_client_protocol_link::translate::pages::activity_page(record, &fixtures::client_limits()).unwrap();
        let c::DecodedActivityLine { source, decoded } = actual.rows.get(0).unwrap();
        assert!(decoded.is_none());
        let c::Activity::Kept { attempt, pending, question: kept_question } = &source.line else { panic!("kept") };
        assert_eq!((*attempt, pending.as_slice()), (3, [19, 23].as_slice()));
        assert_eq!(*kept_question, question);
        let c::DecodedActivityLine { source, .. } = actual.rows.get(1).unwrap();
        let c::Activity::Heard(word) = &source.line else { panic!("heard") };
        assert_eq!(word.kind, c::MessageKind::Met { dependency: 19, removed });
        assert_eq!(word.from, c::Requester::Task(29));
    }
}

fn read_decision(line: jig_domain_tasks::Line) -> jig_client_domain::contract::Activity {
    use jig_domain_tasks as t;
    use skein_lib::{List, Reader, Wall, Writer};
    const TASK: u64 = 7;
    const POSITION: u64 = 3;
    let limits = fixtures::wire_limits();
    let mut rows = List::with_capacity(1);
    rows.push(reads::PageRow::Activity {
        line: t::ActivityLine { task: TASK, position: POSITION, at: Wall::EPOCH, line },
        turn: None,
    })
    .unwrap();
    let w::ReadValue::Activity(record) = activity(&fixtures::page(rows), &limits).unwrap() else { panic!("activity") };
    let mut out = Writer::new(usize::try_from(record.measure(&limits).unwrap()).unwrap());
    record.write(&limits, &mut out).unwrap();
    let bytes = out.finish();
    let record = w::ActivityPage::decode(&limits, &mut Reader::new(&bytes)).unwrap();
    let actual = jig_client_protocol_link::translate::pages::activity_page(record, &fixtures::client_limits()).unwrap();
    actual.rows.get(0).unwrap().source.line.clone()
}

#[test]
fn proposal_lines_keep_their_identity_and_making_through_the_client() {
    use jig_client_domain::contract as c;
    use jig_domain_tasks as t;
    const PROPOSAL: u64 = 19;
    const REVISION: u64 = 5;
    for (proposal, expected) in [
        (None, None),
        (
            Some(t::DecidedProposal { number: PROPOSAL, made: true }),
            Some(c::DecidedProposal { number: PROPOSAL, made: true }),
        ),
        (
            Some(t::DecidedProposal { number: PROPOSAL, made: false }),
            Some(c::DecidedProposal { number: PROPOSAL, made: false }),
        ),
    ] {
        let line = t::Line::Decided { revision: REVISION, proposal, llm: None };
        assert_eq!(read_decision(line), c::Activity::Decided { revision: REVISION, proposal: expected, llm: None });
    }
}

#[test]
fn a_client_reads_the_decisions_choice_without_a_catalogue() {
    use jig_client_domain::contract as c;
    use jig_domain_tasks as t;
    use skein_lib::{List, Name};
    const REVISION: u64 = 5;
    const ACCOUNT: u32 = 12;
    const MODEL: &[u8] = b"removed-model";
    const SUB: &[u8] = b"helper";
    const LATER: &[u8] = b"later-model";
    const EFFORT: &[u8] = b"high";
    const SPEED: &[u8] = b"fast";
    let line = t::Line::Decided {
        revision: REVISION,
        proposal: None,
        llm: Some(Box::new(t::DecidedLlm {
            account: Some(ACCOUNT),
            main: Some(t::DecidedModel {
                model: MODEL.into(),
                effort: Name::from_checked(EFFORT),
                speed: Name::from_checked(SPEED),
            }),
            subagents: Some(Box::new([t::DecidedModel { model: SUB.into(), effort: None, speed: None }])),
            later: Some(t::DecidedLlmLater {
                main: Some(t::DecidedModel { model: LATER.into(), effort: None, speed: None }),
                subagents: Some(Box::default()),
            }),
        })),
    };
    let text = |bytes: &[u8]| c::Text::new(bytes.into(), 32).unwrap();
    let mut subagents = List::with_capacity(1);
    subagents.push(c::ModelEffort { model: text(SUB), effort: None, speed: None }).unwrap();
    assert_eq!(
        read_decision(line),
        c::Activity::Decided {
            revision: REVISION,
            proposal: None,
            llm: Some(c::LlmChoice {
                account: Some(ACCOUNT),
                main: Some(c::ModelEffort { model: text(MODEL), effort: Some(text(EFFORT)), speed: Some(text(SPEED)) }),
                subagents: Some(subagents),
                later: Some(c::LlmLater {
                    main: Some(c::ModelEffort { model: text(LATER), effort: None, speed: None }),
                    subagents: Some(List::with_capacity(0)),
                }),
            })
        }
    );
}

#[test]
fn a_line_at_the_largest_profile_bound_encodes() {
    use jig_domain_tasks as t;
    use skein_lib::{Reader, Wall, Writer};
    let mut words = skein_lib::bytes::zeroed(262_144);
    words.fill(b'w');
    let word = t::Word {
        forced: false,
        number: 1,
        from: t::Party::Person(3),
        kind: t::MessageKind::Words,
        words: words.clone(),
        at: Wall::from_nanos(5),
        hits: 1,
        eligible: true,
        each: false,
        passed: None,
    };
    for line in [
        t::Line::Words { message: 1, by: t::Party::Person(3), kind: t::MessageKind::Words, words: words.clone() },
        t::Line::Heard(word.clone()),
        t::Line::Notified { recipient: t::Party::Person(3), word },
    ] {
        let line = t::ActivityLine { task: 7, position: 1, at: Wall::from_nanos(5), line };
        let record = crate::translate::activity::line(&line).unwrap();
        let mut encoded = Writer::new(
            usize::try_from(record.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
        );
        record.write(&jig_client_protocol_wire::CEILINGS, &mut encoded).unwrap();
        let encoded = encoded.finish();
        let decoded = w::ActivityLine::decode(&w::CEILINGS, &mut Reader::new(&encoded)).unwrap();
        let decoded_words = match &decoded.line {
            w::Activity::Words(record) => record.words.as_ref(),
            w::Activity::Heard(record) => record.value.words.as_ref(),
            w::Activity::Notified(record) => record.word.words.as_ref(),
            other @ (w::Activity::RunBegan(_)
            | w::Activity::RunEnded(_)
            | w::Activity::Turn(_)
            | w::Activity::Decided(_)
            | w::Activity::Milestone(_)
            | w::Activity::NowWritten(_)
            | w::Activity::Stood(_)
            | w::Activity::TalkOpened(_)
            | w::Activity::TalkEnded(_)
            | w::Activity::SessionEnded(_)
            | w::Activity::Kept(_)) => panic!("word line: {other:?}"),
        };
        assert_eq!(decoded_words, words.as_ref());
    }
}

#[test]
fn standing_activity_crosses_both_client_translations_at_its_words_bound() {
    use jig_client_domain::contract as c;
    use jig_domain_tasks as t;
    use skein_lib::{List, Reader, Wall, Writer};
    let limits = fixtures::wire_limits();
    let client = jig_client_domain::Limits { long_text: t::STOOD_WORDS, ..*fixtures::client_limits().client() };
    let client = jig_client_protocol_link::Limits::new(client, 4).unwrap();
    let words = Box::<[u8]>::from([b'w'; 512]);
    let mut cases = List::with_capacity(7);
    cases
        .push((
            t::Line::Stood { attempt: 3, words: words.clone() },
            c::Activity::Stood { attempt: 3, words: c::Text::new(words, t::STOOD_WORDS).unwrap() },
        ))
        .unwrap();
    for (end, expected) in [
        (t::SessionEnd::Quiet, c::SessionEnd::Quiet),
        (t::SessionEnd::Bound, c::SessionEnd::Bound),
        (t::SessionEnd::Unoffered, c::SessionEnd::Unoffered),
        (t::SessionEnd::Fresh, c::SessionEnd::Fresh),
        (t::SessionEnd::Closed, c::SessionEnd::Closed),
        (t::SessionEnd::Rules, c::SessionEnd::Rules),
    ] {
        cases
            .push((t::Line::SessionEnded { attempt: 3, end }, c::Activity::SessionEnded { attempt: 3, end: expected }))
            .unwrap();
    }
    for (line, expected) in cases.into_boxed() {
        let mut rows = List::with_capacity(1);
        rows.push(reads::PageRow::Activity {
            line: t::ActivityLine { task: 7, position: 13, at: Wall::from_nanos(37), line },
            turn: None,
        })
        .unwrap();
        let w::ReadValue::Activity(record) = activity(&fixtures::page(rows), &limits).unwrap() else {
            panic!("activity page")
        };
        let mut out = Writer::new(
            usize::try_from(record.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
        );
        record.write(&jig_client_protocol_wire::CEILINGS, &mut out).unwrap();
        let record = w::ActivityPage::decode(&limits, &mut Reader::new(&out.finish())).unwrap();
        let actual = jig_client_protocol_link::translate::pages::activity_page(record, &client).unwrap();
        let c::DecodedActivityLine { source, decoded } = actual.rows.get(0).unwrap();
        assert_eq!(
            source.as_ref(),
            &c::ActivityLine { task: 7, position: 13, at: Wall::from_nanos(37), line: expected }
        );
        assert!(decoded.is_none());
    }
    let line = t::ActivityLine {
        task: 7,
        position: 13,
        at: Wall::EPOCH,
        line: t::Line::Stood { attempt: 3, words: Box::from([b'w'; 513]) },
    };
    assert_eq!(
        crate::translate::activity::line(&line).unwrap().encode(&limits).unwrap_err().path,
        w::paths::ACTIVITY_STOOD_WORDS
    );
    let line = t::ActivityLine {
        task: 7,
        position: 13,
        at: Wall::EPOCH,
        line: t::Line::Stood { attempt: 3, words: Box::from([b'w'; 512]) },
    };
    let record = crate::translate::activity::line(&line).unwrap();
    let narrower = w::Limits { activity_stood_words: t::STOOD_WORDS - 1, ..limits };
    let mut out = Writer::new(
        usize::try_from(record.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    record.write(&jig_client_protocol_wire::CEILINGS, &mut out).unwrap();
    assert_eq!(
        w::ActivityLine::decode(&narrower, &mut Reader::new(&out.finish())).unwrap_err().path,
        w::paths::ACTIVITY_STOOD_WORDS
    );
}

#[test]
fn talk_lines_and_the_two_session_ends_cross_the_client_wire() {
    use jig_client_domain::contract as c;
    use jig_domain_tasks as t;
    use skein_lib::{Reader, Wall, Writer};
    for (line, expected) in [
        (t::Line::TalkOpened { party: 41 }, c::Activity::TalkOpened { party: 41 }),
        (t::Line::TalkEnded { party: 41, lapsed: false }, c::Activity::TalkEnded { party: 41, lapsed: false }),
        (t::Line::TalkEnded { party: 41, lapsed: true }, c::Activity::TalkEnded { party: 41, lapsed: true }),
        (
            t::Line::SessionEnded { attempt: 3, end: t::SessionEnd::Talk },
            c::Activity::SessionEnded { attempt: 3, end: c::SessionEnd::Talk },
        ),
        (
            t::Line::SessionEnded { attempt: 3, end: t::SessionEnd::Left },
            c::Activity::SessionEnded { attempt: 3, end: c::SessionEnd::Left },
        ),
    ] {
        let mut rows = skein_lib::List::with_capacity(1);
        rows.push(reads::PageRow::Activity {
            line: t::ActivityLine { task: 7, position: 13, at: Wall::from_nanos(37), line },
            turn: None,
        })
        .unwrap();
        let w::ReadValue::Activity(record) = activity(&fixtures::page(rows), &w::CEILINGS).unwrap() else {
            panic!("activity page")
        };
        let mut bytes = Writer::new(
            usize::try_from(record.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
        );
        record.write(&jig_client_protocol_wire::CEILINGS, &mut bytes).unwrap();
        let record = w::ActivityPage::decode(&w::CEILINGS, &mut Reader::new(&bytes.finish())).unwrap();
        let decoded =
            jig_client_protocol_link::translate::pages::activity_page(record, &fixtures::client_limits()).unwrap();
        assert_eq!(decoded.rows.get(0).unwrap().source.line, expected);
    }
}

#[test]
fn an_unreadable_watch_notice_crosses_the_client_wire() {
    use jig_client_domain::contract as c;
    use jig_domain_tasks as t;
    use skein_lib::{List, Reader, Wall};
    let word = t::Word {
        forced: false,
        number: 13,
        from: t::Party::Task(11),
        kind: t::MessageKind::Notice { subscription: 5, target: 11, state: t::NoticeState::Unreadable },
        words: Box::new([]),
        at: Wall::EPOCH,
        hits: 1,
        eligible: false,
        each: false,
        passed: None,
    };
    let mut rows = List::with_capacity(1);
    rows.push(reads::PageRow::Activity {
        line: t::ActivityLine { task: 7, position: 1, at: Wall::EPOCH, line: t::Line::Heard(word) },
        turn: None,
    })
    .unwrap();
    let w::ReadValue::Activity(page) = activity(&fixtures::page(rows), &w::CEILINGS).unwrap() else {
        panic!("activity page")
    };
    let bytes = page.encode(&w::CEILINGS).unwrap();
    let page = w::ActivityPage::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap();
    let page = jig_client_protocol_link::translate::pages::activity_page(page, &fixtures::client_limits()).unwrap();
    let c::Activity::Heard(word) = &page.rows.get(0).unwrap().source.line else { panic!("heard") };
    assert_eq!(word.kind, c::MessageKind::Notice { subscription: 5, target: 11, state: c::NoticeState::Unreadable });
}

#[test]
fn now_written_crosses_the_client_wire_at_its_line_bound() {
    use jig_client_domain::contract as c;
    use jig_domain_tasks as t;
    use skein_lib::{Reader, Wall, Writer};
    let limits = fixtures::wire_limits();
    let client = jig_client_domain::Limits { long_text: t::NOW_LINE, ..*fixtures::client_limits().client() };
    let client = jig_client_protocol_link::Limits::new(client, 4).unwrap();
    let text = "界".repeat(170) + "ab";
    let line = t::ActivityLine {
        task: 7,
        position: 13,
        at: Wall::from_nanos(37),
        line: t::Line::NowWritten { attempt: 3, line: text.as_bytes().into() },
    };
    let mut rows = skein_lib::List::with_capacity(1);
    rows.push(reads::PageRow::Activity { line: line.clone(), turn: None }).unwrap();
    let w::ReadValue::Activity(record) = activity(&fixtures::page(rows), &limits).unwrap() else {
        panic!("activity page")
    };
    let mut bytes = Writer::new(
        usize::try_from(record.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    record.write(&jig_client_protocol_wire::CEILINGS, &mut bytes).unwrap();
    let record = w::ActivityPage::decode(&limits, &mut Reader::new(&bytes.finish())).unwrap();
    let decoded = jig_client_protocol_link::translate::pages::activity_page(record, &client).unwrap();
    let actual = decoded.rows.get(0).unwrap();
    assert_eq!(
        actual.source.as_ref(),
        &c::ActivityLine {
            task: 7,
            position: 13,
            at: Wall::from_nanos(37),
            line: c::Activity::NowWritten {
                attempt: 3,
                line: c::Text::new(text.as_bytes().into(), t::NOW_LINE).unwrap()
            },
        }
    );
    assert!(actual.decoded.is_none());
    let record = crate::translate::activity::line(&line).unwrap();
    let mut bytes = Writer::new(
        usize::try_from(record.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    record.write(&jig_client_protocol_wire::CEILINGS, &mut bytes).unwrap();
    let narrower = w::Limits { activity_now_written_line: t::NOW_LINE - 1, ..limits };
    assert_eq!(
        w::ActivityLine::decode(&narrower, &mut Reader::new(&bytes.finish())).unwrap_err().path,
        w::paths::ACTIVITY_NOW_WRITTEN_LINE
    );
    let line = t::ActivityLine { line: t::Line::NowWritten { attempt: 3, line: Box::from([b'n'; 513]) }, ..line };
    assert_eq!(
        crate::translate::activity::line(&line).unwrap().encode(&limits).unwrap_err().path,
        w::paths::ACTIVITY_NOW_WRITTEN_LINE
    );
}

#[test]
fn run_beginnings_carry_each_fresh_cause_to_the_decoded_client_page() {
    use jig_client_domain::contract as c;
    use jig_domain_tasks as t;
    use skein_lib::{List, Reader, Wall};
    for (fresh, expected) in [
        (None, None),
        (Some(t::Fresh::Moved), Some(c::RunFresh::Moved)),
        (Some(t::Fresh::Closed), Some(c::RunFresh::Closed)),
        (Some(t::Fresh::Cut), Some(c::RunFresh::Cut)),
        (Some(t::Fresh::Limit), Some(c::RunFresh::Limit)),
        (Some(t::Fresh::Session), Some(c::RunFresh::Session)),
    ] {
        let mut exchange = fixtures::read_exchange();
        let limits = exchange.env.limits.wire;
        let read = w::Read::Activity(w::ReadActivity { task: 7, before: None });
        let (owner, reply, _) = exchange.read(&read);
        let mut rows = List::with_capacity(1);
        rows.push(reads::PageRow::Activity {
            line: t::ActivityLine {
                task: 7,
                position: 1,
                at: Wall::EPOCH,
                line: t::Line::RunBegan { attempt: 3, why: t::Why::Ready, resumed: false, fresh },
            },
            turn: None,
        })
        .unwrap();
        exchange.release_read(reply, reads::Answer::Page(Box::new(fixtures::page(rows))));
        let w::ReadAnswer::Value(answer) = exchange.read_answer(owner) else { panic!("served activity") };
        let w::ReadValue::Activity(page) =
            w::ReadValue::decode(&limits, &mut Reader::new(answer.record.as_ref())).unwrap()
        else {
            panic!("activity page")
        };
        let client = jig_client_protocol_link::Limits::new(*fixtures::client_limits().client(), 4).unwrap();
        let page = jig_client_protocol_link::translate::pages::activity_page(page, &client).unwrap();
        assert_eq!(page.rows.len(), 1);
        assert_eq!(
            page.rows.as_slice().first().unwrap().source.line,
            c::Activity::RunBegan { attempt: 3, why: c::RunWhy::Ready, resumed: false, fresh: expected }
        );
    }
}

#[test]
fn suspended_attempts_cross_activity_and_history_bytes_without_becoming_refused() {
    use jig_client_domain::contract as c;
    use jig_domain_core_vocabulary::documents as d;
    use jig_domain_tasks as t;
    use skein_lib::{List, Reader, Wall};
    let limits = fixtures::wire_limits();
    let client_limits = fixtures::client_limits();
    for (why, expected) in
        [(t::SuspendWhy::Stopped, c::SuspendWhy::Stopped), (t::SuspendWhy::Restarted, c::SuspendWhy::Restarted)]
    {
        let end = t::EndKind::Suspended { worker: 2, why };
        let expected = c::RunEnd::Suspended { worker: 2, why: expected };
        let rows = List::from_boxed(Box::new([reads::PageRow::Activity {
            line: t::ActivityLine {
                task: 7,
                position: 13,
                at: Wall::from_nanos(37),
                line: t::Line::RunEnded { attempt: 4, end: end.clone(), spent: 19, bound: None, cut: Box::new([]) },
            },
            turn: None,
        }]));
        let w::ReadValue::Activity(record) = activity(&fixtures::page(rows), &limits).unwrap() else {
            panic!("activity")
        };
        let bytes = record.encode(&limits).unwrap();
        let record = w::ActivityPage::decode(&limits, &mut Reader::new(&bytes)).unwrap();
        let decoded = jig_client_protocol_link::translate::pages::activity_page(record, &client_limits).unwrap();
        assert_eq!(
            decoded.rows.get(0).unwrap().source.line,
            c::Activity::RunEnded {
                attempt: 4,
                end: expected.clone(),
                spent: 19,
                bound: None,
                cut: List::with_capacity(0)
            }
        );
        let rows = List::from_boxed(Box::new([reads::PageRow::Attempt(d::AttemptLine {
            sources: None,
            task: 7,
            attempt: 4,
            claimed: Some(Wall::from_nanos(14)),
            started: Some(Wall::from_nanos(15)),
            ended: Some(Wall::from_nanos(37)),
            end: Some(end),
            phases: Some(3),
        })]));
        let w::ReadValue::History(record) = pages::page(
            &fixtures::models(),
            &reads::Read::History { task: 7, subtree: false, from: None },
            &fixtures::page(rows),
            &crate::Private::none(),
            &limits,
        )
        .unwrap() else {
            panic!("history")
        };
        let bytes = record.encode(&limits).unwrap();
        let record = w::HistoryPage::decode(&limits, &mut Reader::new(&bytes)).unwrap();
        let decoded = jig_client_protocol_link::translate::pages::history_page(record, &client_limits).unwrap();
        let c::HistoryRow::Attempt(row) = decoded.rows.get(0).unwrap() else { panic!("attempt") };
        assert_eq!(row.end, Some(expected));
        assert_eq!((row.task, row.attempt, row.ended), (7, 4, Some(Wall::from_nanos(37))));
    }
}
