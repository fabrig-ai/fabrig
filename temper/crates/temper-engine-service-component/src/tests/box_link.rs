use crate::route::box_link::{Link, Out, Refused, Step};
use alloc::boxed::Box;
use skein_lib::{Queue, Token};
use temper_engine_domain_forge::{SetUpBinary, SetUpFetched};
const REQUEST: Token = Token::new(91);
const OTHER_REQUEST: Token = Token::new(92);

const LINE_BYTES: u32 = 32;
const FORGE: u16 = 7;
const OTHER: u16 = 8;
// Enough for the longest script below, including its ask's three outputs.
const OUTPUTS: u32 = 32;

fn asked() -> (Link, Queue<Out>) {
    let mut link = Link::new(LINE_BYTES, true);
    let mut out = Queue::with_capacity(OUTPUTS);
    link.ask(FORGE, REQUEST, &mut out);
    discard(&mut out);
    (link, out)
}
fn discard(out: &mut Queue<Out>) {
    for _ in 0..out.len() {
        drop(out.pop());
    }
}
fn named(text: &[u8]) -> Out {
    Out::Named(Box::from(text))
}
fn accepted() -> [Out; 3] {
    [
        Out::Write(Box::from(b"start 7\n".as_slice())),
        Out::SettingUp { forge: FORGE, step: None },
        Out::Answered { forge: FORGE, request: REQUEST, answer: Ok(()) },
    ]
}
fn tells(out: &mut Queue<Out>, expected: &[Out]) {
    for event in expected {
        assert_eq!(out.pop(), Some(event.clone()));
    }
    assert_eq!(out.pop(), None);
}
#[test]
fn an_ask_writes_start_and_sets_up_with_no_step() {
    let mut link = Link::new(LINE_BYTES, true);
    let mut out = Queue::with_capacity(OUTPUTS);
    link.ask(FORGE, REQUEST, &mut out);
    tells(&mut out, &accepted());
}
#[test]
fn an_ask_is_held_until_started_or_failed_and_a_second_held_ask_is_busy() {
    for ending in [b"started 7\n".as_slice(), b"failed 7 prepare exited 1\n"] {
        let (mut link, mut out) = asked();
        link.ask(OTHER, OTHER_REQUEST, &mut out);
        tells(
            &mut out,
            &[
                Out::SettingUp { forge: OTHER, step: None },
                Out::Answered { forge: OTHER, request: OTHER_REQUEST, answer: Ok(()) },
            ],
        );
        link.ask(9, REQUEST, &mut out);
        tells(
            &mut out,
            &[
                named(b"box link: fault: a setup ask while busy or closed"),
                Out::Answered { forge: 9, request: REQUEST, answer: Err(Refused::Busy) },
            ],
        );
        link.read(b"step 7 prepare\n", &mut out);
        tells(&mut out, &[Out::SettingUp { forge: FORGE, step: Some(Step::Prepare) }]);
        link.read(ending, &mut out);
        let event = if ending.starts_with(b"started") {
            Out::Started { forge: FORGE }
        } else {
            Out::Failed { forge: FORGE, why: b"prepare exited 1".as_slice().into() }
        };
        tells(&mut out, &[event, Out::Write(b"start 8\n".as_slice().into())]);
        link.read(b"started 8\n", &mut out);
        tells(&mut out, &[Out::Started { forge: OTHER }]);
        link.ask(FORGE, REQUEST, &mut out);
        tells(&mut out, &accepted());
    }
}
#[test]
fn a_held_ask_is_dropped_when_the_pipe_closes() {
    let (mut link, mut out) = asked();
    link.ask(OTHER, OTHER_REQUEST, &mut out);
    discard(&mut out);
    link.closed(&mut out);
    tells(&mut out, &[named(b"box link: the box closed the pipe"), Out::Closed]);
    link.read(b"started 7\n", &mut out);
    tells(&mut out, &[]);
}
#[test]
fn a_fault_ask_needs_only_one_forges_diagnostic_slot() {
    let mut service = super::fixtures::ready();
    let engine = service.engine.as_mut().unwrap();
    let occupied = engine.notes.room() - 1;
    for _ in 0..occupied {
        engine.notes.push(crate::Note::ForgeLacking { number: 1, names: Box::new([]) });
    }
    assert_eq!(engine.notes.room(), 1);
    let mut out = Queue::with_capacity(OUTPUTS);
    engine.box_link.ask(1, REQUEST, &mut out);
    crate::route::box_link::drain(engine, &mut out);
    engine.box_link.ask(1, OTHER_REQUEST, &mut out);
    crate::route::box_link::drain(engine, &mut out);
    for _ in 0..occupied {
        engine.notes.pop().unwrap();
    }
    assert_eq!(
        engine.notes.pop(),
        Some(crate::Note::BoxLink { line: b"box link: fault: a setup ask while busy or closed".as_slice().into() })
    );
    assert!(engine.notes.is_empty());
    let Some(temper_engine_domain::Event::Forge(event)) = engine.events.iter().last() else {
        panic!("the fault ask is answered")
    };
    assert_eq!(
        **event,
        temper_engine_domain_forge::Event::SetUpAnswered {
            forge: 1,
            request: OTHER_REQUEST,
            answer: temper_engine_domain_forge::SetUpAnswer::Refused(temper_engine_domain_forge::SetUpRefusal::Busy),
        }
    );
}
#[test]
fn each_line_for_the_asked_forge_is_told() {
    let rows = [
        (b"step 7 fetch\n".as_slice(), Out::SettingUp { forge: FORGE, step: Some(Step::Fetch) }),
        (b"step 7 prepare\n", Out::SettingUp { forge: FORGE, step: Some(Step::Prepare) }),
        (b"step 7 run\n", Out::SettingUp { forge: FORGE, step: Some(Step::Run) }),
        (
            b"fetched 7 forgejo 10 100\n",
            Out::Fetched {
                forge: FORGE,
                fetched: SetUpFetched { binary: SetUpBinary::Forgejo, done: 10, total: Some(100) },
            },
        ),
        (
            b"fetched 7 runner 0 none\n",
            Out::Fetched { forge: FORGE, fetched: SetUpFetched { binary: SetUpBinary::Runner, done: 0, total: None } },
        ),
        (
            b"fetched 7 runner 100 100\n",
            Out::Fetched {
                forge: FORGE,
                fetched: SetUpFetched { binary: SetUpBinary::Runner, done: 100, total: Some(100) },
            },
        ),
        (
            b"fetched 7 forgejo 10 none\n",
            Out::Fetched {
                forge: FORGE,
                fetched: SetUpFetched { binary: SetUpBinary::Forgejo, done: 10, total: None },
            },
        ),
        (b"started 7\n", Out::Started { forge: FORGE }),
        (
            b"failed 7 prepare 7 exited 1\n",
            Out::Failed { forge: FORGE, why: Box::from(b"prepare 7 exited 1".as_slice()) },
        ),
        (b"failed 7  raw\xff  why \r\n", Out::Failed { forge: FORGE, why: Box::from(b" raw\xff  why \r".as_slice()) }),
    ];
    for (line, event) in rows {
        let (mut link, mut out) = asked();
        link.read(line, &mut out);
        tells(&mut out, &[event]);
    }
}
#[test]
fn a_line_for_another_forge_or_with_none_asked_is_named_and_dropped() {
    let rows = [
        (b"step 8 fetch\n".as_slice(), b"box link: dropped step for forge 8, not asked".as_slice()),
        (b"fetched 8 runner 10 none\n", b"box link: dropped fetched for forge 8, not asked"),
        (b"started 8\n", b"box link: dropped started for forge 8, not asked"),
        (b"failed 8 busy\n", b"box link: dropped failed for forge 8, not asked"),
    ];
    for (line, message) in rows {
        for ask in [false, true] {
            let mut link = Link::new(LINE_BYTES, true);
            let mut out = Queue::with_capacity(OUTPUTS);
            if ask {
                link.ask(FORGE, REQUEST, &mut out);
                discard(&mut out);
            }
            link.read(line, &mut out);
            tells(&mut out, &[named(message)]);
            if ask {
                link.read(b"started 7\n", &mut out);
                tells(&mut out, &[Out::Started { forge: FORGE }]);
            }
        }
    }
}
#[test]
fn a_fetched_line_it_cannot_read_is_named() {
    let lines: &[&[u8]] = &[
        b"fetched 7 forgejo 0 0\n",
        b"fetched 7 runner 11 10\n",
        b"fetched 7 other 0 none\n",
        b"fetched x runner 0 none\n",
        b"fetched 65536 runner 0 none\n",
        b"fetched 7 runner +1 none\n",
        b"fetched 7 runner -1 none\n",
        b"fetched 7 runner x none\n",
        b"fetched 7 runner 0 x\n",
        b"fetched 7 runner 0 -1\n",
        b"fetched 7 runner 0 18446744073709551616\n",
        b"fetched 7 runner 18446744073709551616 none\n",
        b"fetched 7 runner 0\n",
        b"fetched 7 runner 0 \n",
        b"fetched 7 runner  none\n",
        b"fetched 7 runner 0 none extra\n",
        b"fetched 7 runner 0 none \n",
        b"fetched 7 runner 0 none\r\n",
    ];
    for line in lines {
        // The protocol's minimum, so overflow cases reach the decoder.
        let mut link = Link::new(64, true);
        let mut out = Queue::with_capacity(OUTPUTS);
        link.ask(FORGE, REQUEST, &mut out);
        discard(&mut out);
        link.read(line, &mut out);
        tells(&mut out, &[named(b"box link: dropped an unknown line")]);
        link.read(b"started 7\n", &mut out);
        tells(&mut out, &[Out::Started { forge: FORGE }]);
    }
}
#[test]
fn the_longest_fetched_line_fits_the_least_line_bound() {
    // protocol/setup/box.md, 1: LF included, with u16::MAX and two u64::MAX values.
    const LEAST_LINE_BYTES: u32 = 64;
    let bytes = b"fetched 65535 forgejo 18446744073709551615 18446744073709551615\n";
    let mut link = Link::new(LEAST_LINE_BYTES, true);
    let mut out = Queue::with_capacity(OUTPUTS);
    link.ask(u16::MAX, REQUEST, &mut out);
    discard(&mut out);
    for byte in bytes {
        link.read(core::slice::from_ref(byte), &mut out);
    }
    tells(
        &mut out,
        &[Out::Fetched {
            forge: u16::MAX,
            fetched: SetUpFetched { binary: SetUpBinary::Forgejo, done: u64::MAX, total: Some(u64::MAX) },
        }],
    );
    let mut service = super::fixtures::ready();
    let engine = service.engine.as_mut().unwrap();
    out.push(Out::Fetched {
        forge: u16::MAX,
        fetched: SetUpFetched { binary: SetUpBinary::Forgejo, done: u64::MAX, total: Some(u64::MAX) },
    });
    crate::route::box_link::drain(engine, &mut out);
    let Some(temper_engine_domain::Event::Forge(event)) = engine.events.pop() else {
        panic!("fetch progress reaches the root")
    };
    assert_eq!(
        *event,
        temper_engine_domain_forge::Event::Fetched {
            forge: u16::MAX,
            fetched: SetUpFetched { binary: SetUpBinary::Forgejo, done: u64::MAX, total: Some(u64::MAX) }
        }
    );
    assert!(engine.events.is_empty());
}
#[test]
fn an_unknown_word_step_or_number_is_named_and_dropped() {
    let lines: &[&[u8]] = &[
        b"unknown 7\n",
        b"step 7 stop\n",
        b"started x\n",
        b"started 65536\n",
        b"started +7\n",
        b"started -7\n",
        b"started \n",
        b"started 7 \n",
        b"started  7\n",
        b"step 7  fetch\n",
        b"step 7 fetch \n",
        b"step 7\n",
        b"failed 7\n",
        b"failed 7 \n",
        b"started 7\r\n",
        b"\n",
        b"\xff 7\n",
    ];
    for line in lines {
        let (mut link, mut out) = asked();
        link.read(line, &mut out);
        tells(&mut out, &[named(b"box link: dropped an unknown line")]);
        link.read(b"started 7\n", &mut out);
        tells(&mut out, &[Out::Started { forge: FORGE }]);
    }
}
#[test]
fn a_line_at_the_bound_is_read_and_one_byte_past_it_is_skipped_to_its_line_feed() {
    // "failed 7 " + 22 reason bytes + LF = LINE_BYTES.
    let rows = [
        (
            b"failed 7 1234567890123456789012\n".as_slice(),
            Out::Failed { forge: FORGE, why: Box::from(b"1234567890123456789012".as_slice()) },
        ),
        (b"failed 7 12345678901234567890123\n", named(b"box link: dropped a line past box.line_bytes (32)")),
    ];
    for (line, event) in rows {
        let (mut link, mut out) = asked();
        // The overflow ends in a later read, after the bound was filled.
        let (before_lf, lf) = line.split_at_checked(line.len() - 1).expect("fixture ends in LF");
        link.read(before_lf, &mut out);
        tells(&mut out, &[]);
        link.read(lf, &mut out);
        tells(&mut out, &[event]);
        link.ask(FORGE, REQUEST, &mut out);
        discard(&mut out);
        link.read(b"step 7 run\n", &mut out);
        tells(&mut out, &[Out::SettingUp { forge: FORGE, step: Some(Step::Run) }]);
    }
}
#[test]
fn lines_split_and_joined_across_reads_are_read_alike() {
    const SCRIPT: &[u8] = b"step 7 fetch\nstep 7 prepare\nstep 7 run\nfailed 7 12345678901234567890123\nstarted 7\n";
    const ODD_SPLIT: usize = 17; // Inside prepare's step line.
    let (mut whole, mut whole_out) = asked();
    let (mut bytes, mut bytes_out) = asked();
    let (mut chunks, mut chunks_out) = asked();
    whole.read(SCRIPT, &mut whole_out);
    for byte in SCRIPT {
        bytes.read(core::slice::from_ref(byte), &mut bytes_out);
    }
    let (first, second) = SCRIPT.split_at_checked(ODD_SPLIT).expect("split inside script");
    chunks.read(first, &mut chunks_out);
    chunks.read(second, &mut chunks_out);
    let expected = [
        Out::SettingUp { forge: FORGE, step: Some(Step::Fetch) },
        Out::SettingUp { forge: FORGE, step: Some(Step::Prepare) },
        Out::SettingUp { forge: FORGE, step: Some(Step::Run) },
        named(b"box link: dropped a line past box.line_bytes (32)"),
        Out::Started { forge: FORGE },
    ];
    tells(&mut whole_out, &expected);
    tells(&mut bytes_out, &expected);
    tells(&mut chunks_out, &expected);
}
#[test]
fn the_pipe_close_is_carried_once_to_the_root() {
    let (mut link, mut out) = asked();
    link.read(b"step 7 pre", &mut out);
    link.closed(&mut out);
    tells(&mut out, &[named(b"box link: the box closed the pipe"), Out::Closed]);
    link.read(b"pare\nstarted 7\n", &mut out);
    link.closed(&mut out);
    tells(&mut out, &[]);
}
#[test]
fn an_idle_pipe_closes_once_without_failing_a_forge() {
    let mut link = Link::new(LINE_BYTES, true);
    let mut out = Queue::with_capacity(OUTPUTS);
    link.closed(&mut out);
    link.closed(&mut out);
    tells(&mut out, &[named(b"box link: the box closed the pipe"), Out::Closed]);
}
#[test]
fn forge_numbers_at_both_u16_bounds_are_read() {
    for (forge, line) in [(0, b"started 0\n".as_slice()), (u16::MAX, b"started 65535\n")] {
        let mut link = Link::new(LINE_BYTES, true);
        let mut out = Queue::with_capacity(OUTPUTS);
        link.ask(forge, REQUEST, &mut out);
        discard(&mut out);
        link.read(line, &mut out);
        tells(&mut out, &[Out::Started { forge }]);
    }
}

#[test]
fn reset_diagnostics_reach_serves_named_notes() {
    let mut service = super::fixtures::demo_service();
    let engine = service.engine.as_mut().unwrap();
    for _ in 0..engine.notes.len() {
        engine.notes.pop().unwrap();
    }
    let line = b"playground reset: project 7 not removed: no first owner configured".as_slice();
    let cohort = engine.env.limits.forge.forges;
    for _ in 0..cohort {
        crate::route::request(
            engine,
            temper_engine_domain::Request::Party(temper_engine_domain::PartyRequest::Deliver(
                temper_engine_domain::Delivery::PlaygroundNote { line: line.into() },
            )),
        );
    }
    for _ in 0..cohort {
        assert_eq!(engine.notes.pop(), Some(crate::Note::Playground { line: line.into() }));
    }
    assert!(engine.notes.is_empty());
}

#[test]
fn box_group_writes_start_with_its_kind() {
    use temper_engine_domain_forge::BoxKind;
    for (kind, line) in [(BoxKind::Owned, b"start 7\n".as_slice()), (BoxKind::Fake, b"start 7\n")] {
        let mut service = super::fixtures::ready();
        let engine = service.engine.as_mut().unwrap();
        engine.places = None; // This step test isolates the link after the setup file has been kept.
        crate::route::request(engine, temper_engine_domain::Request::BoxGroup { forge: FORGE, kind, request: REQUEST });
        assert_eq!(engine.box_link.write.take().as_deref(), Some(line));
        let Some(temper_engine_domain::Event::Forge(event)) = engine.events.iter().last() else {
            panic!("a group start answers its request")
        };
        assert_eq!(
            **event,
            temper_engine_domain_forge::Event::SetUpAnswered {
                forge: FORGE,
                request: REQUEST,
                answer: temper_engine_domain_forge::SetUpAnswer::SettingUp,
            }
        );
    }
}

#[test]
fn remove_writes_remove_and_removed_answers_box_removed() {
    let mut service = super::fixtures::ready();
    let engine = service.engine.as_mut().unwrap();
    engine.box_link = Link::new(LINE_BYTES, true);
    crate::route::request(engine, temper_engine_domain::Request::BoxRemove { forge: FORGE });
    assert_eq!(engine.box_link.write.take().as_deref(), Some(b"remove 7\n".as_slice()));
    let mut out = Queue::with_capacity(OUTPUTS);
    for (line, message) in [
        (b"removed 8\n".as_slice(), b"box link: dropped removed for forge 8, not asked".as_slice()),
        (b"started 7\n", b"box link: dropped started for forge 7, not asked"),
        (b"stopped 7\n", b"box link: dropped stopped for forge 7, not asked"),
    ] {
        engine.box_link.read(line, &mut out);
        tells(&mut out, &[named(message)]);
    }
    let before = engine.events.len();
    engine.box_link.read(b"removed 7\n", &mut out);
    crate::route::box_link::drain(engine, &mut out);
    assert_eq!(engine.events.len(), before + 1);
    let Some(temper_engine_domain::Event::Forge(event)) = engine.events.iter().last() else {
        panic!("a completed removal reaches the forge")
    };
    assert_eq!(**event, temper_engine_domain_forge::Event::BoxRemoved { forge: FORGE });
    engine.box_link.ask(FORGE, REQUEST, &mut out);
    tells(&mut out, &accepted());
}

#[test]
fn a_failed_remove_answers_nothing() {
    let mut service = super::fixtures::ready();
    let engine = service.engine.as_mut().unwrap();
    engine.box_link = Link::new(LINE_BYTES, true);
    crate::route::request(engine, temper_engine_domain::Request::BoxRemove { forge: FORGE });
    engine.box_link.write.take().unwrap();
    let before = engine.events.len();
    let mut out = Queue::with_capacity(OUTPUTS);
    engine.box_link.read(b"failed 7 remove exited 1\n", &mut out);
    crate::route::box_link::drain(engine, &mut out);
    assert_eq!(
        engine.notes.pop(),
        Some(crate::Note::BoxLink { line: b"box link: remove failed for forge 7: remove exited 1".as_slice().into() })
    );
    assert_eq!(engine.events.len(), before);
    engine.box_link.ask(FORGE, REQUEST, &mut out);
    tells(&mut out, &accepted());
}

#[test]
fn a_pipe_close_is_not_the_pending_remove_answer() {
    let mut service = super::fixtures::ready();
    let engine = service.engine.as_mut().unwrap();
    engine.box_link = Link::new(LINE_BYTES, true);
    crate::route::request(engine, temper_engine_domain::Request::BoxRemove { forge: FORGE });
    assert_eq!(engine.box_write().as_deref(), Some(b"remove 7\n".as_slice()));
    let before = engine.events.len();
    engine.box_closed();
    let events = &engine.events;
    assert_eq!(events.len(), before + 1);
    let Some(temper_engine_domain::Event::Forge(event)) = events.iter().last() else {
        panic!("a pipe close reaches the forge")
    };
    assert_eq!(**event, temper_engine_domain_forge::Event::BoxClosed);
}

#[test]
fn a_remove_drops_a_held_start_of_its_forge() {
    use temper_engine_domain_forge::BoxKind;
    for same_forge in [false, true] {
        let (mut link, mut out) = asked();
        link.group(OTHER, BoxKind::Fake, OTHER_REQUEST, &mut out);
        discard(&mut out);
        let removed = if same_forge { OTHER } else { FORGE };
        link.remove(removed, &mut out);
        tells(&mut out, &[]);
        link.read(b"started 7\n", &mut out);
        let command = if same_forge { b"remove 8\n".as_slice() } else { b"remove 7\n" };
        tells(&mut out, &[Out::Started { forge: FORGE }, Out::Write(command.into())]);
        let reply = if same_forge { b"removed 8\n".as_slice() } else { b"removed 7\n" };
        link.read(reply, &mut out);
        if same_forge {
            tells(&mut out, &[Out::Removed { forge: OTHER }]);
        } else {
            tells(&mut out, &[Out::Removed { forge: FORGE }, Out::Write(b"start 8\n".as_slice().into())]);
        }
    }
}

#[test]
fn a_held_box_group_keeps_its_kind_and_maps_start_replies() {
    use temper_engine_domain_forge::BoxKind;
    for (kind, command) in [(BoxKind::Owned, b"start 8\n".as_slice()), (BoxKind::Fake, b"start 8\n")] {
        for ending in [b"started 8\n".as_slice(), b"failed 8 run exited 1\n"] {
            let (mut link, mut out) = asked();
            link.group(OTHER, kind, OTHER_REQUEST, &mut out);
            tells(
                &mut out,
                &[
                    Out::SettingUp { forge: OTHER, step: None },
                    Out::Answered { forge: OTHER, request: OTHER_REQUEST, answer: Ok(()) },
                ],
            );
            link.read(b"started 7\n", &mut out);
            tells(&mut out, &[Out::Started { forge: FORGE }, Out::Write(command.into())]);
            link.read(b"step 8 run\n", &mut out);
            tells(&mut out, &[Out::SettingUp { forge: OTHER, step: Some(Step::Run) }]);
            link.read(ending, &mut out);
            let expected = if ending.starts_with(b"started") {
                Out::Started { forge: OTHER }
            } else {
                Out::Failed { forge: OTHER, why: b"run exited 1".as_slice().into() }
            };
            tells(&mut out, &[expected]);
        }
    }
}

#[test]
fn closing_the_pipe_drops_active_and_held_removes_without_answering_them() {
    for active in [false, true] {
        let mut link = Link::new(LINE_BYTES, true);
        let mut out = Queue::with_capacity(OUTPUTS);
        if !active {
            link.ask(OTHER, OTHER_REQUEST, &mut out);
        }
        link.remove(FORGE, &mut out);
        discard(&mut out);
        link.closed(&mut out);
        tells(&mut out, &[named(b"box link: the box closed the pipe"), Out::Closed]);
        link.read(b"removed 7\nstarted 8\n", &mut out);
        link.remove(FORGE, &mut out);
        tells(&mut out, &[]);
    }
}
