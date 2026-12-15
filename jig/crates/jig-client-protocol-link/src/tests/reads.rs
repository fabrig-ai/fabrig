use super::*;
use skein_lib::length::len_u64;
#[test]
fn an_activity_answer_with_a_heard_job_result_is_served_whole() {
    use skein_lib::{Wall, Writer};
    let limits = fixtures::limits();
    let word = w::Word {
        number: 19,
        from: w::Requester::Task(w::RequesterTask { value: 11 }),
        kind: w::MessageKind::Result(w::MessageKindResult { value: w::WordResult::Job }),
        words: Box::new([]),
        at: 23,
        hits: 2,
        eligible: true,
    };
    let source =
        w::ActivityLine { task: 7, position: 2, at: 29, line: w::Activity::Heard(w::ActivityHeard { value: word }) };
    let row = w::DecodedActivityLine { source, decoded: None };
    let mut encoded = Writer::new(
        usize::try_from(row.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    row.write(&jig_client_protocol_wire::CEILINGS, &mut encoded).unwrap();
    let mut pieces = Writer::new(
        usize::try_from(row.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"))
            .unwrap()
            .checked_add(4)
            .unwrap(),
    );
    skein_codec::piece::write(&mut pieces, &encoded.finish()).unwrap();
    let page = w::ActivityPage { rows: pieces.finish(), cut: false, before: None, after: None };
    let mut h = fixtures::Harness::with_hello(&limits);
    let exchange = h.read(Readable::Jig(c::Read::Activity { task: 7, before: None, thinking: false }));
    h.answer(exchange, &fixtures::jig_read_value_answer(&w::ReadValue::Activity(page)));
    let Some(Readout::Jig(c::ReadResult::Value(c::ReadValue::Activity(page)))) = h.read_answered() else {
        panic!("activity page, not malformed")
    };
    assert_eq!(page.rows.len(), 1);
    assert!(!page.cut);
    assert!(page.before.is_none() && page.after.is_none());
    let row = page.rows.get(0).unwrap();
    assert!(row.decoded.is_none());
    assert_eq!(
        *row.source,
        c::ActivityLine {
            task: 7,
            position: 2,
            at: Wall::from_nanos(29),
            line: c::Activity::Heard(c::Word {
                number: 19,
                from: c::Requester::Task(11),
                kind: c::MessageKind::Result(c::WordResult::Job),
                words: c::Text::new(Box::new([]), 0).unwrap(),
                at: Wall::from_nanos(23),
                hits: 2,
                eligible: true,
            }),
        }
    );
    assert_eq!(h.read_terminals(), 1);
}

#[test]
fn a_read_keeps_its_long_cursor_as_opaque_bytes() {
    let actual = translate::reads::read(&fixtures::history_read());
    let w::Read::History(record) = actual else { panic!("history record") };
    assert_eq!(record.task, 7);
    assert!(record.subtree);
    assert_eq!(record.after.as_ref().unwrap().value.as_ref(), fixtures::READ_CURSOR);
}
#[test]
fn a_read_cursor_past_its_wire_bound_is_refused() {
    let mut limits = *fixtures::limits().wire();
    limits.cursor_value = 47;
    let problem = translate::reads::read(&fixtures::history_read()).encode(&limits).unwrap_err();
    assert_eq!(problem.path, w::paths::CURSOR_VALUE);
    assert_eq!(problem.reason, skein_codec::Reason::Bound);
}
#[test]
fn a_notes_read_keeps_its_scope_and_filter_with_its_cursor() {
    use jig_client_domain::contract as c;
    for party in [None, Some(u64::MAX)] {
        let mut read = fixtures::notes_read();
        let mut expected = fixtures::notes_scope_record();
        if let Some(party) = party {
            let c::Read::Notes { scope, .. } = &mut read else { panic!("notes read") };
            *scope = c::NoteScope::Party { party };
            expected = w::NoteScope::Party(w::NoteScopeParty { party });
        }
        let actual = translate::reads::read(&read);
        let w::Read::Notes(record) = actual else { panic!("notes record") };
        assert_eq!((&record.scope), &expected);
        assert_eq!(record.description.as_deref(), Some(b"filter".as_slice()));
        assert_eq!(record.after.as_ref().unwrap().value.as_ref(), fixtures::READ_CURSOR);
    }
}

#[test]
fn a_read_body_names_jigs_wire_and_keeps_its_read() {
    let record = translate::reads::owned(Readable::Jig(fixtures::history_read()), fixtures::limits().wire()).unwrap();
    assert_eq!((&record.owner), &w::Owner::Jig);
    assert_eq!(record.version, jig_client_protocol_wire::VERSION);
    let read = w::Read::decode(fixtures::limits().wire(), &mut Reader::new(record.record.as_ref())).unwrap();
    let w::Read::History(read) = read else { panic!("history read") };
    assert_eq!(read.task, 7);
    assert_eq!(read.after.as_ref().unwrap().value.as_ref(), fixtures::READ_CURSOR);
}
#[test]
fn a_family_read_body_keeps_its_opaque_owner_record() {
    let record = translate::reads::owned(
        Readable::Family {
            scope: jig_client_domain::contract::Scope::Project(1),
            window: jig_client_domain::contract::Window { rows: 3, after: None },
            record: fixtures::family_read(),
        },
        fixtures::limits().wire(),
    )
    .unwrap();
    let w::Owner::Family(owner) = &record.owner else { panic!("family owner") };
    assert_eq!(owner.number, 19);
    assert_eq!(record.version, 23);
    let family = w::FamilyRecord::decode(fixtures::limits().wire(), &mut Reader::new(record.record.as_ref())).unwrap();
    assert_eq!(family.record.as_ref(), &[255, 0, 1]);
}
#[test]
fn each_wire_none_keeps_its_reason() {
    for (wire, client) in [
        (w::ReadNone::Malformed, c::ReadNone::Malformed),
        (w::ReadNone::TooLinked(w::ReadTooLinked { joins: 4 }), c::ReadNone::TooLinked { joins: 4 }),
        (w::ReadNone::TooLarge(w::TurnTooLarge { bytes: 8192 }), c::ReadNone::TooLarge { bytes: 8192 }),
        (w::ReadNone::Unknown, c::ReadNone::Unknown),
        (w::ReadNone::Refused, c::ReadNone::Refused),
        (w::ReadNone::Gone, c::ReadNone::Gone),
        (w::ReadNone::Busy, c::ReadNone::Busy),
        (w::ReadNone::SignedOut, c::ReadNone::SignedOut),
    ] {
        assert_eq!(translate::reads::none(&wire), client);
    }
}

#[test]
fn a_read_becomes_one_post_with_its_owner_and_cursor() {
    let (mut h, _) = fixtures::Harness::reading();
    assert_eq!(h.out.len(), 1);
    let Request::Exchange { message: Message::Read(body), .. } = h.out.pop().unwrap() else {
        panic!("expected read exchange")
    };
    let record = w::Owned::decode(fixtures::limits().wire(), &mut Reader::new(&body)).unwrap();
    assert_eq!((&record.owner), &w::Owner::Jig);
    assert_eq!(record.version, jig_client_protocol_wire::VERSION);
    let w::Read::History(value) =
        w::Read::decode(fixtures::limits().wire(), &mut Reader::new(record.record.as_ref())).unwrap()
    else {
        panic!("history read")
    };
    assert_eq!(value.after.as_ref().unwrap().value.as_ref(), fixtures::READ_CURSOR);
}
#[test]
fn a_read_signed_out_is_answered_signed_out() {
    let (mut h, exchange) = fixtures::Harness::reading();
    h.answer(exchange, &fixtures::read_none_answer(w::ReadNone::SignedOut));
    assert_eq!(h.read_answered(), Some(&Readout::Jig(c::ReadResult::None(c::ReadNone::SignedOut))));
    assert_eq!(h.link.next_deadline(), None);
}
#[test]
fn a_read_lost_twice_stays_unreachable() {
    let (mut h, exchange) = fixtures::Harness::reading();
    h.link.step(Time::ZERO, Event::Lost { exchange }, &mut h.out);
    h.link.settle(&mut h.out);
    let retry = h.retry_lost_read();
    h.link.step(Time::ZERO, Event::Lost { exchange: retry }, &mut h.out);
    h.read_unreachable();
    h.answer(exchange, &fixtures::read_none_answer(w::ReadNone::Unknown));
    assert_eq!(h.read_terminals(), 1);
    assert_eq!(h.link.next_deadline(), Some(fixtures::past_two_heartbeats()));
}
#[test]
fn a_read_lost_twice_is_answered_once() {
    let (mut h, exchange) = fixtures::Harness::reading();
    h.link.step(Time::ZERO, Event::Lost { exchange }, &mut h.out);
    h.link.settle(&mut h.out);
    let retry = h.retry_lost_read();
    h.link.step(Time::ZERO, Event::Lost { exchange: retry }, &mut h.out);
    h.read_unreachable();
    h.answer(exchange, &fixtures::read_none_answer(w::ReadNone::Busy));
    assert_eq!(h.read_terminals(), 1);
    assert_eq!(h.link.next_deadline(), Some(fixtures::past_two_heartbeats()));
}
#[test]
fn a_read_none_answer_keeps_each_wire_reason_once() {
    for (wire, client) in [
        (w::ReadNone::Malformed, c::ReadNone::Malformed),
        (w::ReadNone::TooLinked(w::ReadTooLinked { joins: 4 }), c::ReadNone::TooLinked { joins: 4 }),
        (w::ReadNone::TooLarge(w::TurnTooLarge { bytes: 8192 }), c::ReadNone::TooLarge { bytes: 8192 }),
        (w::ReadNone::Unknown, c::ReadNone::Unknown),
        (w::ReadNone::Refused, c::ReadNone::Refused),
        (w::ReadNone::Gone, c::ReadNone::Gone),
        (w::ReadNone::Busy, c::ReadNone::Busy),
    ] {
        let (mut h, exchange) = fixtures::Harness::reading();
        h.answer(exchange, &fixtures::read_none_answer(wire));
        h.answer(exchange, &fixtures::read_none_answer(w::ReadNone::SignedOut));
        assert_eq!(h.read_answered(), Some(&Readout::Jig(c::ReadResult::None(client))));
        assert_eq!(h.read_terminals(), 1);
    }
}
#[test]
fn a_not_served_read_answer_refuses_its_owner_even_with_a_matching_range() {
    let (mut h, exchange) = fixtures::Harness::reading_family();
    let family = Some(fixtures::OWNER.family);
    let bytes = fixtures::encoded_read_answer(&w::ReadAnswer::NotServed(fixtures::not_served()));
    h.answer(exchange, &bytes);
    h.answer(exchange, &bytes);
    assert!(h.has(&Request::Hello { family, served: false }));
    assert_eq!(h.read_answered(), Some(&Readout::NotServed { family }));
    assert_eq!(h.read_terminals(), 1);
    assert!(!h.has(&Request::CloseStream));
}

#[test]
fn a_family_read_is_answered_once_with_its_opaque_value() {
    let (mut h, exchange) = fixtures::Harness::reading_family();
    h.answer(exchange, &fixtures::family_read_answer(19, 23));
    h.answer(exchange, &fixtures::family_read_answer(19, 23));
    assert_eq!(h.read_answered(), Some(&Readout::Family { family: 19, record: Some(Box::from([255, 0, 1])) }));
    assert_eq!(h.read_terminals(), 1);
}
#[test]
fn a_family_read_none_stays_under_its_owner() {
    let (mut h, exchange) = fixtures::Harness::reading_family();
    h.answer(exchange, &fixtures::read_none_answer(w::ReadNone::Unknown));
    assert_eq!(h.read_answered(), Some(&Readout::Family { family: 19, record: None }));
}
#[test]
fn failed_family_reads_do_not_report_an_absent_document() {
    for (wire, expected) in [
        (w::ReadNone::Malformed, c::ReadNone::Malformed),
        (w::ReadNone::Refused, c::ReadNone::Refused),
        (w::ReadNone::TooLarge(w::TurnTooLarge { bytes: 8192 }), c::ReadNone::TooLarge { bytes: 8192 }),
        (w::ReadNone::TooLinked(w::ReadTooLinked { joins: 4 }), c::ReadNone::TooLinked { joins: 4 }),
        (w::ReadNone::Gone, c::ReadNone::Gone),
        (w::ReadNone::SignedOut, c::ReadNone::SignedOut),
        (w::ReadNone::Busy, c::ReadNone::Busy),
    ] {
        let (mut h, exchange) = fixtures::Harness::reading_family();
        h.answer(exchange, &fixtures::read_none_answer(wire));
        h.answer(exchange, &fixtures::read_none_answer(w::ReadNone::Unknown));
        assert_eq!(h.read_answered(), Some(&Readout::Jig(c::ReadResult::None(expected))));
        assert_eq!(h.read_terminals(), 1);
    }
}
#[test]
fn a_read_value_from_another_owner_or_version_is_reported() {
    for (owner, version) in [(20, 23), (19, 24)] {
        let (mut h, exchange) = fixtures::Harness::reading_family();
        h.answer(exchange, &fixtures::family_read_answer(owner, version));
        h.read_malformed();
        assert!(h.has(&Request::Fact { fact: Fact::UndecodableDocument }));
        assert_eq!(h.read_terminals(), 1);
    }
}
#[test]
fn a_malformed_read_body_is_malformed() {
    let (mut h, exchange) = fixtures::Harness::reading();
    h.answer(exchange, &[255]);
    h.read_malformed();
    h.link.step(Time::ZERO, Event::Lost { exchange }, &mut h.out);
    h.link.settle(&mut h.out);
    assert!(h.has(&Request::Fact { fact: Fact::UndecodableDocument }));
    assert_eq!(h.read_terminals(), 1);
}
#[test]
fn reads_and_attempts_share_transport_credit_not_logical_admission() {
    let limits = Limits::new(*fixtures::limits().client(), 1).unwrap();
    let mut h = fixtures::Harness::with_hello(&limits);
    h.send(fixtures::ATTEMPT, fixtures::KEY, fixtures::message());
    h.link.step(
        Time::ZERO,
        Event::Read { read: fixtures::READ, what: Readable::Jig(fixtures::history_read()) },
        &mut h.out,
    );
    h.link.settle(&mut h.out);
    assert_eq!(h.read_terminals(), 0, "the read waits behind the keyed exchange");
    assert_eq!(h.out.len(), 1);
    let Some(Request::Exchange { exchange, .. }) = h.out.pop() else { panic!("keyed exchange") };
    h.answer(exchange, &fixtures::answer_busy());
    assert_eq!(h.exchanges(), 1, "the waiting read leaves after a terminal");
    assert_eq!(h.read_terminals(), 0);
}

#[test]
fn a_read_is_answered_once_with_its_value() {
    let (mut h, exchange) = fixtures::Harness::reading();
    h.answer(exchange, &fixtures::jig_read_value_answer(&fixtures::frame_read_value()));
    h.answer(exchange, &fixtures::read_none_answer(w::ReadNone::Unknown));
    assert_eq!(h.read_answered(), Some(&fixtures::expected_frame_read()));
    assert_eq!(h.read_terminals(), 1);
    assert_eq!(h.link.next_deadline(), Some(fixtures::past_two_heartbeats()));
}
#[test]
fn a_value_past_the_client_s_limits_is_malformed_and_reported() {
    for value in fixtures::values_past_client_limits() {
        let (mut h, exchange) = fixtures::Harness::reading();
        h.answer(exchange, &fixtures::jig_read_value_answer(&value));
        h.read_malformed();
        h.link.step(Time::ZERO, Event::Lost { exchange }, &mut h.out);
        h.link.settle(&mut h.out);
        assert!(h.has(&Request::Fact { fact: Fact::UndecodableDocument }));
        assert_eq!(h.read_terminals(), 1);
    }
}
#[test]
fn each_discriminated_read_value_reaches_its_contract_variant() {
    for (wire, expected) in fixtures::read_value_cases() {
        let (mut h, exchange) = fixtures::Harness::reading();
        h.answer(exchange, &fixtures::jig_read_value_answer(&wire));
        assert_eq!(h.read_answered(), Some(&Readout::Jig(c::ReadResult::Value(expected))));
        assert!(!h.has(&Request::Fact { fact: Fact::UndecodableDocument }));
    }
}
#[test]
fn a_result_read_delivers_raised_lines_to_the_client_document() {
    for raised in [b"a\nb".as_slice(), b""] {
        let mut wire = fixtures::read_wire_result();
        wire.raised = raised.into();
        let (mut h, exchange) = fixtures::Harness::reading();
        h.answer(exchange, &fixtures::jig_read_value_answer(&w::ReadValue::Result(wire)));
        let Some(Readout::Jig(c::ReadResult::Value(c::ReadValue::Result(result)))) = h.read_answered() else {
            panic!("result read")
        };
        assert_eq!(result.raised.bytes(), raised);
    }
}

#[test]
fn a_malformed_read_value_is_malformed_and_reported() {
    for value in fixtures::malformed_read_values() {
        let (mut h, exchange) = fixtures::Harness::reading();
        h.answer(exchange, &fixtures::jig_read_record_answer(value, jig_client_protocol_wire::VERSION));
        h.read_malformed();
        h.link.step(Time::ZERO, Event::Lost { exchange }, &mut h.out);
        h.link.settle(&mut h.out);
        assert!(h.has(&Request::Fact { fact: Fact::UndecodableDocument }));
        assert_eq!(h.read_terminals(), 1);
    }
}
#[test]
fn a_read_value_of_another_wire_version_is_malformed_and_reported() {
    let (mut h, exchange) = fixtures::Harness::reading();
    let value = fixtures::encoded_read_value(&fixtures::frame_read_value());
    h.answer(exchange, &fixtures::jig_read_record_answer(value, 22));
    h.read_malformed();
    h.link.step(Time::ZERO, Event::Lost { exchange }, &mut h.out);
    h.link.settle(&mut h.out);
    assert!(h.has(&Request::Fact { fact: Fact::UndecodableDocument }));
    assert_eq!(h.read_terminals(), 1);
}
#[test]
fn a_read_value_counts_its_discriminator_against_the_document_byte_bound() {
    let value = fixtures::encoded_read_value(&fixtures::frame_read_value());
    let bytes = len_u64(value.len());
    let limits = fixtures::read_byte_limits(bytes);
    assert_eq!(translate::reads::value(&value, &limits), Ok(c::ReadValue::Me(Box::new(fixtures::frame()))));
    let short = fixtures::read_byte_limits(bytes.checked_sub(1).unwrap());
    assert_eq!(translate::reads::value(&value, &short), Err(Undecodable::TooLarge));
}
#[test]
fn a_read_page_keeps_both_long_cursors_without_parsing_them() {
    let (mut h, exchange) = fixtures::Harness::reading();
    let value = w::ReadValue::Notes(fixtures::note_page_with_cursors());
    h.answer(exchange, &fixtures::jig_read_value_answer(&value));
    let expected = c::ReadValue::Notes(Box::new(fixtures::expected_note_page_with_cursors()));
    assert_eq!(h.read_answered(), Some(&Readout::Jig(c::ReadResult::Value(expected))));
}
#[test]
fn a_read_activity_keeps_each_undecodable_turn_in_its_page() {
    for (record, expected) in fixtures::unread_pages() {
        let (mut h, exchange) = fixtures::Harness::reading();
        h.answer(exchange, &fixtures::jig_read_value_answer(&w::ReadValue::Activity(record)));
        let expected = c::ReadValue::Activity(Box::new(expected));
        assert_eq!(h.read_answered(), Some(&Readout::Jig(c::ReadResult::Value(expected))));
    }
}

#[test]
fn me_s_projects_past_the_document_bytes_are_refused_as_too_large() {
    let value = jig_client_test_records::frame_two_projects_record();
    let mut client = *fixtures::limits().client();
    client.document_bytes =
        u64::from(value.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).checked_sub(1).unwrap();
    let limits = Limits::new(client, 4).unwrap();
    assert_eq!(translate::documents::frame(value, &limits), Err(Undecodable::TooLarge));
}

#[test]
fn a_turn_read_keeps_all_three_numbers() {
    let value = translate::reads::read(&fixtures::turn_read());
    let w::Read::Turn(value) = value else { panic!("turn read") };
    assert_eq!((value.task, value.attempt, value.turn), (7, 44, 3));
}
#[test]
fn a_turn_read_keeps_its_archive_metadata() {
    let (mut harness, exchange) = fixtures::reading_turn(&fixtures::limits());
    let answer = fixtures::jig_read_value_answer(&fixtures::single_turn_value());
    harness.answer(exchange, &answer);
    harness.answer(exchange, &answer);
    assert_eq!(
        harness.read_answered(),
        Some(&Readout::Jig(c::ReadResult::Value(c::ReadValue::Turn(Box::new(fixtures::expected_single_turn())))))
    );
    assert_eq!(harness.read_terminals(), 1);
    assert_eq!(harness.link.next_deadline(), Some(fixtures::past_two_heartbeats()));
}
#[test]
fn a_turn_at_the_document_bound_decodes() {
    let limits = fixtures::read_byte_limits(fixtures::TURN_DOCUMENT_BYTES);
    let (mut harness, exchange) = fixtures::reading_turn(&limits);
    harness.answer(exchange, &fixtures::jig_read_value_answer(&fixtures::single_turn_value()));
    assert_eq!(
        harness.read_answered(),
        Some(&Readout::Jig(c::ReadResult::Value(c::ReadValue::Turn(Box::new(fixtures::expected_single_turn())))))
    );
}
#[test]
fn a_turn_past_the_document_bound_keeps_its_size() {
    let limits = fixtures::read_byte_limits(fixtures::TURN_DOCUMENT_BYTES - 1);
    let (mut harness, exchange) = fixtures::reading_turn(&limits);
    let answer = fixtures::jig_read_value_answer(&fixtures::single_turn_value());
    harness.answer(exchange, &answer);
    harness.answer(exchange, &answer);
    assert_eq!(
        harness.read_answered(),
        Some(&Readout::Jig(c::ReadResult::None(c::ReadNone::TooLarge { bytes: fixtures::TURN_PAYLOAD_BYTES })))
    );
    assert_eq!(harness.read_terminals(), 1);
    assert_eq!(harness.link.next_deadline(), Some(fixtures::past_two_heartbeats()));
}
#[test]
fn an_undecodable_single_turn_is_malformed() {
    for body in [&[0, 4][..], &[0, 6][..], &[255][..]] {
        let value = w::ReadValue::Turn(fixtures::single_turn_record(body));
        let harness = fixtures::answered_turn(&fixtures::limits(), &fixtures::jig_read_value_answer(&value));
        assert_eq!(
            harness.read_answered(),
            Some(&Readout::Jig(c::ReadResult::None(c::ReadNone::Malformed))),
            "{body:?}"
        );
    }
}
#[test]
fn a_turn_answer_for_another_identity_is_rejected() {
    for (task, attempt, turn) in [(8, 44, 3), (7, 45, 3), (7, 44, 4)] {
        let mut record = fixtures::single_turn_record(&fixtures::full_turn());
        record.task = task;
        record.name = w::TurnName { attempt, number: turn };
        let value = w::ReadValue::Turn(record);
        let harness = fixtures::answered_turn(&fixtures::limits(), &fixtures::jig_read_value_answer(&value));
        assert_eq!(
            harness.read_answered(),
            Some(&Readout::Jig(c::ReadResult::None(c::ReadNone::Malformed))),
            "{task}/{attempt}/{turn}"
        );
    }
}
#[test]
fn the_turn_inspector_rejects_incomplete_or_false_envelopes() {
    let limits = fixtures::read_byte_limits(fixtures::TURN_DOCUMENT_BYTES - 1);
    for (label, body) in fixtures::malformed_turn_answers() {
        let harness = fixtures::answered_turn(&limits, &body);
        assert_eq!(
            harness.read_answered(),
            Some(&Readout::Jig(c::ReadResult::None(c::ReadNone::Malformed))),
            "{label}"
        );
        assert_eq!(harness.read_terminals(), 1, "{label}");
    }
}

#[test]
fn the_single_turn_decoder_uses_the_archive_bound() {
    // The archive decoder applies its TurnCarriedBytes bound.
    let archive_limits = fixtures::limits();
    assert_eq!(
        translate::turn::archive(fixtures::single_turn_record(&fixtures::full_turn()), &archive_limits),
        Ok(fixtures::expected_single_turn())
    );
}

#[test]
fn a_too_linked_read_keeps_its_bound_after_decoding() {
    let (mut h, exchange) = fixtures::Harness::reading();
    let none = w::ReadNone::TooLinked(w::ReadTooLinked { joins: 4 });
    h.answer(exchange, &fixtures::read_none_answer(none));
    assert_eq!(h.read_answered(), Some(&Readout::Jig(c::ReadResult::None(c::ReadNone::TooLinked { joins: 4 }))));
}

#[test]
fn source_text_reads_keep_offsets_and_reject_false_continuations() {
    let limits = fixtures::limits();
    let field = c::TaskTextField::Result;
    let w::Read::TaskText(read) = translate::reads::read(&c::Read::TaskText { task: 7, field, from: 127 }) else {
        panic!("source read")
    };
    assert_eq!(read.from, 127);
    assert_eq!((&read.field), &w::TaskTextField::Result);
    for (from, total, next, text, valid) in [
        (127, 130, None, "éZ", true),
        (127, 131, Some(130), "éZ", true),
        (127, 131, None, "éZ", false),
        (127, 131, Some(127), "éZ", false),
        (127, 126, None, "", false),
        (127, 131, Some(127), "", false),
        (u64::MAX, u64::MAX, None, "éZ", false),
    ] {
        let value = w::ReadValue::TaskText(w::TaskText {
            task: 7,
            field: w::TaskTextField::Result,
            from,
            total,
            next,
            words: Box::from(text.as_bytes()),
        });
        let mut bytes = skein_lib::Writer::new(
            usize::try_from(value.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
        );
        value.write(&jig_client_protocol_wire::CEILINGS, &mut bytes).unwrap();
        let decoded = translate::reads::value(&bytes.finish(), &limits);
        assert_eq!(decoded.is_ok(), valid, "{from} {total} {next:?}");
        if let Ok(c::ReadValue::TaskText(page)) = decoded {
            assert_eq!(page.text.bytes(), text.as_bytes());
        }
    }
}

#[test]
fn a_source_text_read_accepts_the_members_wire_ceiling() {
    const TASK: u64 = 7;
    const FROM: u64 = 127;
    const PIECE_BYTES: u32 = w::CEILINGS.task_text_words;
    // Room for the full piece plus the read value and owned envelope.
    const DOCUMENT_BYTES: u64 = 131_072;
    let limits = fixtures::read_byte_limits(DOCUMENT_BYTES);
    let mut harness = fixtures::Harness::with_hello(&limits);
    let field = c::TaskTextField::Result;
    let exchange = harness.read(Readable::Jig(c::Read::TaskText { task: TASK, field, from: FROM }));
    let mut words = skein_lib::bytes::zeroed(skein_lib::length::usize_of(PIECE_BYTES));
    words.fill(b'x');
    let total = FROM.checked_add(u64::from(PIECE_BYTES)).expect("the source offset fits");
    let value = w::ReadValue::TaskText(w::TaskText {
        task: TASK,
        field: w::TaskTextField::Result,
        from: FROM,
        total,
        next: None,
        words: words.clone(),
    });
    harness.answer(exchange, &fixtures::jig_read_value_answer(&value));
    let Some(Readout::Jig(c::ReadResult::Value(c::ReadValue::TaskText(page)))) = harness.read_answered() else {
        panic!("the source text must decode: {:?}", harness.read_answered());
    };
    assert_eq!((page.task, page.field, page.from, page.total, page.next), (TASK, field, FROM, total, None));
    assert!(page.text.bytes() == words.as_ref(), "the chunk must be kept whole");
    assert!(!harness.has(&Request::Fact { fact: Fact::UndecodableDocument }));
}

#[test]
fn a_tasks_read_is_sent_with_its_project() {
    let read = c::Read::Notes { scope: c::NoteScope::Tasks { project: 7 }, description: None, after: None };
    let w::Read::Notes(value) = translate::reads::read(&read) else { panic!("notes read") };
    let w::NoteScope::Tasks(scope) = &value.scope else { panic!("tasks scope") };
    assert_eq!(scope.project, 7);
    assert_eq!((&value.description), &None);
}

#[test]
fn a_tasks_scope_is_refused_for_both_client_writes() {
    let limits = fixtures::limits();
    let empty = c::Text::new(Box::new([]), 0).unwrap();
    for (ask, path) in [
        (
            c::Ask::EditNote {
                project: 7,
                note: 1,
                scope: c::NoteScope::Tasks { project: 7 },
                revision: c::Revision { value: 1 },
                description: empty.clone(),
                body: empty,
                references: skein_lib::List::with_capacity(0),
            },
            w::paths::EDIT_NOTE_SCOPE,
        ),
        (
            c::Ask::DeleteNote {
                project: 7,
                note: 1,
                scope: c::NoteScope::Tasks { project: 7 },
                revision: c::Revision { value: 1 },
            },
            w::paths::DELETE_NOTE_SCOPE,
        ),
    ] {
        assert_eq!(
            translate::asks::ask(&ask, limits.wire()),
            Err(w::Problem { path, reason: skein_codec::Reason::Malformed })
        );
    }
}

#[test]
fn a_tasks_scope_on_a_note_row_is_undecodable() {
    let limits = fixtures::limits();
    let page = jig_client_test_records::scoped_notes_page();
    let mut rows = Reader::new(page.rows.as_ref());
    let bytes = skein_codec::piece::split(&mut rows).unwrap().unwrap();
    let source = w::Note::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap();
    for (scope, readable) in [
        (w::NoteScope::Task(w::NoteScopeTask { project: 13, task: 19 }), true),
        (w::NoteScope::Tasks(w::NoteScopeTasks { project: 13 }), false),
    ] {
        let mut parts = source.clone();
        parts.scope = scope;
        let record = parts;
        let result = translate::pages::note_fields(&record, &limits);
        if readable {
            assert_eq!(result.unwrap().scope, c::NoteScope::Task { project: 13, task: 19 });
        } else {
            assert_eq!(result, Err(translate::piece_problem(skein_codec::Reason::Malformed)));
        }
    }
}

#[test]
fn a_family_read_past_the_envelope_bound_is_refused() {
    let limits = fixtures::limits();
    let mut h = fixtures::Harness::new(&limits);
    let record = Family {
        family: 19,
        version: 23,
        bytes: skein_lib::bytes::zeroed(skein_lib::usize_of(limits.wire().owned_record)),
    };
    h.link.step(
        Time::ZERO,
        Event::Read {
            read: fixtures::READ,
            what: Readable::Family { scope: c::Scope::Own, window: c::Window { rows: 2, after: None }, record },
        },
        &mut h.out,
    );
    h.link.settle(&mut h.out);
    assert_eq!(h.read_answered(), Some(&Readout::Jig(c::ReadResult::None(c::ReadNone::Unreachable))));
    assert_eq!(h.exchanges(), 0);
}

mod output;
