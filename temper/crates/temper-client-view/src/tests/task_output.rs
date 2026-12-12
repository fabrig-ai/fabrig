//! The job's output region, driven by delivered task documents and read answers (task-output.md, 2–5, 7).
use super::fixtures::{self, task as f};
use crate::look;
use jig_client::{Down, Readable, Readout, UnlinkedRequest, Up, Watchable, contract as c};
use skein_lib::{Env, List, Queue, Time, Token, Wall};
use skein_ui::{Act as Press, LogEdge, Role, State, Tree};
use temper_client_domain::{Action, Address, Domain, Event, Limits, Place, Request, pages::Act};

const START_SECONDS: u64 = 45_240; // 12:34 UTC.
const NANO: u64 = 1_000_000_000;
const JOB: c::ChipExecutor = c::ChipExecutor::Job { kind: 3 };
const ATTEMPT: u64 = 2;
const PROCESS: u32 = 1;

struct Page {
    root: Domain,
    env: Env<Limits>,
    out: Queue<Request>,
}

impl Page {
    fn job(window_bytes: Option<u64>, frontier: Option<c::OutputFrontier>, ended: bool) -> Self {
        Self::job_at(Address::Task { task: f::TASK }, window_bytes, frontier, ended)
    }

    fn job_at(address: Address, window_bytes: Option<u64>, frontier: Option<c::OutputFrontier>, ended: bool) -> Self {
        let mut limits = fixtures::domain_limits();
        limits.window_bytes = window_bytes;
        let full = address == (Address::Task { task: f::TASK });
        let start =
            if full { address.clone() } else { Address::Inbox { filter: temper_client_domain::address::Filter::ALL } };
        let (root, _, watch, tree) = fixtures::root_at_with_tree(start, &limits);
        let mut page = Self { root, env: Env { limits, now: Time::ZERO, wall: fixtures::NOW }, out: Queue::uncapped() };
        let mut document = f::document();
        document.chip.task = f::TASK;
        document.chip.executor = JOB;
        document.output = frontier;
        let watch = if full {
            watch.expect("task watch")
        } else {
            document.project = fixtures::PROJECT;
            document.chip.details.details.project = fixtures::PROJECT;
            page.open_detail(address)
        };
        if ended {
            f::phase(&mut document, c::ChipPhase::Ended);
        }
        page.deliver(watch, c::Delivery::Task(Box::new(document)));
        if full {
            page.deliver(tree.expect("plan watch"), f::tree());
        }
        page
    }

    fn open_detail(&mut self, address: Address) -> Token {
        self.step(Event::Went { place: Place::Address(address) });
        while let Some(request) = self.out.pop() {
            if let Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down: Down::Open { watch, subject: Watchable::Jig(c::Subject::Task { task: f::TASK }), .. },
                    },
            } = request
            {
                return watch;
            }
        }
        panic!("no selected task watch");
    }

    fn step(&mut self, event: Event) {
        temper_client_domain::step(&mut self.root, &self.env, event, &mut self.out);
    }

    fn up(&mut self, up: Up) {
        self.step(Event::Client { event: jig_client::Event::Up { up } });
    }

    fn deliver(&mut self, watch: Token, delivery: c::Delivery) {
        self.up(Up::Watched { watch, event: c::WatchEvent::Delivered(delivery) });
    }

    fn answer(&mut self, what: c::Read, result: c::ReadResult) {
        while let Some(request) = self.out.pop() {
            if let Request::Unlinked {
                request: UnlinkedRequest::Down { down: Down::Read { read, what: Readable::Jig(actual) } },
            } = request
                && actual == what
            {
                self.up(Up::ReadDone { read, result: Readout::Jig(result) });
                return;
            }
        }
        panic!("no read for {what:?}");
    }

    fn list(&mut self, places: &[c::OutputProcess], after: Option<c::Cursor>, next: Option<c::Cursor>, gone: bool) {
        self.answer(
            c::Read::Processes { task: f::TASK, after },
            c::ReadResult::Value(c::ReadValue::Processes(Box::new(c::ProcessPage {
                processes: List::from_boxed(Box::from(places)),
                after: next,
                gone,
            }))),
        );
    }

    fn output(
        &mut self,
        from: c::OutputFrom,
        process: c::OutputProcess,
        records: &[c::OutputRecord],
        before: Option<u8>,
        after: u8,
    ) {
        self.answer(
            output_read(process.attempt, process.process, from),
            c::ReadResult::Value(c::ReadValue::Output(Box::new(c::OutputPage {
                process,
                records: List::from_boxed(Box::from(records)),
                before: if let Some(before) = before { Some(cursor(before)) } else { None },
                after: cursor(after),
            }))),
        );
    }

    fn act(&mut self, act: Act) {
        self.step(Event::Act { action: Action::Pages(act) });
    }
}

fn cursor(n: u8) -> c::Cursor {
    c::Cursor::new(Box::from([n]), 32).unwrap()
}

fn output_read(attempt: u64, process: u32, from: c::OutputFrom) -> c::Read {
    c::Read::Output { task: f::TASK, attempt, process, from }
}

fn place(
    attempt: u64,
    process: u32,
    label: &[u8],
    length: u64,
    ended: Option<(c::OutputEnding, u64)>,
) -> c::OutputProcess {
    c::OutputProcess {
        attempt,
        process,
        label: c::Text::new(Box::from(label), 256).unwrap(),
        started: Wall::from_nanos(START_SECONDS * NANO),
        length,
        gaps: 0,
        end: if let Some((ending, seconds)) = ended {
            let nanos = START_SECONDS.checked_add(seconds).unwrap().checked_mul(NANO).unwrap();
            Some(c::OutputEnd { ending, ended: Wall::from_nanos(nanos), read: length, dropped: 0 })
        } else {
            None
        },
    }
}

fn chunk(at: u64, bytes: &[u8], runs: &[(c::OutputPipe, u32)]) -> c::OutputRecord {
    let mut held = List::with_capacity(u32::try_from(runs.len()).unwrap());
    for &(pipe, length) in runs {
        held.push(c::OutputRun { pipe, length }).unwrap();
    }
    c::OutputRecord { at, part: c::OutputPart::Chunk(c::OutputChunk { bytes: Box::from(bytes), runs: held }) }
}

fn stdout(at: u64, bytes: &[u8]) -> c::OutputRecord {
    chunk(at, bytes, &[(c::OutputPipe::Stdout, u32::try_from(bytes.len()).unwrap())])
}

fn begin(place: &c::OutputProcess) -> c::OutputRecord {
    c::OutputRecord {
        at: 0,
        part: c::OutputPart::Begin(c::OutputBegin { label: place.label.clone(), started: place.started }),
    }
}

fn named(tree: &Tree, role: Role, name: &[u8]) -> usize {
    let Some(id) = fixtures::find(tree, role, name) else {
        panic!("missing {role:?}: {}", name.escape_ascii());
    };
    index(tree, |node| node.id == id)
}

fn heading(tree: &Tree, level: u8, words: &[u8]) -> usize {
    for (i, node) in tree.nodes().iter().enumerate() {
        if node.role == (Role::Heading { level }) && fixtures::node_text(tree, i).as_ref() == words {
            return i;
        }
    }
    panic!("missing heading {words:?}");
}

#[expect(clippy::disallowed_types, reason = "the test selects semantic nodes by their role, key, or look")]
fn index(tree: &Tree, predicate: impl Fn(&skein_ui::Node) -> bool) -> usize {
    for (i, node) in tree.nodes().iter().enumerate() {
        if predicate(node) {
            return i;
        }
    }
    panic!("no matching node");
}

#[test]
fn output_sits_between_the_header_and_plan_with_an_ordered_heading_for_each_attempt() {
    let mut page = Page::job(None, None, false);
    page.list(&[place(1, 1, b"First", 0, None)], None, Some(cursor(1)), false);
    page.list(&[place(2, 1, b"Second", 0, None)], Some(cursor(1)), None, false);
    let view = fixtures::browser_page_view(&page.root);
    let tree = view.tree();
    let region = named(tree, Role::Region, b"Output");
    let end = region + usize::try_from(tree.nodes()[region].size).unwrap();
    assert!(tree.nodes()[region].styles.as_slice().contains(&look::OUTPUT));
    let header = index(tree, |node| node.role == Role::Heading { level: 1 });
    assert!(header < region && end <= heading(tree, 2, b"Plan"));
    let output = heading(tree, 2, b"Output");
    let first = heading(tree, 3, b"Attempt 1");
    let second = heading(tree, 3, b"Attempt 2");
    assert!(region < output && output < first && first < second && second < end);
}

#[test]
fn process_rows_say_endings_durations_and_local_running_time() {
    use c::OutputEnding::{Cancelled, Deadline, Exited, Signalled};
    let frontier = c::OutputFrontier { attempt: 2, process: 2, length: 0, ended: false };
    let mut page = Page::job(None, Some(frontier), false);
    let cases = [
        (place(1, 1, b"Merge", 0, Some((Exited { code: 1 }, 252))), "Merge · exit 1 · 4 min 12 s"),
        (place(1, 2, b"Check", 0, Some((Signalled { signal: 9 }, 12))), "Check · signal 9 · 12 s"),
        (place(1, 3, b"Wait", 0, Some((Deadline, 3780))), "Wait · past its deadline · 1 h 3 min"),
        (place(1, 4, b"Stop", 0, Some((Cancelled, 5))), "Stop · cancelled · 5 s"),
        (place(2, 1, b"Lost", 0, None), "Lost · no end kept"),
        (place(2, 2, b"Retry", 0, None), "Retry · running since 14:04"),
    ];
    for (i, pair) in cases.as_chunks::<2>().0.iter().enumerate() {
        let n = u8::try_from(i).unwrap();
        page.list(
            &[pair[0].0.clone(), pair[1].0.clone()],
            (n > 0).then_some(cursor(n)),
            (n < 2).then_some(cursor(n + 1)),
            false,
        );
    }
    page.root.set_zone_minutes(90);
    let view = fixtures::browser_page_view(&page.root);
    let tree = view.tree();
    for (_, expected) in cases {
        let row = named(tree, Role::Button, expected.as_bytes());
        assert_eq!(fixtures::node_text(tree, row).as_ref(), expected.as_bytes());
        assert!(tree.nodes()[row].styles.as_slice().contains(&look::OUTPUT_PROCESS));
    }
}

#[test]
fn the_shown_row_is_pressed_and_another_row_selects_its_process() {
    let first = place(1, 2, b"First", 0, None);
    let last = place(2, 1, b"Second", 0, None);
    let mut page = Page::job(None, None, false);
    page.list(&[first, last.clone()], None, None, false);
    page.output(c::OutputFrom::End, last.clone(), &[begin(&last)], None, 1);
    let mut view = fixtures::browser_page_view(&page.root);
    let first = named(view.tree(), Role::Button, "First · no end kept".as_bytes());
    let last = named(view.tree(), Role::Button, "Second · no end kept".as_bytes());
    assert!(!view.tree().nodes()[first].states.as_slice().contains(&State::Pressed));
    assert!(view.tree().nodes()[last].states.as_slice().contains(&State::Pressed));
    let first_id = view.tree().nodes()[first].id;
    let action = crate::act(&mut view, first_id, Press::Press);
    assert_eq!(action, Some(Action::Pages(Act::ShowProcess { attempt: 1, process: 2 })));
    page.step(Event::Act { action: action.unwrap() });
    let tree = fixtures::build(&mut view, &page.root);
    assert!(
        tree.nodes()[named(tree, Role::Button, "First · no end kept".as_bytes())]
            .states
            .as_slice()
            .contains(&State::Pressed)
    );
    assert!(fixtures::find(tree, Role::Log, b"Output of First").is_some());
}

#[test]
fn tasks_detail_shows_output_of_the_selected_process() {
    const LINE: &[u8] = b"merged cleanly";
    let bytes = u64::try_from(LINE.len()).unwrap();
    let address = Address::Tasks {
        project: fixtures::PROJECT,
        task: Some(f::TASK),
        view: temper_client_domain::address::TasksView::all(),
        raw: false,
    };
    let mut page = Page::job_at(address, None, None, false);
    let first = place(ATTEMPT, PROCESS, b"Merge", bytes, None);
    let last = place(ATTEMPT + 1, PROCESS, b"Check", 0, None);
    page.list(&[first.clone(), last.clone()], None, None, false);
    page.output(c::OutputFrom::End, last.clone(), &[begin(&last)], None, 1);
    let mut view = fixtures::browser_page_view(&page.root);
    let button = fixtures::find(view.tree(), Role::Button, "Merge · no end kept".as_bytes()).expect("output row");
    let action = crate::act(&mut view, button, Press::Press).expect("bound process choice");
    page.step(Event::Act { action });
    page.output(c::OutputFrom::End, first.clone(), &[begin(&first), stdout(0, LINE)], None, 1);
    let tree = fixtures::build(&mut view, &page.root);
    let main = index(tree, |node| node.styles.as_slice().contains(&look::TASKS_DETAIL));
    let log = named(tree, Role::Log, b"Output of Merge");
    assert!(main < log && log < main + usize::try_from(tree.nodes()[main].size).unwrap());
    assert_eq!(fixtures::node_text(tree, log).as_ref(), LINE);
}

#[test]
fn the_log_draws_both_pipes_a_grouped_gap_and_the_end() {
    let mut page = Page::job(None, None, false);
    let bytes = b"built!\x1b\n";
    let gap = 1_048_576;
    let at = u64::try_from(bytes.len()).unwrap();
    let place = place(ATTEMPT, PROCESS, b"Merge", at + gap, Some((c::OutputEnding::Exited { code: 1 }, 252)));
    page.list(core::slice::from_ref(&place), None, None, false);
    page.output(
        c::OutputFrom::End,
        place.clone(),
        &[
            begin(&place),
            chunk(0, bytes, &[(c::OutputPipe::Stdout, 5), (c::OutputPipe::Stderr, 3)]),
            c::OutputRecord { at, part: c::OutputPart::Gap(c::OutputGap { bytes: gap }) },
            c::OutputRecord { at: at + gap, part: c::OutputPart::End(place.end.unwrap()) },
        ],
        None,
        1,
    );
    let view = fixtures::browser_page_view(&page.root);
    let tree = view.tree();
    let log = named(tree, Role::Log, b"Output of Merge");
    assert_eq!(
        fixtures::node_text(tree, log).as_ref(),
        b"built!\\u{1b}1,048,576 bytes not kept here.Ended: exit 1 after 4 min 12 s."
    );
    for (style, text) in [
        (look::OUTPUT_STDERR, "!\\u{1b}"),
        (look::OUTPUT_GAP, "1,048,576 bytes not kept here."),
        (look::OUTPUT_END, "Ended: exit 1 after 4 min 12 s."),
    ] {
        let index = index(tree, |node| node.styles.as_slice().contains(&style));
        assert_eq!(fixtures::node_text(tree, index).as_ref(), text.as_bytes());
    }
}

#[test]
fn a_long_line_is_drawn_whole_even_when_a_character_straddles_a_text_node() {
    let mut page = Page::job(None, None, false);
    let mut bytes = [b'y'; 1025];
    bytes[..511].fill(b'x');
    bytes[511] = 0xc3; // é, across the 512-byte node boundary.
    bytes[512] = 0xa9;
    let place = place(ATTEMPT, PROCESS, b"Build", u64::try_from(bytes.len()).unwrap(), None);
    page.list(core::slice::from_ref(&place), None, None, false);
    page.output(c::OutputFrom::End, place.clone(), &[begin(&place), stdout(0, &bytes)], None, 1);
    let view = fixtures::browser_page_view(&page.root);
    let log = named(view.tree(), Role::Log, b"Output of Build");
    assert_eq!(fixtures::node_text(view.tree(), log).as_ref(), bytes);
}

#[test]
fn the_log_is_busy_during_a_read_and_after_a_refusal() {
    for (refusal, notice) in [
        (c::ReadNone::Busy, "Reading its output."),
        (c::ReadNone::Gone, "Its output was dropped with its turns."),
        (c::ReadNone::Malformed, "Its output cannot be read."),
    ] {
        let mut page = Page::job(None, None, false);
        page.list(&[place(ATTEMPT, PROCESS, b"Merge", 0, None)], None, None, false);
        let mut view = fixtures::browser_page_view(&page.root);
        let log = named(view.tree(), Role::Log, b"Output of Merge");
        assert!(view.tree().nodes()[log].states.as_slice().contains(&State::Busy));
        assert!(fixtures::has_text_run(view.tree(), "Reading its output."));
        page.answer(output_read(ATTEMPT, PROCESS, c::OutputFrom::End), c::ReadResult::None(refusal));
        let tree = fixtures::build(&mut view, &page.root);
        let log = named(tree, Role::Log, b"Output of Merge");
        assert!(tree.nodes()[log].states.as_slice().contains(&State::Busy));
        assert!(fixtures::has_text_run(tree, notice));
    }
}

#[test]
fn log_edges_and_latest_change_after_earlier_pages_displace_the_end() {
    let mut page = Page::job(Some(32), None, false);
    let place = place(ATTEMPT, PROCESS, b"Merge", 80, None);
    page.list(core::slice::from_ref(&place), None, None, false);
    page.output(c::OutputFrom::End, place.clone(), &[stdout(40, &[b'b'; 40])], Some(1), 2);
    let mut view = fixtures::browser_page_view(&page.root);
    for dropped in [false, true] {
        if dropped {
            page.act(Act::Older);
            page.output(
                c::OutputFrom::Before(cursor(1)),
                place.clone(),
                &[begin(&place), stdout(0, &[b'a'; 40])],
                None,
                1,
            );
            fixtures::build(&mut view, &page.root);
        }
        let tree = view.tree();
        let log = named(tree, Role::Log, b"Output of Merge");
        let latest = named(tree, Role::Button, b"Latest");
        let log_node = &tree.nodes()[log];
        let pill = &tree.nodes()[latest];
        assert_eq!(latest, log + usize::try_from(log_node.size).unwrap());
        assert!(!log_node.states.as_slice().contains(&State::Busy));
        assert_eq!(log_node.states.as_slice().contains(&State::Continues), dropped);
        assert!(pill.styles.as_slice().contains(&look::LATEST));
        assert!(pill.states.as_slice().contains(&State::ToLogEnd));
        let (log, pill) = (log_node.id, pill.id);
        for (edge, expected) in [
            (LogEdge::Head, (!dropped).then_some(Action::Pages(Act::Older))),
            (LogEdge::Foot, dropped.then_some(Action::Pages(Act::Newer))),
        ] {
            assert_eq!(crate::act(&mut view, log, Press::Near { edge }), expected);
        }
        assert_eq!(crate::act(&mut view, pill, Press::Press), dropped.then_some(Action::Pages(Act::Latest)));
    }
}

#[test]
fn prepending_output_keeps_the_held_line_as_a_scroll_anchor() {
    let mut page = Page::job(None, None, false);
    let mut view = fixtures::view_of(fixtures::browser_words());
    let place = place(ATTEMPT, PROCESS, b"Merge", 9, None);
    page.list(core::slice::from_ref(&place), None, None, false);
    page.output(c::OutputFrom::End, place.clone(), &[stdout(4, b"tail\n")], Some(1), 2);
    let tree = fixtures::build(&mut view, &page.root);
    let log = named(tree, Role::Log, b"Output of Merge");
    let tail = tree.nodes()[log + 1].id;
    page.act(Act::Older);
    page.output(c::OutputFrom::Before(cursor(1)), place.clone(), &[begin(&place), stdout(0, b"top\n")], None, 1);
    let tree = fixtures::build(&mut view, &page.root);
    let log = named(tree, Role::Log, b"Output of Merge");
    let held = index(tree, |node| node.id == tail);
    assert!(held > log + 1, "earlier line was prepended");
    assert_eq!(fixtures::node_text(tree, held).as_ref(), b"tail");
}

#[test]
fn a_process_list_says_what_is_kept_or_why_it_cannot_be_read() {
    let mut fresh = Page::job(None, None, false);
    let view = fixtures::browser_page_view(&fresh.root);
    assert!(fixtures::has_text_run(view.tree(), "Reading its output."));
    fresh.list(&[], None, None, false);
    assert!(fixtures::has_text_run(fixtures::browser_page_view(&fresh.root).tree(), "No output yet."));

    let mut ended = Page::job(None, None, true);
    ended.list(&[], None, None, false);
    assert!(fixtures::has_text_run(fixtures::browser_page_view(&ended.root).tree(), "No output was kept."));

    let mut gone = Page::job(None, None, true);
    gone.list(&[place(1, 1, b"Merge", 0, None)], None, None, true);
    let view = fixtures::browser_page_view(&gone.root);
    assert!(fixtures::has_text_run(view.tree(), "Its output was dropped with its turns."));
    assert!(fixtures::find(view.tree(), Role::Button, "Merge · no end kept".as_bytes()).is_some());

    let mut failed = Page::job(None, None, false);
    failed.answer(c::Read::Processes { task: f::TASK, after: None }, c::ReadResult::None(c::ReadNone::Malformed));
    assert!(fixtures::has_text_run(fixtures::browser_page_view(&failed.root).tree(), "Its output cannot be read."));
}

#[test]
fn a_capped_list_draws_the_held_rows_and_a_cut_notice() {
    let mut page = Page::job(None, None, false);
    for n in 0..128_u8 {
        let attempt = u64::from(n) + 1;
        page.list(
            &[place(attempt, 1, b"First", 0, None), place(attempt, 2, b"Second", 0, None)],
            (n > 0).then_some(cursor(n)),
            Some(cursor(n + 1)),
            false,
        );
    }
    let words = fixtures::browser_words();
    let limits = crate::Limits::of(&page.env.limits, &words).expect("configured view limits");
    let mut view = crate::View::new(&limits, &page.env.limits, words, fixtures::FORGE);
    let tree = fixtures::build(&mut view, &page.root);
    let mut rows = 0_u32;
    for node in tree.nodes() {
        if node.styles.as_slice().contains(&look::OUTPUT_PROCESS) {
            rows += 1;
        }
    }
    assert_eq!(rows, 256);
    assert!(fixtures::has_text_run(tree, "More processes are not shown."));
}

#[test]
fn other_task_kinds_have_no_output_region() {
    for executor in [
        c::ChipExecutor::Procedure { connector: 1, kind: 1 },
        c::ChipExecutor::Agent { charter: 1, scope: None, kind: None },
        c::ChipExecutor::Party { party: 1 },
    ] {
        let root = f::root(executor, None);
        let view = fixtures::browser_page_view(&root);
        assert!(fixtures::find(view.tree(), Role::Region, b"Output").is_none());
    }
}

#[test]
fn a_terminal_has_the_output_log_but_no_latest() {
    let mut page = Page::job(None, None, false);
    let place = place(ATTEMPT, PROCESS, b"Build", 5, None);
    page.list(core::slice::from_ref(&place), None, None, false);
    page.output(c::OutputFrom::End, place.clone(), &[begin(&place), stdout(0, b"done\n")], None, 1);
    let view = fixtures::page_view(&page.root);
    let log = named(view.tree(), Role::Log, b"Output of Build");
    assert_eq!(fixtures::node_text(view.tree(), log).as_ref(), b"done");
    assert!(fixtures::find(view.tree(), Role::Button, b"Latest").is_none());
}
