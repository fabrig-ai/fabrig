use super::fixtures::{self, thread::*};
use crate::{
    contract::*,
    thread::{CallName, Fold, Line, Thread, Words, window::Edge},
};
use skein_lib::{List, Wall};

// Two 193-byte lines fit: line, message and block rooms, plus one text byte.
const WINDOW_BYTES: u64 = 512;
const SIZED_LINES: u32 = 8;
fn sized_window() -> Thread {
    bounded_window(WINDOW_BYTES, SIZED_LINES)
}
fn bounded_window(bytes: u64, lines: u32) -> Thread {
    Thread::new(fixtures::SUBJECT_TASK, &crate::thread::Limits { lines, bytes, text: 100, live: 100 })
}
fn window_at_end(positions: &[u64], older: Option<&[u8]>) -> Thread {
    let mut thread = sized_window();
    thread.moved(*positions.first().unwrap()).expect("initial read");
    assert_eq!(thread.page(sized_page(positions, older, None)), None);
    thread
}
#[test]
fn a_window_lets_whole_lines_go_past_its_bytes() {
    let mut thread = window_at_end(&[6, 5], Some(b"older"));
    assert_eq!(positions(&thread).as_ref(), &[6, 5]);
    assert!(thread.older().is_some());
    assert_eq!(thread.page(sized_page(&[4, 3], Some(b"past"), None)), None);
    assert_eq!(positions(&thread).as_ref(), &[4, 3]);
}
#[test]
fn bytes_keep_the_line_at_the_bound_and_drop_it_one_beyond() {
    // Each sized line weighs 193, so two meet 386 exactly.
    for (bytes, expected) in [(386, &[2, 1][..]), (385, &[1][..])] {
        let mut thread = bounded_window(bytes, u32::try_from(bytes / u64::from(LINE_ROOM)).unwrap());
        assert!(thread.moved(3).is_some());
        assert_eq!(thread.page(sized_page(&[3, 2], Some(b"older"), None)), None);
        assert!(thread.older().is_some());
        assert_eq!(thread.page(sized_page(&[1], None, None)), None);
        assert_eq!(positions(&thread).as_ref(), expected);
    }
}
#[test]
fn new_tail_staging_stops_at_its_bytes() {
    let mut thread = window_at_end(&[2, 1], None);
    assert!(thread.moved(8).is_some());
    assert_eq!(
        thread.page(sized_page(&[8, 7], Some(b"bridge"), None)),
        Some(Read::Activity { task: fixtures::SUBJECT_TASK, before: Some(cursor(b"bridge")), thinking: false })
    );
    assert_eq!(thread.page(sized_page(&[6, 5], Some(b"past"), None)), None);
    assert_eq!(positions(&thread).as_ref(), &[8, 7]);
    assert_eq!(thread.lines.edges.after, Edge::More(cursor(b"bridge")));
}
#[test]
fn reading_older_lets_the_newest_go_and_reading_newer_the_oldest() {
    for (bytes, lines) in [(WINDOW_BYTES, SIZED_LINES), (65536, 2)] {
        let mut thread = bounded_window(bytes, lines);
        assert!(thread.moved(6).is_some());
        assert_eq!(thread.page(sized_page(&[6, 5], Some(b"older"), None)), None);
        assert!(thread.older().is_some());
        assert_eq!(thread.page(sized_page(&[4, 3], Some(b"past"), None)), None);
        assert_eq!(thread.lines.edges.before, Edge::Dropped);
        assert_eq!(
            thread.newer(),
            Some(Read::ActivityBeside {
                task: fixtures::SUBJECT_TASK,
                position: 4,
                side: Side::Later,
                thinking: false
            })
        );
        assert_eq!(thread.page(sized_page(&[5, 6], None, None)), None);
        assert_eq!(positions(&thread).as_ref(), &[6, 5]);
        assert_eq!(thread.lines.edges.after, Edge::Dropped);
        assert_eq!(thread.lines.edges.before, Edge::End);
    }
}
#[test]
fn the_latest_llm_is_the_newest_turn_at_the_live_end() {
    let older = ModelEffort { model: text(b"older-model"), effort: None, speed: None };
    let newest = ModelEffort { model: text(b"newest-model"), effort: Some(text(b"high")), speed: None };
    for (has_turns, decodes, named, expected) in [
        (true, true, true, Some(newest.clone())),
        (true, false, false, Some(older.clone())),
        (true, true, false, Some(older.clone())),
        (false, true, false, None),
    ] {
        let mut thread = bounded_window(65536, 2);
        assert_eq!(thread.latest_llm, None);
        let mut page =
            if has_turns { sized_page(&[6, 5], Some(b"older"), None) } else { page(&[6, 5], Some(b"older"), None) };
        if has_turns {
            for (at, llm) in [(0, named.then_some(newest.clone())), (1, Some(older.clone()))] {
                let archive = page.rows.get_mut(at).unwrap().decoded.as_mut().unwrap();
                let TurnRead::Decoded(turn) = &mut archive.turn else { panic!("decoded fixture") };
                turn.llm = llm;
            }
            if !decodes {
                page.rows.get_mut(0).unwrap().decoded.as_mut().unwrap().turn =
                    TurnRead::Undecodable { why: TurnProblem::Malformed };
            }
        }
        assert!(thread.moved(6).is_some());
        assert_eq!(thread.page(page), None);
        assert_eq!(thread.latest_llm, expected);
        assert!(thread.older().is_some());
        let mut older_page = sized_page(&[4, 3], None, Some(b"newer"));
        let TurnRead::Decoded(turn) = &mut older_page.rows.get_mut(0).unwrap().decoded.as_mut().unwrap().turn else {
            panic!("decoded fixture")
        };
        turn.llm = Some(ModelEffort { model: text(b"history"), effort: None, speed: None });
        assert_eq!(thread.page(older_page), None);
        assert_eq!(positions(&thread).as_ref(), &[4, 3]);
        assert_eq!(thread.latest_llm, expected, "older pages leave the latest model alone");
        assert!(thread.newer().is_some());
        let mut returned = sized_page(&[5, 6], None, None);
        let TurnRead::Decoded(turn) = &mut returned.rows.get_mut(1).unwrap().decoded.as_mut().unwrap().turn else {
            panic!("decoded fixture")
        };
        turn.llm = Some(newest.clone());
        assert_eq!(thread.page(returned), None);
        assert_eq!(thread.latest_llm, Some(newest.clone()), "reading newer to the live end takes its model");
    }
}
fn used_page(positions: &[u64], window: Option<u64>, older: Option<&[u8]>, newer: Option<&[u8]>) -> ActivityPage {
    let mut page = sized_page(positions, older, newer);
    for row in page.rows.iter_mut() {
        let TurnRead::Decoded(turn) = &mut row.decoded.as_mut().unwrap().turn else { panic!("decoded fixture") };
        turn.used.input = row.source.position;
        turn.context_reference = Some(u32::try_from(row.source.position.checked_mul(1_000).unwrap()).unwrap());
        if window == Some(row.source.position) {
            turn.kind = TurnKind::Window;
        }
    }
    page
}

#[test]
fn context_usage_tracks_the_newest_ordinary_turn_only_at_the_live_end() {
    let mut thread = bounded_window(65536, 2);
    assert_eq!(thread.latest_usage(), None);
    assert_eq!(thread.latest_context_reference(), None);

    assert!(thread.moved(6).is_some());
    assert_eq!(thread.page(used_page(&[6, 5], Some(6), Some(b"older"), None)), None);
    assert_eq!(thread.latest_usage().unwrap().input, 5, "window usage is the compaction's");
    assert_eq!(thread.latest_context_reference(), Some(5_000));

    assert!(thread.older().is_some());
    assert_eq!(thread.page(used_page(&[4, 3], None, None, Some(b"newer"))), None);
    assert_eq!(positions(&thread).as_ref(), &[4, 3]);
    assert_eq!(thread.latest_usage().unwrap().input, 5, "history leaves the live reading alone");
    assert_eq!(thread.latest_context_reference(), Some(5_000));

    assert_eq!(thread.moved(9), None);
    assert!(thread.newer().is_some());
    assert_eq!(thread.page(used_page(&[5, 6], Some(6), None, Some(b"more"))), None);
    assert!(thread.newer().is_some());
    assert_eq!(thread.page(used_page(&[7], None, None, Some(b"still newer"))), None);
    assert_eq!(thread.latest_usage().unwrap().input, 5, "even a newer turn is not taken away from the live end");
    assert!(thread.newer().is_some());
    assert_eq!(thread.page(used_page(&[8, 9], Some(9), None, None)), None);
    assert_eq!(thread.latest_usage().unwrap().input, 8);

    assert!(thread.moved(10).is_some());
    assert_eq!(thread.page(used_page(&[10], Some(10), None, None)), None);
    assert_eq!(thread.latest_usage().unwrap().input, 8, "the newest usage outlives its page");
    assert_eq!(thread.latest_context_reference(), Some(8_000));
    assert!(thread.moved(11).is_some());
    assert_eq!(thread.page(sized_page(&[11], None, None)), None);
    assert_eq!(thread.latest_usage().unwrap().input, 0, "an ordinary turn with no reported usage replaces it");
    assert_eq!(thread.latest_context_reference(), None);
}

#[test]
fn caught_up_follows_the_announced_position() {
    let mut thread = bounded_window(65536, 2);
    assert!(thread.caught_up(), "nothing announced");
    let mut task = fixtures::facts_task();
    task.chip.task = fixtures::SUBJECT_TASK;
    task.activity = 6;
    assert!(thread.document(&task).is_some());
    assert!(!thread.caught_up(), "announced page unread");
    assert_eq!(thread.page(sized_page(&[6, 5], Some(b"older"), None)), None);
    assert!(thread.caught_up());
    assert!(thread.older().is_some());
    assert!(thread.caught_up(), "reading history leaves the loaded position alone");
    assert_eq!(thread.page(sized_page(&[4, 3], None, None)), None);
    assert!(thread.caught_up());
    task.activity = 7;
    assert_eq!(thread.document(&task), None);
    assert!(!thread.caught_up(), "a new announcement while in history remains unread");
    assert!(thread.latest().is_some());
    assert_eq!(thread.page(sized_page(&[7], None, None)), None);
    assert!(thread.caught_up());
}
#[test]
fn the_end_comes_back_after_enough_older() {
    // Three forward pages return two lines each.
    const RETURNED_LINES: u32 = 6;
    let mut thread = window_at_end(&[8, 7], Some(b"older"));
    for positions in [&[6, 5], &[4, 3], &[2, 1]] {
        assert!(thread.older().is_some());
        assert_eq!(thread.page(sized_page(positions, Some(b"older"), None)), None);
    }
    let mut returned = List::with_capacity(RETURNED_LINES);
    for (positions, after) in [([3, 4], Some(b"more".as_slice())), ([5, 6], Some(b"more".as_slice())), ([7, 8], None)] {
        let held = thread.lines.rows.get(0).unwrap().source.position;
        assert_eq!(
            thread.newer(),
            Some(Read::ActivityBeside {
                task: fixtures::SUBJECT_TASK,
                position: held,
                side: Side::Later,
                thinking: false
            })
        );
        assert_eq!(thread.page(sized_page(&positions, None, after)), None);
        let expected = sized_page(&positions, None, after);
        assert!(thread.lines.rows.iter().rev().eq(expected.rows.iter()), "lines return whole");
        for row in thread.lines.rows.iter().rev() {
            returned.push(row.source.position).unwrap();
        }
    }
    assert_eq!(returned.as_slice(), &[3, 4, 5, 6, 7, 8]);
    assert_eq!(thread.lines.edges.before, Edge::End);
    assert_eq!(thread.loaded, 8);
    assert_eq!(thread.moved(9), Some(Read::Activity { task: fixtures::SUBJECT_TASK, before: None, thinking: false }));
}
#[test]
fn a_page_alone_past_the_bound_stays() {
    let mut thread = window_at_end(&[5, 4], Some(b"older"));
    assert!(thread.older().is_some());
    assert_eq!(thread.page(sized_page(&[3, 2, 1], None, None)), None);
    assert_eq!(positions(&thread).as_ref(), &[3, 2, 1]);
    assert_eq!(thread.lines.edges.before, Edge::Dropped);
}
#[test]
fn older_past_a_dropped_edge_reads_beside_the_oldest_line() {
    let mut thread = window_at_end(&[4, 3], Some(b"older"));
    assert!(thread.moved(6).is_some());
    assert_eq!(
        thread.page(sized_page(&[6, 5], Some(b"bridge"), None)),
        Some(Read::Activity { task: fixtures::SUBJECT_TASK, before: Some(cursor(b"bridge")), thinking: false })
    );
    assert_eq!(thread.page(sized_page(&[4, 3], None, None)), None);
    assert_eq!(
        thread.older(),
        Some(Read::ActivityBeside { task: fixtures::SUBJECT_TASK, position: 5, side: Side::Earlier, thinking: false })
    );
}
#[test]
fn latest_replaces_the_window() {
    let mut thread = window_at_end(&[4, 3], Some(b"older"));
    assert!(thread.older().is_some());
    assert_eq!(thread.page(sized_page(&[2, 1], None, None)), None);
    assert_eq!(thread.latest(), Some(Read::Activity { task: fixtures::SUBJECT_TASK, before: None, thinking: false }));
    assert_eq!(thread.latest(), None);
    assert_eq!(thread.page(sized_page(&[6], Some(b"latest"), None)), None);
    assert_eq!(positions(&thread).as_ref(), &[6]);
    assert_eq!(thread.loaded, 6);
    assert_eq!(thread.lines.edges.after, Edge::More(cursor(b"latest")));
    assert_eq!(thread.lines.edges.before, Edge::End);
}
#[test]
fn a_window_that_let_its_end_go_reads_no_tail_and_draws_nothing_live() {
    let mut thread = window_at_end(&[4, 3], Some(b"older"));
    thread.run(&run(), Some(&provisional(TURN + 10, b"first")));
    assert!(thread.older().is_some());
    assert_eq!(thread.page(sized_page(&[2, 1], None, None)), None);
    assert_eq!(thread.moved(5), None);
    assert_eq!(thread.committed, 5);
    assert!(thread.sending(fixtures::STOP, fixtures::PARTY, text(b"in the gap"), 0));
    thread.answered(
        fixtures::STOP,
        &Answer::Done(Outcome::Document(DocumentOutcome::Said { task: fixtures::SUBJECT_TASK, message: MESSAGE })),
    );
    thread.run(&run(), Some(&provisional(TURN + 10, b"first grows")));
    for line in thread.lines().into_boxed() {
        match line {
            Line::Turn { .. } => {}
            Line::Words { .. } | Line::Provisional { .. } | Line::Undecoded { .. } | Line::Activity { .. } => {
                panic!("only committed turns are shown while the newest end is absent");
            }
        }
    }
    assert!(thread.newer().is_some());
    assert_eq!(thread.page(sized_page(&[3, 4], None, Some(b"more"))), None);
    assert!(thread.newer().is_some());
    assert_eq!(thread.page(sized_page(&[5], None, None)), None);
    let shown = thread.lines();
    assert!(shown.as_slice().contains(&Line::Words {
        by: thread.words.rows.get(0).unwrap().by.as_ref(),
        words: b"in the gap",
        state: Words::Sent { message: MESSAGE },
        at: None,
        request: Some(fixtures::STOP),
    }));
    assert!(shown.as_slice().contains(&Line::Provisional {
        name: provisional(TURN + 10, b"").turn,
        text: b"first grows",
        cut: false,
    }));
    assert_eq!(thread.loaded, 5);
}
#[test]
fn read_failed_says_which_end_until_it_is_read() {
    use crate::thread::window::End;
    let mut thread = sized_window();
    assert!(thread.moved(4).is_some());
    thread.failed();
    assert_eq!(thread.read_failed, Some(End::Before));
    assert!(thread.latest().is_some());
    assert_eq!(thread.read_failed, None);
    assert_eq!(thread.page(sized_page(&[4, 3], Some(b"older"), None)), None);
    assert!(thread.older().is_some());
    thread.failed();
    assert_eq!(thread.read_failed, Some(End::After));
    assert!(thread.latest().is_some());
    assert_eq!(thread.read_failed, Some(End::After));
    assert_eq!(thread.page(sized_page(&[4, 3], Some(b"older"), None)), None);
    assert!(thread.older().is_some());
    assert_eq!(thread.read_failed, None);
    assert_eq!(thread.page(sized_page(&[2, 1], None, None)), None);
    assert!(thread.newer().is_some());
    thread.failed();
    assert_eq!(thread.read_failed, Some(End::Before));
    assert!(thread.newer().is_some());
    assert_eq!(thread.read_failed, None);
    thread.read_failed = Some(End::Before);
    assert_eq!(thread.page(sized_page(&[3, 4], None, None)), None);
    assert_eq!(thread.read_failed, None);
}
#[test]
fn a_line_weighs_its_bytes_and_its_room() {
    assert_eq!(LINE_ROOM, 64);
    assert_eq!(SIZED_LINES, u32::try_from(WINDOW_BYTES / u64::from(LINE_ROOM)).unwrap());
    assert_eq!(row(1).weight(), 64);
    let mut page = sized_page(&[1], None, None);
    let line = page.rows.get_mut(0).unwrap();
    assert_eq!(line.weight(), 193);
    let TurnRead::Decoded(turn) = &mut line.decoded.as_mut().unwrap().turn else { panic!("decoded fixture") };
    turn.llm = Some(ModelEffort { model: text(b"model"), effort: None, speed: None });
    assert_eq!(line.weight(), 198);
    let TurnRead::Decoded(turn) = &mut line.decoded.as_mut().unwrap().turn else { panic!("decoded fixture") };
    turn.llm.as_mut().unwrap().effort = Some(text(b"high"));
    assert_eq!(line.weight(), 202);
    let TurnRead::Decoded(turn) = &mut line.decoded.as_mut().unwrap().turn else { panic!("decoded fixture") };
    turn.llm = None;
    let mut blocks = List::with_capacity(3);
    blocks.push(Block::Text(text(b"ab"))).unwrap();
    blocks.push(Block::Text(text(b"cd"))).unwrap();
    blocks.push(Block::Text(text(b"ef"))).unwrap();
    turn.messages.get_mut(0).unwrap().blocks = blocks;
    assert_eq!(line.weight(), 326);
    let mut blocks = List::with_capacity(3);
    blocks.push(Block::Text(text(b"Working"))).unwrap();
    blocks.push(Block::Opaque { dialect: text(b"provider"), size: u64::MAX }).unwrap();
    let mut objects = List::with_capacity(1);
    objects.push(ObjectKey::Task(fixtures::SUBJECT_TASK)).unwrap();
    let mut path = List::with_capacity(2);
    path.push(Box::from(b"src".as_slice())).unwrap();
    path.push(Box::from(b"lib.rs".as_slice())).unwrap();
    let mut parts = List::with_capacity(2);
    parts.push(ApplicationPart::Resource { connector: 1, path }).unwrap();
    parts.push(ApplicationPart::Connector { connector: 1 }).unwrap();
    blocks
        .push(Block::Call(Call {
            number: 1,
            tool: text(b"read"),
            input: text(b"file"),
            outcome: Some(text(b"done")),
            failed: false,
            answer: None,
            objects,
            parts,
        }))
        .unwrap();
    let mut messages = List::with_capacity(2);
    messages.push(Message { speaker: Speaker::Assistant, blocks }).unwrap();
    let mut blocks = List::with_capacity(1);
    blocks.push(Block::Result { call: 1, summary: text(b"complete"), failed: false }).unwrap();
    messages.push(Message { speaker: Speaker::Tool, blocks }).unwrap();
    let archive = line.decoded.as_mut().unwrap();
    let TurnRead::Decoded(turn) = &mut archive.turn else { panic!("decoded fixture") };
    turn.messages = messages;
    // 44 retained text/path bytes plus 10 structural rooms, regardless of opaque size.
    assert_eq!(line.weight(), 684);
    line.decoded = Some(ArchivedTurn {
        turn: TurnRead::Undecodable { why: TurnProblem::TooLarge { bytes: u64::MAX } },
        ..line.decoded.take().unwrap()
    });
    assert_eq!(line.weight(), 64);
    line.source.line = Activity::Words {
        message: MESSAGE,
        by: Requester::Task(fixtures::SUBJECT_TASK),
        kind: MessageKind::Words,
        words: text(b"hello"),
    };
    assert_eq!(line.weight(), 69);
    let mut fields = List::with_capacity(1);
    fields.push(ResultField { name: Box::from(b"key".as_slice()), value: Box::from(b"value".as_slice()) }).unwrap();
    line.source.line = Activity::Heard(Word {
        number: MESSAGE,
        from: Requester::Task(fixtures::SUBJECT_TASK),
        kind: MessageKind::Result(WordResult::Verdict { code: 1, fields }),
        words: text(b"hello"),
        at: Wall::EPOCH,
        hits: 0,
        eligible: false,
    });
    assert_eq!(line.weight(), 205);
}
#[test]
fn activity_reads_newest_then_older_and_returns_beside_the_window() {
    let mut c = Thread::new(9, &crate::thread::Limits { lines: 3, bytes: 65536, text: 4096, live: 4096 });
    assert_eq!(c.moved(6), Some(Read::Activity { task: 9, before: None, thinking: false }));
    assert_eq!(c.moved(6), None);
    assert_eq!(c.accept(page(&[6, 5, 4], Some(b"older"), None)), None);
    assert_eq!(positions(&c).as_ref(), &[6, 5, 4]);
    assert_eq!(c.older(), Some(Read::Activity { task: 9, before: Some(cursor(b"older")), thinking: false }));
    assert_eq!(c.accept(page(&[3, 2, 1], None, Some(b"newer"))), None);
    assert_eq!(positions(&c).as_ref(), &[3, 2, 1]);
    assert_eq!(c.lines.edges.before, Edge::Dropped);
    assert_eq!(c.older(), None);
    assert_eq!(c.moved(7), None);
    assert_eq!(c.newer(), Some(Read::ActivityBeside { task: 9, position: 3, side: Side::Later, thinking: false }));
    assert_eq!(
        c.accept(page(&[6, 5, 4], Some(b"older"), None)),
        Some(Read::Activity { task: 9, before: None, thinking: false })
    );
    assert_eq!(c.accept(page(&[7, 6, 5], Some(b"older"), None)), None);
    assert_eq!(positions(&c).as_ref(), &[7, 6, 5]);
}
#[test]
fn activity_document_movement_reads_only_new_lines_and_bridges_small_pages() {
    let mut c = Thread::new(9, &crate::thread::Limits { lines: 4, bytes: 65536, text: 4096, live: 4096 });
    assert!(c.moved(2).is_some());
    assert_eq!(c.accept(page(&[2, 1], None, None)), None);
    assert_eq!(c.moved(2), None);
    assert!(c.moved(5).is_some());
    assert_eq!(
        c.accept(page(&[5, 4], Some(b"tail"), None)),
        Some(Read::Activity { task: 9, before: Some(cursor(b"tail")), thinking: false })
    );
    assert_eq!(c.accept(page(&[3, 2], Some(b"past"), Some(b"reverse"))), None);
    assert_eq!(positions(&c).as_ref(), &[5, 4, 3, 2]);
    assert_eq!(c.loaded, 5);
    assert_eq!(c.moved(5), None);
    assert!(c.moved(6).is_some());
    c.failed();
    assert!(c.moved(6).is_some());
    assert_eq!(
        c.accept(page(&[11, 10], Some(b"remaining"), None)),
        Some(Read::Activity { task: 9, before: Some(cursor(b"remaining")), thinking: false })
    );
    assert_eq!(c.accept(page(&[9, 8, 7], Some(b"overflow"), Some(b"back"))), None);
    assert_eq!(positions(&c).as_ref(), &[11, 10]);
    assert_eq!(c.lines.edges.after, Edge::More(cursor(b"remaining")));
}

// Two ten-line tail pages and ten held lines can all fit without a size cut.
const TAIL_LINES: u32 = 30;
const TAIL_BYTES: u64 = 65536;
const CATCH_UP_PAGES: u32 = 2;
const HELD_END: u64 = 10;
const HELD: [u64; 10] = [10, 9, 8, 7, 6, 5, 4, 3, 2, 1];
const FAR_END: u64 = 100;
const TAIL_FIRST: [u64; 10] = [100, 99, 98, 97, 96, 95, 94, 93, 92, 91];
const TAIL_SECOND: [u64; 10] = [90, 89, 88, 87, 86, 85, 84, 83, 82, 81];

fn held_tail(mut thread: Thread) -> Thread {
    thread.moved(HELD_END).expect("initial read");
    thread.page(page(&HELD, None, None));
    thread
}

fn tail_read(before: Option<Cursor>, thinking: bool) -> Read {
    Read::Activity { task: fixtures::SUBJECT_TASK, before, thinking }
}

#[test]
fn a_resumed_thread_keeps_committed_facts_not_live_state() {
    let initial = [6, 5];
    let history = [4, 3];
    let mut thread = bounded_window(TAIL_BYTES, TAIL_LINES);
    let model = ModelEffort { model: text(b"named-model"), effort: Some(text(b"high")), speed: None };
    let call = CallName { attempt: ATTEMPT, turn: 6, call: 1 };
    let mut newest = used_page(&initial, None, Some(b"back"), None);
    newest.cut = true;
    let TurnRead::Decoded(turn) = &mut newest.rows.get_mut(0).unwrap().decoded.as_mut().unwrap().turn else {
        panic!("decoded fixture")
    };
    turn.llm = Some(model.clone());
    turn.messages.get_mut(0).unwrap().blocks = List::from_boxed(Box::new([Block::Call(Call {
        number: call.call,
        tool: text(b"read"),
        input: text(b"file"),
        outcome: None,
        failed: false,
        answer: None,
        objects: List::with_capacity(0),
        parts: List::with_capacity(0),
    })]));
    thread.moved(6).expect("initial read");
    thread.page(newest);
    thread.older().expect("earlier page");
    thread.page(page(&history, Some(b"past"), Some(b"forward")));
    thread.set_fold(call, Fold::Open, &[]).then_some(()).expect("open the committed call");
    thread.run(&run(), Some(&provisional(7, b"writing")));
    thread
        .sending(ARCHIVE_WORDS, fixtures::SUBJECT_TASK, text(b"pending"), 0)
        .then_some(())
        .expect("pending words fit");
    thread.chips_watch = Some(fixtures::TASK);

    let thread = Thread::resume(thread.keep());
    assert_eq!(thread.task, fixtures::SUBJECT_TASK);
    assert_eq!(positions(&thread).as_ref(), &[6, 5, 4, 3]);
    assert_eq!(thread.lines.edges.before, Edge::End);
    assert_eq!(thread.lines.edges.after, Edge::More(cursor(b"past")));
    assert_eq!((thread.loaded, thread.committed), (6, 6));
    assert_eq!(thread.latest_llm, Some(model));
    assert_eq!(thread.latest_usage().unwrap().input, 6);
    assert!(thread.page_cut);
    assert_eq!((thread.limits.lines, thread.limits.bytes), (TAIL_LINES, TAIL_BYTES));
    assert!(thread.live.is_empty());
    assert!(thread.opened.is_empty());
    assert!(thread.words.rows.is_empty());
    assert_eq!(thread.chips_watch, None);
    assert!(thread.reading.is_none());
}

#[test]
fn keeping_lets_an_outstanding_read_and_staging_go() {
    let mut thread = held_tail(bounded_window(TAIL_BYTES, TAIL_LINES));
    thread.moved(12).expect("unread tail");
    thread.page(page(&[12], Some(b"bridge"), None)).expect("outstanding second page");

    let mut thread = Thread::resume(thread.keep());
    assert!(thread.reading.is_none());
    assert!(thread.fresh.rows.is_empty());
    assert_eq!(thread.fresh.edges.before, Edge::End);
    assert_eq!(thread.fresh.edges.after, Edge::End);
    assert_eq!(thread.accept(page(&[11, 10], None, Some(b"back"))), None);
    assert_eq!(positions(&thread).as_ref(), &HELD);
    assert_eq!((thread.loaded, thread.committed), (HELD_END, 12));
}

#[test]
fn a_document_tail_joins_at_the_page_bound() {
    // The overlap on the first and last allowed page wins over the bound.
    const ONE_PAGE: u32 = 1;
    let mut thread = Thread::resume(held_tail(bounded_window(TAIL_BYTES, TAIL_LINES).with_catch_up(ONE_PAGE)).keep());
    assert_eq!(thread.moved(14), Some(tail_read(None, false)));
    assert_eq!(thread.page(page(&[14, 13, 12, 11, 10, 9], Some(b"overlap"), None)), None);
    assert!(positions(&thread).iter().copied().eq((1..=14).rev()));
    assert_eq!(thread.loaded, 14);
    assert_eq!(thread.lines.edges.after, Edge::End);
}

fn before_far_tail(thread: Thread, thinking: bool) -> Thread {
    let mut thread = Thread::resume(held_tail(thread).keep());
    assert_eq!(thread.moved(FAR_END), Some(tail_read(None, thinking)));
    assert_eq!(thread.page(page(&TAIL_FIRST, Some(b"next"), None)), Some(tail_read(Some(cursor(b"next")), thinking)));
    thread
}

#[test]
fn the_page_bound_survives_resume_and_replaces_the_tail() {
    let thread = bounded_window(TAIL_BYTES, TAIL_LINES).with_thinking().with_catch_up(CATCH_UP_PAGES);
    let mut thread = before_far_tail(thread, true);
    assert_eq!(thread.page(page(&TAIL_SECOND, Some(b"past"), Some(b"back"))), None);
    assert!(positions(&thread).iter().copied().eq((81..=FAR_END).rev()));
    assert_eq!(thread.loaded, FAR_END);
    assert_eq!(thread.lines.edges.before, Edge::End);
    assert_eq!(thread.lines.edges.after, Edge::More(cursor(b"past")));
}

#[test]
fn an_unbounded_catch_up_can_read_a_third_page() {
    let mut thread = before_far_tail(bounded_window(TAIL_BYTES, TAIL_LINES), false);
    assert_eq!(
        thread.page(page(&TAIL_SECOND, Some(b"past"), Some(b"back"))),
        Some(tail_read(Some(cursor(b"past")), false))
    );
    assert_eq!(positions(&thread).as_ref(), &HELD);
}

#[test]
fn a_catch_up_joins_without_a_new_document() {
    let mut thread = held_tail(bounded_window(TAIL_BYTES, TAIL_LINES));
    assert_eq!(thread.catch_up(), Some(tail_read(None, false)));
    assert_eq!(thread.page(page(&[12, 11, 10, 9, 8], None, None)), None);
    assert!(positions(&thread).iter().copied().eq((1..=12).rev()));
    assert_eq!((thread.loaded, thread.committed), (12, HELD_END));
}

#[test]
fn a_catch_up_waits_while_a_read_is_out() {
    let mut thread = held_tail(bounded_window(TAIL_BYTES, TAIL_LINES));
    thread.latest().expect("read out");
    assert_eq!(thread.catch_up(), None);
}

#[test]
fn a_catch_up_does_not_read_away_from_newest() {
    let mut thread = window_at_end(&[6, 5], Some(b"older"));
    thread.older().expect("read into history");
    thread.page(sized_page(&[4, 3], None, Some(b"back")));
    assert_eq!(thread.catch_up(), None);
}

// A sized line's line, message and block rooms, and one byte of text.
const SIZED_LINE_BYTES: u64 = 193;
const TWO_SIZED_LINES: u64 = 2 * SIZED_LINE_BYTES;

#[test]
fn cutting_keeps_newest_lines_and_older_reads_them_back() {
    let mut kept = window_at_end(&[6, 5], None).keep();
    kept.cut(TWO_SIZED_LINES - 1);
    assert_eq!(kept.weight(), SIZED_LINE_BYTES);
    let mut thread = Thread::resume(kept);
    assert_eq!(positions(&thread).as_ref(), &[6]);
    assert_eq!(thread.lines.edges.after, Edge::Dropped);
    assert_eq!(
        thread.older(),
        Some(Read::ActivityBeside { task: fixtures::SUBJECT_TASK, position: 6, side: Side::Earlier, thinking: false })
    );
    assert_eq!(thread.page(sized_page(&[5], None, Some(b"back"))), None);
    assert_eq!(positions(&thread).as_ref(), &[6, 5]);
}

#[test]
fn cutting_to_enough_room_leaves_the_window_alone() {
    for bytes in [TWO_SIZED_LINES, TWO_SIZED_LINES + 1] {
        let mut kept = window_at_end(&[6, 5], Some(b"past")).keep();
        kept.cut(bytes);
        assert_eq!(kept.weight(), TWO_SIZED_LINES);
        let thread = Thread::resume(kept);
        assert_eq!(positions(&thread).as_ref(), &[6, 5]);
        assert_eq!(thread.lines.edges.after, Edge::More(cursor(b"past")));
    }
}

fn kept_thinking() -> crate::thread::Kept {
    let mut thread = sized_window().with_thinking();
    thread.latest().expect("initial read");
    thread.page(thinking_page(&[6], None, None));
    thread.keep()
}

#[test]
fn cutting_below_the_newest_lines_weight_empties_it() {
    let mut kept = kept_thinking();
    // The ordinary text would fit, but the line is returned whole or not at all.
    kept.cut(SIZED_LINE_BYTES);
    assert_eq!(kept.weight(), 0);
    let thread = Thread::resume(kept);
    assert!(thread.lines.rows.is_empty());
    assert_eq!(thread.lines.edges.after, Edge::Dropped);
}

#[test]
fn the_kept_weight_counts_the_retained_thinking_block() {
    // Thinking adds a block's room and 129 bytes, another 193 bytes.
    const WITH_THINKING: u64 = SIZED_LINE_BYTES + 193;
    assert_eq!(kept_thinking().weight(), WITH_THINKING);
}

const ARCHIVE_WORDS: crate::Key = crate::Key { asker: crate::Asker::JIG, number: 77 };
const ATTEMPT: u64 = 1;
const TURN: u32 = 1;
const MESSAGE: u64 = 41;
const FIRST_MESSAGE: u64 = 40;
const TURN_AT: Wall = Wall::from_nanos(17);
fn run() -> RunState {
    RunState {
        task: fixtures::SUBJECT_TASK,
        attempt: Some(ATTEMPT),
        committed_turn: 0,
        background: List::with_capacity(0),
        writing: None,
        call: None,
    }
}
fn provisional(number: u32, words: &[u8]) -> RunText {
    RunText {
        writing: None,
        attempt: ATTEMPT,
        began: None,
        turn: ProvisionalTurnName { attempt: ATTEMPT, number, retry: 0 },
        from: 0,
        through: u32::try_from(words.len()).unwrap(),
        text: text(words),
        cut: false,
        call: None,
    }
}
fn commit(thread: &mut Thread, turn: TurnRead) {
    let mut page = page(&[], None, None);
    page.rows
        .push(DecodedActivityLine {
            source: Box::new(ActivityLine {
                task: 7,
                position: 1,
                at: TURN_AT,
                line: Activity::Turn {
                    reply: 1,
                    attempt: (TurnName { attempt: ATTEMPT, number: TURN }).attempt,
                    turn: (TurnName { attempt: ATTEMPT, number: TURN }).number,
                    read: None,
                },
            }),
            decoded: Some(ArchivedTurn {
                task: 7,
                name: TurnName { attempt: ATTEMPT, number: TURN },
                cumulative: 0,
                read: None,
                at: TURN_AT,
                turn,
            }),
        })
        .unwrap();
    assert!(thread.moved(1).is_some());
    assert_eq!(thread.page(page), None);
}
#[test]
fn a_committed_turn_replaces_its_provisional_text() {
    let mut thread = model();
    thread.run(&run(), Some(&provisional(TURN, b"first")));
    thread.run(&run(), Some(&provisional(TURN + 1, b"second")));
    assert_eq!(thread.live.len(), 2);
    let turn = Turn {
        context_reference: None,
        messages: List::with_capacity(0),
        kind: TurnKind::Ordinary,
        used: Usage { input: 0, output: 0, cached: 0, cache_written: 0 },
        spent: 0,
        read_through: None,
        llm: None,
        cut: false,
    };
    commit(&mut thread, TurnRead::Decoded(turn.clone()));
    assert_eq!(thread.live.len(), 1);
    let lines = thread.lines();
    assert_eq!(
        lines.as_slice(),
        &[
            Line::Turn { name: TurnName { attempt: ATTEMPT, number: TURN }, turn: &turn, at: TURN_AT, position: 1 },
            Line::Provisional { name: provisional(TURN + 1, b"").turn, text: b"second", cut: false }
        ]
    );
}
#[test]
fn a_live_turn_stays_until_its_staged_commit_merges() {
    let mut thread = model();
    assert!(thread.moved(2).is_some());
    assert_eq!(thread.page(page(&[2, 1], None, None)), None);
    thread.run(&run(), Some(&provisional(TURN, b"The answer")));
    assert!(thread.moved(4).is_some());
    let turn = empty_turn();
    let name = TurnName { attempt: ATTEMPT, number: TURN };
    let mut newest = page(&[4, 3], Some(b"older"), None);
    *newest.rows.get_mut(0).unwrap() = DecodedActivityLine {
        source: Box::new(ActivityLine {
            task: 7,
            position: 4,
            at: TURN_AT,
            line: Activity::Turn { reply: 4, attempt: (name).attempt, turn: (name).number, read: None },
        }),
        decoded: Some(ArchivedTurn {
            task: 7,
            name,
            cumulative: 0,
            read: None,
            at: TURN_AT,
            turn: TurnRead::Decoded(turn.clone()),
        }),
    };
    assert_eq!(
        thread.page(newest),
        Some(Read::Activity { task: fixtures::SUBJECT_TASK, before: Some(cursor(b"older")), thinking: false })
    );
    assert_eq!(positions(&thread).as_ref(), &[2, 1]);
    assert_eq!(thread.fresh.rows.len(), 2);
    assert_eq!(thread.live.len(), 1);
    let live = Line::Provisional { name: provisional(TURN, b"").turn, text: b"The answer", cut: false };
    assert_eq!(thread.lines().as_slice(), &[Line::Activity { line: &row(1) }, Line::Activity { line: &row(2) }, live]);
    thread.run(&run(), Some(&provisional(TURN, b"The answer is")));
    let live = Line::Provisional { name: provisional(TURN, b"").turn, text: b"The answer is", cut: false };
    assert!(thread.lines().as_slice().contains(&live));
    assert_eq!(thread.page(page(&[2, 1], None, Some(b"newer"))), None);
    assert_eq!(positions(&thread).as_ref(), &[4, 3, 2, 1]);
    assert_eq!(
        thread.lines().as_slice(),
        &[
            Line::Activity { line: &row(1) },
            Line::Activity { line: &row(2) },
            Line::Activity { line: &row(3) },
            Line::Turn { name, turn: &turn, at: TURN_AT, position: 4 }
        ]
    );
    assert!(thread.live.is_empty());
}
#[test]
fn a_later_retry_replaces_the_same_provisional_turn() {
    let mut thread = model();
    let first = provisional(TURN, b"first");
    let mut retry = provisional(TURN, b"replacement");
    retry.turn.retry = 1;
    thread.run(&run(), Some(&first));
    thread.run(&run(), Some(&retry));
    thread.run(&run(), Some(&first));
    assert_eq!(thread.lines().as_slice(), &[Line::Provisional { name: retry.turn, text: b"replacement", cut: false }]);
}

#[test]
fn a_new_attempt_clears_every_provisional_turn() {
    let mut thread = model();
    thread.run(&run(), Some(&provisional(TURN, b"first")));
    thread.run(&run(), Some(&provisional(TURN + 1, b"second")));
    let mut next = run();
    next.attempt = Some(ATTEMPT + 1);
    thread.run(&next, None);
    assert!(thread.lines().is_empty());
}

fn ended_live_thread() -> Thread {
    let mut thread = model();
    thread.run(&run(), Some(&provisional(TURN, b"first")));
    thread.run(&RunState { attempt: None, ..run() }, None);
    thread
}

#[test]
fn a_runs_end_keeps_its_live_turn_until_its_committed_page() {
    let mut thread = ended_live_thread();
    assert_eq!(
        thread.lines().as_slice(),
        &[Line::Provisional { name: provisional(TURN, b"").turn, text: b"first", cut: false }]
    );
    let turn = empty_turn();
    commit(&mut thread, TurnRead::Decoded(turn.clone()));
    assert_eq!(
        thread.lines().as_slice(),
        &[Line::Turn { name: TurnName { attempt: ATTEMPT, number: TURN }, turn: &turn, at: TURN_AT, position: 1 }]
    );
}

#[test]
fn end_run_takes_a_turn_lost_with_its_host() {
    let mut thread = ended_live_thread();
    thread.end_run();
    assert!(thread.lines().is_empty());
}

#[test]
fn a_new_attempt_after_a_runs_end_clears_the_lost_turn() {
    let mut thread = ended_live_thread();
    thread.run(&RunState { attempt: Some(ATTEMPT + 1), ..run() }, None);
    assert!(thread.lines().is_empty());
}

#[test]
fn a_turn_that_does_not_decode_stays_a_line_saying_why() {
    let mut thread = model();
    commit(&mut thread, TurnRead::Undecodable { why: TurnProblem::Version { found: 99 } });
    let lines = thread.lines();
    assert_eq!(
        lines.as_slice(),
        &[Line::Undecoded {
            name: TurnName { attempt: ATTEMPT, number: TURN },
            why: TurnProblem::Version { found: 99 },
            at: TURN_AT,
            position: 1,
        }]
    );
}
#[test]
fn words_sent_in_a_compound_are_numbered_by_their_place() {
    let mut thread = model();
    assert!(thread.sending(fixtures::STOP, fixtures::PARTY, text(b"second operation"), 1));
    let by = thread.words.rows.get(0).unwrap().by.as_ref();
    assert_eq!(
        thread.lines().as_slice(),
        &[Line::Words {
            by,
            words: b"second operation",
            state: Words::BeingSent,
            at: None,
            request: Some(fixtures::STOP)
        }]
    );
    thread.answered(
        fixtures::STOP,
        &Answer::Done(Outcome::Document(DocumentOutcome::Compound {
            project: fixtures::PROJECT,
            operations: 2,
            first_message: FIRST_MESSAGE,
        })),
    );
    assert_eq!(thread.words.rows.get(0).unwrap().state, Words::Sent { message: MESSAGE });
    let by = thread.words.rows.get(0).unwrap().by.as_ref();
    assert_eq!(
        thread.lines().as_slice(),
        &[Line::Words {
            by,
            words: b"second operation",
            state: Words::Sent { message: MESSAGE },
            at: None,
            request: Some(fixtures::STOP)
        }]
    );
}

#[test]
fn archive_reference_keeps_committed_read_and_local_author_separate_from_raw_sender() {
    use crate::contract::{Activity, ActivityLine, MessageKind, Requester};
    use crate::thread::words::{KeptWords, Words};
    let mut kept = KeptWords::new(2);
    let request = ARCHIVE_WORDS;
    assert!(kept.begin(request, Some(party(7)), text(b"local")));
    assert!(kept.sent(request, 0));
    let line = |position, source| DecodedActivityLine {
        source: Box::new(ActivityLine { task: 8, position, at: Wall::EPOCH, line: source }),
        decoded: None,
    };
    let mut rows = List::with_capacity(2);
    rows.push(line(2, Activity::Turn { reply: 9, attempt: 3, turn: 4, read: Some(0) })).unwrap();
    rows.push(line(
        1,
        Activity::Words { message: 0, by: Requester::Task(7), kind: MessageKind::Question, words: text(b"task words") },
    ))
    .unwrap();
    let page = ActivityPage { rows, before: None, after: None, cut: false };
    kept.observe(&page);
    assert_eq!(kept.rows.len(), 1);
    assert_eq!(kept.rows.get(0).unwrap().state, Words::Read { message: 0 });
    assert_eq!(kept.rows.get(0).unwrap().by.as_ref().unwrap().name.bytes(), b"Pat");
    assert_eq!(page.rows.get(1).unwrap().word_message().unwrap().1.bytes(), b"task words");
    assert!(page.rows.get(0).unwrap().decoded_turn().is_none());
    assert_eq!(page.rows.get(0).unwrap().committed_turn(), Some(TurnName { attempt: 3, number: 4 }));
}

fn party(number: u64) -> Party {
    Party { number, kind: PartyKind::Person, name: text(b"Pat") }
}
fn empty_turn() -> Turn {
    Turn {
        context_reference: None,
        messages: List::with_capacity(0),
        kind: TurnKind::Ordinary,
        used: Usage { input: 0, output: 0, cached: 0, cache_written: 0 },
        spent: 0,
        read_through: None,
        llm: None,
        cut: false,
    }
}

#[test]
fn a_thread_keeps_the_newest_text_within_its_bounds() {
    let mut thread =
        Thread::new(fixtures::SUBJECT_TASK, &crate::thread::Limits { lines: 1, bytes: 2, text: 2, live: 2 });
    thread.run(&run(), Some(&provisional(TURN, b"first")));
    thread.run(&run(), Some(&provisional(TURN + 1, b"second")));
    let lines = thread.lines();
    assert_eq!(
        lines.as_slice(),
        &[Line::Provisional { name: provisional(TURN + 1, b"").turn, text: b"se", cut: true }]
    );
}

#[test]
fn a_live_line_past_a_fields_text_arrives_whole_within_its_bound() {
    let mut thread =
        Thread::new(fixtures::SUBJECT_TASK, &crate::thread::Limits { lines: 4, bytes: 64, text: 2, live: 16 });
    for words in [b"ab".as_slice(), b"abcdefgh"] {
        thread.run(&run(), Some(&provisional(TURN, words)));
        assert_eq!(
            thread.lines().as_slice(),
            &[Line::Provisional { name: provisional(TURN, b"").turn, text: words, cut: false }]
        );
    }
}

#[test]
fn a_live_lines_prefix_survives_suffix_only_snapshots() {
    for (from, suffix, expected) in
        [(5, b"".as_slice(), b"first".as_slice()), (5, b" last", b"first last"), (3, b"st last", b"first last")]
    {
        let mut thread = model();
        thread.run(&run(), Some(&provisional(TURN, b"first")));
        let mut snapshot = provisional(TURN, suffix);
        snapshot.from = from;
        snapshot.through = from + u32::try_from(suffix.len()).unwrap();
        snapshot.cut = true;
        thread.run(&run(), Some(&snapshot));
        assert_eq!(
            thread.lines().as_slice(),
            &[Line::Provisional { name: snapshot.turn, text: expected, cut: false }],
            "suffix from {from} must extend the prefix already held"
        );
    }
}

#[test]
fn suffix_snapshots_keep_the_live_bound_and_do_not_join_across_a_gap() {
    for (bound, from, suffix, expected) in [(6, 3, "界z", "aé界"), (5, 3, "界z", "aé"), (16, 6, "z", "aé")] {
        let mut thread =
            Thread::new(fixtures::SUBJECT_TASK, &crate::thread::Limits { lines: 4, bytes: 64, text: 2, live: bound });
        thread.run(&run(), Some(&provisional(TURN, "aé".as_bytes())));
        let mut snapshot = provisional(TURN, suffix.as_bytes());
        snapshot.from = from;
        snapshot.through = from + u32::try_from(suffix.len()).unwrap();
        thread.run(&run(), Some(&snapshot));
        assert_eq!(
            thread.lines().as_slice(),
            &[Line::Provisional { name: snapshot.turn, text: expected.as_bytes(), cut: true }],
            "bound {bound}, suffix from {from}"
        );
    }
}

#[test]
fn a_live_line_past_its_bound_keeps_its_start_on_a_character_boundary() {
    for (bound, expected) in [(0, ""), (1, "a"), (2, "a"), (3, "aé"), (5, "aé"), (6, "aé界")] {
        let mut thread =
            Thread::new(fixtures::SUBJECT_TASK, &crate::thread::Limits { lines: 4, bytes: 64, text: 2, live: bound });
        for words in ["aé界z", "aé界zmore"] {
            thread.run(&run(), Some(&provisional(TURN, words.as_bytes())));
            assert_eq!(
                thread.lines().as_slice(),
                &[Line::Provisional { name: provisional(TURN, b"").turn, text: expected.as_bytes(), cut: true }],
                "bound={bound}"
            );
        }
    }
}

#[test]
fn a_persons_words_stay_bounded_by_text_beside_a_larger_live_bound() {
    let mut thread =
        Thread::new(fixtures::SUBJECT_TASK, &crate::thread::Limits { lines: 4, bytes: 64, text: 2, live: 16 });
    assert!(!thread.sending(fixtures::STOP, fixtures::PARTY, text(b"abc"), 0));
    assert!(thread.sending(fixtures::STOP, fixtures::PARTY, text(b"ab"), 0));
    assert_eq!(thread.words.rows.get(0).unwrap().words.bytes(), b"ab");
}

// "ab" and "é" fill four bytes; three rows leave room for a refused third send.
const KEPT_WORD_BYTES: u64 = 4;
const KEPT_WORD_LINES: u32 = 3;
const EXTRA_WORDS: crate::Key = crate::Key { asker: crate::Asker::JIG, number: 78 };

#[test]
fn kept_words_stop_at_the_threads_bytes() {
    let mut thread = bounded_window(KEPT_WORD_BYTES, KEPT_WORD_LINES);
    assert_eq!(thread.words.bytes(), 0);
    assert!(thread.sending(fixtures::STOP, fixtures::PARTY, text(b"ab"), 0));
    assert!(thread.sending(ARCHIVE_WORDS, fixtures::PARTY, text("é".as_bytes()), 0));
    assert!(!thread.sending(EXTRA_WORDS, fixtures::PARTY, text(b"x"), 0));
    assert_eq!(thread.words.rows.len(), 2);
    assert_eq!(thread.words.rows.get(0).unwrap().words.bytes(), b"ab");
    assert_eq!(thread.words.rows.get(1).unwrap().words.bytes(), "é".as_bytes());
    assert_eq!(thread.words.bytes(), KEPT_WORD_BYTES);
}

#[test]
fn words_read_free_their_bytes() {
    let mut thread = bounded_window(KEPT_WORD_BYTES, KEPT_WORD_LINES);
    assert!(thread.sending(fixtures::STOP, fixtures::PARTY, text(b"abcd"), 0));
    thread.answered(
        fixtures::STOP,
        &Answer::Done(Outcome::Document(DocumentOutcome::Said { task: fixtures::SUBJECT_TASK, message: MESSAGE })),
    );
    let mut read = page(&[1], None, None);
    read.rows.get_mut(0).unwrap().source.line =
        Activity::Turn { reply: 1, attempt: ATTEMPT, turn: TURN, read: Some(MESSAGE) };
    assert!(thread.moved(1).is_some());
    assert_eq!(thread.page(read), None);
    assert!(thread.sending(ARCHIVE_WORDS, fixtures::PARTY, text(b"next"), 0));
    assert_eq!(thread.words.rows.len(), 1);
    assert_eq!(thread.words.rows.get(0).unwrap().words.bytes(), b"next");
    assert_eq!(thread.words.bytes(), KEPT_WORD_BYTES);
}

fn thinking_page(positions: &[u64], older: Option<&[u8]>, newer: Option<&[u8]>) -> ActivityPage {
    let mut page = sized_page(positions, older, newer);
    for row in page.rows.iter_mut() {
        let TurnRead::Decoded(turn) = &mut row.decoded.as_mut().unwrap().turn else { panic!("sized turn") };
        let blocks = &mut turn.messages.get_mut(0).unwrap().blocks;
        *blocks = List::from_boxed(Box::new([
            Block::Thinking(Text::new(Box::new([b's'; 129]), 129).unwrap()),
            blocks.get(0).unwrap().clone(),
        ]));
    }
    page
}

#[test]
fn thinking_yields_before_the_refresh_stops_and_never_spends_ordinary_row_room() {
    const BYTES: u64 = 3 * 193;
    let task = fixtures::SUBJECT_TASK;
    let mut thread = bounded_window(BYTES, 8).with_thinking();
    assert_eq!(thread.moved(2), Some(Read::Activity { task, before: None, thinking: true }));
    thread.page(thinking_page(&[2], None, None));
    assert_eq!(thread.lines.rows.get(0).unwrap().weight(), 2 * 193);
    assert_eq!(thread.moved(5), Some(Read::Activity { task, before: None, thinking: true }));
    let continuation = Some(Read::Activity { task, before: Some(cursor(b"bridge")), thinking: true });
    assert_eq!(thread.page(thinking_page(&[5, 4], Some(b"bridge"), None)), continuation);
    let first = thread.fresh.rows.get(0).unwrap().weight();
    let next = thread.fresh.rows.get(1).unwrap().weight();
    assert_eq!(first.checked_add(next), Some(BYTES));
    assert_eq!(thread.page(thinking_page(&[3, 2], None, None)), None);
    assert_eq!(positions(&thread).as_ref(), &[5, 4, 3]);
    assert_eq!(thread.lines.rows, sized_page(&[5, 4, 3], None, None).rows);

    let mut thread = bounded_window(BYTES, 8).with_thinking();
    assert!(thread.latest().is_some());
    thread.page(thinking_page(&[4], Some(b"older"), None));
    let older = Some(Read::Activity { task, before: Some(cursor(b"older")), thinking: true });
    assert_eq!(thread.older(), older);
    thread.failed();
    assert_eq!(thread.older(), older);
    assert_eq!(thread.page(thinking_page(&[3, 2], None, Some(b"newer"))), None);
    assert_eq!(thread.lines.rows, sized_page(&[4, 3, 2], None, None).rows);
    assert!(thread.lines.edges.reaches(crate::thread::window::End::Before));
}
