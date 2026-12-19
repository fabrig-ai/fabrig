//! A conversation read through its windows keeps its lines whole and in order, on a chat and on an agent's page.
//!
//! The client is fed the pages the engine would answer, two rows to a page, with no engine behind it.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    clippy::arithmetic_side_effects,
    reason = "ordinary tests inspect drawn trees and printed pages"
)]
use alloc::collections::BTreeSet;

use super::fixtures::{self, chat::PARTY, chat::TASK};
use jig_client::{Readable, contract as c};
use skein_lib::{Env, List, Queue, Time};
use skein_ui::{LogEdge, Role};
use temper_client_domain::{Address, Domain, Event, Place, Request};

const PAGE_ROWS: usize = 2;

/// A window of the conversation as the page draws it: each drawn line's words, oldest first.
type Drawn = Vec<Vec<u8>>;

/// The committed lines of one conversation and a client reading them through windows.
struct Reading {
    root: Domain,
    out: Queue<Request>,
    view: crate::View,
    bounds: crate::Limits,
    limits: temper_client_domain::Limits,
    task: c::Task,
    watch: skein_lib::Token,
    lines: Vec<c::DecodedActivityLine>,
}

fn text(bytes: &[u8], bound: u32) -> c::Text {
    c::Text::new(Box::from(bytes), bound).expect("line text fits its bound")
}
fn cursor(position: u64) -> c::Cursor {
    c::Cursor::new(position.to_be_bytes().to_vec().into_boxed_slice(), 8).expect("cursor")
}
fn position_of(cursor: &c::Cursor) -> u64 {
    u64::from_be_bytes(cursor.value.bytes().try_into().expect("a position cursor"))
}

/// The person's words, committed at `position`.
fn said(position: u64, words: &[u8], bound: u32) -> c::DecodedActivityLine {
    super::documents::line(
        position,
        skein_lib::Wall::EPOCH,
        c::Activity::Words {
            message: position,
            by: c::Requester::Person(PARTY),
            kind: c::MessageKind::Words,
            words: text(words, bound),
        },
    )
}
/// The assistant's whole turn, committed at `position`.
fn replied(position: u64, words: &[u8], bound: u32) -> c::DecodedActivityLine {
    use fixtures::first_run as run;
    let number = u32::try_from(position).expect("small position");
    run::turn(
        position,
        fixtures::chat::ATTEMPT,
        number,
        &[run::message(c::Speaker::Assistant, &[c::Block::Text(text(words, bound))])],
        bound,
    )
}

impl Reading {
    fn open(address: Address, limits: &temper_client_domain::Limits, lines: Vec<c::DecodedActivityLine>) -> Self {
        Self::open_in(address, limits, crate::words::Shell::Browser, lines)
    }

    fn open_in(
        address: Address,
        limits: &temper_client_domain::Limits,
        shell: crate::words::Shell,
        lines: Vec<c::DecodedActivityLine>,
    ) -> Self {
        let agent = address == Address::Task { task: TASK };
        let (mut root, _, _) =
            fixtures::root_at(Address::Inbox { filter: temper_client_domain::address::Filter::ALL }, limits);
        let mut out = Queue::uncapped();
        step(&mut root, limits, Event::Went { place: Place::Address(address) }, &mut out);
        let mut watch = None;
        for request in &out {
            if let Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down {
                        down:
                            jig_client::Down::Open {
                                watch: token,
                                subject: jig_client::Watchable::Jig(c::Subject::Task { .. }),
                                ..
                            },
                    },
            } = request
            {
                watch = Some(*token);
            }
        }
        let task = if agent {
            fixtures::task::delegate()
        } else {
            let template = fixtures::chat::messaging_root();
            let mut task = template.pages().chat().expect("chat").task(template.client()).expect("task").clone();
            task.flags.conversation = true;
            task.requester = c::Requester::Person(root.client().link().party.expect("signed-in requester"));
            task
        };
        let words = fixtures::english_at(limits.client.domain.text, shell);
        let bounds = crate::Limits::of(limits, &words).expect("the view's bounds fit");
        let view = crate::View::new(&bounds, limits, words, fixtures::FORGE);
        let mut reading =
            Self { root, out, view, bounds, limits: *limits, task, watch: watch.expect("the task's watch"), lines };
        reading.announce();
        reading
    }

    /// The task's document says how far the conversation is committed, and the page reads it.
    fn announce(&mut self) {
        self.task.activity = self.lines.last().map_or(0, |line| line.source.position);
        let delivery = c::Delivery::Task(Box::new(self.task.clone()));
        let up = jig_client::Up::Watched { watch: self.watch, event: c::WatchEvent::Delivered(delivery) };
        step(&mut self.root, &self.limits, Event::Client { event: jig_client::Event::Up { up } }, &mut self.out);
        self.settle();
    }

    /// Commit one more line at the end, as the engine does, and let the page read it.
    fn commit(&mut self, line: c::DecodedActivityLine) {
        self.lines.push(line);
        self.announce();
    }

    /// Answer every read the page has out, two rows to a page, as the engine would.
    fn settle(&mut self) {
        while let Some(request) = self.out.pop() {
            let Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down { down: jig_client::Down::Read { read, what: Readable::Jig(wanted) } },
            } = request
            else {
                continue;
            };
            let page = self.page(&wanted);
            let up = jig_client::Up::ReadDone {
                read,
                result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Activity(Box::new(page)))),
            };
            step(&mut self.root, &self.limits, Event::Client { event: jig_client::Event::Up { up } }, &mut self.out);
        }
        fixtures::build(&mut self.view, &self.root);
    }

    /// Rows `[start, end)` of the committed lines, newest first, with a cursor on each side that has more.
    fn page(&self, wanted: &c::Read) -> c::ActivityPage {
        let held = |position: u64| self.lines.iter().position(|line| line.source.position == position);
        let (start, end) = if let c::Read::Activity { before: None, .. } = wanted {
            (self.lines.len().saturating_sub(PAGE_ROWS), self.lines.len())
        } else if let c::Read::Activity { before: Some(cursor), .. } = wanted {
            let end = held(position_of(cursor)).expect("a cursor names a line");
            (end.saturating_sub(PAGE_ROWS), end)
        } else if let c::Read::ActivityBeside { position, side: c::Side::Earlier, .. } = wanted {
            let end = held(*position).expect("a position names a line");
            (end.saturating_sub(PAGE_ROWS), end)
        } else if let c::Read::ActivityBeside { position, side: c::Side::Later, .. } = wanted {
            let start = held(*position).expect("a position names a line") + 1;
            (start, (start + PAGE_ROWS).min(self.lines.len()))
        } else {
            panic!("an activity read")
        };
        let mut rows = List::with_capacity(u32::try_from(PAGE_ROWS).unwrap());
        for line in self.lines[start..end].iter().rev() {
            rows.push(line.clone()).expect("a page's rows");
        }
        c::ActivityPage {
            rows,
            before: (start > 0).then(|| cursor(self.lines[start].source.position)),
            after: (end < self.lines.len()).then(|| cursor(self.lines[end - 1].source.position)),
            cut: false,
        }
    }

    /// The person nears one edge of the conversation, as scrolling to it does.
    fn near(&mut self, edge: LogEdge) {
        let log = fixtures::find(self.view.tree(), Role::Log, b"Conversation").expect("the conversation's log");
        let action = crate::act(&mut self.view, log, skein_ui::Act::Near { edge }).expect("the log reads on");
        step(&mut self.root, &self.limits, Event::Act { action }, &mut self.out);
        self.settle();
    }

    /// The terminal's printed page.
    fn printed(&self) -> (String, Vec<skein_ui::NodeId>) {
        let mut print = skein_ui_text::Print::new(&self.bounds.tree).expect("the terminal's print bounds");
        skein_ui_text::render(self.view.tree(), b"temper", None, &mut print);
        (String::from_utf8(print.text.as_slice().to_vec()).expect("printed UTF-8"), print.numbers.as_slice().to_vec())
    }

    /// A line the person types at the terminal, dispatched as the terminal composition dispatches it.
    fn line(&mut self, bytes: &[u8]) -> String {
        let (page, numbers) = self.printed();
        let command = skein_ui_text::command(bytes, Some(&numbers), self.view.tree(), 4096);
        let skein_ui_text::Command::Act { node, first, .. } = command else {
            panic!("expected a terminal act for {bytes:?}, got {command:?}: {page}")
        };
        let action = crate::act(&mut self.view, node, first).expect("the line is bound");
        step(&mut self.root, &self.limits, Event::Act { action }, &mut self.out);
        self.settle();
        self.printed().0
    }

    fn tree(&self) -> &skein_ui::Tree {
        self.view.tree()
    }

    /// Each drawn line's words, oldest first, from the page's own tree.
    fn drawn(&mut self) -> Drawn {
        let nodes = self.tree().nodes();
        let at = nodes.iter().position(|node| node.role == Role::Log).expect("conversation log");
        let log = &nodes[at..at + usize::try_from(nodes[at].size).expect("log subtree size")];
        log.iter()
            .enumerate()
            .filter(|(_, node)| node.styles.as_slice().contains(&crate::look::SAYS))
            .map(|(at, node)| {
                let count = usize::try_from(node.size).expect("words subtree size");
                log[at..at + count]
                    .iter()
                    .flat_map(|child| child.text.as_slice())
                    .flat_map(|run| run.text.iter().copied())
                    .collect()
            })
            .collect()
    }

    /// What a window never shows: an older button, an omission, a failed read, a line twice.
    fn assert_whole(&mut self) {
        let drawn = self.drawn();
        let tree = self.tree();
        assert!(fixtures::find(tree, Role::Button, b"Older").is_none(), "no Older button");
        for words in [b"Couldn't load earlier messages".as_slice(), b"omitted"] {
            let shown = tree.nodes().iter().any(|node| {
                node.text.as_slice().iter().any(|run| skein_lib::bytes::find(&run.text, words).is_some())
                    || node.name.as_deref().is_some_and(|name| skein_lib::bytes::find(name, words).is_some())
            });
            assert!(!shown, "the page never says {}", String::from_utf8_lossy(words));
        }
        let once: BTreeSet<_> = drawn.iter().collect();
        assert_eq!(once.len(), drawn.len(), "a line appears once");
    }

    /// Which committed lines the drawn window is: whole, consecutive and in conversation order.
    fn window(&mut self) -> core::ops::Range<usize> {
        let drawn = self.drawn();
        let words: Vec<Vec<u8>> = self.lines.iter().map(line_words).collect();
        let first = drawn.first().expect("a nonempty window");
        let start = words.iter().position(|line| line == first).expect("the window starts with a whole line");
        let end = start + drawn.len();
        assert_eq!(words.get(start..end), Some(drawn.as_slice()), "whole lines in order at {start}..{end}");
        start..end
    }
}

fn line_words(line: &c::DecodedActivityLine) -> Vec<u8> {
    if let c::Activity::Words { words, .. } = &line.source.line {
        return words.bytes().to_vec();
    }
    let c::TurnRead::Decoded(turn) = &line.decoded.as_ref().expect("a decoded turn").turn else {
        panic!("a decoded turn")
    };
    let message = turn.messages.get(0).expect("a message");
    let Some(c::Block::Text(text)) = message.blocks.get(0) else { panic!("a text block") };
    text.bytes().to_vec()
}

fn step(root: &mut Domain, limits: &temper_client_domain::Limits, event: Event, out: &mut Queue<Request>) {
    temper_client_domain::step(root, &Env { now: Time::ZERO, wall: fixtures::NOW, limits: *limits }, event, out);
}

/// The world's reading limits: small text and a byte window that lets whole turns go within a short chat.
fn reading_limits(window: u64) -> temper_client_domain::Limits {
    let mut limits = fixtures::domain_limits();
    let domain = &mut limits.client.domain;
    domain.text = 256;
    domain.long_text = 1024;
    domain.turn_text = 1024;
    domain.document_bytes = window;
    limits
}
/// The world's whole-turn limits: browser-sized lines, a megabyte window.
fn whole_turn_limits() -> temper_client_domain::Limits {
    let mut limits = fixtures::domain_limits();
    let domain = &mut limits.client.domain;
    domain.text = 512;
    domain.long_text = 131_072;
    domain.turn_text = 131_072;
    domain.document_bytes = 1_048_576;
    domain.turn_bytes = 1_048_576;
    domain.requests.bytes = 16_777_216;
    domain.ask_bytes = 4_194_304;
    limits
}

/// Read back from the newest window to the oldest, then forward to the newest again, one seam at a time.
fn read_both_ways(reading: &mut Reading, seams: [usize; 2]) -> BTreeSet<usize> {
    let count = reading.lines.len();
    let mut visited = BTreeSet::new();
    let mut previous = reading.window();
    assert_eq!(previous.end, count, "opening at the end");
    visited.extend(previous.clone());
    for (edge, seams) in [(LogEdge::Head, seams[0]), (LogEdge::Foot, seams[1])] {
        let mut taken = 0;
        while match edge {
            LogEdge::Head => previous.start > 0,
            LogEdge::Foot => previous.end < count,
        } {
            reading.near(edge);
            reading.assert_whole();
            let next = reading.window();
            // Each slice is whole and ordered; its new part extends the previous slice on the requested side.
            assert!(
                match edge {
                    LogEdge::Head => next.start < previous.start && (previous.start..=previous.end).contains(&next.end),
                    LogEdge::Foot => next.end > previous.end && (previous.start..=previous.end).contains(&next.start),
                },
                "seam toward {edge:?}: {previous:?} -> {next:?}"
            );
            visited.extend(next.clone());
            previous = next;
            taken += 1;
            assert!(taken <= count, "reaches the {edge:?} of the conversation");
        }
        assert!(taken >= seams, "at least {seams} seams toward {edge:?}, not {taken}");
    }
    assert_eq!(previous.end, count, "the newest line returns");
    visited
}

fn pairs(messages: u64, recent: u64, recent_bytes: usize, older_bytes: usize) -> Vec<c::DecodedActivityLine> {
    let mut lines = Vec::new();
    for number in 1..=messages {
        let message = format!("Reading message {number:02}: please go on.").into_bytes();
        let mut reply = format!("Reading reply {number:02}: ").into_bytes();
        let end = format!(" end {number:02}.");
        let bytes = if number > messages - recent { recent_bytes } else { older_bytes };
        reply.resize(bytes - end.len(), b'x');
        reply.extend_from_slice(end.as_bytes());
        lines.push(said(2 * number - 1, &message, 1024));
        lines.push(replied(2 * number, &reply, 1024));
    }
    lines
}

fn long_words(number: usize, length: usize) -> Vec<u8> {
    let mut words = format!("Long message {number:02}: ").into_bytes();
    words.resize(length - 7, b'x');
    words.extend_from_slice(format!(" end{number:02}.").as_bytes());
    assert_eq!(words.len(), length);
    words
}

#[test]
fn a_conversation_reads_whole_and_in_order_through_each_window_both_ways() {
    struct Row {
        what: String,
        address: Address,
        limits: temper_client_domain::Limits,
        lines: Vec<c::DecodedActivityLine>,
        // The seams read toward the oldest line, then back toward the newest.
        seams: [usize; 2],
    }
    let long = |length: usize| -> Vec<c::DecodedActivityLine> {
        (0..66).map(|number| said(number + 1, &long_words(usize::try_from(number).unwrap(), length), 131_072)).collect()
    };
    let mut rows = vec![
        // In the 2 * 2,048 + 1,024-byte window, three recent pairs reach the opening weight and a fourth still
        // fits; the four older, longer pairs take the history past two windows.
        Row {
            what: "eight message and reply pairs".into(),
            address: Address::Chat { task: TASK },
            limits: reading_limits(2 * 2048 + 1024),
            lines: pairs(8, 4, 710, 955),
            seams: [2, 2],
        },
        Row {
            what: "ten whole turns through a two-turn window".into(),
            address: Address::Chat { task: TASK },
            limits: reading_limits(2048),
            lines: (0..10)
                .map(|number| {
                    let words = format!("Reading turn {number:02}: {} end {number:02}.", "whole words ".repeat(20))
                        .into_bytes();
                    replied(number + 1, &words, 1024)
                })
                .collect(),
            seams: [2, 2],
        },
    ];
    // Sixty-six long messages fit one window of browser-sized lines: older reads reach the start and back
    // nothing more, on a chat and on an agent's page alike.
    for (address, who) in [(Address::Chat { task: TASK }, "chat"), (Address::Task { task: TASK }, "agent page")] {
        rows.push(Row {
            what: format!("sixty-six 1,149-byte messages on a {who}"),
            address: address.clone(),
            limits: whole_turn_limits(),
            lines: long(1149),
            seams: [16, 0],
        });
    }
    for Row { what, address, limits, lines, seams } in rows {
        let agent = address == Address::Task { task: TASK };
        let mut reading = Reading::open(address, &limits, lines);
        reading.assert_whole();
        let styled = |reading: &mut Reading| {
            reading.tree().nodes().iter().any(|node| node.styles.as_slice().contains(&crate::look::AGENT_PAGE))
        };
        assert_eq!(styled(&mut reading), agent, "{what}: the page is the agent's or the chat's");
        let visited = read_both_ways(&mut reading, seams);
        assert_eq!(visited, (0..reading.lines.len()).collect::<BTreeSet<_>>(), "{what}: every line is recovered");
        let count = reading.lines.len();
        reading.commit(replied(u64::try_from(count + 1).unwrap(), b"A new turn at the end", 1024));
        assert_eq!(reading.window().end, count + 1, "{what}: a new turn is followed at the end");
        assert_eq!(reading.drawn().last().map(Vec::as_slice), Some(b"A new turn at the end".as_slice()));
    }
}

#[test]
fn the_terminals_up_down_and_page_up_lines_read_the_conversation() {
    const FIRST: &str = "First terminal answer. This whole answer leaves the window as later replies arrive. This whole answer leaves the window as later replies arrive. This whole answer leaves the window as later replies arrive.";
    const MIDDLE: &str = "Middle terminal answer. This whole answer leaves the window as later replies arrive. This whole answer leaves the window as later replies arrive. This whole answer leaves the window as later replies arrive.";
    const LAST: &str = "Last terminal answer. This whole answer leaves the window as earlier replies arrive. This whole answer leaves the window as earlier replies arrive. This whole answer leaves the window as earlier replies arrive.";
    // Replies this long cross the same 2,048-byte window with three turns.
    let [first, middle, last] = [FIRST, MIDDLE, LAST].map(|text| text.repeat(4));
    let mut limits = reading_limits(2048);
    limits.window_bytes = Some(2048);
    let mut reading = Reading::open_in(
        Address::Chat { task: TASK },
        &limits,
        crate::words::Shell::Terminal,
        vec![replied(1, first.as_bytes(), 1024)],
    );
    let (page, _) = reading.printed();
    assert!(page.contains(&first), "{page}");
    assert!(!page.contains("▍"), "{page}");
    for (position, message, answer) in [
        (2, "Please continue the conversation with a second answer", &middle),
        (4, "Please continue the conversation with a third answer", &last),
    ] {
        reading.commit(said(position, message.as_bytes(), 1024));
        reading.commit(replied(position + 1, answer.as_bytes(), 1024));
        let (page, _) = reading.printed();
        assert!(page.contains(answer), "{page}");
        assert!(!page.contains("▍"), "{page}");
    }
    for (command, holds, lacks) in
        [(b"up".as_slice(), &first, &last), (b"down".as_slice(), &last, &first), (b"\x1b[5~".as_slice(), &first, &last)]
    {
        let mut page = String::new();
        for _ in 0..3_u8 {
            page = reading.line(command);
        }
        assert!(page.contains(holds), "{page}");
        assert!(!page.contains(lacks), "{page}");
        assert!(page.contains("(up, down: more lines)"), "{page}");
    }
}
