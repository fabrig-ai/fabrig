//! Compact runs in a committed window extended by earlier pages (temper/docs/design/client/pages/tasks.md, 4).
use super::{FIRST, SEEDS, World, down, fixture};
use jig_client::{Down, Readable, Readout, Up, Watchable, contract as c};
use skein_lib::{List, Queue, Rng, Token, Wall};
use skein_ui::{Role, Tree};
use temper_client_domain::{Action, Address, Event, Request, address::TasksView, pages::Act};
use temper_client_view::{Limits, View, look};
use temper_client_view_kit::first_run as run;

const TASK: u64 = 19;
const ATTEMPT: u64 = 4;
const CYCLES: usize = 3;
const PAGE_ROWS: u64 = 6;

struct Record {
    row: c::DecodedActivityLine,
    shown: Shown,
}

enum Shown {
    Calls(Vec<(Box<[u8]>, bool)>),
    Words,
    Thinking { displayed: bool },
    Admission,
    Incoming { admission: usize },
}

fn turn(at: usize, blocks: &[c::Block], input: Option<u64>) -> c::DecodedActivityLine {
    let position = u64::try_from(at + 1).expect("fixture position");
    let number = u32::try_from(at + 1).expect("fixture turn number");
    let message = run::message(c::Speaker::Assistant, blocks);
    let mut row = run::turn(position, ATTEMPT, number, &[message], 512);
    row.source.task = TASK;
    row.source.line = c::Activity::Turn { reply: position, attempt: ATTEMPT, turn: number, read: input };
    let archive = row.decoded.as_mut().expect("fixture archive");
    archive.task = TASK;
    archive.read = input;
    let c::TurnRead::Decoded(turn) = &mut archive.turn else { panic!("fixture turn") };
    turn.read_through = input;
    row
}

fn calls(at: usize, rng: &mut Rng) -> Record {
    let mut blocks = Vec::new();
    let mut expected = Vec::new();
    // Each turn reuses call numbers, with its own outcomes and failure flags.
    for number in 1..=rng.between(1, 3) {
        let failed = rng.chance(500);
        let result = format!("outcome of activity {at}, call {number}");
        let c::Block::Call(mut call) = run::call(number, b"report", b"{}", Some(result.as_bytes())) else {
            panic!("fixture call")
        };
        call.failed = failed;
        blocks.push(c::Block::Call(call));
        let state = if failed { "failed: " } else { "" };
        expected.push((format!("report: {state}{result}").into_bytes().into_boxed_slice(), failed));
    }
    Record { row: turn(at, &blocks, None), shown: Shown::Calls(expected) }
}

fn thinking(at: usize, displayed: bool) -> Record {
    let mut row = turn(at, &[], None);
    // With the projection absent the same activity is not a text barrier.
    if displayed {
        let c::TurnRead::Decoded(turn) = &mut row.decoded.as_mut().expect("fixture archive").turn else {
            panic!("fixture turn")
        };
        let message = turn.messages.get_mut(0).expect("assistant head");
        message.blocks.push(c::Block::Thinking(run::text(b"Checking my work"))).expect("summary fits");
    }
    Record { row, shown: Shown::Thinking { displayed } }
}

fn story(rng: &mut Rng, summaries: &mut Rng) -> Vec<Record> {
    let mut records = Vec::new();
    for cycle in 0..CYCLES {
        for call_turn in 0..rng.between(2, 3) {
            records.push(calls(records.len(), rng));
            if call_turn == 0 && summaries.chance(750) {
                let displayed = summaries.chance(500);
                records.push(thinking(records.len(), displayed));
            }
        }
        records.push(Record {
            row: turn(records.len(), &[c::Block::Text(run::text(b"Agent words"))], None),
            shown: Shown::Words,
        });
        for _ in 0..rng.between(2, 3) {
            records.push(calls(records.len(), rng));
        }
        let admission = records.len();
        let message = u64::try_from(cycle + 1).expect("fixture message number");
        records.push(Record {
            row: c::DecodedActivityLine {
                source: Box::new(c::ActivityLine {
                    task: TASK,
                    position: u64::try_from(admission + 1).expect("fixture position"),
                    at: Wall::EPOCH,
                    line: c::Activity::Words {
                        message,
                        by: c::Requester::Person(23),
                        kind: c::MessageKind::Words,
                        words: run::text(b"Incoming words"),
                    },
                }),
                decoded: None,
            },
            shown: Shown::Admission,
        });
        records.push(Record { row: turn(records.len(), &[], Some(message)), shown: Shown::Incoming { admission } });
    }
    records.push(calls(records.len(), rng));
    records
}

fn read_token(out: &Queue<Request>, before: Option<c::Cursor>) -> Token {
    let wanted = Readable::Jig(c::Read::Activity { task: TASK, before, thinking: true });
    out.iter()
        .find_map(|request| match down(request) {
            Some(Down::Read { read, what }) if *what == wanted => Some(*read),
            _ => None,
        })
        .expect("task activity read for the requested page")
}

fn cursor(boundary: usize) -> Option<c::Cursor> {
    let boundary = u64::try_from(boundary).expect("fixture page boundary");
    (boundary != 0).then(|| c::Cursor::new(Box::from(boundary.to_be_bytes()), 8).expect("fixture cursor"))
}

fn check_runs(tree: &Tree, seed: u64, first: usize, records: &[Record]) {
    // Split the loaded fixture by its visible event kinds, independently of the view.
    let expected: Vec<Vec<_>> = records[first..]
        .split(|record| match record.shown {
            Shown::Words => true,
            Shown::Thinking { displayed } => displayed,
            Shown::Incoming { admission } => admission >= first,
            Shown::Calls(_) | Shown::Admission => false,
        })
        .map(|interval| {
            interval
                .iter()
                .flat_map(|record| match &record.shown {
                    Shown::Calls(rows) => rows.as_slice(),
                    Shown::Words | Shown::Thinking { .. } | Shown::Admission | Shown::Incoming { .. } => &[],
                })
                .map(|(name, failed)| (Some(name.as_ref()), *failed))
                .collect::<Vec<_>>()
        })
        .filter(|interval| !interval.is_empty())
        .collect();
    let runs: Vec<Vec<_>> = tree
        .nodes()
        .iter()
        .enumerate()
        .filter(|(_, node)| node.role == Role::Disclosure && node.styles.as_slice().contains(&look::WORK_RUN))
        .map(|(at, node)| {
            let end = at + usize::try_from(node.size).expect("subtree fits");
            tree.nodes()[at..end]
                .iter()
                .filter(|row| row.role == Role::Paragraph)
                .map(|row| (row.name.as_deref(), row.styles.as_slice().contains(&look::WORK_FAILED)))
                .collect()
        })
        .collect();
    assert_eq!(runs, expected, "seed {seed}, loaded suffix from {first}: maximal intervals and turn-local call rows");
}

fn sweep(seed: u64) {
    let mut w = World::new(seed);
    let mut length = Rng::new(seed ^ 0xb10c);
    let mut pages = Rng::new(seed ^ 0xea12);
    let mut summaries = Rng::new(seed ^ 0x7a11);
    let records = story(&mut length, &mut summaries);
    let mut end = records.len();
    let out = w.go(&Address::Tasks { project: FIRST, task: Some(TASK), view: TasksView::all(), raw: false });
    let watch = out
        .iter()
        .find_map(|request| match down(request) {
            Some(Down::Open { watch, subject: Watchable::Jig(c::Subject::Task { task: TASK }), .. }) => Some(*watch),
            _ => None,
        })
        .expect("selected task watch");
    let mut task = fixture::task::document();
    task.project = FIRST;
    task.chip.task = TASK;
    task.chip.executor = c::ChipExecutor::Agent { charter: 1, scope: None };
    task.chip.details.details.project = FIRST;
    task.activity = u64::try_from(end).expect("fixture activity count");
    task.spec.specification.words = fixture::goal::text(b"");
    let mut read = read_token(&w.deliver(watch, c::Delivery::Task(Box::new(task))), None);
    let words = fixture::browser_words();
    let limits = Limits::of(&w.limits, &words).expect("view bounds for the whole activity window");
    let mut view = View::new(&limits, &w.limits, words, fixture::FORGE);
    while end != 0 {
        let size = usize::try_from(pages.between(1, PAGE_ROWS)).expect("fixture page size");
        let start = end.saturating_sub(size);
        let rows = records[start..end].iter().rev().map(|record| record.row.clone()).collect();
        let page = c::ActivityPage { rows: List::from_boxed(rows), before: cursor(start), after: None, cut: false };
        w.event(Event::Client {
            event: jig_client::Event::Up {
                up: Up::ReadDone {
                    read,
                    result: Readout::Jig(c::ReadResult::Value(c::ReadValue::Activity(Box::new(page)))),
                },
            },
        });
        temper_client_view::build(&mut view, &w.root, Wall::EPOCH, &mut Queue::uncapped());
        check_runs(view.tree(), seed, start, &records);
        end = start;
        if end != 0 {
            let out = w.event(Event::Act { action: Action::Pages(Act::TasksEarlier) });
            read = read_token(&out, cursor(end));
        }
    }
}

#[test]
fn tasks_compact_intervals_match_the_fixture_across_earlier_pages() {
    for seed in 0..SEEDS {
        sweep(seed);
    }
}
