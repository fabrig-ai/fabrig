use super::*;
use crate::translate::{Undecodable, documents, live};
use skein_lib::length::len_u64;
// Two empty rows carry two u32 lengths (skein/docs/design/data/codec/README.md, 3).
#[test]
fn piece_lengths_share_the_document_byte_bound() {
    const PIECE_BYTES: usize = 8;
    let bytes = [0_u8; PIECE_BYTES];
    let size = u64::try_from(PIECE_BYTES).unwrap();
    for (most, expected) in [
        (size, Ok(Some(Box::<[u8]>::from([])))),
        (
            size.checked_sub(1).unwrap(),
            Err(w::Problem { path: w::paths::OWNED_RECORD, reason: skein_codec::Reason::Bound }),
        ),
    ] {
        let limits = fixtures::limits_for_document(most);
        let mut reader = Reader::new(&bytes);
        let mut sum = 0_u64;
        translate::next_piece(&mut reader, &mut sum, &limits).expect("first row fits both bounds");
        assert_eq!(translate::next_piece(&mut reader, &mut sum, &limits), expected);
    }
}

#[test]
fn an_overlong_chip_list_keeps_split_sum_and_decode_order() {
    const ROW_BOUND: u32 = 1;
    const EMPTY_ROW_BYTES: usize = 4; // Its u32 length.
    let first = fixtures::chip_pieces(ROW_BOUND);
    let mut bytes = skein_lib::Writer::new(first.len().checked_add(EMPTY_ROW_BYTES).unwrap());
    bytes.put(&first).unwrap();
    // The row past the count bound has valid framing and an empty, undecodable record.
    bytes.put(&0_u32.to_be_bytes()).unwrap();
    let bytes = bytes.finish();
    let size = len_u64(bytes.len());
    for (most, problem) in [
        (size, w::Problem { path: w::paths::CHIP_ROWS, reason: skein_codec::Reason::Short }),
        (size.checked_sub(1).unwrap(), w::Problem { path: w::paths::OWNED_RECORD, reason: skein_codec::Reason::Bound }),
    ] {
        let limits = fixtures::limits_for_document(most);
        assert_eq!(documents::chip_piece(&bytes, &limits, ROW_BOUND), Err(problem));
    }
}

#[test]
fn a_me_record_becomes_the_contract_s_me() {
    assert_eq!(documents::frame(fixtures::frame_record(), &fixtures::limits()), Ok(fixtures::frame()));
}
#[test]
fn a_task_one_row_past_the_client_s_limit_is_refused() {
    assert_eq!(
        documents::task(fixtures::task_with_lineage(3), &fixtures::limits()),
        Err(Undecodable::Bound(w::paths::OWNED_RECORD))
    );
}
#[test]
fn a_run_text_keeps_its_turn_retry_and_offsets() {
    assert_eq!(live::run_text(fixtures::text_record(), &fixtures::limits()), Ok(fixtures::run_text_expected()));
}

#[test]
fn a_chip_in_each_phase_becomes_the_contract_s_chip() {
    for (record, expected) in fixtures::phases() {
        assert_eq!(documents::chip(record, &fixtures::limits()), Ok(expected));
    }
}

fn a_task_keeps_every_supplied_field() {
    assert_eq!(documents::task(fixtures::task_record(), &fixtures::limits()), Ok(fixtures::task()));
}

fn a_tasks_keeps_every_supplied_field() {
    assert_eq!(documents::tasks(fixtures::tasks_record(), &fixtures::limits()), Ok(fixtures::tasks()));
}

fn a_owner_deployment_keeps_every_supplied_field() {
    assert_eq!(documents::deployment(fixtures::deployment_record(), &fixtures::limits()), Ok(fixtures::deployment()));
}

#[test]
fn a_deployment_census_keeps_its_independent_bounds_and_absence() {
    for census in [None, Some(jig_client_test_records::bounded_store_census_record())] {
        let mut parts = fixtures::deployment_record();
        parts.census = census.clone();
        let record = parts;
        let limits = fixtures::limits_for_document(65_536);
        let client = documents::deployment(record, &limits).unwrap();
        match (census, client.census) {
            (None, None) => (),
            (Some(wire), Some(actual)) => {
                assert_eq!((actual.commit, actual.since), (wire.commit, wire.since));
                assert_eq!(actual.keyspaces.len(), 129);
                for (actual, wire) in actual.keyspaces.iter().zip(wire.keyspaces.iter()) {
                    assert_eq!(actual.prefix.as_ref(), wire.prefix.as_ref());
                    assert_eq!(actual.name.as_bytes(), wire.name.as_ref());
                    assert_eq!(
                        (actual.rows, actual.keys, actual.values, actual.puts, actual.erases, actual.written),
                        (wire.rows, wire.keys, wire.values, wire.puts, wire.erases, wire.written)
                    );
                    assert_eq!(actual.heads.len(), 8);
                    for (actual, wire) in actual.heads.iter().zip(wire.heads.iter()) {
                        assert_eq!((actual.head, actual.rows), (wire.head, wire.rows));
                    }
                }
            }
            _ => panic!("census presence preserved"),
        }
    }
}

fn a_owner_project_keeps_every_supplied_field() {
    assert_eq!(documents::project(fixtures::project_record(), &fixtures::limits()), Ok(fixtures::project()));
}

fn a_run_state_keeps_every_supplied_field() {
    assert_eq!(live::run_state(fixtures::run_state_record(), &fixtures::limits()), Ok(fixtures::run_state()));
}

fn a_current_call_keeps_every_supplied_field() {
    assert_eq!(live::current_call(fixtures::current_call_record(), &fixtures::limits()), Ok(fixtures::current_call()));
}
fn a_task_piece_with_a_partial_header_is_malformed() {
    assert_eq!(
        documents::task(fixtures::task_with_piece(&[1, 0, 0]), &fixtures::limits()),
        Err(Undecodable::Malformed)
    );
}
fn a_task_piece_past_its_end_is_malformed() {
    assert_eq!(
        documents::task(fixtures::task_with_piece(&[5, 0, 0, 0, 1]), &fixtures::limits()),
        Err(Undecodable::Malformed)
    );
}
#[test]
fn a_document_at_its_measured_limit_is_admitted() {
    let record = fixtures::frame_record();
    let limits = fixtures::limits_for_document(u64::from(
        record.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"),
    ));
    assert_eq!(documents::frame(record, &limits), Ok(fixtures::frame()));
}
#[test]
fn a_document_one_byte_past_its_measured_limit_is_refused() {
    let record = fixtures::frame_record();
    let limits = fixtures::limits_for_document(
        u64::from(record.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"))
            .checked_sub(1)
            .unwrap(),
    );
    assert_eq!(documents::frame(record, &limits), Err(Undecodable::TooLarge));
}
#[test]
fn whole_received_text_keeps_its_ceiling_beside_narrowed_outgoing_bodies() {
    let base = fixtures::limits();
    for long_text in [32, 8192, w::CEILINGS.document_text_bytes + 1] {
        let client = jig_client_domain::Limits {
            long_text,
            document_bytes: u64::from(w::CEILINGS.owned_record),
            ask_bytes: u64::from(u32::MAX),
            ..*base.client()
        };
        let limits = Limits::new(client, base.exchanges()).expect("whole text limits");
        assert_eq!(limits.receiving().call_input, w::CEILINGS.call_input);
        for bounds in [limits.wire(), limits.receiving()] {
            assert_eq!(bounds.document_text_bytes, w::CEILINGS.document_text_bytes);
            assert_eq!(bounds.specification_words, w::CEILINGS.specification_words);
            assert_eq!(bounds.word_words, w::CEILINGS.word_words);
            assert_eq!(bounds.activity_words_words, w::CEILINGS.activity_words_words);
            assert_eq!(bounds.run_text_text, w::CEILINGS.run_text_text);
            assert_eq!(bounds.edit_note_body, long_text.min(w::CEILINGS.edit_note_body));
            assert_eq!(bounds.message_words, long_text.min(w::CEILINGS.message_words));
            assert_eq!(bounds.stop_reason, long_text.min(w::CEILINGS.stop_reason));
            assert_eq!(bounds.answer_question_words, long_text.min(w::CEILINGS.answer_question_words));
        }
    }
}

#[test]
fn document_decodes_borrow_the_kept_bounds() {
    let limits = fixtures::limits();
    let bounds = limits.receiving();
    assert_eq!(documents::frame(fixtures::frame_record(), &limits), Ok(fixtures::frame()));
    assert!(core::ptr::eq(bounds, limits.receiving()), "decoders retain the same receiving bounds");
}
#[test]
fn invalid_receiving_limits_are_refused_at_construction() {
    let limits = fixtures::limits();
    let client = jig_client_domain::Limits { text: u32::MAX, ..*limits.client() };
    assert_eq!(Limits::new(client, limits.exchanges()), Err(Unusable::Limits));
}

#[test]
fn a_run_text_without_optional_values_keeps_their_absence() {
    assert_eq!(live::run_text(fixtures::run_text_record(), &fixtures::limits()), Ok(fixtures::run_text()));
}
#[test]
fn a_task_at_its_row_bound_is_admitted() {
    assert_eq!(
        documents::task(fixtures::task_at_row_bound(), &fixtures::limits()),
        Ok(fixtures::task_with_two_chips())
    );
}
#[test]
fn run_text_past_the_text_knob_reads_whole() {
    let run = live::run_text(fixtures::run_text_past_text_knob(), &fixtures::limits()).unwrap();
    assert_eq!(run.text.bytes(), fixtures::RUN_TEXT_PAST_TEXT_KNOB);
}
#[test]
fn an_account_later_keeps_its_optional_wall() {
    for until in [None, Some(0), Some(u64::MAX)] {
        assert_eq!(
            documents::deployment(fixtures::with_account(until), &fixtures::limits()),
            Ok(fixtures::account_expected(until))
        );
    }
}

#[test]
fn a_raw_live_call_keeps_its_provider_retry_and_start() {
    assert_eq!(live::live_call(fixtures::raw_live_call(), &fixtures::limits()), Ok(fixtures::raw_live_call_expected()));
}
#[test]
fn a_decoded_live_call_keeps_its_committed_call() {
    // The fixture expects every supplied field and no answer kind.
    assert_eq!(
        live::live_call(fixtures::decoded_live_call(), &fixtures::limits()),
        Ok(fixtures::decoded_live_call_expected())
    );
}

#[test]
fn malformed_task_pieces_are_refused() {
    table([
        ("a_task_piece_with_a_partial_header_is_malformed", a_task_piece_with_a_partial_header_is_malformed),
        ("a_task_piece_past_its_end_is_malformed", a_task_piece_past_its_end_is_malformed),
    ]);
}

type Case = (&'static str, fn());

fn table<const N: usize>(cases: [Case; N]) {
    skein_rows::check(cases, |case| case());
}

#[test]
fn documents_keep_every_supplied_field() {
    table([
        ("a_task_keeps_every_supplied_field", a_task_keeps_every_supplied_field),
        ("a_tasks_keeps_every_supplied_field", a_tasks_keeps_every_supplied_field),
        ("a_owner_deployment_keeps_every_supplied_field", a_owner_deployment_keeps_every_supplied_field),
        ("a_owner_project_keeps_every_supplied_field", a_owner_project_keeps_every_supplied_field),
        ("a_run_state_keeps_every_supplied_field", a_run_state_keeps_every_supplied_field),
        ("a_current_call_keeps_every_supplied_field", a_current_call_keeps_every_supplied_field),
    ]);
}

#[test]
fn a_resource_path_at_its_segment_bound_is_decoded_past_the_row_bound() {
    let mut expected = fixtures::task();
    let c::TaskContractDocument::Approval { part, .. } = &mut expected.result_contract else { panic!("approval") };
    let mut path = skein_lib::List::with_capacity(4);
    for _ in 0_u32..4 {
        path.push(Box::from(b"segment".as_slice())).unwrap();
    }
    part.key = c::PartKey::Path(path);
    assert_eq!(documents::task(fixtures::task_with_resource_path(4), &fixtures::limits()), Ok(expected));
}

#[test]
fn a_resource_path_one_segment_past_its_bound_is_refused() {
    assert_eq!(
        documents::task(fixtures::task_with_resource_path(5), &fixtures::limits()),
        Err(Undecodable::Bound(w::paths::PART_KEY_PATH_VALUE))
    );
}

#[test]
fn an_authority_uses_its_own_bound_beyond_the_document_rows() {
    let limits = fixtures::limits();
    assert_eq!(limits.client().rows, 2);
    let (record, expected) = fixtures::task_with_authority_grants(limits.client().authority);
    assert_eq!(documents::task(record, &limits), Ok(expected));
    let (record, _) = fixtures::task_with_authority_grants(limits.client().authority + 1);
    assert_eq!(documents::task(record, &limits), Err(Undecodable::Bound(w::paths::OWNED_RECORD)));
}

fn catalogue_frame(address: &[u8]) -> w::Me {
    let row = w::ProviderOffer {
        provider: 37,
        key_bytes: 256,
        name: w::DocumentText { bytes: b"Arbitrary".as_slice().into(), cut: false },
        sign_in: true,
        key: true,
        programs_cut: false,
        none: false,
        signed_in_plan: true,
        programs: skein_lib::List::with_capacity(0),
        manage_usage: Some(address.into()),
    };
    let mut writer = skein_lib::Writer::new(
        usize::try_from(row.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    row.write(&jig_client_protocol_wire::CEILINGS, &mut writer).unwrap();
    let bytes = writer.finish();
    let mut writer = skein_lib::Writer::new(bytes.len().checked_add(4).unwrap());
    skein_codec::piece::write(&mut writer, &bytes).unwrap();
    let mut frame = fixtures::frame_record();
    frame.providers = writer.finish();
    frame
}
#[test]
fn catalogue_addresses_are_checked_before_publication() {
    for address in [b"ftp://x".as_slice(), b"https:///", b"https://x/\""] {
        assert_eq!(documents::frame(catalogue_frame(address), &fixtures::limits()), Err(Undecodable::Malformed));
    }
}
#[test]
fn catalogue_keeps_the_configured_provider_words() {
    let frame = documents::frame(catalogue_frame(b"https://usage.example/"), &fixtures::limits()).unwrap();
    let row = frame.providers.get(0).unwrap();
    assert_eq!(row.provider, 37);
    assert_eq!(row.name.bytes(), b"Arbitrary");
    assert!(row.sign_in && row.key && row.signed_in_plan);
}

fn repeated_catalogue(count: usize) -> w::Me {
    let mut frame = catalogue_frame(b"https://usage.example/");
    let mut writer = skein_lib::Writer::new(frame.providers.len().checked_mul(count).unwrap());
    for _ in 0..count {
        writer.put(&frame.providers).unwrap();
    }
    frame.providers = writer.finish();
    frame
}
#[test]
fn catalogue_repeated_providers_are_refused() {
    assert_eq!(documents::frame(repeated_catalogue(2), &fixtures::limits()), Err(Undecodable::Malformed));
}
#[test]
fn catalogue_row_capacity_is_bounded() {
    assert_eq!(
        documents::frame(repeated_catalogue(3), &fixtures::limits()),
        Err(Undecodable::Bound(w::paths::OWNED_RECORD))
    );
}

fn redirect_frame(bound: u32) -> w::Me {
    let mut parts = fixtures::frame_record();
    parts.redirect_bytes = bound;
    parts
}
#[test]
fn the_redirect_bound_at_the_wire_bound_is_advertised() {
    let limits = fixtures::limits();
    assert_eq!(
        documents::frame(redirect_frame(limits.wire().keyed_value_some), &limits).unwrap().redirect_bytes,
        limits.wire().keyed_value_some
    );
}
#[test]
fn a_redirect_bound_past_the_wire_bound_is_refused() {
    let limits = fixtures::limits();
    assert_eq!(
        documents::frame(redirect_frame(limits.wire().keyed_value_some + 1), &limits),
        Err(Undecodable::Bound(w::paths::OWNED_RECORD))
    );
}

#[test]
fn task_settings_revisions_cross_into_the_client_document() {
    for settings in [
        None,
        Some(c::TaskSettings { task: 7, run: None, newest: 9 }),
        Some(c::TaskSettings { task: 7, run: Some(6), newest: 9 }),
    ] {
        let mut parts = fixtures::task_record();
        parts.settings = None;
        if let Some(value) = settings {
            parts.settings = Some(w::TaskSettings { task: value.task, run: value.run, newest: value.newest });
        }
        let record = parts;
        let task = documents::task(record, &fixtures::limits()).expect("task document");
        assert_eq!(task.settings, settings);
    }
}

#[test]
fn unread_words_cross_into_the_client_document_empty_and_full() {
    use skein_lib::List;
    let limits = fixtures::limits_for_document(u64::from(w::CEILINGS.owned_record));
    for count in [0, w::CEILINGS.task_unread] {
        let mut parts = fixtures::task_record();
        let mut expected = fixtures::task();
        parts.unread = List::with_capacity(count);
        expected.unread = List::with_capacity(count);
        for message in 0..count {
            let by = if message % 2 == 0 { c::Requester::Person(42) } else { c::Requester::Task(41) };
            let sender = match by {
                c::Requester::Person(value) => w::Requester::Person(w::RequesterPerson { value }),
                c::Requester::Task(value) => w::Requester::Task(w::RequesterTask { value }),
                c::Requester::Deployment { .. } => unreachable!(),
            };
            let head = Box::<[u8]>::from([b'x'; 256]);
            parts
                .unread
                .push(w::UnreadWords {
                    message: u64::from(message),
                    by: sender,
                    at: 77,
                    seen: message % 2 == 0,
                    head: head.clone(),
                    bytes: 300,
                })
                .unwrap();
            expected
                .unread
                .push(c::UnreadWords {
                    message: u64::from(message),
                    by,
                    at: skein_lib::Wall::from_nanos(77),
                    seen: message % 2 == 0,
                    head: c::Text::new(head, 256).unwrap(),
                    bytes: 300,
                })
                .unwrap();
        }
        let record = parts;
        let actual = documents::task(record, &limits).unwrap();
        assert_eq!(actual.unread.len(), expected.unread.len());
        for (actual, expected) in actual.unread.iter().zip(expected.unread.iter()) {
            assert_eq!(actual.message, expected.message);
            assert_eq!(actual.by, expected.by);
            assert_eq!(actual.at, expected.at);
            assert_eq!(actual.seen, expected.seen);
            assert_eq!(actual.head, expected.head);
            assert_eq!(actual.bytes, expected.bytes);
        }
    }
}

#[test]
fn chip_phases_refuse_missing_end_time_and_retry_notice() {
    let limits = fixtures::limits();
    let backing_off =
        w::ChipPhase::Active(w::ChipPhaseActive { value: w::RunStage::BackingOff(w::RunStageBackingOff { until: 0 }) });
    for (phase, compact) in [(w::ChipPhase::Ended, w::Phase::Ended), (backing_off, w::Phase::BackingOff)] {
        for present in [false, true] {
            let w::Fact::Chip(root) = fixtures::chip_root_fact() else { panic!("chip root") };
            let mut root = root;
            let mut fields = root.value;
            fields.phase = compact.clone();
            root.value = fields;
            let mut details = fixtures::wire_owner_chip_details_row();
            let mut fields = details.value;
            if present {
                fields.ended_at = Some(0);
                fields.retry = Some(w::RetryNotice::Refused(w::RetryNoticeRefused { count: 0, reason: None }));
            }
            details.value = fields;
            let chip = fixtures::chip_from_rows(&[
                w::Fact::Chip(root),
                w::Fact::ChipPhase(w::ChipPhaseRow {
                    parent: Some(0),
                    value: w::ChipPhaseOwnerFields { phase: phase.clone(), details: 2 },
                }),
                w::Fact::ChipDetails(Box::new(details)),
            ]);
            let decoded = documents::chip(chip, &limits);
            if present {
                assert!(decoded.is_ok(), "zero-valued required facts are supplied");
            } else {
                assert_eq!(decoded, Err(Undecodable::Malformed));
            }
        }
    }
}

#[test]
fn receiving_inventory_bounds_keep_their_schema_ceilings() {
    let base = fixtures::limits();
    let client = jig_client_domain::Limits {
        rows: 32,
        text: 8192,
        long_text: 262_144,
        turn_text: 8192,
        turn_bytes: 8192,
        document_bytes: u64::from(w::CEILINGS.owned_record),
        ask_bytes: u64::from(u32::MAX),
        ..*base.client()
    };
    let limits = Limits::new(client, base.exchanges()).unwrap();
    assert_eq!(limits.wire().word_words, 262_144);
    assert_eq!(limits.wire().activity_words_words, 262_144);
    assert_eq!(limits.wire().message_words, 262_144);
    assert_eq!(limits.wire().answer_question_words, 262_144);
    assert_eq!(limits.wire().create_tasks, 1_048_576);
    assert_eq!(limits.wire().charter_instructions, 1_114_240);
    assert_eq!(limits.wire().propose_settings_items, 1_114_240);
    assert_eq!(limits.wire().change_settings_items, 1_114_240);
    assert_eq!(limits.wire().charter_alternatives, 63);
    assert_eq!(limits.wire().policy_edit_templates_overrides, 16);
    assert_eq!(limits.wire().setting_model_efforts, 16);
    assert_eq!(limits.wire().setting_policy_templates, 16);
    assert_eq!(limits.receiving().settings_document_settings, 512);
    assert_eq!(limits.wire().model_set_names_names_item, 4096);
    assert_eq!(limits.wire().setting_model_name, 4096);
    assert_eq!(limits.wire().setting_model_program_some, 32);
    assert_eq!(limits.wire().setting_model_effort_some, 32);
    assert_eq!(limits.wire().setting_model_efforts_item, 32);
}

#[test]
fn hold_words_decode_whole_past_the_text_preview_bound() {
    let defaults = fixtures::limits();
    let client = jig_client_domain::Limits { long_text: 128, ..*defaults.client() };
    let limits = Limits::new(client, defaults.exchanges()).unwrap();
    let cases: [(Box<[u8]>, bool); 2] = [(Box::new([b'x'; 1024]), true), (Box::new([b'x'; 1025]), false)];
    for (bytes, accepted) in cases {
        let mut parts = jig_client_test_records::hold_record();
        parts.words = Some(w::DocumentText { bytes: bytes.clone(), cut: false });
        assert!(parts.measure(limits.wire()).is_ok(), "the document text ceiling is independent of the hold limit");
        let mut task = fixtures::task_record();
        task.hold = Some(parts);
        let decoded = documents::task(task, &limits);
        if accepted {
            let words = decoded.unwrap().hold.unwrap().words.unwrap();
            assert_eq!(words.bytes.bytes(), bytes.as_ref());
            assert!(!words.cut);
        } else {
            assert_eq!(decoded, Err(Undecodable::Bound(w::paths::OWNED_RECORD)));
        }
    }
}

#[test]
fn document_text_is_received_at_its_wire_ceiling_not_the_outgoing_bound() {
    let base = fixtures::limits();
    let client = jig_client_domain::Limits {
        long_text: 1024,
        document_bytes: u64::from(w::CEILINGS.owned_record),
        ..*base.client()
    };
    let limits = Limits::new(client, base.exchanges()).unwrap();
    for (size, accepted) in [(w::CEILINGS.document_text_bytes, true), (w::CEILINGS.document_text_bytes + 1, false)] {
        let mut bytes = skein_lib::bytes::zeroed(usize::try_from(size).unwrap());
        bytes.fill(b'x');
        let record = w::DocumentText { bytes, cut: false };
        let mut frame = fixtures::frame_record();
        let mut party = frame.party;
        party.login = record.clone();
        frame.party = party;
        let decoded = documents::frame(frame, &limits);
        if accepted {
            let decoded = decoded.unwrap();
            assert_eq!(decoded.party.login.bytes.bytes(), record.bytes.as_ref());
            assert!(!decoded.party.login.cut);
        } else {
            assert_eq!(decoded, Err(Undecodable::Bound(w::paths::DOCUMENT_TEXT_BYTES)));
        }
    }
}

#[test]
fn a_task_waiting_on_its_question_round_trips_through_the_wire_and_link() {
    let limits = fixtures::limits();
    let mut parts = fixtures::task_record();
    parts.waits_on = w::WaitsOn::Question(w::WaitsOnQuestion { number: 7 });
    let record = parts;
    let mut bytes = skein_lib::Writer::new(
        usize::try_from(record.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    record.write(&jig_client_protocol_wire::CEILINGS, &mut bytes).unwrap();
    let bytes = bytes.finish();
    let record = w::Task::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap();
    let task = documents::task(record, &limits).unwrap();
    assert_eq!(task.waits_on, c::WaitsOn::Question { number: 7 });
}

#[test]
fn a_concluded_refusal_decodes_its_concluding_wall() {
    let limits = fixtures::limits();
    let at = 123_456;
    let wire = w::Refusal::Concluded(w::RefusalConcluded { at });
    let mut bytes = skein_lib::Writer::new(
        usize::try_from(wire.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    wire.write(&jig_client_protocol_wire::CEILINGS, &mut bytes).unwrap();
    let wire = w::Refusal::decode(limits.wire(), &mut Reader::new(&bytes.finish())).unwrap();
    assert_eq!(
        translate::answers::refusal(&wire, &limits),
        Ok(c::Refusal::Concluded { at: skein_lib::Wall::from_nanos(at) })
    );
}

#[test]
fn a_task_document_reads_every_wait_form_in_wire_order() {
    let limits = fixtures::limits();
    let (wire, expected) = jig_client_test_records::structured_waits();
    let mut record = fixtures::task_record();
    record.waits = wire;
    record.wait_count = 13;
    let bytes = record.encode(limits.receiving()).unwrap();
    let record = w::Task::decode(limits.receiving(), &mut Reader::new(&bytes)).unwrap();
    let task = documents::task(record, &limits).unwrap();
    assert_eq!(task.waits, expected);
    assert_eq!(task.wait_count, 13);
}

#[test]
fn a_task_document_reads_received_questions_apart_from_its_own_waits() {
    use c::waits::{DeferUntil, WaitDeferral};
    use skein_lib::{List, Wall};
    let limits = fixtures::limits();
    let (wire, client) = jig_client_test_records::structured_waits();
    let plain = wire.get(4).expect("wire question fixture").clone();
    let expected = client.get(4).expect("client question fixture").clone();
    assert_eq!(plain.kind, w::WaitKind::Question);
    let mut deferred = plain.clone();
    deferred.object = w::WaitObject::Question(w::WaitQuestion { number: 24, answerer: 29 });
    deferred.since = deferred.since.checked_add(1).expect("later question in fixture");
    deferred.deferral = Some(w::WaitDeferral {
        until: w::WaitUntil::Answer(w::WaitUntilAnswer { question: 5 }),
        words: b"waiting for the decision".as_slice().into(),
        since: 41,
    });
    let mut record = fixtures::task_record();
    record.received = List::from_boxed(Box::new([plain, deferred]));
    record.received_count = 3;
    let bytes = record.encode(limits.receiving()).expect("task document fits");
    let record = w::Task::decode(limits.receiving(), &mut Reader::new(&bytes)).expect("task document decodes");
    let task = documents::task(record, &limits).expect("task document translates");
    let mut expected_deferred = expected.clone();
    expected_deferred.object = c::WaitObject::Question { number: 24, answerer: 29 };
    expected_deferred.since = Wall::from_nanos(expected.since.as_nanos().checked_add(1).expect("later question"));
    expected_deferred.deferral = Some(WaitDeferral {
        until: DeferUntil::Answer { question: 5 },
        words: c::Text::new(b"waiting for the decision".as_slice().into(), 200).expect("bounded reason"),
        since: Wall::from_nanos(41),
    });
    assert!(task.waits.is_empty());
    assert_eq!(task.wait_count, 0);
    assert_eq!(task.received.as_slice(), &[expected, expected_deferred]);
    assert_eq!(task.received_count, 3);
}

#[test]
fn a_task_document_reads_the_descendants_wait_and_the_separate_nearest() {
    use skein_lib::Wall;
    let limits = fixtures::limits();
    let (wire, client) = jig_client_test_records::structured_waits();
    let mut record = fixtures::task_record();
    let mut wait = wire.get(0).unwrap().clone();
    wait.task = 71;
    record.wait = Some(wait);
    record.nearest = Some(w::Nearest { at: 59, then: w::AtBound::Hold, kind: w::WaitKind::Resource });
    let bytes = record.encode(limits.receiving()).unwrap();
    let record = w::Task::decode(limits.receiving(), &mut Reader::new(&bytes)).unwrap();
    let task = documents::task(record, &limits).unwrap();
    let mut expected = client.get(0).unwrap().clone();
    expected.task = 71;
    assert_eq!(task.wait, Some(expected));
    assert_eq!(
        task.nearest,
        Some(c::Nearest { at: Wall::from_nanos(59), then: c::AtBound::Hold, kind: c::WaitKind::Resource })
    );
}

#[test]
fn a_task_line_reads_the_descendants_wait_and_the_separate_nearest() {
    use skein_lib::Wall;
    let limits = fixtures::limits();
    let (wire, client) = jig_client_test_records::structured_waits();
    let mut record = jig_client_test_records::task_line_record();
    let mut wait = wire.get(0).unwrap().clone();
    wait.task = 71;
    record.wait = Some(wait);
    record.nearest = Some(w::Nearest { at: 59, then: w::AtBound::Hold, kind: w::WaitKind::Resource });
    let bytes = record.encode(limits.receiving()).unwrap();
    let record = w::TaskLine::decode(limits.receiving(), &mut Reader::new(&bytes)).unwrap();
    let line = translate::queries::line(&record, &limits).unwrap();
    let mut expected = client.get(0).unwrap().clone();
    expected.task = 71;
    assert_eq!(line.wait, Some(expected));
    assert_eq!(
        line.nearest,
        Some(c::Nearest { at: Wall::from_nanos(59), then: c::AtBound::Hold, kind: c::WaitKind::Resource })
    );
}

#[test]
fn wait_hold_chips_decode_with_their_words() {
    const WORDS: &[u8] = b"Waited 24 h for a reply";
    let limits = fixtures::limits();
    let mut held = jig_client_test_records::hold_record();
    held.words = Some(w::DocumentText { bytes: WORDS.into(), cut: false });
    for (reason, expected) in
        [(w::HoldCategory::Waited, c::HoldCategory::Waited), (w::HoldCategory::Deadline, c::HoldCategory::Deadline)]
    {
        held.reason = reason;
        let mut task = fixtures::task_record();
        task.hold = Some(held.clone());
        let read = documents::task(task, &limits).unwrap().hold.expect("decoded hold");
        assert_eq!(read.reason, expected);
        let words = read.words.expect("wait source's words");
        assert_eq!(words.bytes.bytes(), WORDS);
        assert!(!words.cut);
    }
}

#[test]
fn a_chip_reads_a_name_from_the_wire_separately_from_its_title() {
    let limits = fixtures::limits();
    for name in [Some(b"Away mode".as_slice()), None] {
        let original = fixtures::chip_record();
        let mut reader = Reader::new(&original.rows);
        let mut rows = skein_lib::List::with_capacity(3);
        for index in 0_u32..3 {
            let bytes = skein_codec::piece::split(&mut reader).unwrap().unwrap();
            let mut fact = w::Fact::decode(limits.wire(), &mut Reader::new(&bytes)).unwrap();
            if index == 0 {
                let w::Fact::Chip(row) = &mut fact else { panic!("chip root") };
                row.value.name = match name {
                    Some(name) => Some(Box::from(name)),
                    None => None,
                };
            }
            rows.push(fact).unwrap();
        }
        assert!(reader.is_empty());
        let wire = fixtures::chip_from_rows(rows.as_slice());
        let mut expected = fixtures::chip();
        expected.name = match name {
            Some(name) => Some(c::Text::new(name.into(), c::TASK_NAME_BYTES).unwrap()),
            None => None,
        };
        assert_eq!(documents::chip(wire, &limits), Ok(expected));
    }
}
