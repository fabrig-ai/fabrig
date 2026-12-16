use super::fixtures::{self, SIZES_LARGE, SIZES_ONE_SLOT};
use crate::Kind;
use crate::Record;
use crate::sizes::{Cap, Sizes, WorkerCap, engine_cap, largest_body, limits, worker_cap};
use crate::v22::{
    self, OutputBegin, OutputChunk, OutputEnd, OutputEnding, OutputGap, OutputPart, OutputPipe, OutputRun,
};
use skein_lib::{List, bytes::zeroed, usize_of};

#[test]
fn output_kind_sizes_follow_the_chunk_bound_and_fit_the_stock_room() {
    const CHUNK: u32 = 65_536;
    const ROOM: u32 = 1_048_576;
    // Envelope (32), part tag (1), two lengths (8), payload and runs (5 bytes each).
    const BODY: u32 = 32 + 1 + 8 + CHUNK + 5 * CHUNK;
    let sizes = Sizes { output_chunk: CHUNK, ..SIZES_ONE_SLOT };
    let codec = limits(&sizes).expect("stock codec limits");
    assert_eq!((codec.output_chunk_bytes, codec.output_chunk_runs), (CHUNK, CHUNK));
    for (kind, body) in [(Kind::Output, BODY), (Kind::OutputKept, 20), (Kind::OutputBusy, 20)] {
        assert_eq!(largest_body(&sizes, kind), Some(body));
    }
    let frame = largest_body(&sizes, Kind::Output).unwrap() + 8;
    assert!(frame <= ROOM);

    let smaller = limits(&Sizes { output_chunk: 1_024, ..sizes }).expect("smaller chunk");
    assert_eq!((smaller.output_chunk_bytes, smaller.output_chunk_runs), (1_024, 1_024));
    let larger = limits(&Sizes { output_chunk: 65_537, ..sizes }).expect("the run count stops at its schema ceiling");
    assert_eq!((larger.output_chunk_bytes, larger.output_chunk_runs), (65_537, 65_536));
    assert!(limits(&Sizes { output_chunk: 1_048_577, ..sizes }).is_none());
}

fn full_output_chunk(bytes: u32, runs: u32) -> OutputPart {
    let mut list = List::with_capacity(runs);
    let length = bytes.checked_div(runs).expect("nonempty runs");
    for number in 0..runs {
        let pipe = if number % 2 == 0 { OutputPipe::Stdout } else { OutputPipe::Stderr };
        list.push(OutputRun { pipe, length }).expect("room for each run");
    }
    OutputPart::Chunk(OutputChunk { bytes: zeroed(usize_of(bytes)), runs: list })
}

#[test]
fn each_output_frame_fits_its_hub_charge() {
    const HEADER: u32 = 8;
    // The hub charge (protocol/channel/output.md, 4), including the largest end.
    const OVERHEAD: u32 = 67;
    const RUN_CHARGE: u32 = 8;
    let sizes = Sizes { output_chunk: 65_536, ..SIZES_ONE_SLOT };
    let codec = limits(&sizes).expect("stock output chunk limits");
    let mut label = zeroed(usize_of(codec.output_begin_label));
    label.fill(b'x');
    let bytes = sizes.output_chunk;
    for (name, part, payload, runs) in [
        ("begin", OutputPart::Begin(OutputBegin { label, started: u64::MAX }), codec.output_begin_label, 0),
        ("one run", full_output_chunk(sizes.output_chunk, 1), bytes, 1),
        ("one byte per run", full_output_chunk(sizes.output_chunk, sizes.output_chunk), bytes, bytes),
        ("gap", OutputPart::Gap(OutputGap { bytes: u64::MAX }), 0, 0),
        (
            "end",
            OutputPart::End(OutputEnd {
                ending: OutputEnding::Exited(v22::OutputExited { code: u8::MAX }),
                ended: u64::MAX,
                read: u64::MAX,
                dropped: u64::MAX,
            }),
            0,
            0,
        ),
    ] {
        let output =
            v22::Output { task: u64::MAX, attempt: u64::MAX, number: u32::MAX, process: u32::MAX, at: u64::MAX, part };
        let frame = HEADER + output.measure(&codec).expect("output within limits");
        let charge = OVERHEAD + payload + RUN_CHARGE * runs;
        assert!(frame <= charge, "{name}: {frame}-byte frame exceeds {charge}-byte charge");
    }
}

#[test]
fn the_largest_turn_kept_body_is_twenty_bytes() {
    // Task u64 + attempt u64 + number u32.
    assert_eq!(largest_body(&SIZES_ONE_SLOT, Kind::TurnKept), Some(20));
}

#[test]
fn the_largest_model_given_body_follows_the_record_and_refusal_bounds() {
    // Task and attempt (16), call name and its length (20), answer tag (1), payload length (4).
    const OVERHEAD: u32 = 41;
    const HEADER: u32 = 8;
    let sizes = Sizes { model_record: 437, model_refusal: 256, ..SIZES_ONE_SLOT };
    let body = largest_body(&sizes, Kind::ModelGiven).expect("bounded model answer");
    assert_eq!(body, OVERHEAD + 437);
    assert!(body + HEADER < 620);
    let longer = Sizes { model_record: 453, ..sizes };
    assert_eq!(largest_body(&longer, Kind::ModelGiven), Some(body + 16));
    let refusal = Sizes { model_record: 128, ..sizes };
    assert_eq!(largest_body(&refusal, Kind::ModelGiven), Some(OVERHEAD + 256));
}

#[test]
fn the_engine_cap_for_one_slot_is_the_hand_summed_bytes() {
    // Assignment362, message65, relayed58, kept20, ack16, cancel16, grants2*73;
    // eight frame headers add64:350+73+66+28+24+24+162=727.
    // Sources84 + two checks44 + two sign-outs44 add260 and five frames.
    // One read list (read8 + endpoint4 + grant57 + header8) adds77 and one frame.
    // Figures adds its fixed schema bound 10,062,736 + header8 and one frame.
    // Two application answers: 2 * (24 + tag1 + length4 + bytes16 + header8) =106.
    // ReadUsage (read8 + source36 + header8) adds52 and one frame.
    // A part acknowledgement adds28 and one frame.
    // ModelGiven prices the shared relay slot at 478 + header8 instead of 58 + header8.
    // Per job, 1,000 / 64 + 1 reserves 16 notices at 28 bytes.
    assert_eq!(engine_cap(&SIZES_ONE_SLOT, u32::MAX), Some(Cap { bytes: 10_064_434 + 448, frames: 19 + 16 }));
}

// Answer's bound: option tag, variant tag, u64. Cut: count and sixteen length-prefixed descriptions.
const ANSWER_STOPPED: u32 = (1 + 1 + 8) + (4 + 16 * (4 + 256));
// Hello399 (114 + fresh1 + endpoint count4 + 64 * 4 + jobs count4 + bound20)
// plus length-prefixed application bytes,
// Turn71, Answer259 (including ModelFailure.refusal) plus stopped fields, Model168
// (larger than Call87), Unauthorized28, Limited29, AccountRefused60, and seven headers.
// Then Logins678, two SignedOut66, ListRead96021 (read8 + tag1 + count4 + 256 rows375 + header8),
// two application asks (each task/attempt/name24 + length4 + bytes16 + header8), Draining8,
// Usage87, and UsageRead493 (read8 + tag1 + count4 + 8 windows59 + header8).
// Job output adds 1,000 bytes of room plus its largest frame (begin: 32+1+4+256+8+8=309).
const WORKER_WITHOUT_FACTS: u32 = 399
    + (4 + 1_048_576)
    + 71
    + 259
    + ANSWER_STOPPED
    + 168
    + 28
    + 29
    + 60
    + 7 * 8
    + 678
    + 2 * 66
    + 96_021
    + 2 * (24 + 4 + 16 + 8)
    + 8
    + 87
    + 493
    + 1_000
    + 309;

#[test]
fn the_worker_cap_for_one_slot_is_the_hand_summed_bytes() {
    // The facts reserve fits fifteen shortest facts of 25 bytes each; job output adds 16 frames.
    assert_eq!(
        worker_cap(&SIZES_ONE_SLOT),
        Some(WorkerCap { cap: Cap { bytes: WORKER_WITHOUT_FACTS + 390, frames: 31 + 16 }, facts: 390 })
    );
}

#[test]
fn the_worker_cap_reserves_the_facts_share_last() {
    let sizes = Sizes { facts: 75, ..SIZES_ONE_SLOT };
    // Three shortest facts of 25 bytes each; none of the reserve goes toward job output.
    assert_eq!(
        worker_cap(&sizes),
        Some(WorkerCap { cap: Cap { bytes: WORKER_WITHOUT_FACTS + 75, frames: 19 + 16 }, facts: 75 })
    );
}

#[test]
fn job_output_grows_both_caps_in_each_slot() {
    let small = Sizes { slots: 2, output_room: 63, ..SIZES_ONE_SLOT };
    let large = Sizes { output_chunk: 64, output_room: 64, ..small };
    let worker_before = worker_cap(&small).expect("small worker cap").cap;
    let worker_after = worker_cap(&large).expect("large worker cap").cap;
    let engine_before = engine_cap(&small, u32::MAX).expect("small engine cap");
    let engine_after = engine_cap(&large, u32::MAX).expect("large engine cap");

    // Per slot: one more byte of room and the largest frame grows from 309 (begin)
    // to 49 + 64 * 6 = 433 (chunk). The caps reserve one more output frame and notice.
    assert_eq!(
        worker_after,
        Cap { bytes: worker_before.bytes + 2 * (1 + 433 - 309), frames: worker_before.frames + 2 }
    );
    assert_eq!(engine_after, Cap { bytes: engine_before.bytes + 2 * 28, frames: engine_before.frames + 2 });
}

#[test]
fn the_largest_turn_body_matches_a_measured_fullest_turn() {
    let turn = fixtures::fullest_turn();
    // Fixed28 + read9 + window1 + refusal list13 + body20 =71.
    assert_eq!(turn.measure(&crate::CEILINGS).expect("record within limits"), 71);
    assert_eq!(largest_body(&SIZES_ONE_SLOT, Kind::Turn), Some(71));
}

#[test]
fn the_largest_assignment_body_matches_a_measured_fullest_assignment() {
    let assignment = fixtures::fullest_assignment();
    // Fixed32 + workspace29 + save1 + live3 + charter20 + transcript20 + calls66
    // + messages53 + grants118 + parts20 =362 (two full program names).
    assert_eq!(assignment.measure(&crate::CEILINGS).expect("record within limits"), 362);
    assert_eq!(largest_body(&SIZES_ONE_SLOT, Kind::Assignment), Some(362));
}

#[test]
fn the_largest_grant_body_holds_a_four_kib_credential() {
    // The small profile's token bound.
    let sizes = Sizes { grant: 7934, ..SIZES_ONE_SLOT };
    // Task8 + attempt8 + number4 + generation8 + valid8 + arm1, and the
    // largest arm, credential: scheme1 + token7938 =7976.
    assert_eq!(largest_body(&sizes, Kind::Grant), Some(7976));
    let granted = fixtures::granted_key(&[b'k'; 4096]);
    // Up to the arm 37 + scheme1 + key4100 =4138.
    assert_eq!(granted.measure(&crate::CEILINGS).expect("record within limits"), 4138);
}

#[test]
fn sizes_past_a_ceiling_give_no_codec_limits() {
    assert!(limits(&Sizes { saved: 16_777_216, ..SIZES_ONE_SLOT }).is_some());
    assert_eq!(crate::CEILINGS.work_left_some, 65_536);
    for (field, sizes) in [
        ("program sources", Sizes { program_sources: 65_537, ..SIZES_ONE_SLOT }),
        ("charter", Sizes { charter: 67_108_865, ..SIZES_ONE_SLOT }),
        ("transcript", Sizes { transcript: 134_217_729, ..SIZES_ONE_SLOT }),
        ("piece", Sizes { piece: 4097, ..SIZES_ONE_SLOT }),
        ("turn", Sizes { turn: 33_554_433, ..SIZES_ONE_SLOT }),
        ("message", Sizes { message: 1_048_577, ..SIZES_ONE_SLOT }),
        ("sender", Sizes { sender: 1025, ..SIZES_ONE_SLOT }),
        ("call name", Sizes { call_name: 65, ..SIZES_ONE_SLOT }),
        ("tool name", Sizes { tool_name: 65, ..SIZES_ONE_SLOT }),
        ("call input", Sizes { call_input: 1_048_577, ..SIZES_ONE_SLOT }),
        ("answer", Sizes { answer: 1_048_577, ..SIZES_ONE_SLOT }),
        ("result", Sizes { result: 67_108_865, ..SIZES_ONE_SLOT }),
        ("detail", Sizes { detail: 4097, ..SIZES_ONE_SLOT }),
        ("grant", Sizes { grant: 8193, ..SIZES_ONE_SLOT }),
        ("name", Sizes { name: 257, ..SIZES_ONE_SLOT }),
        ("secret", Sizes { secret: 1025, ..SIZES_ONE_SLOT }),
        ("items", Sizes { items: 1_048_577, ..SIZES_ONE_SLOT }),
        ("left", Sizes { left: 65_537, ..SIZES_ONE_SLOT }),
        ("saved", Sizes { saved: 16_777_217, ..SIZES_ONE_SLOT }),
        ("evidence", Sizes { evidence: 1_048_577, ..SIZES_ONE_SLOT }),
        ("resource", Sizes { resource: 1025, ..SIZES_ONE_SLOT }),
        ("slots", Sizes { slots: 65_537, ..SIZES_ONE_SLOT }),
        ("inbox", Sizes { inbox: 1025, ..SIZES_ONE_SLOT }),
        ("answered", Sizes { answered: 1025, ..SIZES_ONE_SLOT }),
        ("models", Sizes { models: 65, ..SIZES_ONE_SLOT }),
        ("workstreams", Sizes { workstreams: 65_537, ..SIZES_ONE_SLOT }),
        ("accounts", Sizes { accounts: 64, ..SIZES_ONE_SLOT }),
        ("credentials", Sizes { credentials: 64, ..SIZES_ONE_SLOT }),
    ] {
        assert_eq!(limits(&sizes), None, "{field}");
    }
}

#[test]
fn a_refused_accounts_code_and_reason_take_the_details_bound_within_their_ceilings() {
    let small = limits(&SIZES_ONE_SLOT).expect("small size bounds");
    assert_eq!((small.account_refused_code, small.account_refused_reason), (16, 16));
    let large = limits(&Sizes { detail: 4096, ..SIZES_ONE_SLOT }).expect("the detail's ceiling");
    assert_eq!((large.account_refused_code, large.account_refused_reason), (128, 512));
}

#[test]
fn a_cap_past_a_u32_is_none() {
    assert!(limits(&SIZES_LARGE).is_some());
    assert_eq!(engine_cap(&SIZES_LARGE, u32::MAX), None);
    assert_eq!(worker_cap(&SIZES_LARGE), None);
}

#[test]
fn a_grant_count_sum_that_overflows_has_no_codec_limits() {
    let sizes = Sizes { accounts: u32::MAX, credentials: 1, ..SIZES_ONE_SLOT };
    assert_eq!(limits(&sizes), None);
}

#[test]
fn the_facts_reserve_that_overflows_the_cap_is_refused() {
    let sizes = Sizes { facts: u32::MAX, ..SIZES_ONE_SLOT };
    assert_eq!(worker_cap(&sizes), None);
}

/// Job body bounds use the deployment's limits (jig/docs/design/protocol/channel/records.md, 4).
#[test]
fn job_body_bounds_follow_the_supplied_limits() {
    // Job: task16 + kind4 + spec20 + deadline8 + workspace29 + grants118.
    // Answer: task16 + failed tag1 + unprepared permanent23 + detail20 + work42.
    for (kind, expected) in [(Kind::Job, 195), (Kind::JobAnswer, 102)] {
        assert_eq!(largest_body(&SIZES_ONE_SLOT, kind), Some(expected));
    }
}

#[test]
fn application_asks_and_answers_have_their_own_limits_and_output_room() {
    let sizes = Sizes { application_ask: 4, application_answer: 5, ..SIZES_ONE_SLOT };
    let limits = limits(&sizes).expect("application bounds");
    assert_eq!((limits.ask_bytes, limits.ask_bytes_bytes), (4, 5));
    assert_eq!(Kind::Ask.number(), 0x010d);
    assert_eq!(Kind::Asked.number(), 0x018d);
    assert_eq!(largest_body(&sizes, Kind::Ask), Some(24 + 4 + 4));
    assert_eq!(largest_body(&sizes, Kind::Asked), Some(24 + 1 + 4 + 5));
    crate::Ask { run: 1, attempt: 2, number: 3, bytes: b"xxxx".as_slice().into() }.encode(&limits).unwrap();
    (crate::Ask { run: 1, attempt: 2, number: 3, bytes: b"xxxxx".as_slice().into() }).encode(&limits).unwrap_err();
    crate::AskBytes { bytes: b"yyyyy".as_slice().into() }.encode(&limits).unwrap();
    (crate::AskBytes { bytes: b"yyyyyy".as_slice().into() }).encode(&limits).unwrap_err();
    let larger = Sizes { application_ask: 5, application_answer: 6, ..sizes };
    assert_eq!(
        worker_cap(&larger).expect("cap").cap.bytes,
        worker_cap(&sizes).expect("cap").cap.bytes.checked_add(2).expect("small cap")
    );
    assert_eq!(
        engine_cap(&larger, u32::MAX).expect("cap").bytes,
        engine_cap(&sizes, u32::MAX).expect("cap").bytes.checked_add(2).expect("small cap")
    );
    assert!(crate::sizes::limits(&Sizes { application_ask: 1_048_577, ..sizes }).is_none());
    assert!(crate::sizes::limits(&Sizes { application_answer: 1_048_577, ..sizes }).is_none());
}

#[test]
fn the_engine_cap_prices_fitted_assignments_and_part_notices_without_shrinking_terms() {
    // The complete assignment frame is 370 bytes; 70 bytes go at a 300-byte room.
    assert_eq!(engine_cap(&SIZES_ONE_SLOT, 300), Some(Cap { bytes: 10_064_364 + 448, frames: 19 + 16 }));
    assert_eq!(engine_cap(&SIZES_ONE_SLOT, 400), Some(Cap { bytes: 10_064_434 + 448, frames: 19 + 16 }));
    assert_eq!(largest_body(&SIZES_ONE_SLOT, Kind::Assignment), Some(362));
    let large_window = Sizes { transcript: 64 * 1024 * 1024, ..SIZES_ONE_SLOT };
    let declared = largest_body(&large_window, Kind::Assignment).unwrap() + 8;
    assert_eq!(engine_cap(&large_window, 300).unwrap().bytes, declared, "the channel admits its declared frame");
}
