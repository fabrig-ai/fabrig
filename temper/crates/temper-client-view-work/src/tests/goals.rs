use super::fixtures;

use crate::{
    bindings::Bindings,
    look,
    pages::goals,
    words::{Times, Words},
};

use jig_client::contract as c;

use skein_lib::{List, Queue, Wall};

use skein_ui::{Builder, Role, Style, Tree};

use temper_client_domain::{
    Address, GoalsFilter,
    pages::{
        goals::{State, Wait},
        report::Report,
    },
};

// The mock's row has six landed tasks out of nine (client/pages/README.md).

use super::fixtures::goals::named_template;
pub(super) use super::fixtures::goals::{TEXT_BYTES, TOTAL, line, template};

const EMPTY: u32 = 0;

const ONE: u32 = 1;

// The row has one link and a top line with title and progress.
const ROW_NODES: usize = 17;

const TOP_NODES: u32 = 15;

const META_NODES: u32 = 13;

// Eight states, with the two needs words checked separately.
const STATE_CASES: usize = 9;

// The template fixture's bounds and identities, independent of its name.

const TASK_WAY: u32 = 2;

const WHOLE_WAY: u32 = 4;

const UNTRACKED_WAY: u32 = 7;

const OTHER_WAY: u32 = 9;

// Three such names exceed the fixture words' joined-name bound.
const LONG_WAY: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZABCDEFGHIJKLMNOPQRSTUVWXYZ";

// Nanoseconds and epoch days for Thursday 22 October 2026 and its Monday.
const MINUTE: u64 = 60_000_000_000;

const HOUR: u64 = 3_600_000_000_000;

const DAY: u64 = 86_400_000_000_000;

const THURSDAY: u64 = 20_748 * DAY;

const MONDAY: u64 = 20_745 * DAY;

const FRIDAY: u64 = 20_749 * DAY;

const NOON: u64 = THURSDAY + 12 * HOUR;

const TODAY_END: u64 = THURSDAY + HOUR + 12 * MINUTE;

const MONDAY_END: u64 = MONDAY + 18 * HOUR + 40 * MINUTE;

fn tree(line: &c::TaskLine, state: State, report: Option<&Report>, words: &Words) -> (Tree, Bindings) {
    tree_named(line, state, report, words, &goals::Names::new())
}

fn tree_named(
    line: &c::TaskLine,
    state: State,
    report: Option<&Report>,
    words: &Words,
    names: &goals::Names<'_>,
) -> (Tree, Bindings) {
    let mut b = Builder::new(&fixtures::tree_limits());
    let mut bindings = Bindings::new(fixtures::tree_limits().bindings);
    goals::row(&mut b, words, &mut bindings, &mut Times::new(fixtures::NOW), line, state, report, names);
    (b.finish(), bindings)
}

fn states() -> [(State, &'static [u8], Style, bool); STATE_CASES] {
    [
        (State::Needs { funds: true }, b"needs funds", look::GOALS_STATE_NEEDS, false),
        (State::Needs { funds: false }, b"needs you", look::GOALS_STATE_NEEDS, false),
        (State::Paused, b"paused by you", look::GOALS_STATE_PAUSED, false),
        (
            State::Waits(Wait { first: 12, second: None, count: 1, more: false }),
            b"waits on task 12",
            look::GOALS_STATE_WAITS,
            false,
        ),
        (State::WaitsForRoom, b"waits for its resources", look::GOALS_STATE_WAITS, false),
        (State::Running, b"running", look::GOALS_STATE_RUNNING, false),
        (State::Landed, b"landed", look::GOALS_STATE_LANDED, true),
        (State::Closed, b"closed", look::GOALS_STATE_CLOSED, true),
        (State::Failed, b"failed", look::GOALS_STATE_CLOSED, true),
    ]
}

fn styled_text(tree: &Tree, style: Style) -> Box<[u8]> {
    for (index, node) in tree.nodes().iter().enumerate() {
        if node.styles.as_slice().contains(&style) {
            return fixtures::node_text(tree, index);
        }
    }
    panic!("styled node")
}

#[test]
fn a_row_is_one_link_to_its_task() {
    let (tree, bindings) = tree(&line(), State::Running, None, &fixtures::browser_words());
    let nodes = tree.nodes();
    let mut links = EMPTY;
    for node in nodes {
        if node.role == Role::Link {
            links = links.checked_add(ONE).unwrap();
        }
    }
    assert_eq!(links, ONE);
    let link = &nodes[0];
    assert_eq!(link.role, Role::Link);
    assert_eq!(usize::try_from(link.size).unwrap(), nodes.len());
    assert_eq!(link.styles.as_slice(), [look::GOALS_ROW]);
    let binding = link.binding.expect("row binding");
    assert_eq!(link.link, Some(binding));
    assert_eq!(
        bindings.decode(binding.token, skein_ui::Act::Press),
        Some(temper_client_domain::Action::Pages(temper_client_domain::pages::Act::Go {
            address: Address::Task { task: line().chip.task }
        }))
    );
    // Text roles map to spans in the browser: top(title, count(state)), then line.
    assert_eq!(nodes.len(), ROW_NODES);
    assert_eq!(nodes[1].role, Role::Text);
    assert_eq!(nodes[1].styles.as_slice(), [look::GOALS_TOP]);
    assert_eq!(nodes[1].size, TOP_NODES);
    assert_eq!(nodes[2].role, Role::Text);
    assert_eq!(fixtures::node_text(&tree, 2).as_ref(), b"Hello");
    assert_eq!(nodes[3].role, Role::Text);
    assert_eq!(nodes[3].size, META_NODES);
    assert_eq!(nodes[3].styles.as_slice(), [look::GOALS_PROGRESS]);
    assert_eq!(nodes[16].role, Role::Text);
    assert_eq!(nodes[16].styles.as_slice(), [look::GOALS_LINE]);
}

#[test]
fn each_state_says_its_word_and_carries_its_token() {
    for (state, word, token, _) in states() {
        let (tree, _) = tree(&line(), state, None, &fixtures::browser_words());
        assert_eq!(styled_text(&tree, token).as_ref(), word, "{state:?}");
    }
    // 22 October 2026, and the Monday in the same week.
    let now = Wall::from_nanos(NOON);
    for (at, expected) in [(TODAY_END, b"landed 01:12".as_slice()), (MONDAY_END, b"landed Mon 18:40".as_slice())] {
        let mut line = line();
        line.ended_at = Some(Wall::from_nanos(at));
        let mut b = Builder::new(&fixtures::tree_limits());
        let mut times = Times::new(now);
        goals::row(
            &mut b,
            &fixtures::browser_words(),
            &mut Bindings::new(fixtures::tree_limits().bindings),
            &mut times,
            &line,
            State::Landed,
            None,
            &goals::Names::new(),
        );
        assert_eq!(styled_text(&b.finish(), look::GOALS_STATE_LANDED).as_ref(), expected);
        assert_eq!(times.next, Some(Wall::from_nanos(FRIDAY)));
    }
}

#[test]
fn a_wait_names_what_the_page_holds_in_both_shells() {
    assert_eq!(look::NAMES.style(look::GOALS_STATE_WAITS), Some(b"temper-goals-state-waits".as_slice()));
    let mut first = line();
    first.chip.task = 12;
    let mut second = line();
    second.chip.task = 13;
    second.chip.title = fixtures::goal::text(b"S5 first step");
    for (dependencies, more, holds, title, both, expected) in [
        (&[12][..], false, false, "S6 retention by horizon", true, "waits on S6"),
        (&[12][..], false, false, "Fast service tests", true, "waits on Fast service tests"),
        (
            &[12][..],
            false,
            false,
            "A long dependency title that exceeds forty characters by far",
            true,
            "waits on A long dependency title that exceeds…",
        ),
        (&[99][..], false, false, "S6 retention by horizon", true, "waits on task 99"),
        (&[13, 12][..], false, false, "S6 retention by horizon", true, "waits on S5 and S6"),
        (&[13, 12][..], false, false, "S6 retention by horizon", false, "waits on 2 tasks"),
        (&[12, 13, 14][..], false, false, "S6 retention by horizon", true, "waits on 3 tasks"),
        (&[12, 13, 14][..], true, false, "S6 retention by horizon", true, "waits on 3+ tasks"),
        (&[][..], true, false, "S6 retention by horizon", true, "waits on 0+ tasks"),
        (&[][..], false, true, "S6 retention by horizon", true, "waits for its resources"),
    ] {
        first.chip.title = fixtures::goal::text(title.as_bytes());
        let mut names = goals::Names::new();
        names.add(&first);
        if both {
            names.add(&second);
        }
        let mut waiting = line();
        waiting.delegates_total = 0;
        waiting.chip.details.phase =
            c::ChipPhase::Waiting { dependencies: List::from_boxed(dependencies.into()), more, holds };
        waiting.chip.phase = c::Phase::Waiting;
        let state = temper_client_domain::pages::goals::state(&waiting.chip, false, false, 0);
        let mut sentence = crate::accounts::words::join(&[expected.as_bytes(), b"."]);
        sentence[0].make_ascii_uppercase();
        for words in [fixtures::browser_words(), fixtures::words()] {
            let (tree, _) = tree_named(&waiting, state, None, &words, &names);
            if words.shell == crate::words::Shell::Browser {
                assert_eq!(styled_text(&tree, look::GOALS_STATE_WAITS).as_ref(), expected.as_bytes());
            }
            assert_eq!(styled_text(&tree, look::GOALS_LINE).as_ref(), sentence.as_ref());
            let text = fixtures::text(&tree);
            assert!(skein_lib::bytes::find(&text, expected.as_bytes()).is_some());
            if words.shell == crate::words::Shell::Terminal {
                let mut print = skein_ui_text::Print::new(&fixtures::tree_limits()).unwrap();
                skein_ui_text::render(&tree, b"temper", None, &mut print);
                assert!(skein_lib::bytes::find(print.text.as_slice(), expected.as_bytes()).is_some());
                assert!(skein_lib::bytes::find(print.text.as_slice(), &sentence).is_some());
            }
            let report = Report {
                headline: Box::from(*b"Read report."),
                paragraphs: List::uncapped(),
                left: None,
                risk: None,
                decided: List::uncapped(),
                at: None,
            };
            let (tree, _) = tree_named(&waiting, state, Some(&report), &words, &names);
            assert_eq!(styled_text(&tree, look::GOALS_LINE).as_ref(), b"Read report.");
        }
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "test inspects whether a bar is drawn")]
fn its_count_is_left_out_with_no_delegates() {
    for (total, expected) in [(EMPTY, b"Hellorunning".as_slice()), (TOTAL, "Hello6 / 9 · running".as_bytes())] {
        let mut line = line();
        line.delegates_total = total;
        let (tree, _) = tree(&line, State::Running, None, &fixtures::browser_words());
        assert_eq!(styled_text(&tree, look::GOALS_TOP).as_ref(), expected);
        assert_eq!(tree.nodes().iter().any(|node| node.styles.as_slice().contains(&look::GOAL_BAR)), total != 0);
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "test locates the progress subtree")]
fn its_bar_counts_done_tasks_and_one_live_task() {
    for (done, total, state, expected, name, count) in [
        (5, 6, State::Running, "LLLLLR", "5 done of 6", "5 / 6 · running"),
        (3, 7, State::Running, "LLLR---", "3 done of 7", "3 / 7 · running"),
        (6, 6, State::Landed, "LLLLLL", "6 done of 6", "6 / 6 · landed"),
        (3, 7, State::Closed, "LLL----", "3 done of 7", "3 / 7 · closed"),
        (6, 6, State::Running, "LLLLLL", "6 done of 6", "6 / 6 · running"),
    ] {
        let mut line = line();
        line.delegates_done = done;
        line.delegates_total = total;
        let (tree, _) = tree(&line, state, None, &fixtures::browser_words());
        let progress =
            tree.nodes().iter().position(|node| node.styles.as_slice().contains(&look::GOALS_PROGRESS)).unwrap();
        assert_eq!(fixtures::node_text(&tree, progress).as_ref(), count.as_bytes());
        let bar = &tree.nodes()[progress + 1];
        assert_eq!(bar.role, Role::Figure);
        assert_eq!(bar.styles.as_slice(), [look::GOAL_BAR]);
        assert_eq!(bar.name.as_deref(), Some(name.as_bytes()));
        assert_eq!(bar.size, total + 1);
        for (node, expected) in tree.nodes()[progress + 2..].iter().zip(expected.bytes()) {
            assert_eq!(node.role, Role::Text);
            let styles: &[Style] = match expected {
                b'L' => &[look::GOAL_BAR_LANDED],
                b'R' => &[look::GOAL_BAR_RUNNING],
                b'-' => &[],
                _ => panic!("part"),
            };
            assert_eq!(node.styles.as_slice(), styles);
        }
    }
}

#[test]
#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test makes Unicode titles and inspects the row link"
)]
fn its_title_is_cut_on_a_word_within_eighty_characters() {
    for (title, expected) in [
        ("é".repeat(80), "é".repeat(80)),
        ("word ".repeat(20), format!("{}…", "word ".repeat(16).trim_end())),
        ("é".repeat(81), format!("{}…", "é".repeat(79))),
        (format!("{} end", "é".repeat(79)), format!("{}…", "é".repeat(79))),
        ("Short. Another sentence".into(), "Short. Another sentence".into()),
    ] {
        let mut line = line();
        line.chip.title = fixtures::goal::text(title.as_bytes());
        for words in [fixtures::browser_words(), fixtures::words()] {
            let (tree, _) = tree(&line, State::Running, None, &words);
            let control = tree.nodes().iter().find(|node| node.role == Role::Link).unwrap();
            let name = control.name.as_deref().unwrap();
            assert!(name.starts_with(expected.as_bytes()));
            assert_eq!(name.get(expected.len()..), Some(" · 6 / 9 · running".as_bytes()));
            let drawn = if words.shell == crate::words::Shell::Browser {
                format!("{expected}6 / 9 · runningSix of nine tasks done.")
            } else {
                format!("{expected} · 6 / 9 · runningSix of nine tasks done.")
            };
            assert_eq!(fixtures::text(&tree).as_ref(), drawn.as_bytes());
        }
    }
}

#[test]
fn its_headline_is_the_reports_or_its_states() {
    let report = Report {
        headline: Box::from(*b"The store is split in two."),
        paragraphs: List::uncapped(),
        left: None,
        risk: None,
        decided: List::uncapped(),
        at: None,
    };
    for (state, fallback) in [
        (State::Waits(Wait { first: 12, second: None, count: 1, more: false }), b"Waits on task 12.".as_slice()),
        (State::WaitsForRoom, b"Waits for its resources.".as_slice()),
        (State::Running, b"Six of nine tasks done.".as_slice()),
        (State::Paused, b"Six of nine tasks done.".as_slice()),
        (State::Needs { funds: true }, b"Six of nine tasks done.".as_slice()),
        (State::Needs { funds: false }, b"Six of nine tasks done.".as_slice()),
        (State::Landed, b"Landed.".as_slice()),
        (State::Closed, b"Closed by you.".as_slice()),
        (State::Failed, b"Failed.".as_slice()),
    ] {
        for (given, expected) in [(None, fallback), (Some(&report), report.headline.as_ref())] {
            let (tree, _) = tree(&line(), state, given, &fixtures::browser_words());
            assert_eq!(styled_text(&tree, look::GOALS_LINE).as_ref(), expected, "{state:?}");
        }
    }
    for (done, total, expected) in [
        (5, 6, b"Five of six tasks done.".as_slice()),
        (5, 12, b"Five of 12 tasks done.".as_slice()),
        (12, 15, b"12 of 15 tasks done.".as_slice()),
        (0, 6, b"None of six tasks done.".as_slice()),
        (1, 2, b"One of two tasks done.".as_slice()),
    ] {
        let mut line = line();
        line.delegates_done = done;
        line.delegates_total = total;
        assert_eq!(
            goals::headline(&fixtures::browser_words(), &line, State::Running, None, &goals::Names::new()).as_ref(),
            expected
        );
    }
    let mut empty = line();
    empty.delegates_done = EMPTY;
    empty.delegates_total = EMPTY;
    for state in [State::Needs { funds: true }, State::Needs { funds: false }, State::Running] {
        for (given, expected) in
            [(None, b"Planning from the draft.".as_slice()), (Some(&report), report.headline.as_ref())]
        {
            let (tree, _) = tree(&empty, state, given, &fixtures::browser_words());
            assert_eq!(styled_text(&tree, look::GOALS_LINE).as_ref(), expected, "{state:?}");
        }
    }
}

#[test]
fn an_ended_row_is_marked() {
    for (state, _, _, ended) in states() {
        let (tree, _) = tree(&line(), state, None, &fixtures::browser_words());
        assert_eq!(tree.nodes()[0].styles.as_slice().contains(&look::GOALS_ROW_ENDED), ended, "{state:?}");
    }
}

#[test]
fn a_row_reads_in_the_terminal() {
    let needs = State::Needs { funds: true };
    for (state, total, name, headline) in [
        (State::Running, EMPTY, "Hello · running", b"Planning from the draft.".as_slice()),
        (needs, EMPTY, "Hello · needs funds", b"Planning from the draft.".as_slice()),
        (needs, TOTAL, "Hello · 6 / 9 · needs funds", b"Six of nine tasks done.".as_slice()),
    ] {
        let mut line = line();
        if total == EMPTY {
            line.delegates_done = EMPTY;
        }
        line.delegates_total = total;
        let (mut tree, bindings) = tree(&line, state, None, &fixtures::words());
        let limits = fixtures::tree_limits();
        skein_ui::diff(&Tree::new(limits.nodes), &mut tree, &limits, &mut 0, &mut Queue::with_capacity(limits.patches));
        let name = name.as_bytes();
        let control = fixtures::find(&tree, Role::Link, name).expect("one goal link");
        let (node, act) = fixtures::terminal_command(&tree, &limits, control, name, headline);
        let mut bound = EMPTY;
        let mut binding = None;
        for item in tree.nodes() {
            assert!(!item.styles.as_slice().contains(&look::GOAL_BAR));
            if item.binding.is_some() {
                bound = bound.checked_add(ONE).unwrap();
            }
            if item.id == node {
                binding = item.binding;
            }
        }
        assert_eq!(bound, ONE);
        let binding = binding.expect("goal link binding");
        assert_eq!(
            bindings.decode(binding.token, act),
            Some(temper_client_domain::Action::Pages(temper_client_domain::pages::Act::Go {
                address: Address::Task { task: line.chip.task }
            }))
        );
    }
}

// The state table has five live rows (two needs) and three ended rows.
const PAGE_ROWS: u32 = 8;

const NEEDS_TASK: u64 = 101;

const FUNDS_TASK: u64 = 102;

const PAUSED_TASK: u64 = 103;

const NO_PARTS_TASK: u64 = 104;

const RUNNING_TASK: u64 = 105;

const LANDED_TASK: u64 = 106;

const CLOSED_TASK: u64 = 107;

const FAILED_TASK: u64 = 108;

const CURSOR_BYTES: u32 = 32;

struct Page {
    root: temper_client_domain::Domain,
    out: Queue<temper_client_domain::Request>,
    watch: Option<skein_lib::Token>,
    needs: Option<skein_lib::Token>,
    ended_mark: u64,
    me: skein_lib::Token,
    limits: temper_client_domain::Limits,
}

impl Page {
    fn new() -> Self {
        let mut limits = fixtures::domain_limits();
        limits.client.domain.rows = PAGE_ROWS;
        // Work keeps its lists and the project's needs watch alongside the frame.
        limits.client.domain.handles = 64;
        limits.client.domain.reads = 32;
        limits.client.exchanges = 32;
        let (mut root, me, _) = fixtures::root_at(
            Address::Inbox {
                filter: temper_client_domain::address::Filter {
                    project: Some(fixtures::PROJECT),
                    ..temper_client_domain::address::Filter::ALL
                },
            },
            &limits,
        );
        let mut frame = root.pages().me(root.client()).unwrap().clone();
        frame.projects.get_mut(EMPTY).unwrap().templates =
            List::from_boxed(Box::new([template(jig_client::shapes::GOAL, b"goal", true)]));
        fixtures::deliver_me(&mut root, me, frame);
        let mut page = Self { root, out: Queue::uncapped(), watch: None, needs: None, ended_mark: 0, me, limits };
        page.event(temper_client_domain::Event::Went {
            place: temper_client_domain::Place::Address(Address::Goals {
                project: fixtures::PROJECT,
                filter: GoalsFilter::All,
            }),
        });
        for request in &page.out {
            if let temper_client_domain::Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down {
                        down:
                            jig_client::Down::Open {
                                watch,
                                subject: jig_client::Watchable::Jig(c::Subject::Tasks { query, .. }),
                                ..
                            },
                    },
            } = request
                && query.tracked == Some(true)
            {
                assert_eq!(page.watch.replace(*watch), None);
            }
            // temper/docs/design/client/pages/needs-you-state.md, 1, The project's needs.
            if let temper_client_domain::Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down {
                        down:
                            jig_client::Down::Open {
                                watch,
                                subject:
                                    jig_client::Watchable::Jig(c::Subject::Inbox {
                                        project: Some(fixtures::PROJECT), ..
                                    }),
                                ..
                            },
                    },
            } = request
            {
                assert_eq!(page.needs.replace(*watch), None);
            }
        }
        page
    }
    fn event(&mut self, event: temper_client_domain::Event) {
        temper_client_domain::step(
            &mut self.root,
            &skein_lib::Env { now: skein_lib::Time::ZERO, wall: fixtures::NOW, limits: self.limits },
            event,
            &mut self.out,
        );
    }
    fn up(&mut self, up: jig_client::Up) {
        self.event(temper_client_domain::Event::Client { event: jig_client::Event::Up { up } });
    }
    fn ended_read(&mut self) -> skein_lib::Token {
        let mut found = None;
        let mut held = Queue::uncapped();
        while let Some(request) = self.out.pop() {
            if let temper_client_domain::Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down {
                        down:
                            jig_client::Down::Read { read, what: jig_client::Readable::Jig(c::Read::Tasks { query, .. }) },
                    },
            } = &request
                && query.tracked == Some(true)
            {
                assert_eq!(found.replace(*read), None);
            } else {
                held.push(request);
            }
        }
        self.out = held;
        found.expect("ended goals read")
    }
    fn answer(&mut self, read: skein_lib::Token, value: c::ReadValue) {
        self.up(jig_client::Up::ReadDone { read, result: jig_client::Readout::Jig(c::ReadResult::Value(value)) });
    }
    fn live(&mut self, lines: &[c::TaskLine], more: bool) {
        self.live_at(lines, more, self.ended_mark);
    }
    fn live_at(&mut self, lines: &[c::TaskLine], more: bool, ended_mark: u64) {
        self.ended_mark = ended_mark;
        self.up(jig_client::Up::Watched {
            watch: self.watch.expect("goals watch"),
            event: c::WatchEvent::Delivered(c::Delivery::Tasks(Box::new(c::Tasks {
                live_tail: None,
                ended_mark: self.ended_mark,
                rows: List::from_boxed(lines.into()),
                more,
            }))),
        });
    }
    fn ended(&mut self, lines: &[c::TaskLine], more: bool) {
        let read = self.ended_read();
        self.answer(
            read,
            c::ReadValue::Tasks(Box::new(c::TaskPage {
                ended_mark: self.ended_mark,
                live: List::uncapped(),
                live_after: None,
                ended: c::EndedGroup::Rows {
                    rows: List::from_boxed(lines.into()),
                    cut: lines.is_empty() && more,
                    after: if more {
                        Some(c::Cursor::new(b"next".as_slice().into(), CURSOR_BYTES).unwrap())
                    } else {
                        None
                    },
                },
            })),
        );
    }
    fn needs_empty(&mut self) {
        self.up(jig_client::Up::WatchEnded {
            watch: self.needs.expect("project needs watch"),
            end: c::WatchEnd::NotAllowed,
        });
    }
    fn deliver_needs(&mut self, task: u64, goals: &[u64]) {
        let row = temper_fixtures::client_documents::entry(
            c::ObjectKey::PersonTask(task),
            fixtures::PROJECT,
            1,
            fixtures::NOW,
            None,
        );
        let selection = c::InboxSelection { cursor: row.cursor, goals: List::from_boxed(goals.into()) };
        let mut needs = temper_fixtures::client_documents::inbox(
            List::from_boxed(Box::new([row])),
            1,
            c::Count { value: 0, limited: false },
            0,
            false,
        );
        needs.selection = Some(List::from_boxed(Box::new([selection])));
        self.up(jig_client::Up::Watched {
            watch: self.needs.expect("project needs watch"),
            event: c::WatchEvent::Delivered(c::Delivery::Inbox(Box::new(needs))),
        });
    }
    fn populated() -> Self {
        Self::populated_with_ended_more(false)
    }
    fn populated_with_ended_more(more: bool) -> Self {
        let mut page = Self::new();
        page.live(&live_lines(), false);
        page.ended(
            &[
                page_line(LANDED_TASK, State::Landed),
                page_line(CLOSED_TASK, State::Closed),
                page_line(FAILED_TASK, State::Failed),
            ],
            more,
        );
        page.deliver_needs(NEEDS_TASK, &[NEEDS_TASK, FUNDS_TASK]);
        page
    }
    fn tree(&self, words: &Words) -> (Tree, Bindings) {
        let mut b = Builder::new(&fixtures::tree_limits());
        let mut bindings = Bindings::new(fixtures::tree_limits().bindings);
        goals::main(&mut b, &self.root, words, &mut bindings, fixtures::PROJECT, &mut Times::new(fixtures::NOW));
        (b.finish(), bindings)
    }
    fn filter(&mut self, filter: GoalsFilter) {
        self.event(temper_client_domain::Event::Went {
            place: temper_client_domain::Place::Address(Address::Goals { project: fixtures::PROJECT, filter }),
        });
    }
}

// The needs pair, paused and two running rows precede the ended page.
const LIVE_ROWS: usize = 5;

fn live_lines() -> [c::TaskLine; LIVE_ROWS] {
    [
        page_line(NEEDS_TASK, State::Needs { funds: false }),
        page_line(FUNDS_TASK, State::Needs { funds: true }),
        page_line(PAUSED_TASK, State::Paused),
        running_without_parts(),
        page_line(RUNNING_TASK, State::Running),
    ]
}

fn running_without_parts() -> c::TaskLine {
    let mut line = page_line(NO_PARTS_TASK, State::Running);
    line.delegates_done = EMPTY;
    line.delegates_total = EMPTY;
    line
}

fn page_line(task: u64, state: State) -> c::TaskLine {
    let mut line = line();
    line.chip.task = task;
    match state {
        State::Waits(wait) => {
            let mut dependencies = List::uncapped();
            dependencies.push(wait.first).unwrap();
            if let Some(second) = wait.second {
                dependencies.push(second).unwrap();
            }
            line.chip.details.phase = c::ChipPhase::Waiting { dependencies, more: wait.more, holds: false };
            line.chip.phase = c::Phase::Waiting;
            line.delegates_total = EMPTY;
        }
        State::WaitsForRoom => {
            line.chip.details.phase =
                c::ChipPhase::Waiting { dependencies: List::uncapped(), more: false, holds: true };
            line.chip.phase = c::Phase::Waiting;
            line.delegates_total = EMPTY;
        }
        State::Needs { funds: false } | State::Running => {}
        State::Needs { funds: true } => {
            line.chip.details.phase = c::ChipPhase::Held {
                reason: c::HoldCategory::Exceeded(c::Exceeded { bound: c::Bound::Answer, value: ONE.into() }),
                revision: ONE.into(),
            }
        }
        State::Paused => {
            line.chip.details.phase = c::ChipPhase::Held { reason: c::HoldCategory::Stopped, revision: ONE.into() };
            line.chip.details.details.hold = Some(c::ChipHold {
                placed: Some(c::PlacedHold {
                    number: ONE.into(),
                    owner: c::HoldOwner::Party { person: ONE.into() },
                    mode: c::HoldMode::Stop,
                    scope: c::HoldScope::Subtree { task },
                    reason: Box::default(),
                    placed_at: Wall::EPOCH,
                    revision: c::Revision { value: ONE.into() },
                    lifted: false,
                    may_lift: true,
                }),
                words: None,
                circle: None,
                account: None,
                source: None,
                reason: c::HoldCategory::Stopped,
                revision: ONE.into(),
                before: c::PriorPhase::Active(c::RunStage::Idle),
                escalation: None,
                tries: c::FailureTries {
                    transient: EMPTY,
                    permanent: EMPTY,
                    run: EMPTY,
                    agent: EMPTY,
                    lost: EMPTY,
                    invalid: EMPTY,
                    infrastructure: 0,
                },
                hold_wait_since: None,
            });
        }
        State::Landed | State::Closed | State::Failed => {
            line.chip.phase = c::Phase::Ended;
            line.chip.details.phase = c::ChipPhase::Ended;
            let text = || c::DocumentText::complete(c::Text::new(b"Done".as_slice().into(), TEXT_BYTES).unwrap());
            line.chip.details.details.ending = Some(match state {
                State::Landed => c::ChipEnding::Done(c::ResultValue::Report(text())),
                State::Closed => {
                    c::ChipEnding::Cancelled { reason: text(), result: None, by: line.requester, at: Wall::EPOCH }
                }
                State::Failed => c::ChipEnding::Failed(text()),
                State::Needs { .. } | State::Paused | State::Waits(_) | State::WaitsForRoom | State::Running => {
                    unreachable!()
                }
            });
        }
    }
    line
}

fn row_tasks(tree: &Tree, bindings: &Bindings) -> Box<[u64]> {
    let mut tasks = List::uncapped();
    for node in tree.nodes() {
        if node.styles.as_slice().contains(&look::GOALS_ROW) {
            let action = bindings.decode(node.binding.unwrap().token, skein_ui::Act::Press);
            if let Some(temper_client_domain::Action::Pages(temper_client_domain::pages::Act::Go {
                address: Address::Task { task, .. },
            })) = action
            {
                tasks.push(task).unwrap();
            } else {
                panic!("row action: {action:?}");
            }
        }
    }
    tasks.into_boxed()
}

fn role_nodes(tree: &Tree, role: Role) -> Box<[usize]> {
    let mut nodes = List::uncapped();
    for (index, node) in tree.nodes().iter().enumerate() {
        if node.role == role {
            nodes.push(index).unwrap();
        }
    }
    nodes.into_boxed()
}

#[expect(clippy::manual_find, reason = "the crate disallows iterator search closures")]
fn styled_node(tree: &Tree, style: Style) -> Option<&skein_ui::Node> {
    for node in tree.nodes() {
        if node.styles.as_slice().contains(&style) {
            return Some(node);
        }
    }
    None
}

fn style_order(tree: &Tree, wanted: &[Style]) -> Box<[Style]> {
    let mut styles = List::uncapped();
    for node in tree.nodes() {
        for style in &node.styles {
            if wanted.contains(style) {
                styles.push(*style).unwrap();
            }
        }
    }
    styles.into_boxed()
}

#[test]
fn a_goal_with_a_funds_need_uses_its_other_state_with_budgets_off() {
    let mut page = Page::populated();
    for budgets in [c::Budgets::On, c::Budgets::Off] {
        fixtures::set_budgets(&mut page.root, page.me, budgets);
        for words in [fixtures::words(), fixtures::browser_words()] {
            let (tree, bindings) = page.tree(&words);
            assert!(row_tasks(&tree, &bindings).contains(&FUNDS_TASK));
            let text = fixtures::text(&tree);
            assert_eq!(skein_lib::bytes::find(&text, b"needs funds").is_some(), budgets == c::Budgets::On);
            assert!(skein_lib::bytes::find(&text, b"needs you").is_some());
            if budgets == c::Budgets::Off {
                let mut found = false;
                for node in tree.nodes() {
                    if node.styles.as_slice().contains(&look::GOALS_ROW)
                        && bindings.decode(node.binding.unwrap().token, skein_ui::Act::Press)
                            == Some(temper_client_domain::Action::Pages(temper_client_domain::pages::Act::Go {
                                address: Address::Task { task: FUNDS_TASK },
                            }))
                    {
                        found = node.name.as_deref().unwrap().ends_with(b"running");
                    }
                }
                assert!(found, "funds row says running instead");
            }
        }
    }
}

#[test]
fn the_headline_counts_every_row_in_every_form() {
    for words in [fixtures::browser_words(), fixtures::words()] {
        for (live, more, expected) in [
            ([].as_slice(), false, "No goals yet."),
            ([page_line(RUNNING_TASK, State::Running)].as_slice(), false, "1 goal, 1 under way."),
            ([page_line(RUNNING_TASK, State::Running)].as_slice(), true, "More than 1 goal, 1 under way."),
        ] {
            let mut page = Page::new();
            page.live(live, false);
            page.ended(&[], more);
            page.needs_empty();
            let (tree, _) = page.tree(&words);
            assert_eq!(styled_text(&tree, look::GOALS_HEADLINE).as_ref(), expected.as_bytes());
        }
        for (more, expected) in [(false, "8 goals, 5 under way."), (true, "More than 8 goals, 5 under way.")] {
            let mut page = Page::populated_with_ended_more(more);
            for filter in [GoalsFilter::All, GoalsFilter::Needs, GoalsFilter::Live, GoalsFilter::Ended] {
                page.filter(filter);
                assert_eq!(styled_text(&page.tree(&words).0, look::GOALS_HEADLINE).as_ref(), expected.as_bytes());
            }
        }
    }
}

#[test]
fn waiting_rows_are_under_way_and_only_an_own_need_says_you() {
    let wait = State::Waits(Wait { first: NEEDS_TASK, second: Some(FUNDS_TASK), count: 2, more: false });
    let mut page = Page::populated();
    let mut waiting = page_line(200, wait);
    // The own need is last: Wait stores only the first two dependencies.
    waiting.chip.details.phase = c::ChipPhase::Waiting {
        dependencies: List::from_boxed(Box::new([FUNDS_TASK, 99, NEEDS_TASK])),
        more: false,
        holds: false,
    };
    let room = page_line(201, State::WaitsForRoom);
    page.live_at(&[waiting.clone(), room.clone()], false, 1);
    page.ended(&[], false);
    for words in [fixtures::browser_words(), fixtures::words()] {
        page.filter(GoalsFilter::Live);
        let (tree, bindings) = page.tree(&words);
        assert_eq!(row_tasks(&tree, &bindings).as_ref(), &[200, 201]);
        assert_eq!(styled_text(&tree, look::GOALS_HEADLINE).as_ref(), b"2 goals, 2 under way.");
        assert!(skein_lib::bytes::find(&fixtures::text(&tree), b"Waits for you.").is_some());
        for filter in [GoalsFilter::Needs, GoalsFilter::Ended] {
            page.filter(filter);
            let (tree, bindings) = page.tree(&words);
            assert!(row_tasks(&tree, &bindings).is_empty());
        }
        waiting.chip.details.phase =
            c::ChipPhase::Waiting { dependencies: List::from_boxed(Box::new([FUNDS_TASK])), more: false, holds: false };
        page.live(&[waiting.clone(), room.clone()], false);
        page.filter(GoalsFilter::Live);
        assert!(
            skein_lib::bytes::find(&fixtures::text(&page.tree(&words).0), b"Waits on task 102.").is_some(),
            "an ancestor is not the reader's own task"
        );
        waiting.chip.details.phase = c::ChipPhase::Waiting {
            dependencies: List::from_boxed(Box::new([FUNDS_TASK, 99, NEEDS_TASK])),
            more: false,
            holds: false,
        };
        page.live(&[waiting.clone(), room.clone()], false);
    }
}

#[test]
fn the_lede_names_the_projects_ways() {
    let mut page = Page::new();
    let mut me = page.root.pages().me(page.root.client()).unwrap().clone();
    for (templates, expected) in [
        ([].as_slice(), "A goal turns a request or a draft into landed work."),
        (
            [named_template(TASK_WAY, b"goal", b"goal", true)].as_slice(),
            "A goal turns a request or a draft into landed work, its own way: task by task.",
        ),
        (
            [
                template(OTHER_WAY, "ÉTAPES".as_bytes(), true),
                named_template(WHOLE_WAY, b"draft-goal", b"goal landed whole", true),
                named_template(TASK_WAY, b"goal", b"goal", true),
                template(UNTRACKED_WAY, b"unused", false),
            ]
            .as_slice(),
            "A goal turns a request or a draft into landed work, its own way: task by task, plan, tasks, land whole, étapes.",
        ),
        (
            [
                template(TASK_WAY, LONG_WAY, true),
                template(WHOLE_WAY, LONG_WAY, true),
                template(OTHER_WAY, LONG_WAY, true),
            ]
            .as_slice(),
            "A goal turns a request or a draft into landed work, its own way: abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyz, abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyz, abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyz.",
        ),
    ] {
        me.projects.get_mut(EMPTY).unwrap().templates = List::from_boxed(templates.into());
        fixtures::deliver_me(&mut page.root, page.me, me.clone());
        for words in [fixtures::words(), fixtures::browser_words()] {
            let (tree, _) = page.tree(&words);
            assert_eq!(styled_text(&tree, look::WORK_KICKER).as_ref(), "Shop · Work".as_bytes());
            assert_eq!(styled_text(&tree, look::GOALS_LEDE).as_ref(), expected.as_bytes());
            let mut print = skein_ui_text::Print::new(&fixtures::tree_limits()).unwrap();
            skein_ui_text::render(&tree, b"temper", None, &mut print);
            assert!(skein_lib::bytes::find(print.text.as_slice(), expected.as_bytes()).is_some());
        }
    }
}

#[test]
fn the_intro_holds_its_heading_until_its_lists_answer() {
    let mut page = Page::new();
    for root in [Box::new(temper_client_domain::unlinked(&page.limits, fixtures::SEED)), Box::new(Page::new().root)] {
        page.root = *root;
        for words in [fixtures::words(), fixtures::browser_words()] {
            let (tree, _) = page.tree(&words);
            assert!(styled_node(&tree, look::WORK_KICKER).is_some());
            assert!(styled_node(&tree, look::GOALS_LEDE).is_some());
            let held = styled_node(&tree, look::GOALS_HEADLINE);
            assert_eq!(held.is_some(), words.shell == crate::words::Shell::Browser);
            if let Some(held) = held {
                assert!(held.name.is_none());
                assert!(held.text.is_empty());
            }
            assert!(styled_node(&tree, look::GOALS_SECTION).is_none());
        }
    }
}

#[test]
fn the_filters_press_and_move() {
    let mut page = Page::populated();
    let filters = [
        (GoalsFilter::All, b"All".as_slice()),
        (GoalsFilter::Needs, b"Needs you"),
        (GoalsFilter::Live, b"Under way"),
        (GoalsFilter::Ended, b"Ended"),
    ];
    for (chosen, _) in filters {
        page.filter(chosen);
        for words in [fixtures::words(), fixtures::browser_words()] {
            page.filter(chosen);
            let (tree, bindings) = page.tree(&words);
            let buttons = role_nodes(&tree, Role::Button);
            assert_eq!(buttons.len(), filters.len(), "no goal start control beside the filters");
            for (index, (filter, label)) in buttons.iter().zip(filters) {
                let node = &tree.nodes()[*index];
                assert_eq!(node.name.as_deref(), Some(label));
                assert_eq!(node.states.as_slice().contains(&skein_ui::State::Pressed), chosen == filter);
                let action = bindings.decode(node.binding.unwrap().token, skein_ui::Act::Press).unwrap();
                assert_eq!(
                    action,
                    temper_client_domain::Action::Pages(temper_client_domain::pages::Act::GoalsFilter { filter })
                );
                page.out = Queue::uncapped();
                page.event(temper_client_domain::Event::Act { action });
                let mut moves = List::uncapped();
                for request in &page.out {
                    if let temper_client_domain::Request::Show { address, .. } = request {
                        moves.push(address.clone()).unwrap();
                    }
                }
                assert_eq!(moves.as_slice(), [Address::Goals { project: fixtures::PROJECT, filter }]);
            }
        }
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test inspects grouped semantic subtrees")]
fn each_filter_groups_only_its_shown_goals_at_the_first_goal() {
    let mut page = Page::populated();
    let m = fixtures::milestones::TASK;
    let without_parts = fixtures::milestones::in_milestone(running_without_parts(), m);
    let mut needs = page_line(NEEDS_TASK, State::Needs { funds: false });
    needs = fixtures::milestones::in_milestone(needs, m);
    let mut landed = page_line(LANDED_TASK, State::Landed);
    landed = fixtures::milestones::in_milestone(landed, m);
    let mut unknown = page_line(PAUSED_TASK, State::Paused);
    unknown.requester = c::Requester::Task(9999);
    page.live_at(&[page_line(RUNNING_TASK, State::Running), without_parts.clone(), unknown, needs.clone()], false, 1);
    page.ended(&[landed.clone(), page_line(FAILED_TASK, State::Failed)], false);
    let out = fixtures::milestones::offer(&mut page.root, page.me, &page.limits);
    let listed = fixtures::milestones::watch(&out, Some(fixtures::milestones::LABEL), None, PAGE_ROWS);
    let mut milestone = line();
    milestone.chip.task = m;
    milestone.chip.title = fixtures::goal::text(b"Store shape");
    let mut empty = milestone.clone();
    empty.chip.task = m + 1;
    let totals = temper_client_protocol_wire::v1::MilestoneTotals {
        task: m,
        done: 1,
        failed: 0,
        closed: 0,
        live: 2,
        ended: None,
        last_landing: None,
        spent: 0,
        reds: 0,
    };
    milestone.parts = List::from_boxed(Box::new([fixtures::milestones::part(None, totals, &[], 0)]));
    fixtures::milestones::live(&mut page.root, &page.limits, listed, &[milestone, empty], false);
    page.up(jig_client::Up::ReadDone {
        read: milestone_ended(&out),
        result: jig_client::Readout::Jig(c::ReadResult::None(c::ReadNone::Refused)),
    });
    for words in [fixtures::browser_words(), fixtures::words()] {
        for (filter, expected, children) in [
            (
                GoalsFilter::All,
                &[RUNNING_TASK, m, NO_PARTS_TASK, NEEDS_TASK, LANDED_TASK, PAUSED_TASK, FAILED_TASK][..],
                &[NO_PARTS_TASK, NEEDS_TASK, LANDED_TASK][..],
            ),
            (GoalsFilter::Live, &[RUNNING_TASK, m, NO_PARTS_TASK, PAUSED_TASK][..], &[NO_PARTS_TASK][..]),
            (GoalsFilter::Needs, &[m, NEEDS_TASK][..], &[NEEDS_TASK][..]),
            (GoalsFilter::Ended, &[m, LANDED_TASK, FAILED_TASK][..], &[LANDED_TASK][..]),
        ] {
            page.filter(filter);
            let (tree, bindings) = page.tree(&words);
            assert_eq!(row_tasks(&tree, &bindings).as_ref(), expected);
            assert_eq!(styled_text(&tree, look::GOALS_HEADLINE).as_ref(), b"6 goals, 4 under way.");
            let group = styled_node(&tree, look::GOALS_GROUP).unwrap();
            let index = tree.nodes().iter().position(|n| n.styles.as_slice().contains(&look::GOALS_GROUP)).unwrap();
            let end = index + usize::try_from(group.size).unwrap();
            let subtree = &tree.nodes()[index..end];
            assert_eq!(
                subtree.iter().filter(|n| n.styles.as_slice().contains(&look::GOALS_ROW)).count(),
                children.len() + 1,
                "{filter:?} {:?} group {group:?}",
                words.shell
            );
            assert_eq!(
                tree.nodes().iter().filter(|n| n.styles.as_slice().contains(&look::GOALS_GROUP)).count(),
                1,
                "no group without a shown goal"
            );
            assert!(styled_node(&tree, look::GOALS_GROUP_ROWS).is_some());
            if words.shell == crate::words::Shell::Terminal {
                let mut print = skein_ui_text::Print::new(&fixtures::tree_limits()).unwrap();
                skein_ui_text::render(&tree, b"temper", None, &mut print);
                assert!(skein_lib::bytes::find(print.text.as_slice(), "milestone · Store shape".as_bytes()).is_some());
            }
        }
    }
    page.live(&[page_line(RUNNING_TASK, State::Running)], false);
    page.filter(GoalsFilter::Needs);
    let (tree, bindings) = page.tree(&fixtures::browser_words());
    assert!(row_tasks(&tree, &bindings).is_empty());
    assert!(styled_node(&tree, look::GOALS_GROUP).is_none());
}

#[test]
fn each_filter_shows_its_states() {
    let mut page = Page::populated();
    for (filter, expected) in [
        (
            GoalsFilter::All,
            [NEEDS_TASK, FUNDS_TASK, PAUSED_TASK, NO_PARTS_TASK, RUNNING_TASK, LANDED_TASK, CLOSED_TASK, FAILED_TASK]
                .as_slice(),
        ),
        (GoalsFilter::Needs, [NEEDS_TASK, FUNDS_TASK].as_slice()),
        (GoalsFilter::Live, [PAUSED_TASK, NO_PARTS_TASK, RUNNING_TASK].as_slice()),
        (GoalsFilter::Ended, [LANDED_TASK, CLOSED_TASK, FAILED_TASK].as_slice()),
    ] {
        page.filter(filter);
        for words in [fixtures::words(), fixtures::browser_words()] {
            let (tree, bindings) = page.tree(&words);
            assert_eq!(row_tasks(&tree, &bindings).as_ref(), expected);
        }
    }
}

#[test]
fn a_filter_no_goal_matches_says_none() {
    let mut page = Page::new();
    page.live(&[], false);
    page.ended(&[], false);
    page.needs_empty();
    for filter in [GoalsFilter::All, GoalsFilter::Needs, GoalsFilter::Live, GoalsFilter::Ended] {
        page.filter(filter);
        for words in [fixtures::words(), fixtures::browser_words()] {
            let (tree, bindings) = page.tree(&words);
            assert_eq!(styled_text(&tree, look::GOALS_EMPTY).as_ref(), b"None.");
            assert!(row_tasks(&tree, &bindings).is_empty());
        }
    }
    page.live(&[page_line(RUNNING_TASK, State::Running)], false);
    page.filter(GoalsFilter::Needs);
    assert_eq!(styled_text(&page.tree(&fixtures::browser_words()).0, look::GOALS_EMPTY).as_ref(), b"None.");
}

#[test]
fn an_empty_ended_goal_page_offers_more_instead_of_none() {
    let mut page = Page::new();
    page.live(&[], false);
    page.ended(&[], true);
    page.needs_empty();
    for filter in [GoalsFilter::All, GoalsFilter::Ended] {
        page.filter(filter);
        for words in [fixtures::words(), fixtures::browser_words()] {
            let (tree, bindings) = page.tree(&words);
            assert!(row_tasks(&tree, &bindings).is_empty());
            assert!(styled_node(&tree, look::GOALS_EMPTY).is_none());
            assert_eq!(styled_text(&tree, look::GOALS_HEADLINE).as_ref(), b"More than 0 goals, 0 under way.");
            let more = styled_node(&tree, look::GOALS_MORE).expect("ended goals continue");
            assert_eq!(more.name.as_deref(), Some(b"More goals".as_slice()));
        }
    }
}

#[test]
fn more_goals_offers_and_reads() {
    let mut page = Page::new();
    page.live(&[], false);
    page.ended(&[page_line(LANDED_TASK, State::Landed)], true);
    page.needs_empty();
    for words in [fixtures::words(), fixtures::browser_words()] {
        let (tree, bindings) = page.tree(&words);
        let more = styled_node(&tree, look::GOALS_MORE).unwrap();
        assert_eq!(more.role, Role::Button);
        assert_eq!(more.name.as_deref(), Some(b"More goals".as_slice()));
        let action = bindings.decode(more.binding.unwrap().token, skein_ui::Act::Press).unwrap();
        assert_eq!(action, temper_client_domain::Action::Pages(temper_client_domain::pages::Act::MoreGoals));
    }
    page.out = Queue::uncapped();
    page.event(temper_client_domain::Event::Act {
        action: temper_client_domain::Action::Pages(temper_client_domain::pages::Act::MoreGoals),
    });
    let mut cursors = List::uncapped();
    for request in &page.out {
        if let temper_client_domain::Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down: jig_client::Down::Read { what: jig_client::Readable::Jig(c::Read::Tasks { ended, .. }), .. },
                },
        } = request
        {
            cursors
                .push(match ended {
                    Some(cursor) => Some(cursor.value.bytes()),
                    None => None,
                })
                .unwrap();
        }
    }
    assert_eq!(cursors.as_slice(), [Some(b"next".as_slice())]);
    page.ended(&[page_line(FAILED_TASK, State::Failed)], false);
    for words in [fixtures::words(), fixtures::browser_words()] {
        let (tree, bindings) = page.tree(&words);
        assert!(styled_node(&tree, look::GOALS_MORE).is_none());
        assert_eq!(row_tasks(&tree, &bindings).as_ref(), [FAILED_TASK]);
        assert_eq!(styled_text(&tree, look::GOALS_HEADLINE).as_ref(), b"2 goals, 0 under way.");
    }
}

#[test]
fn the_page_draws_no_spend() {
    let page = Page::populated();
    for words in [fixtures::words(), fixtures::browser_words()] {
        let (tree, bindings) = page.tree(&words);
        let text = fixtures::text(&tree);
        for forbidden in [b"spent".as_slice(), b"budget"] {
            assert!(skein_lib::bytes::find(&text, forbidden).is_none());
        }
        let mut row_links = 0;
        for node in tree.nodes() {
            if node.role == Role::Link && !node.styles.as_slice().contains(&look::WORK_CHIP) {
                row_links += 1;
            }
        }
        assert_eq!(row_links, row_tasks(&tree, &bindings).len());
        assert_eq!(tree.nodes()[0].styles.as_slice(), [look::MAIN, look::GOALS]);
        let sections = style_order(
            &tree,
            &[look::GOALS_INTRO, look::GOALS_SECTION, look::GOALS_SECTION_HEAD, look::GOALS_FILTERS, look::GOALS_ROWS],
        );
        assert_eq!(
            sections.as_ref(),
            [look::GOALS_INTRO, look::GOALS_SECTION, look::GOALS_SECTION_HEAD, look::GOALS_FILTERS, look::GOALS_ROWS]
        );
    }
}

#[test]
fn the_section_head_has_no_start_button_with_a_tracked_template() {
    let page = Page::populated();
    for words in [fixtures::words(), fixtures::browser_words()] {
        let (tree, _) = page.tree(&words);
        assert!(fixtures::find(&tree, Role::Button, b"Start one").is_none());
    }
}

#[test]
fn the_section_head_has_no_start_button_without_a_tracked_template() {
    let mut page = Page::populated();
    let mut me = page.root.pages().me(page.root.client()).unwrap().clone();
    me.projects.get_mut(0).unwrap().templates = List::from_boxed(Box::new([template(UNTRACKED_WAY, b"chat", false)]));
    fixtures::deliver_me(&mut page.root, page.me, me);
    for words in [fixtures::words(), fixtures::browser_words()] {
        let (tree, _) = page.tree(&words);
        assert!(fixtures::find(&tree, Role::Button, b"Start one").is_none());
    }
}

fn milestone_ended(out: &Queue<temper_client_domain::Request>) -> skein_lib::Token {
    for request in out {
        if let temper_client_domain::Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down: jig_client::Down::Read { read, what: jig_client::Readable::Jig(c::Read::Tasks { query, .. }) },
                },
        } = request
            && query.label == Some(fixtures::milestones::LABEL)
        {
            return *read;
        }
    }
    panic!("milestone ended read");
}

#[test]
fn goals_first_draw_with_their_needs_state_and_milestone_group() {
    for words in [fixtures::browser_words(), fixtures::words()] {
        for last in 0_usize..4 {
            let mut page = Page::new();
            let out = fixtures::milestones::offer(&mut page.root, page.me, &page.limits);
            let watch = fixtures::milestones::watch(&out, Some(fixtures::milestones::LABEL), None, PAGE_ROWS);
            let read = milestone_ended(&out);
            let m = fixtures::milestones::TASK;
            let goal = fixtures::milestones::in_milestone(page_line(RUNNING_TASK, State::Running), m);
            page.filter(GoalsFilter::Needs);
            let mut order = skein_lib::Map::uncapped();
            for rank in 0_usize..4 {
                order.insert((rank == last, rank), rank).unwrap();
            }
            for (index, (_, rank)) in order.iter().enumerate() {
                match rank {
                    0 => page.live(core::slice::from_ref(&goal), false),
                    1 => page.ended(&[], false),
                    2 => page.deliver_needs(RUNNING_TASK, &[RUNNING_TASK]),
                    3 => {
                        let mut milestone = line();
                        milestone.chip.task = m;
                        milestone.chip.title = fixtures::goal::text(b"Store shape");
                        fixtures::milestones::live(&mut page.root, &page.limits, watch, &[milestone], false);
                        page.up(jig_client::Up::ReadDone {
                            read,
                            result: jig_client::Readout::Jig(c::ReadResult::None(c::ReadNone::Refused)),
                        });
                    }
                    _ => unreachable!(),
                }
                let (tree, bindings) = page.tree(&words);
                if index < 3 {
                    assert!(row_tasks(&tree, &bindings).is_empty(), "last={last}, answer={rank}");
                    let held = styled_node(&tree, look::GOALS_HEADLINE);
                    assert_eq!(held.is_some(), words.shell == crate::words::Shell::Browser);
                    if let Some(held) = held {
                        assert!(held.text.is_empty());
                        assert!(held.name.is_none());
                    }
                    assert!(styled_node(&tree, look::GOALS_EMPTY).is_none());
                } else {
                    assert_eq!(row_tasks(&tree, &bindings).as_ref(), &[m, RUNNING_TASK]);
                    assert!(styled_node(&tree, look::GOALS_GROUP).is_some());
                    assert!(skein_lib::bytes::find(&fixtures::text(&tree), b"needs you").is_some());
                    assert_eq!(styled_text(&tree, look::GOALS_HEADLINE).as_ref(), b"1 goal, 1 under way.");
                }
            }
        }
    }
}

#[test]
fn refused_or_failed_goal_lists_answer_empty_in_both_shells() {
    // A version the owner doesn't serve ends the watch; a dropped watch waits for a reconnect.
    for (result, end) in
        [(c::ReadNone::Refused, c::WatchEnd::NotAllowed), (c::ReadNone::Unreachable, c::WatchEnd::NotServed)]
    {
        let mut page = Page::new();
        let out = fixtures::milestones::offer(&mut page.root, page.me, &page.limits);
        let milestones = fixtures::milestones::watch(&out, Some(fixtures::milestones::LABEL), None, PAGE_ROWS);
        let ended = page.ended_read();
        for read in [ended, milestone_ended(&out)] {
            page.up(jig_client::Up::ReadDone { read, result: jig_client::Readout::Jig(c::ReadResult::None(result)) });
        }
        for watch in [page.watch.expect("goals watch"), milestones] {
            page.up(jig_client::Up::WatchEnded { watch, end: c::WatchEnd::NotAllowed });
        }
        page.up(jig_client::Up::WatchEnded { watch: page.needs.expect("project needs watch"), end });
        for words in [fixtures::browser_words(), fixtures::words()] {
            let (tree, bindings) = page.tree(&words);
            assert!(row_tasks(&tree, &bindings).is_empty());
            assert_eq!(styled_text(&tree, look::GOALS_HEADLINE).as_ref(), b"No goals yet.");
            assert_eq!(styled_text(&tree, look::GOALS_EMPTY).as_ref(), b"None.");
        }
    }
}
