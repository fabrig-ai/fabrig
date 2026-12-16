//! Chat entries and hand-written frames (temper/docs/design/client/tui/pages/README.md and temper/docs/design/client/tui/theme.md).
use super::{fixtures as f, goldens, printed as p};
use crate::{
    Scheme, Told, Tui, look,
    view::{
        self,
        chat::{self, Chat, Entry, Piece},
        foot, printed,
    },
};
use jig_client::contract as c;
use skein_lib::{Duration, List, Queue, Wall};
use skein_ui::{Role, Style};
use temper_client_domain::pages::chat::Shown;
use temper_client_domain::{self as d, Domain, Event};
use temper_client_view_parts::shared;

mod thinking;

pub(super) use f::conversation::chat_event;
use f::conversation::{
    ATTEMPT, DELEGATE, Input, REQUEST, TASK, call, cancelled_task, current_call, delegate, heard, line, root, task,
    text, turn, words,
};
use f::note_call;

const CARD_TITLE: &[u8] =
    b"Should README.md hold just \"hello world\", or keep its \"# hello\" heading with \"hello world\" below it?";
const ANSWER: &[u8] = b"Three changes landed between 22:10 and 06:40:\n\n1. csv-export: the report's columns, the first of its three tasks.\n2. csv-export: the export button on the report page.\n3. fix-login: a session no longer ends when the forge restarts.\n\ncsv-export's last task waits on you: whether the file separates its\nvalues with a comma or a";
const COMMITTED: &[u8] = b"Three changes landed between 22:10 and 06:40:\n\n1. csv-export: the report's columns, the first of its three tasks.\n2. csv-export: the export button on the report page.\n3. fix-login: a session no longer ends when the forge restarts.\n\ncsv-export's last task waits on you: whether the file separates its\nvalues with a comma or a semicolon. Most spreadsheets expect a comma.";

pub(super) const CHOICES: &[u8] = "One point is yours. Move at once, or side by side?\n\n1. Move it at once — no mixed state\n2. Side by side\n3. Tell me something else".as_bytes();
pub(super) const REPLY_TURN: c::TurnName = c::TurnName { attempt: ATTEMPT, number: 1 };

pub(super) fn reply_root(case: &str) -> Domain {
    let mut rows = List::uncapped();
    rows.push(turn(&[c::Block::Text(text(if case == "no choices" { b"No question." } else { CHOICES }))])).unwrap();
    if case == "newer" || case == "newer without choices" || case == "newer without text" {
        let mut newer =
            turn(&[c::Block::Text(text(if case == "newer without choices" { b"No question." } else { CHOICES }))]);
        newer.source.position = 2;
        let archive = newer.decoded.as_mut().unwrap();
        archive.name.number = 2;
        if case == "newer without text" {
            let c::TurnRead::Decoded(turn) = &mut archive.turn else { unreachable!() };
            turn.messages.clear();
        }
        newer.source.line = c::Activity::Turn { reply: 2, attempt: ATTEMPT, turn: 2, read: None };
        rows.push(newer).unwrap();
    }
    if case == "person after" {
        let mut said = words(c::Requester::Person(73), b"My own words");
        said.source.position = 2;
        rows.push(said).unwrap();
    }
    let mut task = task();
    if case == "writing draft" {
        task.acts = List::from_boxed(Box::new([c::Offered {
            act: c::ActKind::Message,
            admission: c::Admission::Allowed,
            effect: None,
        }]));
    }
    task.chip.title = c::DocumentText::complete(text(b"Move the cluster"));
    task.spec.specification.words = c::DocumentText::complete(text(b"Plan the cluster's move."));
    root(&Input {
        task: Some(Box::new(task)),
        rows: rows.into_boxed(),
        writing: if case == "provisional after" { Some(b"Thinking") } else { None },
        working: case == "working" || case == "provisional after",
        question: case == "held question" || case == "walk",
        draft: case != "plain chat" && case != "writing draft",
        asking: case == "writing draft",
        ..Input::empty()
    })
}

pub(super) fn talk_root(case: &str) -> Domain {
    f::talk_root(case, &[])
}

pub(super) fn view() -> crate::View {
    let words = f::words();
    let page = temper_client_view_words::Limits::of(&f::limits(), words.view()).unwrap();
    crate::View::new(&crate::limits(&f::limits(), &page.tree, 512).unwrap(), words)
}
fn draw(part: Chat, list: Option<foot::Options>, columns: u16) -> crate::View {
    draw_request(part, list, columns, REQUEST)
}
fn draw_request(part: Chat, list: Option<foot::Options>, columns: u16, request: &[u8]) -> crate::View {
    let mut view = view();
    let root = f::live(Some(f::me(&[b"Hello"]))).0;
    draw_into(&mut view, &root, part, list, columns, request);
    view
}
fn draw_into(
    view: &mut crate::View,
    root: &Domain,
    part: Chat,
    list: Option<foot::Options>,
    columns: u16,
    request: &[u8],
) {
    let mut foot = foot::read(root, &Tui::new(f::ADDRESS), view.words(), f::NOW);
    foot.columns = columns;
    foot.launchpad = false;
    foot.rule = Some(foot::Rule {
        kind: foot::RuleKind::Chat,
        title: chat::cut(&shared::heading(request), view.words()),
        context: None,
    });
    foot.closed = Some("Claude Opus 5.5 · high".as_bytes().into());
    foot.needs = d::pages::needs::Count { count: 1, cut: false };
    foot.composer.as_mut().unwrap().placeholder = view.words().say(crate::words::Word::ChatReply, &[]);
    foot.composer.as_mut().unwrap().focus = 1;
    if list.is_none() {
        foot.working = view::working::Row::Active { since: Wall::EPOCH, wall: wall_ms(23_000), label: None };
        foot.pause = true;
    }
    foot.list = list;
    view::signed(view, &view::Signed { body: view::Body::Chat(part), foot }, root, &mut Queue::uncapped());
}
fn data(entries: Box<[Entry]>) -> Chat {
    Chat {
        head: None,
        to_end: 1,
        intro: None,
        earlier: None,
        opening: None,
        padding: 0,
        entries: f::conversation::transcript(entries),
        recent_changes: false,
        accepted: Box::default(),
        pane: None,
        wall: f::NOW,
        notes: foot::Notes {
            lines: Box::default(),
            gave_up: None,
            log: None,
            stopping: None,
            link: None,
            terminal_login_too_large: None,
        },
    }
}
struct Row {
    name: &'static str,
    input: Input,
    entries: &'static [(Style, &'static str)],
    end: usize,
    ordered: Option<u32>,
    failed: bool,
    code: usize,
}
fn row(name: &'static str, input: Input, entries: &'static [(Style, &'static str)]) -> Row {
    Row { name, input, entries, end: 0, ordered: None, failed: false, code: 0 }
}
#[test]
fn the_request_title_is_cut_at_word_boundaries() {
    let words = f::words();
    for (title, expected) in [
        ("", ""),
        ("A short title", "A short title"),
        ("12345678901234567890", "12345678901234567890"),
        ("What can you tell me about Hello?", "What can you tell…"),
        ("123456789 123456789 next", "123456789 123456789…"),
        ("123456789 123456789  next", "123456789 123456789…"),
        ("123456789012345678901", "1234567890123456789…"),
        ("ééééééééé ééééééééé next", "ééééééééé ééééééééé…"),
        ("界界界界界界界界界界界界界界界界界界界界界", "界界界界界界界界界界界界界界界界界界界…"),
    ] {
        assert_eq!(chat::cut(title.as_bytes(), &words).as_ref(), expected.as_bytes(), "{title}");
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one table inspects semantic trees and formats per-row failure diagnostics"
)]
fn the_chat_draws_each_entry() {
    let mut rows = [
        row(
            "request and later words",
            Input {
                rows: Box::new([words(c::Requester::Person(73), b"Later words\nNext paragraph")]),
                ..Input::empty()
            },
            &[(look::SAID, "What landed overnight?"), (look::SAID, "Later wordsNext paragraph")],
        ),
        row(
            "task words",
            Input { rows: Box::new([words(c::Requester::Task(DELEGATE), b"A delegate's words")]), ..Input::empty() },
            &[(look::SAID, "What landed overnight?"), (look::AGENT, "T7 · A delegate's words")],
        ),
        row(
            "two calls then text and time",
            Input {
                rows: Box::new([
                    line(
                        1,
                        c::Activity::RunBegan { attempt: ATTEMPT, why: c::RunWhy::Made, resumed: false, fresh: None },
                    ),
                    {
                        let mut t = turn(&[
                            call(1, b"settings", b"{}", false),
                            call(2, b"settings", b"{}", false),
                            c::Block::Text(text(b"The answer")),
                        ]);
                        t.source.position = 2;
                        t
                    },
                ]),
                ..Input::empty()
            },
            &[
                (look::SAID, "What landed overnight?"),
                (look::RUN, "Checked settings 2×  6 s"),
                (look::AGENT, "The answer"),
            ],
        ),
        row(
            "see phrases",
            Input {
                rows: Box::new([turn(&[
                    call(1, b"see", b"{\"address\":\"changes\"}", false),
                    call(2, b"see", b"{\"address\":\"change 1\"}", false),
                    call(3, b"see", b"{\"address\":\"change 2\"}", false),
                    call(4, b"see", b"{\"address\":\"change 3\"}", false),
                ])]),
                ..Input::empty()
            },
            &[(look::SAID, "What landed overnight?"), (look::RUN, "Listed changes, read 3 changes")],
        ),
        row(
            "failed run description",
            Input { rows: Box::new([turn(&[call(1, b"settings", b"{}", true)])]), ..Input::empty() },
            &[(look::SAID, "What landed overnight?"), (look::RUN, "Checked the inventory  failed: denied")],
        ),
        row(
            "ended call and current call",
            Input {
                working: true,
                current: Some(current_call(b"see", br#"{"address":"change 3"}"#, None)),
                rows: Box::new([turn(&[call(1, b"see", b"{\"address\":\"changes\"}", false)])]),
                ..Input::empty()
            },
            &[(look::SAID, "What landed overnight?"), (look::RUN, "Listing changes, reading 1 change…└  change 3")],
        ),
        row(
            "no dots before the reply",
            Input { working: true, ..Input::empty() },
            &[(look::SAID, "What landed overnight?")],
        ),
        row(
            "growing blocks",
            Input { working: true, writing: Some(b"A paragraph\n\n1. First\n2. Last"), ..Input::empty() },
            &[(look::SAID, "What landed overnight?"), (look::AGENT, "A paragraphFirstLast ")],
        ),
        row(
            "committed blocks",
            Input {
                rows: Box::new([turn(&[c::Block::Text(text(b"A paragraph\n\n1. First\n2. Last"))])]),
                ..Input::empty()
            },
            &[(look::SAID, "What landed overnight?"), (look::AGENT, "A paragraphFirstLast")],
        ),
        row(
            "a reply with a view between two paragraphs",
            Input {
                rows: Box::new([turn(&[c::Block::Text(text(p::MIXED))])]),
                shown: Some(Shown::Drawn(Box::new(p::checked_path()))),
                ..Input::empty()
            },
            &[
                (look::SAID, "What landed overnight?"),
                (
                    look::AGENT,
                    "On the main branch:○ you ask✦ produce▪ check✦ repair▪ check○ you approve✦ resolve▪ merge┃ mainThe path ends at main.",
                ),
            ],
        ),
        row(
            "a reply with a view still asking",
            Input { rows: Box::new([turn(&[c::Block::Text(text(p::MIXED))])]), ..Input::empty() },
            &[
                (look::SAID, "What landed overnight?"),
                (look::AGENT, "On the main branch:Drawing path acme/shop…The path ends at main."),
            ],
        ),
        row(
            "provisional text with a view block",
            Input { working: true, writing: Some(p::MIXED), ..Input::empty() },
            &[
                (look::SAID, "What landed overnight?"),
                (look::AGENT, "On the main branch:path acme/shop\nThe path ends at main. "),
            ],
        ),
        row(
            "hidden blocks",
            Input {
                rows: Box::new([turn(&[
                    c::Block::Opaque { dialect: text(b"reason"), size: 10 },
                    call(1, b"note", "{}".as_bytes(), false),
                ])]),
                older: true,
                ..Input::empty()
            },
            &[(look::RUN, "Wrote a note")],
        ),
        row(
            "delegation lines and proposal card",
            landed_change_with_proposal(),
            &[
                (look::SAID, "What landed overnight?"),
                (look::AGENT, "Started a change: csv-export"),
                (look::AGENT, "I sent the change."),
                (look::RUN, "Read task 7"),
                (look::AGENT, "The change ended: csv-export · Landed"),
                (look::AGENT, "I saw it land."),
                (look::AGENT, "Proposal Use plain conditions"),
            ],
        ),
        row(
            "requester cancellation is hidden",
            Input {
                task: Some(Box::new(cancelled_task())),
                rows: Box::new([line(1, c::Activity::Decided { revision: 1, proposal: None, llm: None })]),
                ..Input::empty()
            },
            &[(look::SAID, "What landed overnight?")],
        ),
        row(
            "filled backward from the tail",
            two_pages(),
            &[
                (look::SAID, "What landed overnight?"),
                (look::RUN, "Listed changes, read 3 changes"),
                (look::SAID, "Later words"),
                (look::AGENT, "The answer"),
            ],
        ),
    ];
    rows[4].failed = true;
    rows[7].end = 1;
    rows[7].ordered = Some(1);
    rows[8].ordered = Some(1);
    rows[11].end = 1;
    rows[11].code = 1;
    let mut view = view();
    let foot_root = f::live(Some(f::me(&[b"Hello"]))).0;
    let mut failures = List::uncapped();
    for row in rows {
        let root = root(&row.input);
        let part = chat::read(&root, &Tui::new(f::ADDRESS), view.words(), f::NOW, &[]);
        draw_into(&mut view, &foot_root, part, None, 80, REQUEST);
        let tree = view.tree();
        if row.name == "delegation lines and proposal card" {
            for (bytes, styles) in [
                (b"Started a change: ".as_slice(), &[look::HINT][..]),
                (b"The change ended: ".as_slice(), &[look::HINT][..]),
                (b"csv-export".as_slice(), &[][..]),
                (" · ".as_bytes(), &[look::FAINT][..]),
                (b"Landed".as_slice(), &[look::HINT][..]),
                (b"Proposal".as_slice(), &[look::SIGNAL][..]),
            ] {
                assert_eq!(f::find(tree, Role::Text, bytes).styles.as_slice(), styles);
            }
        }
        let entries: Vec<_> = tree
            .nodes()
            .iter()
            .filter(|n| {
                n.role == Role::Item
                    && n.styles.as_slice().iter().any(|s| [look::SAID, look::AGENT, look::RUN].contains(s))
            })
            .map(|n| (n.styles.as_slice()[0], f::text(tree, n)))
            .collect();
        let expected: Vec<_> =
            row.entries.iter().map(|(style, words)| (*style, Box::<[u8]>::from(words.as_bytes()))).collect();
        let end = tree.nodes().iter().filter(|n| n.styles.as_slice().contains(&look::END)).count();
        let ordered = tree.nodes().iter().find_map(|n| n.ordered);
        let failed = tree.nodes().iter().any(|n| n.styles.as_slice().contains(&look::RUN_FAILED));
        let code = tree.nodes().iter().filter(|n| n.role == Role::Code).count();
        let log = tree.nodes().iter().find(|n| n.role == Role::Log);
        let unbound = log.is_some_and(|n| {
            let at = f::index(tree, n.id);
            tree.nodes()[at..at + usize::try_from(n.size).unwrap()].iter().all(|n| n.binding.is_none())
        });
        if entries != expected
            || end != row.end
            || ordered != row.ordered
            || failed != row.failed
            || !unbound
            || code != row.code
        {
            failures.push(format!("{}: entries {entries:?}, expected {expected:?}; end {end}/{}, ordered {ordered:?}/{:?}, failed {failed}/{}, unbound {unbound}, code {code}/{}", row.name,row.end,row.ordered,row.failed,row.code)).unwrap();
        }
    }
    assert!(failures.is_empty(), "{}", failures.as_slice().join("\n"));
}

#[test]
fn a_closed_chat_keeps_its_model_change_as_status() {
    const LINE: &[u8] = "Model changed to GPT-6.2 Sol · high, from the next turn.".as_bytes();
    let choice = c::LlmChoice {
        account: None,
        main: Some(c::ModelEffort {
            model: text(b"GPT-6.2 Sol"),
            effort: Some(text(b"high")),
            speed: Some(text(b"standard")),
        }),
        subagents: Some(List::with_capacity(0)),
        later: None,
    };
    let root = root(&Input {
        task: Some(Box::new(cancelled_task())),
        rows: Box::new([
            line(1, c::Activity::Decided { revision: 1, proposal: None, llm: Some(choice) }),
            line(2, c::Activity::Decided { revision: 2, proposal: None, llm: None }),
        ]),
        ..Input::empty()
    });
    let mut view = view();
    let part = chat::read(&root, &Tui::new(f::ADDRESS), view.words(), f::NOW, &[]);
    draw_into(&mut view, &root, part, None, 80, REQUEST);
    let tree = view.tree();
    let status = f::find(tree, Role::Paragraph, LINE);
    assert_eq!(status.styles.as_slice(), &[look::HINT]);
    for node in tree.nodes() {
        if node.role == Role::Item
            && (node.styles.as_slice().contains(&look::SAID) || node.styles.as_slice().contains(&look::AGENT))
        {
            let words = f::text(tree, node);
            assert_ne!(words.as_ref(), LINE);
            assert_ne!(words.as_ref(), b"Decision made");
        }
    }
}

fn landed_change_with_proposal() -> Input {
    let mut change = delegate(DELEGATE, b"csv-export");
    change.result_contract = c::TaskContractDocument::Change { connector: 1, kind: 1, words: 64 };
    change.chip.details.phase = c::ChipPhase::Ended;
    change.chip.phase = c::Phase::Done;
    change.result = Some(c::TaskResult::Ending(Box::new(c::ChipEnding::Done(c::ResultValue::Change {
        kind: 1,
        part: c::Part { connector: 1, kind: c::PartKind::Result, key: c::PartKey::Number(DELEGATE) },
        words: c::DocumentText::complete(text(b"abcde0123")),
    }))));
    Input {
        proposal: true,
        delegates: Box::new([change]),
        rows: Box::new([
            turn(&[
                f::delegation_call(),
                c::Block::Text(text(b"I sent the change.")),
                call(2, b"see", br#"{"address":"task 7"}"#, false),
                result(2, "Result from task 7:\nabcde0123", false),
                c::Block::Text(text(b"I saw it land.")),
            ]),
            heard(2, DELEGATE, b"abcde0123"),
            line(
                3,
                c::Activity::Decided {
                    revision: 1,
                    proposal: Some(c::DecidedProposal { number: 13, made: true }),
                    llm: None,
                },
            ),
        ]),
        ..Input::empty()
    }
}

/// A chat of two activity pages: an older one from its start with a run and its first words
/// line, and a newest one that weighs a screen and a half, where an opening by weight stops.
fn two_pages() -> Input {
    let run = turn(&[
        call(1, b"see", b"{\"address\":\"changes\"}", false),
        call(2, b"see", b"{\"address\":\"change 1\"}", false),
        call(3, b"see", b"{\"address\":\"change 2\"}", false),
        call(4, b"see", b"{\"address\":\"change 3\"}", false),
    ]);
    let mut said = words(c::Requester::Person(73), b"Later words");
    said.source.position = 2;
    let mut newest = turn(&[
        c::Block::Opaque { dialect: text(&[b'x'; 1500]), size: 1500 },
        c::Block::Opaque { dialect: text(&[b'y'; 1500]), size: 1500 },
        c::Block::Text(text(b"The answer")),
    ]);
    newest.source.position = 3;
    newest.source.line = c::Activity::Turn { reply: 2, attempt: ATTEMPT, turn: 2, read: None };
    newest.decoded.as_mut().unwrap().name.number = 2;
    assert!(newest.weight() >= d::pages::chat::OPENING_WEIGHT, "the newest page holds a screen and a half");
    Input { rows: Box::new([newest]), earlier: Box::new([run, said]), ..Input::empty() }
}

#[test]
fn a_short_chat_draws_its_request_first_when_its_start_is_held() {
    use f::conversation::{activity_read, reply_activity, root_watching};
    const OLDER: &[u8] = b"older";
    const SHORT: skein_ui_screen::Size = skein_ui_screen::Size { columns: 80, rows: 8 };
    let input = Input { hold_activity: true, ..two_pages() };
    let (mut root, watches) = root_watching(&input, &f::conversation::chat_limits());
    let mut view = view();
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Size { columns: SHORT.columns });
    reply_activity(&mut root, watches.activity.unwrap(), input.rows, Some(OLDER));
    let tail = run_frame(&mut view, &tui, &root, f::NOW).text();
    assert!(skein_lib::bytes::find(&tail, b"The answer").is_some());
    assert!(skein_lib::bytes::find(&tail, REQUEST).is_none());

    let out = chat_event(&mut root, Event::Act { action: d::Action::Pages(d::pages::Act::Older) });
    reply_activity(&mut root, activity_read(out, OLDER), input.earlier, None);
    let end = run_frame_at(&mut view, &tui, &root, f::NOW, SHORT).text();
    assert!(skein_lib::bytes::find(&end, b"The answer").is_some());
    assert!(skein_lib::bytes::find(&end, b"Later words").is_some());
    let whole = run_frame(&mut view, &tui, &root, f::NOW).text();
    let request = skein_lib::bytes::find(&whole, REQUEST).unwrap();
    let words = skein_lib::bytes::find(&whole, b"Later words").unwrap();
    let answer = skein_lib::bytes::find(&whole, b"The answer").unwrap();
    assert!(request < words && words < answer);
}

fn card_entries() -> Box<[Entry]> {
    let chat = root(&Input {
        rows: Box::new([turn(&[f::delegation_call()])]),
        delegates: Box::new([delegate(DELEGATE, CARD_TITLE)]),
        ..Input::empty()
    });
    let read = chat::read(&chat, &Tui::new(f::ADDRESS), &f::words(), f::NOW, &[]);
    let [_, start] =
        *Box::<[chat::TranscriptEntry; 2]>::try_from(read.entries).expect("the request and a delegate's start");
    let mut page = temper_client_view_kit::cards::batch_proposal();
    let c::ReadValue::Proposal(proposal) = &mut page else { unreachable!() };
    let c::ProposalAction::Batch(tasks) = &mut proposal.action else { unreachable!() };
    tasks.get_mut(0).unwrap().spec.specification.words = c::DocumentText::complete(text(&skein_lib::bytes::concat(&[
        CARD_TITLE,
        b"\nCompare both layouts before changing the file.",
    ])));
    let root = temper_client_view_kit::chat::proposal_root_with_document(None, Some(page));
    let card = root.pages().chat().unwrap().cards.as_slice().first().unwrap();
    Box::new([start.entry, chat::read::proposal(card).unwrap()])
}

#[test]
fn the_chat_reads_card_titles_whole() {
    assert_eq!(CARD_TITLE.len(), 100);
    let entries = card_entries();
    let [Entry::DelegateStarted { title: start, .. }, Entry::Proposal(proposal)] = entries.as_ref() else {
        unreachable!()
    };
    assert_eq!(start.as_ref(), CARD_TITLE);
    assert_eq!(proposal.as_ref(), CARD_TITLE);
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the golden rows embed generated frame literals")]
fn the_chat_cards_are_their_goldens() {
    use skein_ui_screen::{Focus, Size};
    let mut views = List::uncapped();
    for columns in [150, 80] {
        let mut entries = List::uncapped();
        entries.push(Entry::Said(b"Check README.md".as_slice().into())).unwrap();
        entries
            .push(Entry::Agent { words: b"I will compare the two README layouts.".as_slice().into(), growing: false })
            .unwrap();
        for entry in card_entries() {
            entries.push(entry).unwrap();
        }
        views.push(draw_request(data(entries.into_boxed()), None, columns, b"Check README.md")).unwrap();
    }
    let mut checks = List::uncapped();
    for ((name, size, want), view) in [
        (
            "chat-cards-150x39-dark",
            Size { columns: 150, rows: 39 },
            include_bytes!("golden/chat-cards-150x39-dark.txt").as_slice(),
        ),
        (
            "chat-cards-80x24-dark",
            Size { columns: 80, rows: 24 },
            include_bytes!("golden/chat-cards-80x24-dark.txt").as_slice(),
        ),
    ]
    .iter()
    .zip(&views)
    {
        checks
            .push(goldens::Golden {
                name,
                size: *size,
                want,
                tree: view.tree(),
                scheme: Scheme::Dark,
                background: Some(crate::theme::palette(Scheme::Dark)[0].1),
                focus: Focus::default(),
            })
            .unwrap();
    }
    goldens::check(checks.as_slice());
}

#[test]
#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the request's frame rows are compared as text"
)]
fn the_request_rule_without_usage_is_just_its_title() {
    use skein_ui_screen::{Focus, Frame, Size, render};
    let request = b"What can you tell me about Hello?";
    let mut task = task();
    task.chip.title = c::DocumentText::complete(c::Text::new(request.as_slice().into(), 64).unwrap());
    task.spec.specification.words = c::DocumentText::complete(c::Text::new(request.as_slice().into(), 64).unwrap());
    let root = root(&Input { task: Some(Box::new(task)), ..Input::empty() });
    let mut view = f::view();
    for boxed in [true, false] {
        let mut tui = Tui::new(&crate::Origin::Http("127.0.0.1:40691".parse().expect("fixture socket")));
        tui.step(Told::Size { columns: 80 });
        if boxed {
            tui.step(Told::Boxed);
        }
        f::build(&mut view, &tui, &root);
        for scheme in [Scheme::Dark, Scheme::Light] {
            let size = Size { columns: 80, rows: 24 };
            let mut frame = Frame::new(size);
            render(view.tree(), &crate::theme(scheme, None), size, &mut Focus::default(), &mut frame);
            let printed = String::from_utf8(frame.print().into_vec()).unwrap();
            assert_eq!(printed.lines().next(), Some("❯ What can you tell me about Hello?"));
            let rule = printed.lines().find(|line| line.starts_with('─')).unwrap();
            assert_eq!(rule.trim_matches('─').trim(), "What can you tell…");
            assert!(rule.ends_with(" ──"), "{rule}");
        }
    }
}

#[test]
#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the request's frame rows are compared as text"
)]
fn the_native_chat_keeps_a_long_title_readable() {
    use skein_ui_screen::{Focus, Frame, Size, render};
    let bound = temper_client_view_words::words::CHAT_TITLE_BYTES;
    let title = "🍃".repeat(usize::try_from(bound / 4).unwrap());
    let mut task = task();
    task.chip.title = c::DocumentText::complete(c::Text::new(title.as_bytes().into(), bound).unwrap());
    task.spec.specification.words = c::DocumentText::complete(text(b"Keep this request readable."));
    let root = root(&Input { task: Some(Box::new(task)), ..Input::empty() });
    let mut view = f::view();
    let mut tui = Tui::new(&crate::Origin::Http("127.0.0.1:40691".parse().expect("fixture socket")));
    tui.step(Told::Size { columns: 80 });
    f::build(&mut view, &tui, &root);
    let size = Size { columns: 80, rows: 24 };
    let mut frame = Frame::new(size);
    render(view.tree(), &crate::theme(Scheme::Dark, None), size, &mut Focus::default(), &mut frame);
    let printed = String::from_utf8(frame.print().into_vec()).unwrap();
    assert_eq!(printed.lines().next(), Some("❯ Keep this request readable."));
    let rule = printed.lines().find(|line| line.starts_with('─')).unwrap();
    assert!(rule.contains("🍃") && rule.contains('…'), "{rule}");
    assert_eq!(root.pages().chat().unwrap().task(root.client()).unwrap().chip.title.bytes(), title.as_bytes());
}

pub(super) const CONTEXT_USAGE: c::Usage = c::Usage { input: 60, cached: 40, cache_written: 100, output: 60 };
const NO_USAGE: c::Usage = c::Usage { input: 0, cached: 0, cache_written: 0, output: 0 };

const LUNA: &[u8] = b"gpt-6-luna";
const NEXT_MODEL: &[u8] = b"another";
const LUNA_BLOCK_B: c::Usage = c::Usage { input: 34_819, cached: 41_984, cache_written: 0, output: 6 };

pub(super) fn context_root(
    for_role: bool,
    usage: Option<c::Usage>,
    reference: Option<u32>,
) -> (Domain, skein_lib::Token) {
    use f::conversation::{chat_limits, root_watching};
    use temper_client_view_kit::choice::offer_row;
    let mut task = task();
    task.llm = Some(c::LlmChoice {
        later: None,
        account: None,
        main: Some(c::ModelEffort { model: text(LUNA), effort: None, speed: None }),
        subagents: Some(List::with_capacity(0)),
    });
    if for_role {
        task.chip.title = c::DocumentText::complete(text(b"Porter"));
        task.talk = Some(c::Talk { party: 73, opened: f::NOW, last: f::NOW });
    }
    let rows = if let Some(usage) = usage {
        let mut row = turn(&[]);
        let c::TurnRead::Decoded(turn) = &mut row.decoded.as_mut().unwrap().turn else { panic!("decoded fixture") };
        turn.llm = Some(c::ModelEffort { model: text(LUNA), effort: None, speed: None });
        turn.used = usage;
        turn.context_reference = reference;
        Box::from([row])
    } else {
        Box::<[c::DecodedActivityLine]>::default()
    };
    let (mut root, watches) =
        root_watching(&Input { talk: for_role, task: Some(Box::new(task)), rows, ..Input::empty() }, &chat_limits());
    let mut me = f::me(&[b"Hello"]);
    let mut luna = offer_row(LUNA, None);
    luna.window = 1_048_576;
    luna.shown = Some(text(b"Luna"));
    let mut next_model = offer_row(NEXT_MODEL, None);
    next_model.shown = Some(text(b"Another model"));
    next_model.number = 2;
    next_model.window = 200_000;
    next_model.estimated = true;
    me.projects.get_mut(0).unwrap().models = List::from_boxed(Box::new([luna, next_model]));
    f::deliver(&mut root, skein_lib::Token::new(0), me);
    (root, watches.task.expect("the task is watched"))
}

#[test]
fn a_chats_context_shows_measured_tokens_without_a_verified_window() {
    const LUNA_OPENING: c::Usage = c::Usage { input: 7_219, output: 7, ..NO_USAGE };
    const LUNA_BLOCK_A: c::Usage = c::Usage { input: 42_122, output: 6, ..NO_USAGE };
    const MAX_USAGE: c::Usage =
        c::Usage { input: u64::MAX, cached: u64::MAX, cache_written: u64::MAX, output: u64::MAX };
    let tui = Tui::new(f::ADDRESS);
    let words = f::words();
    for (usage, expected) in [
        (Some(LUNA_OPENING), Some(b"7,226 tokens".as_slice())),
        (Some(LUNA_BLOCK_A), Some(b"42,128 tokens")),
        (Some(LUNA_BLOCK_B), Some(b"76,809 tokens")),
        (Some(CONTEXT_USAGE), Some(b"260 tokens")),
        (Some(c::Usage { input: 1, ..NO_USAGE }), Some(b"1 token")),
        (Some(MAX_USAGE), Some(b"73786976294838206460 tokens")),
        (None, None),
        (Some(NO_USAGE), None),
    ] {
        let (root, _) = context_root(false, usage, None);
        let part = foot::read(&root, &tui, &words, f::NOW);
        assert_eq!(part.closed.as_deref(), Some(b"Luna".as_slice()));
        let rule = part.rule.expect("chat's rule");
        assert_eq!(rule.title.as_ref(), "What landed…".as_bytes());
        assert_eq!(rule.context.as_deref(), expected, "usage {usage:?}");
    }
}

#[test]
fn a_chats_context_rounds_the_turns_referenced_usage() {
    const TERRA_LAST: c::Usage = c::Usage { input: 4_971, cached: 41_088, output: 6, ..NO_USAGE };
    const SONNET_LAST: c::Usage = c::Usage { input: 4, cached: 34_656, cache_written: 21_303, output: 7 };
    const ROUNDING_WINDOW: u32 = 1_000;
    let tui = Tui::new(f::ADDRESS);
    let words = f::words();
    for (usage, window, expected) in [
        (TERRA_LAST, 475_000, Some(b"10% context".as_slice())),
        (SONNET_LAST, 1_000_000, Some(b"6% context".as_slice())),
        (TERRA_LAST, 1_048_576, Some(b"4% context".as_slice())),
        (c::Usage { input: 4, ..NO_USAGE }, ROUNDING_WINDOW, Some(b"0% context".as_slice())),
        (c::Usage { input: 5, ..NO_USAGE }, ROUNDING_WINDOW, Some(b"1% context".as_slice())),
        (c::Usage { input: u64::MAX, cached: u64::MAX, ..NO_USAGE }, ROUNDING_WINDOW, Some(b"100% context".as_slice())),
        (c::Usage { input: 1, ..NO_USAGE }, 0, Some(b"1 token".as_slice())),
        (NO_USAGE, ROUNDING_WINDOW, None),
    ] {
        let (root, _) = context_root(false, Some(usage), Some(window));
        let rule = foot::read(&root, &tui, &words, f::NOW).rule.expect("chat's rule");
        assert_eq!(rule.context.as_deref(), expected, "usage {usage:?}, window {window}");
    }
}

#[test]
fn choosing_the_next_model_does_not_change_the_recorded_turns_context() {
    let (mut root, watch) = context_root(false, Some(LUNA_BLOCK_B), Some(475_000));
    let tui = Tui::new(f::ADDRESS);
    let words = f::words();
    let before = foot::read(&root, &tui, &words, f::NOW);
    assert_eq!(before.closed.as_deref(), Some(b"Luna".as_slice()));

    let mut document = root.pages().chat().unwrap().task(root.client()).unwrap().clone();
    document.llm.as_mut().unwrap().main.as_mut().unwrap().model = text(NEXT_MODEL);
    temper_client_view_kit::choice::delivered(&mut root, watch, c::Delivery::Task(Box::new(document)));

    let after = foot::read(&root, &tui, &words, f::NOW);
    assert_eq!(after.closed.as_deref(), Some(b"Another model".as_slice()));
    let expected = Some(b"16% context".as_slice());
    assert_eq!(before.rule.unwrap().context.as_deref(), expected);
    assert_eq!(after.rule.unwrap().context.as_deref(), expected);
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the golden rows embed hand-written frame literals")]
#[expect(clippy::too_many_lines, reason = "one table checks the chat frames and printed views at their review sizes")]
fn the_chats_are_their_goldens() {
    use skein_ui_screen::{Focus, Size};
    let full = Size { columns: 80, rows: 24 };
    let narrow = Size { columns: 40, rows: 12 };
    let background = Some(crate::theme::palette(Scheme::Dark)[0].1);
    let rows = [
        ("chat-80x24-dark", full, false, background, include_bytes!("golden/chat-80x24-dark.txt").as_slice()),
        (
            "chat-80x24-dark-neutral-band",
            full,
            false,
            None,
            include_bytes!("golden/chat-80x24-dark-neutral-band.txt").as_slice(),
        ),
        (
            "chat-question-80x24-dark",
            full,
            true,
            background,
            include_bytes!("golden/chat-question-80x24-dark.txt").as_slice(),
        ),
        ("chat-40x12-dark", narrow, false, background, include_bytes!("golden/chat-40x12-dark.txt").as_slice()),
    ];
    let mut views = List::uncapped();
    for (_, size, question, _, _) in &rows {
        let mut entries = List::uncapped();
        entries.push(Entry::Said(REQUEST.into())).unwrap();
        entries
            .push(Entry::Run(shared::RunLine {
                name: b"Listed changes, read 3 changes".as_slice().into(),
                counts: Box::new([shared::RunCount { from: 21, to: 22 }]),
                description: Some(b"6 s".as_slice().into()),
                failed: 0,
                running: false,
                call: None,
                began: None,
                calls: Box::default(),
            }))
            .unwrap();
        entries
            .push(Entry::Agent { words: if *question { COMMITTED.into() } else { ANSWER.into() }, growing: !question })
            .unwrap();
        let list = if *question {
            entries.push(Entry::Said(b"Answer it with a comma".as_slice().into())).unwrap();
            foot::lists::question_list(
                shared::Question {
                    object: c::ObjectKey::Question { task: DELEGATE, message: 1 },
                    head: b"Answer csv-export's question with \"Comma\"?".as_slice().into(),
                    choices: Box::new([
                        shared::QuestionChoice { words: b"Answer Comma".as_slice().into(), recommended: true },
                        shared::QuestionChoice { words: b"Answer Semicolon".as_slice().into(), recommended: false },
                    ]),
                    primary: Some(0),
                },
                None,
                &f::words(),
            )
        } else {
            None
        };
        views.push(draw(data(entries.into_boxed()), list, size.columns)).unwrap();
    }
    let mut checks = List::uncapped();
    for ((name, size, _, background, want), view) in rows.iter().zip(&views) {
        checks
            .push(goldens::Golden {
                background: *background,
                name,
                tree: view.tree(),
                scheme: Scheme::Dark,
                size: *size,
                focus: Focus::default(),
                want,
            })
            .unwrap();
    }
    goldens::check(checks.as_slice());
    let view_rows = [
        ("chat-views-80x24-dark", full, Scheme::Dark, include_bytes!("golden/chat-views-80x24-dark.txt").as_slice()),
        ("chat-views-80x24-light", full, Scheme::Light, include_bytes!("golden/chat-views-80x24-light.txt").as_slice()),
        (
            "chat-views-110x32-dark",
            Size { columns: 110, rows: 32 },
            Scheme::Dark,
            include_bytes!("golden/chat-views-110x32-dark.txt").as_slice(),
        ),
    ];
    let request = b"How does a change land?";
    let mut views = List::uncapped();
    for (_, size, _, _) in &view_rows {
        let part = data(Box::new([
            Entry::Said(request.as_slice().into()),
            Entry::Viewed(Box::new([
                Piece::Text(b"On the main branch:".as_slice().into()),
                Piece::View(printed::Printed::Drawn(Box::new(p::checked_path()))),
                Piece::Text(b"The path ends at main.".as_slice().into()),
            ])),
        ]));
        views.push(draw_request(part, None, size.columns, request)).unwrap();
    }
    let mut checks = List::uncapped();
    for ((name, size, scheme, want), view) in view_rows.iter().zip(&views) {
        checks
            .push(goldens::Golden {
                name,
                size: *size,
                scheme: *scheme,
                want,
                tree: view.tree(),
                focus: Focus::default(),
                background: Some(crate::theme::palette(*scheme)[0].1),
            })
            .unwrap();
    }
    goldens::check(checks.as_slice());
    pane_goldens();
    choice_goldens();
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the golden rows embed the painted frames")]
fn the_chats_markdown_is_its_goldens() {
    const ASK: &[u8] = b"How do we share a cache key?";
    const WORDS: &[u8] = br#"The key includes `RUSTFLAGS`. See the [cache doc](https://example.org/cache).

```rust
fn key(flags: &str) -> Key {
    // The target's flags are part of the key.
    Key::of("rustflags", flags)
}
```

```unknown
let plain = "unaltered";
```

```diff
- RUSTFLAGS: "-C debuginfo=1"
+ RUSTFLAGS: ""
```

> Both runners then share one key.

- Check the cache after CI runs."#;
    let part = data(Box::new([Entry::Said(ASK.into()), Entry::Agent { words: WORDS.into(), growing: false }]));
    let view = draw_request(part, None, MARKDOWN_FRAME.columns, ASK);
    markdown_goldens(
        &view,
        [
            ("chat-markdown-80x24-dark", Scheme::Dark, include_bytes!("golden/chat-markdown-80x24-dark.txt")),
            ("chat-markdown-80x24-light", Scheme::Light, include_bytes!("golden/chat-markdown-80x24-light.txt")),
        ],
    );
}

fn markdown_goldens(view: &crate::View, rows: [(&str, Scheme, &[u8]); 2]) {
    goldens::check(&rows.map(|(name, scheme, want)| goldens::Golden {
        name,
        tree: view.tree(),
        scheme,
        size: MARKDOWN_FRAME,
        background: Some(crate::theme::palette(scheme)[0].1),
        focus: skein_ui_screen::Focus::default(),
        want,
    }));
}

#[expect(clippy::disallowed_macros, reason = "the golden rows embed hand-written frame oracles")]
fn choice_goldens() {
    use skein_ui_screen::{Focus, Size};
    let root = reply_root("choices");
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Size { columns: 80 });
    let mut view = view();
    crate::build(&mut view, &tui, &root, f::NOW, &mut Queue::uncapped());
    let mut checks = List::uncapped();
    for (name, scheme, want) in [
        ("chat-choices-80x24-dark", Scheme::Dark, include_bytes!("golden/chat-choices-80x24-dark.txt").as_slice()),
        ("chat-choices-80x24-light", Scheme::Light, include_bytes!("golden/chat-choices-80x24-light.txt").as_slice()),
    ] {
        checks
            .push(goldens::Golden {
                name,
                scheme,
                want,
                tree: view.tree(),
                size: Size { columns: 80, rows: 24 },
                focus: Focus::default(),
                background: Some(crate::theme::palette(scheme)[0].1),
            })
            .unwrap();
    }
    goldens::check(checks.as_slice());
}

#[test]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "the rendered rows are collected as text for comparison"
)]
fn agent_markdown_bullets_keep_their_own_mark_at_every_depth() {
    use skein_ui_screen::{Focus, Frame, Size, render};
    let bytes = b"Here is how:\n\n- **How temper works**: a box.\n  - nested\n- second\n\n1. one\n2. two";
    let expected =
        ["✦ Here is how:", "  • How temper works: a box.", "    • nested", "  • second", "  1. one", "  2. two"];
    let size = Size { columns: 80, rows: 24 };
    for growing in [false, true] {
        let view = draw(data(Box::new([Entry::Agent { words: bytes.as_slice().into(), growing }])), None, 80);
        let mut frame = Frame::new(size);
        render(view.tree(), &crate::theme(Scheme::Dark, None), size, &mut Focus::default(), &mut frame);
        let lines: Vec<String> = (0..size.rows)
            .map(|row| frame.row(row).unwrap().iter().map(|cell| cell.glyph).collect::<String>().trim_end().into())
            .filter(|row: &String| !row.is_empty())
            .take(expected.len())
            .collect();
        assert_eq!(lines, expected, "growing: {growing}");
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test compares nonblank lines of the frame's UTF-8 text")]
fn agent_markdown_tables_share_columns() {
    use skein_ui_screen::{Focus, Frame, Size, render};
    let bytes = b"Two paths:\n\n| Step | Notes |\n| --- | --- |\n\
                  | Send | Pack the files carefully before handing them over |\n| Done | Ready |";
    for (columns, expected) in [
        (
            80,
            concat!(
                "✦ Two paths:\n",
                "  Step │ Notes\n",
                "  ─────┼──────────────────────────────────────────────────\n",
                "  Send │ Pack the files carefully before handing them over\n",
                "  ─────┼──────────────────────────────────────────────────\n",
                "  Done │ Ready\n",
            ),
        ),
        (
            40,
            concat!(
                "✦ Two paths:\n",
                "  Step │ Notes\n",
                "  ─────┼────────────────────────────────\n",
                "  Send │ Pack the files carefully before\n",
                "       │ handing them over\n",
                "  ─────┼────────────────────────────────\n",
                "  Done │ Ready\n",
            ),
        ),
    ] {
        let size = Size { rows: 24, columns };
        for growing in [false, true] {
            let view = draw(data(Box::new([Entry::Agent { words: bytes.as_slice().into(), growing }])), None, columns);
            let mut frame = Frame::new(size);
            render(view.tree(), &crate::theme(Scheme::Dark, None), size, &mut Focus::default(), &mut frame);
            let text = frame.text();
            let mut lines = core::str::from_utf8(&text).unwrap().lines().filter(|line| !line.is_empty());
            for expected in expected.lines() {
                assert_eq!(lines.next(), Some(expected), "{columns} columns; growing: {growing}");
            }
        }
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the frame's validated text is compared a row at a time")]
fn agent_headings_keep_their_words_and_paint_while_growing() {
    use skein_ui_screen::{Focus, Frame, Paint, Size, render};
    let bytes = b"Here is how:\n\n# One\n## Two\n### Three\n#### Four";
    let size = Size { columns: 80, rows: 24 };
    let bold = Paint { bold: true, ..Paint::NONE };
    for scheme in [Scheme::Dark, Scheme::Light] {
        for growing in [false, true] {
            let view = draw(data(Box::new([Entry::Agent { words: bytes.as_slice().into(), growing }])), None, 80);
            let mut frame = Frame::new(size);
            render(view.tree(), &crate::theme(scheme, None), size, &mut Focus::default(), &mut frame);
            let printed = frame.text();
            assert!(!core::str::from_utf8(&printed).unwrap().contains('#'));
            frame_rows(
                &printed,
                "Here is how",
                &["✦ Here is how:", "", "  One", "", "  Two", "", "  Three", "", "  Four"],
            );
            for heading in ["One", "Two", "Three", "Four"] {
                let (row, _) = frame_row(&printed, heading);
                assert_paint(&frame, row, 2, heading, bold);
            }
            let (last, _) = frame_row(&printed, "Four");
            let end = &frame.row(last).unwrap()[6]; // Two columns in, after four letters.
            assert_eq!((end.glyph, end.paint.reverse), (' ', growing));
        }
    }
}

const INLINE_MARKDOWN: &[u8] = b"**Who's asking:** still *active*.";
const MARKDOWN_FRAME: skein_ui_screen::Size = skein_ui_screen::Size { columns: 80, rows: 24 };

fn inline_theme(scheme: Scheme) -> skein_ui_screen::Theme {
    use skein_ui_screen::Paint;
    let mut theme = crate::theme(scheme, None);
    // Give the runs colours to inherit; the shipped themes leave both to the terminal.
    let [(_, back), (_, fore), ..] = crate::theme::palette(scheme);
    theme.base = Paint { fore: Some(fore), back: Some(back), ..Paint::NONE };
    theme
}

fn assert_inline_paint(frame: &skein_ui_screen::Frame, row: u16, mut column: usize, base: skein_ui_screen::Paint) {
    use skein_ui_screen::Paint;
    for (words, paint) in [
        ("Who's asking:", Paint { bold: true, ..base }),
        (" still ", base),
        ("active", Paint { italic: true, ..base }),
        (".", base),
    ] {
        assert_paint(frame, row, column, words, paint);
        column = column.checked_add(words.len()).unwrap();
    }
}

#[test]
fn agent_inline_markdown_keeps_its_paint_while_growing() {
    use skein_ui_screen::{Focus, Frame, Paint, render};
    let size = MARKDOWN_FRAME;
    for growing in [false, true] {
        let view = draw(data(Box::new([Entry::Agent { words: INLINE_MARKDOWN.into(), growing }])), None, size.columns);
        for scheme in [Scheme::Dark, Scheme::Light] {
            let theme = inline_theme(scheme);
            let mut frame = Frame::new(size);
            render(view.tree(), &theme, size, &mut Focus::default(), &mut frame);
            let printed = frame.text();
            let (row, line) = frame_row(&printed, "Who's asking");
            assert_eq!(line, "✦ Who's asking: still active.");
            assert_inline_paint(&frame, row, 2, theme.base);
            assert_paint(&frame, row, line.chars().count(), " ", Paint { reverse: growing, ..theme.base });
        }
    }
}

#[test]
fn agent_code_keeps_its_paint_while_growing() {
    use skein_ui_screen::{Focus, Frame, Paint, render};
    let size = MARKDOWN_FRAME;
    for scheme in [Scheme::Dark, Scheme::Light] {
        let theme = inline_theme(scheme);
        let [_, _, _, (_, faint), .., (_, code), (_, keyword), _] = crate::theme::palette(scheme);
        let bar = Paint { fore: Some(faint), ..theme.base };
        let code = Paint { fore: Some(code), ..theme.base };
        let keyword = Paint { fore: Some(keyword), ..theme.base };
        for (bytes, line, spans) in [
            (b"Run `car".as_slice(), "✦ Run car", &[(6, "car", code)][..]),
            (b"Run `cargo", "✦ Run cargo", &[(6, "cargo", code)]),
            (b"Key:\n\n```rust\nfn key", "  ▎fn key", &[(2, "▎", bar), (3, "fn", keyword)]),
            (b"Key:\n\n```rust\nfn key() {", "  ▎fn key() {", &[(2, "▎", bar), (3, "fn", keyword)]),
        ] {
            let view = draw(data(Box::new([Entry::Agent { words: bytes.into(), growing: true }])), None, size.columns);
            let mut frame = Frame::new(size);
            render(view.tree(), &theme, size, &mut Focus::default(), &mut frame);
            let printed = frame.text();
            let (row, actual) = frame_row(&printed, line);
            assert_eq!(actual, line);
            for (column, words, paint) in spans {
                assert_paint(&frame, row, *column, words, *paint);
            }
        }
    }
}

fn assert_paint(frame: &skein_ui_screen::Frame, row: u16, column: usize, words: &str, paint: skein_ui_screen::Paint) {
    let cells = frame.row(row).unwrap().get(column..).unwrap();
    assert!(cells.len() >= words.len(), "{words}");
    for (glyph, cell) in words.chars().zip(cells) {
        assert_eq!(*cell, skein_ui_screen::Cell { glyph, paint }, "{words}");
    }
}

// Enough room for the block fixtures and the composer without scrolling.
const BLOCK_FRAME: skein_ui_screen::Size = skein_ui_screen::Size { columns: 80, rows: 40 };

fn block_frame(entries: Box<[Entry]>) -> skein_ui_screen::Frame {
    use skein_ui_screen::{Focus, Frame, render};
    let view = draw(data(entries), None, BLOCK_FRAME.columns);
    let mut frame = Frame::new(BLOCK_FRAME);
    render(view.tree(), &crate::theme(Scheme::Dark, None), BLOCK_FRAME, &mut Focus::default(), &mut frame);
    frame
}

#[test]
fn agent_markdown_leaves_one_gap_only_between_blocks() {
    let bytes = b"Where things stand:\n\n## Milestones in flight\n| Goal | State |\n|---|---|\n| csv | Running |\n\
                  - one\n- two\n  - two, nested\n\n- three\n\n1. first\n2. second\n\n```\nline one\nline two\n```\n\nAll done.";
    for growing in [false, true] {
        let frame = block_frame(Box::new([
            Entry::Agent { words: bytes.as_slice().into(), growing },
            Entry::Said(b"Next".as_slice().into()),
        ]));
        let printed = frame.text();
        assert_eq!(frame_row(&printed, "Where things stand").0, 0);
        frame_rows(
            &printed,
            "Where things stand",
            &[
                "✦ Where things stand:",
                "",
                "  Milestones in flight",
                "",
                "  Goal │ State",
                "  ─────┼────────",
                "  csv  │ Running",
                "",
                "  • one",
                "  • two",
                "    • two, nested",
                "",
                "  • three",
                "",
                "  1. first",
                "  2. second",
                "",
                "  ▎line one",
                "  ▎line two",
                "",
                "  All done.",
                "",
                "❯ Next",
            ],
        );
        let (last, words) = frame_row(&printed, "All done.");
        let end = &frame.row(last).unwrap()[words.len()];
        assert_eq!((end.glyph, end.paint.reverse), (' ', growing));
    }
}

#[test]
fn a_printed_view_keeps_its_own_rows_together() {
    use temper_client_protocol_wire::v1 as w;
    let path = p::path(&[
        (w::Actor::Person, w::PathStep::Ask, b"ask for a change"),
        (w::Actor::Code, w::PathStep::Check, b"check it"),
    ]);
    let charter = w::View::Charter(w::CharterView { charter: 1, card: p::card() });
    let frame = block_frame(Box::new([Entry::Viewed(Box::new([
        Piece::Text(b"First, the path:".as_slice().into()),
        Piece::View(printed::Printed::Drawn(Box::new(w::View::Path(path)))),
        Piece::Text(b"Here is the way:".as_slice().into()),
        Piece::View(printed::Printed::Drawn(Box::new(p::checked_path()))),
        Piece::View(printed::Printed::Drawn(Box::new(charter))),
        Piece::Text(b"Those are the rules.".as_slice().into()),
    ]))]));
    frame_rows(
        &frame.text(),
        "First, the path",
        &[
            "✦ First, the path:",
            "",
            "  ○ ask for a change",
            "      ▪ check it",
            "",
            "  Here is the way:",
            "",
            "  ○ you ask",
            "  ✦ produce",
            "      ▪ check",
            "  ✦ repair",
            "      ▪ check",
            "  ○ you approve",
            "  ✦ resolve",
            "      ▪ merge",
            "      ┃ main",
            "",
            "  The coding agent",
            "  an agent",
            "  Can:",
            "    push its branch",
            "",
            "  Those are the rules.",
        ],
    );
}

// A later edit moves the lines written earlier in the turn before sections are found.
#[expect(clippy::disallowed_macros, clippy::disallowed_types, reason = "table rows name their line changes")]
#[test]
fn pane_marks_follow_writes_across_sections() {
    use d::pages::chat::document::NoteChange::{First, Later};
    let body = b"# A\n\none\n\n## B\n\ntwo\n";
    for (name, writes, want) in [
        ("none", vec![], vec![]),
        ("first", vec![First { lines: 7 }], vec![0, 1]),
        ("last line", vec![Later { added: 1, removed: 1, first: 7 }], vec![1]),
        ("removal", vec![Later { added: 0, removed: 1, first: 7 }], vec![1]),
        ("spans sections", vec![Later { added: 3, removed: 0, first: 4 }], vec![0, 1]),
        (
            "moves down",
            vec![Later { added: 1, removed: 1, first: 4 }, Later { added: 3, removed: 0, first: 1 }],
            vec![0, 1],
        ),
        (
            "moves up",
            vec![Later { added: 1, removed: 1, first: 10 }, Later { added: 0, removed: 3, first: 2 }],
            vec![0, 1],
        ),
        ("each once", vec![Later { added: 1, removed: 1, first: 7 }; 2], vec![1]),
        ("past end", vec![Later { added: u32::MAX, removed: 0, first: u32::MAX }], vec![1]),
    ] {
        assert_eq!(crate::marked(body, &writes).as_ref(), want, "{name}");
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "one table inspects pane states, keys and Markdown roles")]
fn panes_show_the_selected_mode() {
    use d::pages::chat::document::Mode;
    const BODY: &[u8] = b"# A\n\none\n\n## B\n\ntwo\n\n```mermaid\nflowchart LR\nA --> B\n```\n";
    let mut view = view();
    let signed_out = f::signed_out();
    for (name, draft, writing, mode, columns, shown, next) in [
        ("folded", true, false, Mode::Chat, 80, Some(Mode::Chat), Some(Mode::Split)),
        ("half", true, false, Mode::Split, 80, Some(Mode::Split), Some(Mode::Draft)),
        ("all", true, false, Mode::Draft, 80, Some(Mode::Draft), Some(Mode::Chat)),
        ("narrow half", true, false, Mode::Split, 79, Some(Mode::Draft), Some(Mode::Chat)),
        ("narrow folded", true, false, Mode::Chat, 79, Some(Mode::Chat), Some(Mode::Draft)),
        ("no draft folded", false, false, Mode::Chat, 80, None, None),
        ("no draft half", false, false, Mode::Split, 80, None, None),
        ("no draft all", false, false, Mode::Draft, 80, None, None),
        ("writing half", false, true, Mode::Split, 80, Some(Mode::Split), Some(Mode::Draft)),
        ("writing all", false, true, Mode::Draft, 80, Some(Mode::Draft), Some(Mode::Chat)),
    ] {
        let mut task = task();
        if writing {
            task.acts = List::from_boxed(Box::new([c::Offered {
                act: c::ActKind::Message,
                admission: c::Admission::Allowed,
                effect: None,
            }]));
        }
        let mut root = root(&Input {
            task: Some(Box::new(task)),
            draft,
            asking: writing,
            body: Some(BODY),
            rows: if draft {
                Box::new([turn(&[note_call(b"note", "Note 1 revision 2 written · +1 −1 · line 7".as_bytes(), false)])])
            } else {
                Box::default()
            },
            ..Input::empty()
        });
        if writing {
            chat_event(&mut root, Event::Act { action: d::Action::Pages(d::pages::Act::AddDraft) });
        }
        chat_event(&mut root, Event::Act { action: d::Action::Pages(d::pages::Act::Mode { mode }) });
        let mut tui = Tui::new(f::ADDRESS);
        tui.step(Told::Size { columns });
        crate::build(&mut view, &tui, &root, f::NOW, &mut Queue::uncapped());
        assert_eq!(view.pane_mode(), shown, "{name}");
        let event = next.map(|mode| crate::Event::Act { act: d::pages::Act::Mode { mode } });
        assert_eq!(crate::pane_key(&view), event, "{name}");
        let tree = view.tree();
        assert_eq!(tree.nodes().iter().any(|n| n.region == Some(look::PANE)), shown == Some(Mode::Split), "{name}");
        assert_eq!(tree.nodes().iter().any(|n| n.role == Role::Log), shown != Some(Mode::Draft), "{name}");
        assert!(tree.nodes().iter().any(|n| n.region == Some(look::BOX)), "{name}");
        assert_eq!(tree.nodes().iter().any(|n| n.region == Some(look::WORKING)), shown == Some(Mode::Draft), "{name}");
        let open = shown == Some(Mode::Split) || shown == Some(Mode::Draft);
        assert_eq!(tree.nodes().iter().any(|n| n.role == Role::Code), draft && open, "{name}");
        assert!(!tree.nodes().iter().any(|n| n.role == Role::Drawing), "{name}: no pane drawing");
        if draft && open {
            assert!(
                tree.nodes()
                    .iter()
                    .any(|n| n.styles.as_slice() == [look::NAME] && f::text(tree, n).as_ref() == b"migration.md"),
                "{name}"
            );
            assert!(
                tree.nodes()
                    .iter()
                    .any(|n| n.styles.as_slice() == [look::SIGNAL] && f::text(tree, n).as_ref() == b"  new"),
                "{name}: mark"
            );
            assert_eq!(
                tree.nodes().iter().any(|n| n.role == Role::Heading { level: 3 } && f::text(tree, n).as_ref() == b"A"),
                shown == Some(Mode::Draft),
                "{name}: half starts at new"
            );
        }
        if writing && open {
            assert!(tree.nodes().iter().any(|n| f::text(tree, n).as_ref() == b"untitled.md"), "{name}");
            assert!(
                tree.nodes()
                    .iter()
                    .any(|n| f::text(tree, n).as_ref() == b"The draft appears here as you write it together."),
                "{name}"
            );
        }
        // Changing the root alone cannot change a key decoded against the last tree.
        chat_event(&mut root, Event::Act { action: d::Action::Pages(d::pages::Act::Mode { mode: Mode::Chat }) });
        assert_eq!(crate::pane_key(&view), event, "{name}: last tree");
        crate::build(&mut view, &tui, &signed_out, f::NOW, &mut Queue::uncapped());
        assert_eq!(crate::pane_key(&view), None, "{name}: tree replaced");
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test checks the conversation on the built tree")]
fn a_design_session_is_just_a_chat() {
    use d::pages::chat::document::Mode;
    let mut root = root(&Input { session: true, draft: true, ..Input::empty() });
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Size { columns: 110 });
    let mut view = f::view();
    assert_eq!(root.pages().chat().unwrap().mode, Mode::Chat);
    chat_event(&mut root, Event::Act { action: d::Action::Pages(d::pages::Act::Mode { mode: Mode::Split }) });
    f::build(&mut view, &tui, &root);
    assert_eq!(crate::pane_key(&view), None);
    assert_eq!(view.pane_mode(), None);
    assert!(view.tree().nodes().iter().any(|node| node.role == Role::Log));
    let quiet = f::text(view.tree(), f::bottom_halves(view.tree()).0);
    assert!(skein_lib::bytes::find(&quiet, b"drafter").is_none());
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the tree's drawing and code roles are counted")]
fn drawings_stay_in_the_conversation_not_the_pane() {
    use d::pages::chat::document::Mode;
    // Each fixture has one closed fence in each of the conversation and document.
    const FENCES: usize = 1;
    let mut view = view();
    let foot_root = f::live(Some(f::me(&[b"Hello"]))).0;
    for body in [
        b"```mermaid\nflowchart LR\nA --> B\n```\n".as_slice(),
        b"``` mermaid\nflowchart LR\nA --> B\n```\n".as_slice(),
    ] {
        let mut root = root(&Input { draft: true, body: Some(body), ..Input::empty() });
        for (mode, drawings, code) in [(Mode::Chat, FENCES, 0), (Mode::Split, FENCES, FENCES), (Mode::Draft, 0, FENCES)]
        {
            chat_event(&mut root, Event::Act { action: d::Action::Pages(d::pages::Act::Mode { mode }) });
            let mut tui = Tui::new(f::ADDRESS);
            tui.step(Told::Size { columns: 80 });
            let mut part = chat::read(&root, &tui, view.words(), f::NOW, &[]);
            part.entries = f::conversation::transcript(Box::new([Entry::Agent { words: body.into(), growing: false }]));
            draw_into(&mut view, &foot_root, part, None, 80, REQUEST);
            let tree = view.tree();
            assert_eq!(tree.nodes().iter().filter(|n| n.role == Role::Drawing).count(), drawings, "{mode:?}");
            assert_eq!(tree.nodes().iter().filter(|n| n.role == Role::Code).count(), code, "{mode:?}");
        }
    }
}

#[test]
#[expect(clippy::disallowed_macros, clippy::disallowed_types, reason = "write rows format tool outcomes")]
fn pane_writes_select_successful_writes_to_its_note() {
    use d::pages::chat::document::NoteChange::First;
    for (name, tool, failed, note, person, want) in [
        ("note", b"note".as_slice(), false, 1_u64, false, vec![First { lines: 7 }]),
        ("document", b"document".as_slice(), false, 1_u64, false, vec![First { lines: 7 }]),
        ("failed", b"note".as_slice(), true, 1, false, vec![]),
        ("other note", b"note".as_slice(), false, 2, false, vec![]),
        ("before person", b"note".as_slice(), false, 1, true, vec![]),
        ("not a writer", b"read".as_slice(), false, 1, false, vec![]),
    ] {
        let outcome = format!("Note {note} revision 1 written · 7 lines");
        let mut rows = vec![turn(&[note_call(tool, outcome.as_bytes(), failed)])];
        if person {
            let mut said = words(c::Requester::Person(73), b"Next turn");
            said.source.position = 2;
            rows.push(said);
        }
        let root = root(&Input { draft: true, rows: rows.into_boxed_slice(), ..Input::empty() });
        assert_eq!(view::pane::writes(root.pages().chat().unwrap()).as_ref(), want, "{name}");
    }
}

#[test]
fn pane_writes_follow_the_latest_persons_turn() {
    use d::pages::chat::document::NoteChange::Later;
    let mut before = turn(&[note_call(b"note", "Note 1 revision 1 written · 7 lines".as_bytes(), false)]);
    before.source.position = 1;
    let mut said = words(c::Requester::Person(73), b"Update B");
    said.source.position = 2;
    let mut after = turn(&[
        note_call(b"note", "Note 1 revision 2 written · +1 −1 · line 7".as_bytes(), false),
        note_call(b"document", "Note 1 revision 3 written · +2 −1 · line 1\nSaved".as_bytes(), false),
    ]);
    after.source.position = 3;
    after.decoded.as_mut().unwrap().name.number = 2;
    after.source.line = c::Activity::Turn { reply: 2, attempt: ATTEMPT, turn: 2, read: None };
    let root = root(&Input { draft: true, rows: Box::new([before, said, after]), ..Input::empty() });
    assert_eq!(
        view::pane::writes(root.pages().chat().unwrap()).as_ref(),
        [Later { added: 1, removed: 1, first: 7 }, Later { added: 2, removed: 1, first: 1 }]
    );
}

const PANE_BODY: &[u8] = b"# Raft to vsr\n\nReplace raft with vsr in cowsql.\n\n## 4. Snapshots and state transfer\n\n4.1 cowsql keeps its WAL page format; vsr's checkpoint is the host's.\n\n- 4.2 A witness keeps the log and never a checkpoint.\n\n## 5. What changes for users\n\n5.1 Nothing in the SQL API.\n";
const PANE_REQUEST: &[u8] = b"Snapshots: can vsr's state transfer carry cowsql's WAL pages?";
const PANE_ANSWER: &[u8] = b"Mostly. vsr's checkpoint is the host's to make, so cowsql keeps its page format. I've written it as 4.1 and 4.2, beside.";
const PANE_QUESTION: &[u8] = b"One point is yours. While a cluster moves, run raft and vsr side by side, or move it at once?\n\n1. Move it at once: no mixed state\n2. Side by side, raft the fallback\n3. Tell me something else";

fn pane_golden(mode: d::pages::chat::document::Mode, columns: u16, linked: bool) -> crate::View {
    let mut task = task();
    task.chip.title = c::DocumentText::complete(text(b"Raft to vsr"));
    let mut root = root(&Input {
        task: Some(Box::new(task)),
        asking: true,
        draft: true,
        body: Some(PANE_BODY),
        draft_title: Some(b"Raft to vsr"),
        goal: Some(linked),
        rows: Box::new([turn(&[note_call(
            b"document",
            "Note 1 revision 2 written · +1 −1 · line 7".as_bytes(),
            false,
        )])]),
        ..Input::empty()
    });
    chat_event(&mut root, Event::Act { action: d::Action::Pages(d::pages::Act::Mode { mode }) });
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Size { columns });
    let mut part = chat::read(&root, &tui, &f::words(), f::NOW, &[]);
    part.entries = f::conversation::transcript(Box::new([
        Entry::Said(PANE_REQUEST.into()),
        Entry::Agent { words: PANE_ANSWER.into(), growing: false },
        Entry::Run(shared::RunLine {
            name: b"Read 6 files in vsr, 4 in cowsql".as_slice().into(),
            counts: Box::new([shared::RunCount { from: 5, to: 6 }, shared::RunCount { from: 21, to: 22 }]),
            description: Some(b"41 s".as_slice().into()),
            failed: 0,
            running: false,
            call: None,
            began: None,
            calls: Box::default(),
        }),
        Entry::Agent { words: PANE_QUESTION.into(), growing: false },
    ]));
    let mut foot = foot::read(&root, &tui, &f::words(), f::NOW);
    foot.project = Some(b"cowsql".as_slice().into());
    foot.closed = Some("Opus 5.5 · xhigh".as_bytes().into());
    let composer = foot.composer.as_mut().unwrap();
    composer.value = b"1".as_slice().into();
    composer.focus = 1;
    let mut view = view();
    view::signed(&mut view, &view::Signed { body: view::Body::Chat(part), foot }, &root, &mut Queue::uncapped());
    view
}

#[test]
fn pane_headings_keep_their_bold_paint_under_the_new_mark() {
    use d::pages::chat::document::Mode;
    use skein_ui_screen::{Focus, Frame, Paint, Size, render};
    let size = Size { columns: 80, rows: 24 };
    let bold = Paint { bold: true, ..Paint::NONE };
    let marked = "4. Snapshots and state transfer";
    for mode in [Mode::Split, Mode::Draft] {
        let view = pane_golden(mode, size.columns, false);
        for scheme in [Scheme::Dark, Scheme::Light] {
            let theme = crate::theme(scheme, None);
            let [_, _, _, _, (_, accent), ..] = crate::theme::palette(scheme);
            let signal = Paint { fore: Some(accent), ..bold };
            let mut frame = Frame::new(size);
            render(view.tree(), &theme, size, &mut Focus::default(), &mut frame);
            let printed = frame.text();
            for heading in ["Raft to vsr", marked, "5. What changes for users"] {
                if mode == Mode::Split && heading == "Raft to vsr" {
                    continue;
                }
                let (row, line) = frame_row(&printed, heading);
                let (start, words) = match line.split_once("│ ") {
                    Some((before, words)) => (before.chars().count() + 2, words),
                    None => (0, line),
                };
                assert_eq!(words.strip_prefix(heading), Some(if heading == marked { "  new" } else { "" }));
                assert_paint(&frame, row, start, heading, bold);
                if heading == marked {
                    assert_paint(&frame, row, start + marked.len(), "  new", signal);
                }
            }
        }
    }
}

fn draft_view(body: &'static [u8]) -> crate::View {
    use d::pages::chat::document::Mode;
    let mut root = root(&Input { asking: true, draft: true, body: Some(body), ..Input::empty() });
    chat_event(&mut root, Event::Act { action: d::Action::Pages(d::pages::Act::Mode { mode: Mode::Draft }) });
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Size { columns: MARKDOWN_FRAME.columns });
    let mut view = view();
    crate::build(&mut view, &tui, &root, f::NOW, &mut Queue::uncapped());
    view
}

#[test]
fn document_inline_markdown_keeps_its_paint_in_the_pane() {
    use skein_ui_screen::{Focus, Frame, render};
    let size = MARKDOWN_FRAME;
    let view = draft_view(INLINE_MARKDOWN);
    for scheme in [Scheme::Dark, Scheme::Light] {
        let theme = inline_theme(scheme);
        let mut frame = Frame::new(size);
        render(view.tree(), &theme, size, &mut Focus::default(), &mut frame);
        let printed = frame.text();
        let (row, line) = frame_row(&printed, "Who's asking");
        assert_eq!(line, "Who's asking: still active.");
        assert_inline_paint(&frame, row, 0, theme.base);
    }
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the golden rows embed the painted frames")]
fn the_document_panes_markdown_is_its_goldens() {
    const BODY: &[u8] = b"# Cache key\n\nRead `RUSTFLAGS` as in the [cache doc](https://example.org/cache).\n\n\
                         ```rust\nlet flags = \"-C debuginfo=1\";\n```\n";
    markdown_goldens(
        &draft_view(BODY),
        [
            ("chat-pane-markdown-80x24-dark", Scheme::Dark, include_bytes!("golden/chat-pane-markdown-80x24-dark.txt")),
            (
                "chat-pane-markdown-80x24-light",
                Scheme::Light,
                include_bytes!("golden/chat-pane-markdown-80x24-light.txt"),
            ),
        ],
    );
}

#[expect(
    clippy::disallowed_macros,
    clippy::too_many_lines,
    reason = "the rows embed both sizes, themes, pane states and a linked goal"
)]
fn pane_goldens() {
    use d::pages::chat::document::Mode;
    use skein_ui_screen::{Focus, Size};
    let rows = [
        (
            "chat-pane-folded-80x24-dark",
            Mode::Chat,
            Size { columns: 80, rows: 24 },
            Scheme::Dark,
            false,
            include_bytes!("golden/chat-pane-folded-80x24-dark.txt").as_slice(),
        ),
        (
            "chat-pane-folded-80x24-light",
            Mode::Chat,
            Size { columns: 80, rows: 24 },
            Scheme::Light,
            false,
            include_bytes!("golden/chat-pane-folded-80x24-light.txt").as_slice(),
        ),
        (
            "chat-pane-folded-110x32-dark",
            Mode::Chat,
            Size { columns: 110, rows: 32 },
            Scheme::Dark,
            false,
            include_bytes!("golden/chat-pane-folded-110x32-dark.txt").as_slice(),
        ),
        (
            "chat-pane-folded-110x32-light",
            Mode::Chat,
            Size { columns: 110, rows: 32 },
            Scheme::Light,
            false,
            include_bytes!("golden/chat-pane-folded-110x32-light.txt").as_slice(),
        ),
        (
            "chat-pane-half-80x24-dark",
            Mode::Split,
            Size { columns: 80, rows: 24 },
            Scheme::Dark,
            false,
            include_bytes!("golden/chat-pane-half-80x24-dark.txt").as_slice(),
        ),
        (
            "chat-pane-half-80x24-light",
            Mode::Split,
            Size { columns: 80, rows: 24 },
            Scheme::Light,
            false,
            include_bytes!("golden/chat-pane-half-80x24-light.txt").as_slice(),
        ),
        (
            "chat-pane-half-110x32-dark",
            Mode::Split,
            Size { columns: 110, rows: 32 },
            Scheme::Dark,
            false,
            include_bytes!("golden/chat-pane-half-110x32-dark.txt").as_slice(),
        ),
        (
            "chat-pane-half-110x32-light",
            Mode::Split,
            Size { columns: 110, rows: 32 },
            Scheme::Light,
            false,
            include_bytes!("golden/chat-pane-half-110x32-light.txt").as_slice(),
        ),
        (
            "chat-pane-all-80x24-dark",
            Mode::Draft,
            Size { columns: 80, rows: 24 },
            Scheme::Dark,
            false,
            include_bytes!("golden/chat-pane-all-80x24-dark.txt").as_slice(),
        ),
        (
            "chat-pane-all-80x24-light",
            Mode::Draft,
            Size { columns: 80, rows: 24 },
            Scheme::Light,
            false,
            include_bytes!("golden/chat-pane-all-80x24-light.txt").as_slice(),
        ),
        (
            "chat-pane-all-110x32-dark",
            Mode::Draft,
            Size { columns: 110, rows: 32 },
            Scheme::Dark,
            false,
            include_bytes!("golden/chat-pane-all-110x32-dark.txt").as_slice(),
        ),
        (
            "chat-pane-all-110x32-light",
            Mode::Draft,
            Size { columns: 110, rows: 32 },
            Scheme::Light,
            false,
            include_bytes!("golden/chat-pane-all-110x32-light.txt").as_slice(),
        ),
        (
            "chat-pane-goal-110x32-dark",
            Mode::Split,
            Size { columns: 110, rows: 32 },
            Scheme::Dark,
            true,
            include_bytes!("golden/chat-pane-goal-110x32-dark.txt").as_slice(),
        ),
    ];
    let mut views = List::uncapped();
    for (_, mode, size, _, linked, _) in &rows {
        views.push(pane_golden(*mode, size.columns, *linked)).unwrap();
    }
    let mut checks = List::uncapped();
    for ((name, _, size, scheme, _, want), view) in rows.iter().zip(&views) {
        checks
            .push(goldens::Golden {
                name,
                tree: view.tree(),
                scheme: *scheme,
                size: *size,
                background: Some(crate::theme::palette(*scheme)[0].1),
                focus: Focus::default(),
                want,
            })
            .unwrap();
    }
    goldens::check(checks.as_slice());
}

pub(super) fn prompt_pin_views(columns: u16) -> (crate::View, crate::View) {
    const FIRST_ANSWER: &[u8] = b"The report has three new columns.\n\n\
        The first is the order number.\n\n\
        The second is the customer name.\n\n\
        The third is the date the order shipped.\n\n\
        An order can have no ship date yet.\n\n\
        Those orders still appear in the report.\n\n\
        The report lists them as pending.\n\n\
        You can sort the new columns.\n\n\
        The filters remain where they were.\n\n\
        The date filter now includes today.\n\n\
        The report still opens on the same tab.\n\n\
        Look for Export above the results.\n\n\
        It saves the report as a CSV.\n\n\
        The file uses the report's headings.\n\n\
        It can be opened in a spreadsheet.\n\n\
        That is what landed overnight.";
    const PROMPT: &[u8] = b"Can you show how those changes affect the report, including what happens when I export a long list of results from the report page?\nPlease use an example.";
    const SECOND_ANSWER: &[u8] = b"Here is how an export works.\n\n\
        Open the report and choose this week.\n\n\
        Suppose there are 150 results.\n\n\
        The page only shows the first 25.\n\n\
        Sort by order number.\n\n\
        Select Export without changing pages.\n\n\
        The CSV uses the same filter.\n\n\
        The export keeps the report's sort order.\n\n\
        It starts with the column names.\n\n\
        Then it writes one line for each order.\n\n\
        A pending order has an empty ship date.\n\n\
        A comma in a customer name is quoted.\n\n\
        Results beyond the first page still count.\n\n\
        There are 150 data lines in the file.\n\n\
        The highest order number is last.\n\n\
        The final row is still included in the exported file.";
    let mut root = root(&Input {
        asking: true,
        draft: true,
        body: Some(b"# Report export\n\nKeep all rows in the order shown on the report.\n"),
        draft_title: Some(b"Report export"),
        rows: Box::new([
            turn(&[c::Block::Text(text(FIRST_ANSWER))]),
            timed_words(2, 0, PROMPT),
            timed_reply(3, 0, 2, &[c::Block::Text(text(SECOND_ANSWER))]),
        ]),
        ..Input::empty()
    });
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Size { columns });
    let mut folded = view();
    crate::build(&mut folded, &tui, &root, f::NOW, &mut Queue::uncapped());
    chat_event(
        &mut root,
        Event::Act { action: d::Action::Pages(d::pages::Act::Mode { mode: d::pages::chat::document::Mode::Split }) },
    );
    let mut half = view();
    crate::build(&mut half, &tui, &root, f::NOW, &mut Queue::uncapped());
    (folded, half)
}

// The current call comes after the two committed checks, and begins at an even period.
const RUN_BEGAN: Wall = Wall::from_nanos(Duration::from_secs(12).as_nanos());
const LIVE_TASK: &[u8] = br#"{"address":"task 19177 activity"}"#;
// The two tasks already read before the live call, and the six in the ended example.
const EARLIER_TASKS: [u64; 2] = [19175, 19176];
const ENDED_TASKS: [u64; 6] = [19172, 19173, 19174, 19175, 19176, 19177];
const RUN_FRAME: skein_ui_screen::Size = skein_ui_screen::Size { columns: 150, rows: 39 };
const RUN_NAME: &str = "Listing goals, reading 3 tasks…";
const CALL_ROW: &str = "  └  task 19177 activity";

fn goals_run(tasks: &[u64]) -> Box<[c::Block]> {
    let mut calls = List::uncapped();
    calls.push(call(1, b"see", br#"{"address":"goals"}"#, false)).unwrap();
    for (index, task) in tasks.iter().enumerate() {
        let task = skein_lib::Decimal::of(*task);
        let address = skein_lib::bytes::concat(&[br#"{"address":"task "#, task.as_bytes(), br#""}"#]);
        calls.push(call(u64::try_from(index).unwrap().checked_add(2).unwrap(), b"see", &address, false)).unwrap();
    }
    calls.into_boxed()
}
fn live_run(current: jig_client_protocol_wire::CurrentCall) -> Domain {
    let mut task = task();
    task.made = RUN_BEGAN;
    root(&Input {
        working: true,
        task: Some(Box::new(task)),
        rows: Box::new([turn(&goals_run(&EARLIER_TASKS))]),
        current: Some(current),
        ..Input::empty()
    })
}
fn ended_run(calls: &[c::Block]) -> Domain {
    root(&Input { rows: f::ended_rows(calls), ..Input::empty() })
}
fn run_tui() -> Tui {
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Size { columns: RUN_FRAME.columns });
    tui
}
fn run_frame(view: &mut crate::View, tui: &Tui, root: &Domain, wall: Wall) -> skein_ui_screen::Frame {
    run_frame_at(view, tui, root, wall, RUN_FRAME)
}
fn run_frame_at(
    view: &mut crate::View,
    tui: &Tui,
    root: &Domain,
    wall: Wall,
    size: skein_ui_screen::Size,
) -> skein_ui_screen::Frame {
    let mut frame = skein_ui_screen::Frame::new(size);
    crate::build(view, tui, root, wall, &mut Queue::uncapped());
    let theme = crate::theme(Scheme::Dark, Some(crate::theme::palette(Scheme::Dark)[0].1));
    let mut focus = skein_ui_screen::Focus { follow: true, ..skein_ui_screen::Focus::default() };
    skein_ui_screen::render(view.tree(), &theme, size, &mut focus, &mut frame);
    frame
}
#[expect(clippy::disallowed_methods, reason = "the frame's validated text is compared a row at a time")]
fn frame_row<'a>(frame: &'a [u8], contains: &str) -> (u16, &'a str) {
    for (row, words) in core::str::from_utf8(frame).unwrap().lines().enumerate() {
        if words.contains(contains) {
            return (u16::try_from(row).unwrap(), words);
        }
    }
    unreachable!("row is absent: {contains}");
}
fn wall_ms(millis: u64) -> Wall {
    Wall::from_nanos(Duration::from_millis(millis).as_nanos())
}

// A non-integral start distinguishes the row's second boundaries from the wall's.
const SAID_MS: u64 = 10_400;
const ENDED_MS: u64 = SAID_MS + 65_000;
const WORKING_AT_MS: u64 = SAID_MS + 23_400;
const WORKING_ROW: &str = "✶ Working · 23 s · Esc stops it";
const GROWING_REPLY: &[u8] = b"Here is my reply.";
const REQUEST_MS: u64 = 400;

fn working_task() -> c::Task {
    let mut task = task();
    task.made = wall_ms(REQUEST_MS);
    task.acts = List::from_boxed(Box::new([
        c::Offered { act: c::ActKind::Stop, admission: c::Admission::Allowed, effect: None },
        c::Offered { act: c::ActKind::Message, admission: c::Admission::Allowed, effect: None },
    ]));
    task
}

fn working_rows(ended: bool) -> Box<[c::DecodedActivityLine]> {
    let said = timed_words(1, SAID_MS, b"Time this reply.\nOne\nTwo\nThree\nFour\nFive\nSix\nSeven\nEight");
    if ended { Box::new([said, timed_end(2, ENDED_MS, ATTEMPT, c::RunEnd::Finished)]) } else { Box::new([said]) }
}

fn timed_words(position: u64, millis: u64, bytes: &[u8]) -> c::DecodedActivityLine {
    const PERSON: c::Requester = c::Requester::Person(73);
    let mut said = line(
        position,
        c::Activity::Words { message: position, by: PERSON, kind: c::MessageKind::Words, words: text(bytes) },
    );
    said.source.at = wall_ms(millis);
    said
}

fn timed_reply(position: u64, millis: u64, number: u32, blocks: &[c::Block]) -> c::DecodedActivityLine {
    let mut reply = turn(blocks);
    reply.source.position = position;
    reply.source.at = wall_ms(millis);
    reply.source.line = c::Activity::Turn { reply: position, attempt: ATTEMPT, turn: number, read: None };
    let archive = reply.decoded.as_mut().unwrap();
    archive.name.number = number;
    archive.at = reply.source.at;
    reply
}

fn run_end(position: u64, millis: u64) -> c::DecodedActivityLine {
    timed_end(position, millis, ATTEMPT, c::RunEnd::Parked)
}

fn timed_end(position: u64, millis: u64, attempt: u64, end: c::RunEnd) -> c::DecodedActivityLine {
    timed_end_with_facts(position, millis, attempt, end, None, &[])
}

fn timed_end_with_facts(
    position: u64,
    millis: u64,
    attempt: u64,
    end: c::RunEnd,
    bound: Option<c::RunBound>,
    descriptions: &[&[u8]],
) -> c::DecodedActivityLine {
    let mut cut = List::with_capacity(u32::try_from(descriptions.len()).unwrap());
    for description in descriptions {
        cut.push(text(description)).unwrap();
    }
    let mut end = line(position, c::Activity::RunEnded { attempt, end, spent: 0, bound, cut });
    end.source.at = wall_ms(millis);
    end
}

fn timed_begin(position: u64, millis: u64, attempt: u64) -> c::DecodedActivityLine {
    let mut began =
        line(position, c::Activity::RunBegan { attempt, why: c::RunWhy::Ready, resumed: false, fresh: None });
    began.source.at = wall_ms(millis);
    began
}

fn active_at_words() -> Domain {
    root(&Input { working: true, task: Some(Box::new(working_task())), rows: working_rows(false), ..Input::empty() })
}

#[expect(clippy::disallowed_methods, reason = "the frame's validated text is compared a row at a time")]
fn foot_rows(frame: &[u8]) -> (&str, &str, &str) {
    let printed = core::str::from_utf8(frame).unwrap();
    let rule =
        printed.lines().find(|line| line.starts_with('─') && line.ends_with(" ──")).expect("the box's titled rule");
    let (body, _foot) = printed.split_once(rule).unwrap();
    let (head, row) = body.strip_suffix('\n').unwrap().rsplit_once('\n').unwrap();
    let (body, blank) = head.rsplit_once('\n').unwrap();
    (body, blank, row)
}

#[test]
fn completed_turn_shows_its_time_below_the_reply() {
    // 20:18 UTC is 22:18 at the view's two-hour offset.
    const END_MS: u64 = 73_080_000;
    const EXPECTED: &str = "Worked for 18 s · 22:18";
    let root = root(&Input {
        rows: Box::new([
            timed_words(1, END_MS - 18_000, b"What landed?"),
            timed_reply(2, END_MS, 1, &[c::Block::Text(text(b"Three changes landed."))]),
            run_end(3, END_MS),
        ]),
        ..Input::empty()
    });
    let mut shared = f::words().view().clone();
    shared.set_zone_minutes(120);
    let mut view = f::view_of(crate::words::Words::english(shared, &f::limits()).unwrap());
    let frame = run_frame(&mut view, &run_tui(), &root, wall_ms(END_MS + 300_000)).text();
    let (reply, _) = frame_row(&frame, "✦ Three changes landed.");
    assert_eq!(frame_row(&frame, EXPECTED), (reply + 2, EXPECTED));
    assert_eq!(foot_rows(&frame).2, "");
    assert_eq!(f::find(view.tree(), Role::Paragraph, EXPECTED.as_bytes()).styles.as_slice(), &[look::HINT]);
    assert_eq!(view.tick(), None);
}

#[test]
fn two_turns_keep_their_own_times_with_calls_open() {
    const NEXT_SAID_MS: u64 = 120_000;
    const NEXT_END_MS: u64 = NEXT_SAID_MS + 125_000;
    let mut root = root(&Input {
        task: Some(Box::new(working_task())),
        rows: Box::new([
            timed_words(1, SAID_MS, b"What landed?"),
            timed_reply(2, 20_000, 1, &[c::Block::Text(text(b"Three changes landed."))]),
            run_end(3, ENDED_MS),
            timed_words(4, NEXT_SAID_MS, b"Which needs me?"),
            timed_reply(
                5,
                NEXT_END_MS,
                2,
                &[
                    call(1, b"see", br#"{"address":"change 2"}"#, false),
                    c::Block::Text(text(b"The second change needs you.")),
                ],
            ),
            run_end(6, NEXT_END_MS),
        ]),
        ..Input::empty()
    });
    send_again(&mut root);
    let mut tui = run_tui();
    let mut view = view();
    for (state, call_row) in [("folded", "▸ Read change 2"), ("open", "▸ see change 2")] {
        let frame = run_frame(&mut view, &tui, &root, wall_ms(NEXT_END_MS)).text();
        let (body, _, row) = foot_rows(&frame);
        assert_eq!(row, "", "{state}");
        assert!(body.contains("✦ Three changes landed.\n\nWorked for 1 min · 00:01\n\n❯ Which needs me?"), "{body}");
        let Some((calls, after)) = body.split_once(call_row) else { panic!("{state}: {body}") };
        assert!(calls.contains("❯ Which needs me?"), "{body}");
        assert!(after.contains("✦ The second change needs you.\n\nWorked for 2 min · 00:04\n\n❯ Again"), "{body}");
        assert_eq!(body.matches("Worked for").count(), 2, "{body}");
        tui.step(Told::Calls);
    }
}

#[test]
fn first_turn_uses_the_chat_requests_time() {
    const MADE_MS: u64 = 120_000;
    const END_MS: u64 = MADE_MS + 18_000;
    let mut chat = working_task();
    chat.made = wall_ms(MADE_MS);
    let root = root(&Input {
        task: Some(Box::new(chat)),
        rows: Box::new([
            timed_reply(1, END_MS, 1, &[c::Block::Text(text(b"Three changes landed."))]),
            run_end(2, END_MS),
        ]),
        ..Input::empty()
    });
    let frame = run_frame(&mut view(), &run_tui(), &root, wall_ms(END_MS)).text();
    assert!(
        foot_rows(&frame).0.contains("❯ What landed overnight?\n\n✦ Three changes landed.\n\nWorked for 18 s · 00:02")
    );
}

#[test]
fn a_delegate_wake_uses_its_recorded_run_beginning() {
    const BEGIN_MS: u64 = 120_000;
    const END_MS: u64 = BEGIN_MS + 18_000;
    const NEXT_ATTEMPT: u64 = ATTEMPT + 1;
    let root = root(&Input {
        rows: Box::new([
            timed_words(1, SAID_MS, b"Ask a delegate."),
            timed_end(2, ENDED_MS, ATTEMPT, c::RunEnd::Finished),
            timed_begin(3, BEGIN_MS, NEXT_ATTEMPT),
            timed_end(4, END_MS, NEXT_ATTEMPT, c::RunEnd::Finished),
        ]),
        ..Input::empty()
    });
    let frame = run_frame(&mut view(), &run_tui(), &root, wall_ms(END_MS)).text();
    assert!(foot_rows(&frame).0.contains("Worked for 1 min · 00:01\n\nWorked for 18 s · 00:02"));
}

#[test]
fn a_run_end_without_its_start_adds_no_line() {
    // A prior run end fences the task's request, and the window also lacks the chat's start.
    let root =
        root(&Input { rows: Box::new([run_end(2, ENDED_MS), run_end(3, ENDED_MS)]), older: true, ..Input::empty() });
    let frame = run_frame(&mut view(), &run_tui(), &root, wall_ms(ENDED_MS)).text();
    assert!(!foot_rows(&frame).0.contains("Worked for"));
}

const PARKED: &str = "⏸ Stopped without replying. Send anything to carry on.";
const CARRY_ON: &str = "❯ Send anything to carry on, or ← to leave.";
const CUT_COMMAND: &[u8] = b"Run the brief's exit tests";

fn parked_mid_work(working: bool, cut: &[&[u8]]) -> Domain {
    let mut chat = task();
    chat.chip.title = c::DocumentText::complete(text(b"ways description"));
    root(&Input {
        task: Some(Box::new(chat)),
        working,
        rows: Box::new([
            timed_words(1, SAID_MS, b"Only your own fixture."),
            timed_reply(
                2,
                WORKING_AT_MS,
                1,
                &[
                    c::Block::Text(text(
                        b"Only my own fixture. I'll make it neutral so nobody reads it as the project's wording:",
                    )),
                    call(1, b"Edit", b"{}", false),
                ],
            ),
            timed_reply(3, ENDED_MS, 2, &[call(2, b"wait", b"{}", false)]),
            timed_end_with_facts(4, ENDED_MS, ATTEMPT, c::RunEnd::Parked, None, cut),
        ]),
        ..Input::empty()
    })
}

#[test]
fn parking_mid_work_draws_the_end_after_calls() {
    let root = parked_mid_work(false, &[]);
    let mut view = view();
    let shown = run_frame(&mut view, &run_tui(), &root, wall_ms(ENDED_MS)).text();
    let (body, ..) = foot_rows(&shown);
    let (work, ending) = body.split_once(PARKED).unwrap();
    assert!(work.ends_with("▸ Edited 1 file, waited  1 min\n\n"), "{body}");
    assert!(ending.trim_end().is_empty(), "{body}");
    assert!(!work.contains("Worked for"), "{body}");
    assert_eq!(f::find(view.tree(), Role::Paragraph, PARKED.as_bytes()).styles.as_slice(), &[look::HINT]);
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the frame embeds its generated golden")]
fn a_chat_parked_mid_work_is_its_golden() {
    const SIZE: skein_ui_screen::Size = skein_ui_screen::Size { columns: 100, rows: 24 };
    let root = parked_mid_work(false, &[CUT_COMMAND]);
    let mut view = view();
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Size { columns: SIZE.columns });
    crate::build(&mut view, &tui, &root, wall_ms(ENDED_MS), &mut Queue::uncapped());
    goldens::check(&[goldens::Golden {
        name: "chat-parked-mid-work-100x24-dark",
        tree: view.tree(),
        scheme: Scheme::Dark,
        size: SIZE,
        background: None,
        focus: skein_ui_screen::Focus { follow: true, ..skein_ui_screen::Focus::default() },
        want: include_bytes!("golden/chat-parked-mid-work-100x24-dark.txt"),
    }]);
}

#[test]
fn the_box_prompts_to_carry_on_until_work_restarts() {
    for (working, expected) in [(false, CARRY_ON), (true, "❯ Reply, or ← to leave.")] {
        let root = parked_mid_work(working, &[]);
        let shown = run_frame(&mut view(), &run_tui(), &root, wall_ms(ENDED_MS)).text();
        assert_eq!(frame_row(&shown, "or ← to leave.").1, expected);
    }
}

fn assert_run_end_line(root: &Domain, expected: &[u8]) {
    let mut view = view();
    crate::build(&mut view, &run_tui(), root, wall_ms(ENDED_MS), &mut Queue::uncapped());
    let line = f::find(view.tree(), Role::Paragraph, expected);
    assert_eq!(line.styles.as_slice(), &[look::HINT]);
}

#[test]
fn a_silent_park_names_the_commands_it_cut_short() {
    // ActivityRunEnded.cut and its item ceiling (jig/docs/design/protocol/client/wire.md, 1).
    const CUT_MAX: usize = 16;
    const DESCRIPTION_MAX: usize = 256;
    let full_words = [b'x'; DESCRIPTION_MAX];
    let full_cut = [full_words.as_slice(); CUT_MAX];
    let full_line = skein_lib::bytes::concat(&[
        "⏸ Stopped without replying, and its commands \"".as_bytes(),
        &full_words,
        b"\" and 15 more were cut short. Send anything to carry on.",
    ]);
    let named_more = "⏸ Stopped without replying, and its commands \"Run the brief's exit tests\" and 1 more were cut short. Send anything to carry on.";
    for (descriptions, expected) in [
        ([CUT_COMMAND, b"Check the fixture"].as_slice(), named_more.as_bytes()),
        (&[b"", CUT_COMMAND], named_more.as_bytes()),
        (
            &[b""],
            "⏸ Stopped without replying, and a command it started was cut short. Send anything to carry on.".as_bytes(),
        ),
        (
            &[b"", b""],
            "⏸ Stopped without replying, and 2 commands it started were cut short. Send anything to carry on."
                .as_bytes(),
        ),
        (&full_cut, full_line.as_ref()),
    ] {
        assert_run_end_line(&parked_mid_work(false, descriptions), expected);
    }
}

// The measured bounds in run-end.md, 1, plus the spend example's budget.
const ONE_HOUR: c::RunBound = c::RunBound::Time(Duration::from_secs(3_600));
const EIGHT_HOURS: c::RunBound = c::RunBound::Time(Duration::from_secs(8 * 3_600));
const FORTY_FIVE_MINUTES: c::RunBound = c::RunBound::Time(Duration::from_secs(45 * 60));
const TURN_LIMIT: c::RunBound = c::RunBound::Turns(64);
const SPEND_LIMIT: c::RunBound = c::RunBound::Spend(1_000_000);
const PAUSED_AT_AN_HOUR: &str = "⏸ Paused at its 1 hour limit. Its work is saved; send anything to carry on.";

fn bounded_chat(end: c::RunEnd, bound: c::RunBound, blocks: &[c::Block], cut: &[&[u8]]) -> Domain {
    root(&Input {
        rows: Box::new([
            timed_words(1, SAID_MS, b"What landed?"),
            timed_reply(2, ENDED_MS, 1, blocks),
            timed_end_with_facts(3, ENDED_MS, ATTEMPT, end, Some(bound), cut),
        ]),
        ..Input::empty()
    })
}

#[test]
fn a_bounded_end_names_what_ran_out() {
    let wait = [call(1, b"wait", b"{}", false)];
    for (end, bound, expected) in [
        (c::RunEnd::Parked, ONE_HOUR, PAUSED_AT_AN_HOUR),
        (
            c::RunEnd::Failed { class: c::HoldFailure::Run, invalid_reason: None, unreadable: None },
            TURN_LIMIT,
            "⏸ Paused at its 64 turn limit. Its work is saved; send anything to carry on.",
        ),
        (c::RunEnd::Parked, EIGHT_HOURS, "⏸ Paused at its 8 hour limit. Its work is saved; send anything to carry on."),
        (
            c::RunEnd::Parked,
            FORTY_FIVE_MINUTES,
            "⏸ Paused at its 45 minute limit. Its work is saved; send anything to carry on.",
        ),
        (c::RunEnd::Parked, SPEND_LIMIT, "⏸ Paused: its budget is spent. Its work is saved."),
    ] {
        assert_run_end_line(&bounded_chat(end, bound, &wait, &[CUT_COMMAND]), expected.as_bytes());
    }
}

#[test]
fn a_measured_bound_replaces_the_time_after_a_reply() {
    let root = bounded_chat(c::RunEnd::Parked, ONE_HOUR, &[c::Block::Text(text(b"Here is my reply."))], &[]);
    let frame = run_frame(&mut view(), &run_tui(), &root, wall_ms(ENDED_MS)).text();
    let (body, ..) = foot_rows(&frame);
    assert!(body.contains("✦ Here is my reply.\n\n⏸ Paused at its 1 hour limit."), "{body}");
    assert!(!body.contains("Worked for"), "{body}");
}

#[test]
fn the_composer_follows_a_bounds_invitation() {
    let reply = [c::Block::Text(text(b"Here is my reply."))];
    for (bound, expected) in [(ONE_HOUR, CARRY_ON), (SPEND_LIMIT, "❯ Reply, or ← to leave.")] {
        let root = bounded_chat(c::RunEnd::Parked, bound, &reply, &[]);
        let frame = run_frame(&mut view(), &run_tui(), &root, wall_ms(ENDED_MS)).text();
        assert_eq!(frame_row(&frame, "or ← to leave.").1, expected);
    }
}

#[test]
fn a_last_turn_with_reply_words_keeps_its_time() {
    let reply = c::Block::Text(text(b"Here is my reply."));
    // The conversation decoder keeps accepted finish words as assistant text, not a call.
    let finished = c::Block::Text(text(b"Here is the completed work."));
    let words_only = [reply.clone()];
    for blocks in [words_only.as_slice(), &[call(2, b"wait", b"{}", false), reply], &[finished]] {
        let root = root(&Input {
            rows: Box::new([
                timed_words(1, SAID_MS, b"What landed?"),
                timed_reply(2, ENDED_MS, 1, blocks),
                run_end(3, ENDED_MS),
            ]),
            ..Input::empty()
        });
        let part = chat::read(&root, &run_tui(), &f::words(), wall_ms(ENDED_MS), &[]);
        let Some(chat::TranscriptEntry { entry: Entry::Worked { .. }, .. }) = part.entries.last() else {
            unreachable!("reply did not keep its time: {:?}", part.entries);
        };
    }
}

#[test]
fn a_delivered_offer_keeps_its_time_after_waiting() {
    const DELIVER: u64 = 1;
    let root = root(&Input {
        rows: Box::new([
            timed_words(1, SAID_MS, b"Make me an offer."),
            timed_reply(2, WORKING_AT_MS, 1, &[
                call(DELIVER, b"deliver", b"{}", false),
                c::Block::Result {
                    call: DELIVER,
                    summary: text(b"delivered\nreceipt directory=0 text=offer 4, at a123; your checkout stays detached, as expected"),
                    failed: false,
                },
            ]),
            timed_reply(3, ENDED_MS, 2, &[call(2, b"wait", b"{}", false)]),
            run_end(4, ENDED_MS),
        ]),
        ..Input::empty()
    });
    let part = chat::read(&root, &run_tui(), &f::words(), wall_ms(ENDED_MS), &[]);
    let Some(chat::TranscriptEntry { entry: Entry::Worked { .. }, .. }) = part.entries.last() else {
        unreachable!("offer did not keep its time: {:?}", part.entries);
    };
}

#[test]
fn a_silent_delegate_wake_leaves_no_second_end_line() {
    const NEXT_ATTEMPT: u64 = ATTEMPT + 1;
    const BEGAN: u64 = 120_000;
    const END: u64 = 125_000;
    let root = root(&Input {
        rows: Box::new([
            timed_words(1, SAID_MS, b"Ask a delegate."),
            timed_reply(2, ENDED_MS, 1, &[c::Block::Text(text(b"I asked a delegate."))]),
            run_end(3, ENDED_MS),
            heard(4, DELEGATE, b"The records are checked."),
            timed_begin(5, BEGAN, NEXT_ATTEMPT),
            timed_end(6, END, NEXT_ATTEMPT, c::RunEnd::Parked),
        ]),
        ..Input::empty()
    });
    let part = chat::read(&root, &run_tui(), &f::words(), wall_ms(END), &[]);
    let [
        chat::TranscriptEntry { entry: Entry::Said(_), .. },
        chat::TranscriptEntry { entry: Entry::Said(_), .. },
        chat::TranscriptEntry { entry: Entry::Agent { .. }, .. },
        chat::TranscriptEntry { entry: Entry::Worked { .. }, .. },
    ] = part.entries.as_ref()
    else {
        unreachable!("a silent delegate wake added an end line: {:?}", part.entries);
    };
}

fn backing_off() -> c::Task {
    let mut retrying = task();
    retrying.chip.details.phase = c::ChipPhase::Active(c::RunStage::BackingOff { until: wall_ms(390_000) });
    retrying
}

fn refused_rows(tries: usize, next: bool) -> Box<[c::DecodedActivityLine]> {
    const MINUTE: u64 = 60_000;
    // The fourth end is at five minutes, and the fifth end and next start at six.
    const RUNS: [(u64, u64, u64); 5] = [
        (ATTEMPT, 0, MINUTE),
        (ATTEMPT + 1, 2 * MINUTE, 3 * MINUTE),
        (ATTEMPT + 2, 3 * MINUTE, 4 * MINUTE),
        (ATTEMPT + 3, 4 * MINUTE, 5 * MINUTE),
        (ATTEMPT + 4, 5 * MINUTE, 6 * MINUTE),
    ];
    let mut rows = List::uncapped();
    rows.push(timed_words(1, 0, b"I don't see your offer")).unwrap();
    for &(attempt, began, ended) in RUNS.get(..tries).unwrap() {
        let position = u64::from(rows.len()).checked_add(1).unwrap();
        rows.push(timed_begin(position, began, attempt)).unwrap();
        rows.push(timed_end(position.checked_add(1).unwrap(), ended, attempt, c::RunEnd::Refused)).unwrap();
        if attempt == ATTEMPT {
            // Another line between the ends makes the place of the folded line observable.
            rows.push(timed_words(4, ended, b"Still waiting for the offer.")).unwrap();
        }
    }
    if next {
        let position = u64::from(rows.len()).checked_add(1).unwrap();
        rows.push(timed_begin(position, 6 * MINUTE, ATTEMPT + 5)).unwrap();
    }
    rows.into_boxed()
}

#[test]
fn a_refusal_streak_updates_in_the_first_ends_place() {
    for (tries, next, task, expected, paint) in [
        (4, false, backing_off(), "⚠ Couldn't start its run · trying again (4 tries, 5 min)", look::WARN),
        (5, false, backing_off(), "⚠ Couldn't start its run · trying again (5 tries, 6 min)", look::WARN),
        (5, true, task(), "⚠ Couldn't start its run for 6 min", look::HINT),
    ] {
        let root = root(&Input {
            rows: refused_rows(tries, next),
            task: Some(Box::new(task)),
            working: true,
            ..Input::empty()
        });
        let mut view = view();
        let shown = run_frame(&mut view, &run_tui(), &root, wall_ms(360_000)).text();
        let part = chat::read(&root, &run_tui(), view.words(), wall_ms(360_000), &[]);
        let [
            chat::TranscriptEntry { entry: Entry::Said(_), .. },
            chat::TranscriptEntry { entry: Entry::Said(_), .. },
            chat::TranscriptEntry { entry: Entry::RunEnd(_), .. },
            chat::TranscriptEntry { entry: Entry::Said(_), .. },
        ] = part.entries.as_ref()
        else {
            unreachable!("refusal streak isn't one line at its first end: {:?}", part.entries);
        };
        let (row, line) = frame_row(&shown, "Couldn't start its run");
        assert_eq!(line, expected);
        assert!(row < frame_row(&shown, "Still waiting for the offer.").0);
        assert_eq!(f::find(view.tree(), Role::Paragraph, expected.as_bytes()).styles.as_slice(), &[paint]);
    }
}

#[test]
fn a_final_refusal_asks_only_open_chats_to_retry() {
    for (task, expected, placeholder) in [
        (task(), "⚠ Couldn't start its run, and stopped trying. Send anything to try again.", CARRY_ON),
        (cancelled_task(), "⚠ Couldn't start its run.", "❯ /new starts another chat, or ← to leave."),
    ] {
        let root = root(&Input {
            rows: Box::new([timed_begin(1, SAID_MS, ATTEMPT), timed_end(2, ENDED_MS, ATTEMPT, c::RunEnd::Refused)]),
            task: Some(Box::new(task)),
            ..Input::empty()
        });
        let shown = run_frame(&mut view(), &run_tui(), &root, wall_ms(ENDED_MS)).text();
        assert_eq!(frame_row(&shown, "Couldn't start its run").1, expected);
        assert_eq!(frame_row(&shown, "or ← to leave.").1, placeholder);
    }
}

#[test]
fn an_interrupted_run_says_why_and_whether_it_retries() {
    let lost = c::RunEnd::Failed { class: c::HoldFailure::Lost, invalid_reason: None, unreadable: None };
    let failed = c::RunEnd::Failed { class: c::HoldFailure::Run, invalid_reason: None, unreadable: None };
    let suspended = c::RunEnd::Suspended { worker: 2, why: c::SuspendWhy::Restarted };
    for (end, working, expected) in [
        (c::RunEnd::Cancelled, false, "⏸ Stopped. Send anything to carry on."),
        (suspended.clone(), false, "⏸ Its run stopped with its worker. Send anything to carry on."),
        (suspended, true, "⏸ Its run stopped with its worker. Trying again."),
        (lost.clone(), false, "⏸ Its run was lost. Send anything to carry on."),
        (lost, true, "⏸ Its run was lost. Trying again."),
        (failed.clone(), false, "⚠ Its run failed. Send anything to carry on."),
        (failed, true, "⚠ Its run failed. Trying again."),
    ] {
        let root = root(&Input {
            rows: Box::new([timed_end(1, ENDED_MS, ATTEMPT, end)]),
            task: Some(Box::new(backing_off())),
            working,
            ..Input::empty()
        });
        let mut view = view();
        let shown = run_frame(&mut view, &run_tui(), &root, wall_ms(ENDED_MS)).text();
        let (body, ..) = foot_rows(&shown);
        assert!(body.trim_end().ends_with(expected), "{body}");
        assert!(!body.contains("Worked for"), "{body}");
        assert_eq!(f::find(view.tree(), Role::Paragraph, expected.as_bytes()).styles.as_slice(), &[look::HINT]);
    }
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the frame's stable suffix is shared by the animation samples")]
fn the_working_star_moves_without_moving_its_words() {
    let root = active_at_words();
    let tui = run_tui();
    let mut view = view();
    // Start on a cycle boundary, then cross a second between two frame boundaries.
    for (millis, glyph, label, next) in [
        (33_600, '✦', "23 s", 33_750),
        (33_750, '✶', "23 s", 33_900),
        (33_900, '✷', "23 s", 34_050),
        (34_050, '✸', "23 s", 34_200),
        (34_200, '✹', "23 s", 34_350),
        (34_350, '✸', "23 s", 34_400),
        (34_400, '✸', "24 s", 34_500),
        (34_500, '✷', "24 s", 34_650),
        (34_650, '✶', "24 s", 34_800),
        (34_800, '✦', "24 s", 34_950),
        (SAID_MS + 125_000, '✷', "2 min", 135_450),
    ] {
        let frame = run_frame(&mut view, &tui, &root, wall_ms(millis));
        let printed = frame.text();
        let (row, line) = frame_row(&printed, "Working");
        let words = alloc::format!("Working · {label}");
        assert_eq!(line, alloc::format!("{glyph} {words} · Esc stops it"));
        assert_eq!(view.tick(), Some(wall_ms(next)));
        assert_eq!(skein_ui_screen::width(glyph), 1);
        let palette = crate::theme::palette(Scheme::Dark);
        let cells = frame.row(row).unwrap();
        assert_eq!((cells[0].glyph, cells[0].paint.fore, cells[2].glyph), (glyph, Some(palette[4].1), 'W'));
        let mut mark = [0; 4];
        let tree = view.tree();
        assert_eq!(
            f::find(tree, Role::Text, glyph.encode_utf8(&mut mark).as_bytes()).styles.as_slice(),
            &[look::SIGNAL]
        );
        assert_eq!(f::find(tree, Role::Text, words.as_bytes()).styles.as_slice(), &[look::RUNNING]);
        assert_eq!(f::find(tree, Role::Text, " · Esc stops it".as_bytes()).styles.as_slice(), &[look::HINT]);
    }
}

#[test]
fn the_first_seen_clock_restarts_after_the_agent_stops() {
    const SEEN_MS: u64 = ENDED_MS + 500;
    let active = root(&Input { working: true, rows: working_rows(true), ..Input::empty() });
    let idle = root(&Input { rows: working_rows(true), ..Input::empty() });
    let mut tui = run_tui();
    let mut view = view();
    for (root, at, expected, refresh) in [
        (&active, SEEN_MS, Some("✷ Working · 0 s"), false),
        (&active, SEEN_MS + 5_000, Some("✸ Working · 5 s"), false),
        (&idle, SEEN_MS + 6_000, None, true),
        (&active, SEEN_MS + 12_000, Some("✷ Working · 0 s"), true),
    ] {
        // Force a rebuild for a different root's independently counted revision.
        if refresh {
            tui.step(Told::Went);
        }
        let frame = run_frame(&mut view, &tui, root, wall_ms(at)).text();
        if let Some(expected) = expected {
            assert_eq!(frame_row(&frame, "Working").1, expected);
        } else {
            let (body, _, row) = foot_rows(&frame);
            assert_eq!((row, view.tick()), ("", None));
            assert!(!body.contains("Working"), "{body}");
            assert!(body.contains("  Eight\n\nWorked for 1 min · 00:01\n\n"), "{body}");
        }
    }
}

#[test]
fn only_the_working_row_shows_work_before_a_reply() {
    let chat = root(&Input { working: true, task: Some(Box::new(working_task())), ..Input::empty() });
    let talk = talk_root("working before a reply");
    let head = "Porter · a standing role · owns vsr-rs · this week 49 of 60\
                Status, 06:58: two landings behind; porting the witness catch-up check, waiting on the handoff fix";
    for (root, head, said, at, expected) in [
        (&chat, "", REQUEST, REQUEST_MS + 5_000, "✹ Working · 5 s · Esc stops it"),
        (
            &talk,
            head,
            b"Fine. From now on, port likely() and unlikely() as plain conditions.".as_slice(),
            5_000,
            "✶ Working · 5 s",
        ),
    ] {
        let mut view = view();
        let frame = run_frame(&mut view, &run_tui(), root, wall_ms(at));
        let tree = view.tree();
        // The talk's head precedes the request but is not a conversation item.
        // Match the whole log so even an unstyled ellipsis fails.
        let log = f::find(tree, Role::Log, &skein_lib::bytes::concat(&[head.as_bytes(), said]));
        let start = f::index(tree, log.id);
        let end = start.checked_add(usize::try_from(log.size).unwrap()).unwrap();
        let mut items = 0_usize;
        for node in &tree.nodes()[start..end] {
            if node.role == Role::Item {
                assert_eq!(node.styles.as_slice(), &[look::SAID]);
                assert_eq!(f::text(tree, node).as_ref(), said);
                items = items.checked_add(1).unwrap();
            } else {
                assert!(!node.styles.as_slice().contains(&look::SAID));
            }
        }
        assert_eq!(items, 1);
        assert_eq!(frame_row(&frame.text(), "Working").1, expected);
    }
}

fn send_again(root: &mut Domain) {
    for action in [d::pages::Act::MessageWords { words: b"Again".as_slice().into() }, d::pages::Act::Send] {
        chat_event(root, Event::Act { action: d::Action::Pages(action) });
    }
}

#[test]
fn undated_words_use_the_time_first_seen_working() {
    let mut root = active_at_words();
    send_again(&mut root);
    let tui = run_tui();
    let mut view = view();
    for (at, expected) in
        [(WORKING_AT_MS, "✶ Working · 0 s · Esc stops it"), (WORKING_AT_MS + 5_000, "✷ Working · 5 s · Esc stops it")]
    {
        let frame = run_frame(&mut view, &tui, &root, wall_ms(at));
        assert_eq!(frame_row(&frame.text(), expected).1, expected);
    }
}

#[test]
fn a_send_leaves_the_previous_replies_duration_in_history() {
    let mut root = root(&Input { task: Some(Box::new(working_task())), rows: working_rows(true), ..Input::empty() });
    send_again(&mut root);
    let frame = run_frame(&mut view(), &run_tui(), &root, wall_ms(ENDED_MS)).text();
    let (body, _, row) = foot_rows(&frame);
    assert_eq!(row, "");
    assert!(body.contains("Worked for 1 min · 00:01\n\n❯ Again"), "{body}");
}

const FULL_BODY: skein_ui_screen::Size = skein_ui_screen::Size { rows: 12, ..RUN_FRAME };

#[test]
fn the_working_row_moves_with_a_short_conversation() {
    let short = root(&Input { working: true, task: Some(Box::new(working_task())), ..Input::empty() });
    let longer = root(&Input {
        working: true,
        task: Some(Box::new(working_task())),
        rows: Box::new([turn(&[c::Block::Text(text(b"An opening paragraph.\n\nAnother paragraph."))])]),
        ..Input::empty()
    });
    let tui = run_tui();
    let mut positions = List::uncapped();
    for (root, last, expected_rule) in [
        (&short, "What landed overnight?", " What landed… ──"),
        (&longer, "Another paragraph.", " What landed… · 8,220 tokens ──"),
    ] {
        let frame = run_frame(&mut view(), &tui, root, wall_ms(6_400)).text();
        let (last, _) = frame_row(&frame, last);
        let (working, _) = frame_row(&frame, "Working · 6 s · Esc stops it");
        let (rule, _) = frame_row(&frame, expected_rule);
        assert_eq!(working, last + 2);
        assert!(rule > working + 1);
        positions.push(working).unwrap();
    }
    // An entry gap, two paragraphs, and their gap add four rows.
    assert_eq!(positions.as_slice()[1], positions.as_slice()[0] + 4);
}

#[test]
fn the_working_row_leaves_one_gap_at_the_end_of_a_full_body() {
    let idle = root(&Input { rows: working_rows(false), ..Input::empty() });
    let active = active_at_words();
    let ended = root(&Input { rows: working_rows(true), ..Input::empty() });
    let tui = run_tui();
    let wall = wall_ms(WORKING_AT_MS);
    let frame = run_frame_at(&mut view(), &tui, &idle, wall, FULL_BODY).text();
    let (_, last, blank) = foot_rows(&frame);
    assert_eq!((last, blank), ("  Eight", ""));
    let frame = run_frame_at(&mut view(), &tui, &active, wall, FULL_BODY).text();
    let (_, blank, row) = foot_rows(&frame);
    assert_eq!((blank, row), ("", WORKING_ROW));

    let mut view = view();
    let frame = run_frame_at(&mut view, &tui, &ended, wall, FULL_BODY).text();
    let (_, last, blank) = foot_rows(&frame);
    let worked = "Worked for 1 min · 00:01";
    assert_eq!((last, blank, view.tick()), (worked, "", None));
    assert_eq!(f::find(view.tree(), Role::Paragraph, worked.as_bytes()).styles.as_slice(), &[look::HINT]);
}

#[test]
fn waiting_keeps_a_still_star_and_has_no_tick() {
    let mut delegate = task();
    delegate.chip.details.details.live_delegates = 1;
    let delegate = root(&Input { task: Some(Box::new(delegate)), rows: working_rows(true), ..Input::empty() });
    let account = account_wait(None, None, c::TaskWaitWhy::Empty);
    let unsigned = account_wait(Some(4), Some(7), c::TaskWaitWhy::Host);
    let untooled = account_wait(Some(4), Some(7), c::TaskWaitWhy::Untooled { worker: 2 });
    let tui = run_tui();
    let mut waiting = view();
    let frame = run_frame_at(&mut waiting, &tui, &delegate, wall_ms(ENDED_MS), FULL_BODY).text();
    let (_, _, last) = foot_rows(&frame);
    assert_eq!((last, waiting.tick()), ("◷ Waiting on 1", None));
    for node in waiting.tree().nodes() {
        assert_ne!(node.region, Some(look::WORKING));
    }

    for (root, expected) in [
        (&account, "✦ Waiting for an account"),
        (&unsigned, "✦ Waiting for an account"),
        (&untooled, "✦ Program started without its tools on worker 2. Check the program login to retry."),
    ] {
        for millis in [ENDED_MS, ENDED_MS + 150] {
            let mut view = view();
            let frame = run_frame_at(&mut view, &tui, root, wall_ms(millis), FULL_BODY).text();
            let (_, blank, row) = foot_rows(&frame);
            assert_eq!((blank, row, view.tick()), ("", expected, None));
            let label = expected.strip_prefix("✦ ").unwrap();
            assert_eq!(f::find(view.tree(), Role::Text, label.as_bytes()).styles.as_slice(), &[look::RUNNING]);
        }
    }
}

fn account_wait(account: Option<u32>, source: Option<u32>, why: c::TaskWaitWhy) -> Domain {
    let mut task = task();
    task.chip.details.phase = c::ChipPhase::Active(c::RunStage::Due);
    task.run_wait = Some(c::TaskRunWait::Account { account, source, why });
    root(&Input { task: Some(Box::new(task)), rows: working_rows(true), ..Input::empty() })
}

#[test]
fn the_working_row_steps_aside_until_a_call_or_commit() {
    let whitespace = root(&Input {
        working: true,
        task: Some(Box::new(working_task())),
        writing: Some(b" \n"),
        rows: working_rows(false),
        ..Input::empty()
    });
    let writing = root(&Input {
        working: true,
        task: Some(Box::new(working_task())),
        writing: Some(GROWING_REPLY),
        rows: working_rows(false),
        ..Input::empty()
    });
    let calling = root(&Input {
        working: true,
        task: Some(Box::new(working_task())),
        writing: Some(GROWING_REPLY),
        current: Some(current_call(b"see", LIVE_TASK, None)),
        rows: working_rows(false),
        ..Input::empty()
    });
    let committed = root(&Input {
        working: true,
        task: Some(Box::new(working_task())),
        rows: Box::new([turn(&[c::Block::Text(text(GROWING_REPLY))])]),
        ..Input::empty()
    });
    let mut tui = run_tui();
    let mut view = view();
    let wall = wall_ms(WORKING_AT_MS);
    let printed = run_frame_at(&mut view, &tui, &whitespace, wall, FULL_BODY).text();
    assert_eq!(frame_row(&printed, "Working").1, WORKING_ROW);
    tui.step(Told::Went);
    let frame = run_frame_at(&mut view, &tui, &writing, wall, FULL_BODY);
    let printed = frame.text();
    let (_, reply, blank) = foot_rows(&printed);
    assert_eq!((reply, blank, view.tick()), ("✦ Here is my reply.", "", None));
    let (row, _) = frame_row(&printed, "Here is my reply.");
    assert!(frame.row(row).unwrap()[2 + GROWING_REPLY.len()].paint.reverse);
    assert_eq!(crate::escape(&view), Some(crate::Event::Command { command: d::pages::terminal::Command::Pause }));
    for (root, line) in [(&calling, "└  task 19177 activity"), (&committed, "Here is my reply.")] {
        tui.step(Told::Went);
        let frame = run_frame_at(&mut view, &tui, root, wall, FULL_BODY).text();
        let (last, _) = frame_row(&frame, line);
        let (working, _) = frame_row(&frame, "Working");
        assert_eq!(working, last + 2);
        assert_eq!(view.tick(), Some(wall_ms(33_900)));
    }
}

#[test]
fn the_working_row_stays_above_the_box_when_the_draft_covers_the_reply() {
    use d::pages::chat::document::Mode;
    let mut root = root(&Input {
        working: true,
        task: Some(Box::new(working_task())),
        writing: Some(GROWING_REPLY),
        draft: true,
        rows: working_rows(false),
        ..Input::empty()
    });
    chat_event(&mut root, Event::Act { action: d::Action::Pages(d::pages::Act::Mode { mode: Mode::Draft }) });
    let mut view = view();
    let frame = run_frame(&mut view, &run_tui(), &root, wall_ms(WORKING_AT_MS)).text();
    let (_, blank, row) = foot_rows(&frame);
    assert_eq!((blank, row, view.tick()), ("", FOLDING_ROW, Some(wall_ms(33_900))));
    assert_eq!(skein_lib::bytes::find(&frame, GROWING_REPLY), None);
}

#[test]
fn a_narrow_working_row_loses_hint_before_time() {
    const STOP_FIT: u16 = 31;
    const FOLD_FIT: u16 = 37;
    const TIME_FIT: u16 = 16;
    const TIMED: &str = "✶ Working · 23 s";
    let plain = active_at_words();
    let pane = working_with_pane(d::pages::chat::document::Mode::Draft);
    let mut tui = run_tui();
    for (root, columns, expected) in [
        (&plain, STOP_FIT, WORKING_ROW),
        (&plain, STOP_FIT - 1, TIMED),
        (&plain, TIME_FIT, TIMED),
        (&plain, TIME_FIT - 1, "✶ Working"),
        (&pane, FOLD_FIT, FOLDING_ROW),
        (&pane, FOLD_FIT - 1, TIMED),
        (&pane, TIME_FIT - 1, "✶ Working"),
    ] {
        tui.step(Told::Size { columns });
        let size = skein_ui_screen::Size { columns, ..RUN_FRAME };
        let frame = run_frame_at(&mut view(), &tui, root, wall_ms(WORKING_AT_MS), size).text();
        assert_eq!(frame_row(&frame, "Working").1, expected, "{columns} columns");
    }
}

fn working_with_pane(mode: d::pages::chat::document::Mode) -> Domain {
    let mut root = root(&Input {
        working: true,
        task: Some(Box::new(working_task())),
        draft: true,
        rows: working_rows(false),
        ..Input::empty()
    });
    chat_event(&mut root, Event::Act { action: d::Action::Pages(d::pages::Act::Mode { mode }) });
    root
}

const FOLDING_ROW: &str = "✶ Working · 23 s · Esc folds the pane";

#[test]
fn escape_folds_the_half_pane_before_stopping_the_agent() {
    use d::pages::{Act, chat::document::Mode};
    let mut root = working_with_pane(Mode::Split);
    let tui = run_tui();
    let mut view = view();
    let frame = run_frame(&mut view, &tui, &root, wall_ms(WORKING_AT_MS));
    let fold = crate::escape(&view);
    assert_eq!(fold, Some(crate::Event::Act { act: Act::Mode { mode: Mode::Chat } }));
    let printed = frame.text();
    let (_, row) = frame_row(&printed, "Working");
    let (body, _pane) = row.split_once('│').unwrap();
    assert_eq!(body.trim_end(), FOLDING_ROW);
    let Some(crate::Event::Act { act }) = fold else { unreachable!() };
    chat_event(&mut root, Event::Act { action: d::Action::Pages(act) });
    let frame = run_frame(&mut view, &tui, &root, wall_ms(WORKING_AT_MS));
    assert_eq!(crate::escape(&view), Some(crate::Event::Command { command: d::pages::terminal::Command::Pause }));
    assert_eq!(frame_row(&frame.text(), "Working").1, WORKING_ROW);
}

#[test]
fn escape_folds_a_pane_that_fills_the_body() {
    use d::pages::{Act, chat::document::Mode};
    const NARROW: u16 = crate::HALVES - 1;
    for (mode, columns) in [(Mode::Draft, crate::HALVES), (Mode::Split, NARROW)] {
        let mut root = reply_root("no choices");
        chat_event(&mut root, Event::Act { action: d::Action::Pages(Act::Mode { mode }) });
        let mut tui = Tui::new(f::ADDRESS);
        tui.step(Told::Size { columns });
        let mut view = f::view();
        f::build(&mut view, &tui, &root);
        assert_eq!(crate::escape(&view), Some(crate::Event::Act { act: Act::Mode { mode: Mode::Chat } }));
    }
}

#[test]
fn escape_sets_reply_choices_aside_before_folding_the_pane() {
    use d::pages::{Act, chat::document::Mode};
    let mut root = reply_root("choices");
    chat_event(&mut root, Event::Act { action: d::Action::Pages(Act::Mode { mode: Mode::Split }) });
    // The choices keep their Esc event even when typing takes their list off screen.
    for words in [b"".as_slice(), b"2"] {
        chat_event(&mut root, Event::Act { action: d::Action::Pages(Act::MessageWords { words: words.into() }) });
        let mut view = f::view();
        f::build(&mut view, &run_tui(), &root);
        assert_eq!(crate::escape(&view), Some(crate::Event::ReplyAside { turn: REPLY_TURN }));
    }
}

#[test]
fn a_list_takes_escape_without_hiding_the_clock() {
    let root = working_with_pane(d::pages::chat::document::Mode::Draft);
    let mut tui = run_tui();
    tui.step(Told::ThemeList { open: true });
    let mut view = view();
    let frame = run_frame(&mut view, &tui, &root, wall_ms(WORKING_AT_MS));
    assert_eq!(frame_row(&frame.text(), "Working").1, "✶ Working · 23 s");
    assert_eq!(crate::escape(&view), Some(crate::Event::Theme { choice: None }));
}

fn after_run_began(millis: u64) -> Wall {
    Wall::from_nanos(RUN_BEGAN.as_nanos().checked_add(Duration::from_millis(millis).as_nanos()).unwrap())
}

#[test]
fn a_streamed_call_draws_before_the_first_turn_commits() {
    const REQUEST: &[u8] = b"What does held.txt on qa-held say?";
    const INPUT: &[u8] = br#"{"address":"file work/hello held.txt qa-held"}"#;
    const NAME: &str = "Reading held.txt…";
    const ARGUMENT: &str = "  └  file work/hello held.txt qa-held";
    let mut task = task();
    task.chip.title = c::DocumentText::complete(text(REQUEST));
    task.spec.specification.words = c::DocumentText::complete(text(REQUEST));
    let root = root(&Input {
        working: true,
        task: Some(Box::new(task)),
        streamed: Some(current_call(b"see", INPUT, Some(RUN_BEGAN))),
        ..Input::empty()
    });
    let tui = run_tui();
    let mut view = view();
    let printed = run_frame(&mut view, &tui, &root, after_run_began(100)).text();
    let (row, name) = frame_row(&printed, NAME);
    assert_eq!(name, "▸ Reading held.txt…");
    assert_eq!(frame_row(&printed, ARGUMENT), (row + 1, ARGUMENT));

    let printed = run_frame(&mut view, &tui, &root, after_run_began(2000)).text();
    assert_eq!(frame_row(&printed, ARGUMENT).1, "  └  file work/hello held.txt qa-held · 2 s");
}

#[test]
fn a_live_message_names_the_action_above_its_target() {
    let input = br#"{"target":3,"form":"words","words":"The work is ready"}"#;
    let root = root(&Input {
        working: true,
        current: Some(current_call(b"message", input, Some(RUN_BEGAN))),
        ..Input::empty()
    });
    let printed = run_frame(&mut view(), &run_tui(), &root, RUN_BEGAN).text();
    let (row, name) = frame_row(&printed, "Sending a message…");
    assert_eq!(name, "▸ Sending a message…");
    assert_eq!(frame_row(&printed, "target 3"), (row + 1, "  └  target 3"));
}

const OFFER: &[u8] =
    br#"{"fields":{"title":"Cache the build keys","body":"Use the previous run's keys","way":"goal"}}"#;
const DRAFT: &[u8] = br#"{"fields":{"title":"Cache the build keys","body":"Use the previous run's keys"}}"#;
const DELIVERY_TITLE: &str = "  └  Cache the build keys";

#[test]
fn a_live_offer_follows_the_provisional_reply() {
    const REPLY: &str = "You chose 1: a goal. I'll make the offer now. …";
    const BEGAN_MS: u64 = (8 * 3600 + 56 * 60 + 16) * 1000;
    const SAID_MS: u64 = BEGAN_MS - 17_000;
    const BODY_BYTES: usize = 3072;
    let input = skein_lib::bytes::concat(&[
        br#"{"fields":{"title":"Cache the build keys","body":""#,
        &[b'a'; BODY_BYTES],
        br#"","way":"goal"}}"#,
    ]);
    let tui = run_tui();
    for streamed in [false, true] {
        let call = current_call(b"deliver", &input, Some(wall_ms(BEGAN_MS)));
        let (current, streamed_call) = if streamed { (None, Some(call)) } else { (Some(call), None) };
        let root = root(&Input {
            working: true,
            rows: Box::new([timed_words(1, SAID_MS, b"1")]),
            writing: Some(REPLY.as_bytes()),
            current,
            streamed: streamed_call,
            ..Input::empty()
        });
        let mut view = view();
        for (elapsed, name, title) in [
            (0, "▸ Making an offer…", DELIVERY_TITLE),
            (2000, "▸ Making an offer…", "  └  Cache the build keys · 2 s"),
            (15000, "  Making an offer…", "  └  Cache the build keys · 15 s"),
        ] {
            let printed = run_frame(&mut view, &tui, &root, wall_ms(BEGAN_MS + elapsed)).text();
            let (reply_row, _) = frame_row(&printed, REPLY);
            let (run_row, drawn_name) = frame_row(&printed, "Making an offer…");
            assert!(reply_row < run_row, "streamed={streamed}, +{elapsed} ms");
            assert_eq!(drawn_name, name);
            assert_eq!(frame_row(&printed, DELIVERY_TITLE), (run_row + 1, title));
        }
    }
}

#[test]
fn a_live_draft_has_a_title_even_without_a_supplied_start() {
    let tui = run_tui();
    for (began, title) in [(Some(RUN_BEGAN), "  └  Cache the build keys · 2 s"), (None, DELIVERY_TITLE)] {
        let root =
            root(&Input { working: true, current: Some(current_call(b"deliver", DRAFT, began)), ..Input::empty() });
        let printed = run_frame(&mut view(), &tui, &root, after_run_began(2000)).text();
        frame_rows(&printed, "Delivering the draft…", &["  Delivering the draft…", title]);
    }
}

#[test]
fn a_delivery_times_its_writing_then_its_work() {
    use f::conversation::{chat_limits, root_watching, run_state_event, run_text, streamed_text};
    const WRITING_ROW: &str = "  └  writing it";
    const FIRST_SEEN_MS: u64 = 400;
    const WRITTEN_MS: u64 = FIRST_SEEN_MS + 2000;
    const MADE_MS: u64 = 3000;
    let writing = jig_client_protocol_wire::WritingCall {
        id: b"call_offer".as_slice().into(),
        tool: b"deliver".as_slice().into(),
        from: 0,
        through: 0,
        input: Box::default(),
        cut: false,
    };
    let (mut root, watches) =
        root_watching(&Input { working: true, writing_call: Some(writing.clone()), ..Input::empty() }, &chat_limits());
    let watch = watches.run.expect("run watch opened");
    let tui = run_tui();
    let mut view = view();
    let printed = run_frame(&mut view, &tui, &root, after_run_began(FIRST_SEEN_MS)).text();
    frame_rows(&printed, "Delivering…", &["▸ Delivering…", WRITING_ROW]);
    let printed = run_frame(&mut view, &tui, &root, after_run_began(WRITTEN_MS - 1)).text();
    assert_eq!(frame_row(&printed, WRITING_ROW).1, WRITING_ROW);

    let mut text = run_text(2);
    text.writing = Some(jig_client_protocol_wire::WritingCall {
        input: OFFER.into(),
        through: u32::try_from(OFFER.len()).unwrap(),
        ..writing
    });
    chat_event(&mut root, streamed_text(watch, text));
    let printed = run_frame(&mut view, &tui, &root, after_run_began(WRITTEN_MS)).text();
    frame_rows(&printed, "Delivering…", &["▸ Delivering…", "  └  writing it · 2 s"]);

    let call = current_call(b"deliver", OFFER, Some(after_run_began(MADE_MS)));
    chat_event(&mut root, run_state_event(watch, Some(call)));
    let printed = run_frame(&mut view, &tui, &root, after_run_began(MADE_MS)).text();
    frame_rows(&printed, "Making an offer…", &["  Making an offer…", DELIVERY_TITLE]);
    let printed = run_frame(&mut view, &tui, &root, after_run_began(MADE_MS + 2000)).text();
    assert_eq!(frame_row(&printed, DELIVERY_TITLE).1, "  └  Cache the build keys · 2 s");
}

#[test]
fn an_ended_delivery_times_the_run_not_the_call() {
    const COMMITTED_MS: u64 = SAID_MS + 52_000;
    const BEGAN_MS: u64 = COMMITTED_MS - 19_000;
    let tui = run_tui();
    let said = timed_words(1, SAID_MS, b"1");
    let live = root(&Input {
        working: true,
        rows: Box::new([said.clone()]),
        current: Some(current_call(b"deliver", OFFER, Some(wall_ms(BEGAN_MS)))),
        ..Input::empty()
    });
    let printed = run_frame(&mut view(), &tui, &live, wall_ms(COMMITTED_MS)).text();
    assert_eq!(frame_row(&printed, DELIVERY_TITLE).1, "  └  Cache the build keys · 19 s");
    for (input, name, expected) in [
        (OFFER, "Made an offer", "▸ Made an offer  52 s"),
        (DRAFT, "Delivered the draft", "▸ Delivered the draft  52 s"),
    ] {
        let reply = timed_reply(2, COMMITTED_MS, 1, &[call(1, b"deliver", input, false)]);
        let root = root(&Input { rows: Box::new([said.clone(), reply]), ..Input::empty() });
        let printed = run_frame(&mut view(), &tui, &root, wall_ms(COMMITTED_MS)).text();
        assert_eq!(frame_row(&printed, name).1, expected);
    }
}

#[test]
fn a_live_run_draws_its_argument_on_a_faint_branch() {
    let root = live_run(current_call(b"see", LIVE_TASK, Some(RUN_BEGAN)));
    let frame = run_frame(&mut view(), &run_tui(), &root, RUN_BEGAN);
    let printed = frame.text();
    let (row, name) = frame_row(&printed, RUN_NAME);
    let (arg_row, argument) = frame_row(&printed, "task 19177 activity");
    let palette = crate::theme::palette(Scheme::Dark);
    let cells = frame.row(arg_row).unwrap();
    // The branch sits at the first letter's column; its words begin three later.
    let (branch, words) = (&cells[2], &cells[5]);
    assert_eq!(
        (name, argument, arg_row, branch.paint.fore, words.paint.fore),
        ("▸ Listing goals, reading 3 tasks…", CALL_ROW, row + 1, Some(palette[3].1), Some(palette[2].1)),
    );
    for cell in frame.row(row).unwrap() {
        assert!(!cell.paint.bold);
    }
}

#[test]
fn a_live_call_times_whole_seconds_then_whole_minutes() {
    let root = live_run(current_call(b"see", LIVE_TASK, Some(RUN_BEGAN)));
    let tui = run_tui();
    // The 2 s threshold and the switch to whole minutes (client/tui/pages/chat.md, 1).
    for (millis, expected) in [
        (1000, CALL_ROW),
        (1999, CALL_ROW),
        (2000, "  └  task 19177 activity · 2 s"),
        (3000, "  └  task 19177 activity · 3 s"),
        (61000, "  └  task 19177 activity · 1 min"),
    ] {
        // Force a fresh view at each supplied wall, independent of the blink tick.
        let frame = run_frame(&mut view(), &tui, &root, after_run_began(millis));
        assert_eq!(frame_row(&frame.text(), CALL_ROW).1, expected, "{millis} ms");
    }
}

#[test]
fn an_unreadable_live_input_draws_no_argument_row() {
    let mut current = current_call(b"read", br#"{"path":"unfinished"#, Some(RUN_BEGAN));
    current.cut = true;
    let root = live_run(current);
    let frame = run_frame(&mut view(), &run_tui(), &root, RUN_BEGAN);
    let printed = frame.text();
    let (_, name) = frame_row(&printed, "Listing goals");
    assert_eq!(name, "▸ Listing goals, reading 2 tasks, reading 1 file…");
    assert_eq!(skein_lib::bytes::find(&printed, "└".as_bytes()), None);
}

#[test]
fn the_run_mark_blinks_without_moving_the_name() {
    let root = live_run(current_call(b"see", LIVE_TASK, Some(RUN_BEGAN)));
    let mut view = view();
    let tui = run_tui();
    // The mark changes on the 600 ms boundary and the name stays in column 2.
    let mut rows = List::uncapped();
    for (millis, expected, next) in [
        (100, "▸ Listing goals, reading 3 tasks…", 150),
        (599, "▸ Listing goals, reading 3 tasks…", 600),
        (600, "  Listing goals, reading 3 tasks…", 750),
        (1000, "  Listing goals, reading 3 tasks…", 1050),
        (1200, "▸ Listing goals, reading 3 tasks…", 1350),
    ] {
        let frame = run_frame(&mut view, &tui, &root, after_run_began(millis));
        let printed = frame.text();
        let (row, run) = frame_row(&printed, RUN_NAME);
        assert_eq!((run, view.tick()), (expected, Some(after_run_began(next))), "{millis} ms");
        rows.push(row).unwrap();
    }
    for row in &rows {
        assert_eq!(Some(row), rows.as_slice().first());
    }
}

#[test]
fn the_chat_adds_no_tick_without_a_running_run() {
    let tui = run_tui();
    let idle = root(&Input::empty());
    let ended = ended_run(&goals_run(&ENDED_TASKS));
    for root in [&idle, &ended] {
        let mut view = view();
        crate::build(&mut view, &tui, root, RUN_BEGAN, &mut Queue::uncapped());
        assert_eq!(view.tick(), None);
    }
}

#[test]
fn the_ended_run_bolds_only_the_count_digits() {
    let root = ended_run(&goals_run(&ENDED_TASKS));
    let frame = run_frame(&mut view(), &run_tui(), &root, RUN_BEGAN);
    let printed = frame.text();
    let (row, words) = frame_row(&printed, "Listed goals");
    let expected = "▸ Listed goals, read 6 tasks  8 s";
    let mut bold = List::uncapped();
    for (column, cell) in frame.row(row).unwrap().iter().enumerate() {
        if cell.paint.bold {
            bold.push((column, cell.glyph)).unwrap();
        }
    }
    assert_eq!((words, bold.as_slice()), (expected, [(21, '6')].as_slice()));
}

#[test]
fn the_failed_runs_description_takes_the_alarm_paint() {
    let root = ended_run(&[call(1, b"settings", b"{}", true)]);
    let frame = run_frame(&mut view(), &run_tui(), &root, RUN_BEGAN);
    let printed = frame.text();
    let (row, words) = frame_row(&printed, "Checked the inventory");
    let prefix = "▸ Checked the inventory  ";
    let expected = "failed: denied · 8 s";
    let start = prefix.chars().count();
    let end = start + expected.chars().count();
    let cells = frame.row(row).unwrap();
    let alarm = skein_ui_screen::Rgb { red: 0xf2, green: 0x8b, blue: 0x82 };
    assert_eq!(words.strip_prefix(prefix), Some(expected));
    for cell in &cells[start..end] {
        assert_eq!(cell.paint.fore, Some(alarm));
    }
}

fn result(call: u64, summary: &str, failed: bool) -> c::Block {
    c::Block::Result { call, summary: text(summary.as_bytes()), failed }
}

#[expect(clippy::disallowed_methods, reason = "the frame's validated text is compared a row at a time")]
fn frame_rows(frame: &[u8], start: &str, expected: &[&str]) {
    let (row, _) = frame_row(frame, start);
    let words = core::str::from_utf8(frame).unwrap();
    let mut rows = words.lines().skip(usize::from(row));
    for expected in expected {
        assert_eq!(rows.next(), Some(*expected));
    }
}

#[test]
fn toggling_calls_shows_the_whole_see_result_then_the_run_line_again() {
    let root = ended_run(&[
        call(1, b"see", br#"{"address":"task 28860"}"#, false),
        result(
            1,
            "task 28860 · waiting to retry\nrequested by: task 28859, jig's core children become private to the engine\nexecutor: a job, kind 6\ndelegates: 0 live\nsee: task 28860 activity · task 28860 tree\n",
            false,
        ),
        c::Block::Text(text(b"There are five goals in flight.")),
    ]);
    let mut tui = run_tui();
    tui.step(Told::Calls);
    let mut view = view();
    let frame = run_frame(&mut view, &tui, &root, RUN_BEGAN);
    let printed = frame.text();
    let expected = [
        "▸ see task 28860",
        "  └  task 28860 · waiting to retry",
        "     requested by: task 28859, jig's core children become private to the engine",
        "     executor: a job, kind 6",
        "     delegates: 0 live",
        "",
        "✦ There are five goals in flight.",
    ];
    frame_rows(&printed, "▸ see", &expected);
    assert_eq!(f::find(view.tree(), Role::Text, b"see").styles.as_slice(), &[look::NAME]);
    let tree = view.tree();
    let first = f::find(tree, Role::Text, "task 28860 · waiting to retry".as_bytes());
    let item = &tree.nodes()[f::index(tree, first.id) - 1];
    assert_eq!(item.role, Role::Item);
    assert_eq!(item.styles.as_slice(), &[look::RESULT]);
    let (row, _) = frame_row(&printed, "waiting to retry");
    let palette = crate::theme::palette(Scheme::Dark);
    assert_eq!(frame.row(row).unwrap()[2].paint.fore, Some(palette[3].1));
    let dim = palette[2].1;
    for (offset, line) in expected[1..5].iter().enumerate() {
        for cell in &frame.row(row + u16::try_from(offset).unwrap()).unwrap()[5..line.chars().count()] {
            assert_eq!(cell.paint.fore, Some(dim));
        }
    }

    tui.step(Told::Calls);
    let frame = run_frame(&mut view, &tui, &root, RUN_BEGAN);
    frame_rows(&frame.text(), "▸ Read task", &["▸ Read task 28860  8 s", "", "✦ There are five goals in flight."]);
    assert_eq!(skein_lib::bytes::find(&frame.text(), "└".as_bytes()), None);
}

#[test]
fn shown_result_lines_and_wraps_hang_five_columns_in() {
    // The width of the wrapped result in pages/chat.md, 1, with room for the foot.
    const SIZE: skein_ui_screen::Size = skein_ui_screen::Size { columns: 120, rows: RUN_FRAME.rows };
    const FIRST: &str = "task 19179, A task's record keeps one part per kind of executor · a goal · idle. Each kind has a private state and its own lifecycle.";
    const SECOND: &str = "report: The design is written and four steps are being built in order: the executor part with a person's and a procedure's state, then a hosted run, then an …";
    let summary = skein_lib::bytes::concat(&[FIRST.as_bytes(), b"\n", SECOND.as_bytes()]);
    let root = ended_run(&[
        call(1, b"see", br#"{"address":"task 19179"}"#, false),
        c::Block::Result { call: 1, summary: text(&summary), failed: false },
    ]);
    let mut tui = run_tui();
    tui.step(Told::Size { columns: SIZE.columns });
    tui.step(Told::Calls);
    let mut view = view();
    let frame = run_frame_at(&mut view, &tui, &root, RUN_BEGAN, SIZE);
    frame_rows(
        &frame.text(),
        "▸ see task 19179",
        &[
            "▸ see task 19179",
            "  └  task 19179, A task's record keeps one part per kind of executor · a goal · idle. Each kind has a private state and",
            "     its own lifecycle.",
            "     report: The design is written and four steps are being built in order: the executor part with a person's and a",
            "     procedure's state, then a hosted run, then an …",
        ],
    );
    for line in [FIRST, SECOND] {
        f::find(view.tree(), Role::Text, line.as_bytes());
    }
}

#[test]
fn shown_calls_keep_order_outcomes_and_failed_result_lines() {
    let mut absent = call(2, b"list", br#"{"path":"src"}"#, false);
    if let c::Block::Call(call) = &mut absent {
        call.outcome = None;
    }
    let root = ended_run(&[
        call(1, b"read", br#"{"path":"src/lib.rs"}"#, false),
        result(1, "src/lib.rs: lines 1–3\n\nsee: literal text from the file\n\n", false),
        absent,
        call(3, b"settings", b"{}", true),
        result(3, "not permitted\nask an administrator\n\n", true),
        call(4, b"read_docs", br#"{"topic":"index"}"#, false),
        c::Block::Text(text(b"Those are the results.")),
    ]);
    let mut tui = run_tui();
    tui.step(Told::Calls);
    let mut view = view();
    let frame = run_frame(&mut view, &tui, &root, RUN_BEGAN);
    frame_rows(
        &frame.text(),
        "▸ read src",
        &[
            "▸ read src/lib.rs",
            "  └  src/lib.rs: lines 1–3",
            "",
            "     see: literal text from the file",
            "",
            "▸ list src",
            "",
            "▸ settings the inventory",
            "  └  failed: not permitted",
            "     ask an administrator",
            "",
            "▸ read_docs index",
            "  └  denied",
            "     private details",
            "",
            "✦ Those are the results.",
        ],
    );
    for words in [b"failed: not permitted".as_slice(), b"ask an administrator"] {
        assert_eq!(f::find(view.tree(), Role::Text, words).styles.as_slice(), &[look::RUN_FAILED]);
    }
}

#[test]
fn only_the_shown_call_under_way_blinks() {
    let mut task = task();
    task.made = RUN_BEGAN;
    let root = root(&Input {
        working: true,
        task: Some(Box::new(task)),
        rows: Box::new([turn(&[
            call(1, b"see", br#"{"address":"task 2"}"#, false),
            result(1, "task 2 · done\nfinished earlier", false),
        ])]),
        current: Some(current_call(b"see", br#"{"address":"task 3"}"#, Some(Wall::EPOCH))),
        ..Input::empty()
    });
    let mut tui = run_tui();
    tui.step(Told::Calls);
    let mut view = view();
    for (millis, mark, style, next) in
        [(599, "▸ see task 3", look::RUN, 600), (600, "  see task 3", look::RUN_OFF, 750)]
    {
        let frame = run_frame(&mut view, &tui, &root, after_run_began(millis));
        let printed = frame.text();
        frame_rows(
            &printed,
            "▸ see task 2",
            &["▸ see task 2", "  └  task 2 · done", "     finished earlier", "", mark],
        );
        assert_eq!(f::find(view.tree(), Role::Item, b"see task 3").styles.as_slice(), &[style]);
        let (row, _) = frame_row(&printed, mark);
        assert_eq!(frame_row(&printed, "└").0 + 3, row);
        assert_eq!(skein_lib::bytes::count(&printed, "└".as_bytes(), 2), 1);
        assert_eq!(skein_lib::bytes::find(&printed, b"Reading"), None);
        assert_eq!(view.tick(), Some(after_run_began(next)));
    }
}

#[test]
fn shown_calls_leave_an_accepted_finish_as_the_reply() {
    let root = ended_run(&[c::Block::Text(text(b"The change is ready.")), result(1, "accepted", false)]);
    let mut tui = run_tui();
    tui.step(Told::Calls);
    let printed = run_frame(&mut view(), &tui, &root, RUN_BEGAN).text();
    assert_eq!(frame_row(&printed, "ready").1, "✦ The change is ready.");
    for absent in ["▸", "└", "finish", "accepted"] {
        assert_eq!(skein_lib::bytes::find(&printed, absent.as_bytes()), None);
    }
}

const QUESTION_TITLE: &[u8] = b"Does this test question look right on the Needs you page?";
const LOOKS_RIGHT: &[u8] = b"Looks right";
const QUESTION_STARTED: &str = "✦ Started a question: Does this test question look right on the Needs you page?";
const QUESTION_ENDED: &str =
    "✦ The question ended: Does this test question look right on the Needs you page? · Completed";

fn question_delegate(number: u64) -> c::Task {
    let mut task = delegate(number, QUESTION_TITLE);
    task.chip.executor = c::ChipExecutor::Party { party: 73 };
    task
}

fn completed_question(number: u64) -> c::Task {
    let mut task = question_delegate(number);
    task.chip.details.phase = c::ChipPhase::Ended;
    task.chip.phase = c::Phase::Done;
    task.result = Some(c::TaskResult::Ending(Box::new(c::ChipEnding::Done(c::ResultValue::Words(
        c::DocumentText::complete(text(LOOKS_RIGHT)),
    )))));
    task
}

#[test]
fn a_completed_question_does_not_follow_newer_chat_turns() {
    let mut rows = List::uncapped();
    rows.push(turn(&[f::delegation_call(), c::Block::Text(text(b"I asked you to check."))])).unwrap();
    rows.push(heard(2, DELEGATE, LOOKS_RIGHT)).unwrap();
    rows.push(timed_words(3, 10_000, b"You can move on.")).unwrap();
    let newer = [result(1, "Result from task 7:\nLooks right", false), c::Block::Text(text(b"Thanks for checking."))];
    let newest = [c::Block::Text(text(b"On to the next thing."))];
    for (position, millis, number, blocks, reply) in [
        (4, 18_000, 2, newer.as_slice(), "Thanks for checking."),
        (5, 24_000, 3, newest.as_slice(), "On to the next thing."),
    ] {
        rows.push(timed_reply(position, millis, number, blocks)).unwrap();
        let root = root(&Input {
            rows: rows.as_slice().into(),
            delegates: Box::new([completed_question(DELEGATE)]),
            ..Input::empty()
        });
        assert!(root.pages().chat().unwrap().delegation(root.client(), DELEGATE).is_some());
        let printed = run_frame(&mut view(), &run_tui(), &root, RUN_BEGAN).text();
        assert_eq!(skein_lib::bytes::count(&printed, QUESTION_TITLE, 3), 2);
        let (start_row, start) = frame_row(&printed, "Started a question:");
        let (end_row, end) = frame_row(&printed, "The question ended:");
        assert_eq!((start, end), (QUESTION_STARTED, QUESTION_ENDED));
        assert!(start_row < frame_row(&printed, "I asked you to check.").0);
        assert!(frame_row(&printed, "I asked you to check.").0 < end_row);
        assert!(end_row < frame_row(&printed, "You can move on.").0);
        assert!(frame_row(&printed, "You can move on.").0 < frame_row(&printed, "Thanks for checking.").0);
        let last_reply = skein_lib::bytes::find(&printed, reply.as_bytes()).unwrap();
        assert_eq!(skein_lib::bytes::find(printed.get(last_reply..).unwrap(), QUESTION_TITLE), None);
    }
}

#[test]
fn a_talk_does_not_show_a_question_from_before_it_opened() {
    const OLD_QUESTION: u64 = 34849;
    let mut role = task();
    role.chip.title = c::DocumentText::complete(text(b"Triager"));
    role.chip.executor = c::ChipExecutor::Role { project: 1, role: 1 };
    role.talk = Some(c::Talk { party: 73, opened: wall_ms(18_000), last: wall_ms(18_000) });
    let mut opening = line(3, c::Activity::TalkOpened { party: 73 });
    opening.source.at = wall_ms(18_000);
    let mut rows = List::from_boxed(Box::new([
        turn(&[f::delegate_call(1, &[OLD_QUESTION])]),
        heard(2, OLD_QUESTION, LOOKS_RIGHT),
        opening,
    ]));
    rows.raise(6);
    for (position, millis, number, reply) in
        [(4, 24_000, 2, b"Let's triage.".as_slice()), (5, 30_000, 3, b"Two items left."), (6, 36_000, 4, b"All clear.")]
    {
        rows.push(timed_reply(position, millis, number, &[c::Block::Text(text(reply))])).unwrap();
        let root = root(&Input {
            talk: true,
            task: Some(Box::new(role.clone())),
            rows: rows.as_slice().into(),
            delegates: Box::new([completed_question(OLD_QUESTION)]),
            ..Input::empty()
        });
        let chat = root.pages().chat().unwrap();
        assert_eq!(chat.talk().unwrap().from(), Some(3));
        assert!(chat.delegation(root.client(), OLD_QUESTION).is_some());
        let printed = run_frame(&mut view(), &run_tui(), &root, RUN_BEGAN).text();
        assert!(skein_lib::bytes::find(&printed, reply).is_some());
        assert_eq!(skein_lib::bytes::find(&printed, QUESTION_TITLE), None);
    }
}

#[test]
fn live_delegates_take_their_calls_place_in_order() {
    const REPORT: u64 = 8;
    let mut report = delegate(REPORT, b"Check the records");
    report.result_contract = c::TaskContractDocument::Report { words: 64 };
    let root = root(&Input {
        delegates: Box::new([question_delegate(DELEGATE), report]),
        rows: Box::new([turn(&[
            call(1, b"see", br#"{"address":"task 4"}"#, false),
            f::delegate_call(2, &[REPORT, DELEGATE]),
            f::delegate_call(3, &[REPORT]),
            call(4, b"see", br#"{"address":"task 5"}"#, false),
            c::Block::Text(text(b"I'll wait for both.")),
        ])]),
        ..Input::empty()
    });
    let mut view = view();
    let printed = run_frame(&mut view, &run_tui(), &root, RUN_BEGAN).text();
    frame_rows(
        &printed,
        "Read task 4",
        &[
            "▸ Read task 4",
            "",
            "✦ Started a report: Check the records",
            "",
            QUESTION_STARTED,
            "",
            "▸ Read task 5",
            "",
            "✦ I'll wait for both.",
        ],
    );
    for prefix in [b"Started a report: ".as_slice(), b"Started a question: "] {
        assert_eq!(f::find(view.tree(), Role::Text, prefix).styles.as_slice(), &[look::HINT]);
    }
    assert_eq!(skein_lib::bytes::count(&printed, b"Started ", 3), 2);
    assert_eq!(skein_lib::bytes::find(&printed, b" ended: "), None);
}

#[test]
fn a_ways_start_call_names_its_goal() {
    let mut goal = delegate(DELEGATE, b"Get the after-landing test suite green");
    goal.recipes = Some(c::WorkRecipes {
        name: Box::from(*b"goal"),
        source: Box::from(*b"project"),
        revision: 1,
        shown: Box::from(*b"Goal"),
    });
    let root = root(&Input {
        delegates: Box::new([goal]),
        rows: Box::new([turn(&[note_call(b"start", b"Delegated tasks: 7", false)])]),
        ..Input::empty()
    });
    let printed = run_frame(&mut view(), &run_tui(), &root, RUN_BEGAN).text();
    assert_eq!(frame_row(&printed, "Started").1, "✦ Started a goal: Get the after-landing test suite green");
}

#[test]
fn a_heard_result_waits_for_the_delegates_ended_document() {
    let (mut root, watches) = f::conversation::root_watching(
        &Input {
            delegates: Box::new([question_delegate(DELEGATE)]),
            rows: Box::new([turn(&[f::delegation_call()]), heard(2, DELEGATE, LOOKS_RIGHT)]),
            ..Input::empty()
        },
        &f::conversation::chat_limits(),
    );
    let mut view = view();
    let tui = run_tui();
    let before = run_frame(&mut view, &tui, &root, RUN_BEGAN).text();
    assert_eq!(frame_row(&before, "Started").1, QUESTION_STARTED);
    assert_eq!(skein_lib::bytes::find(&before, b"The question ended:"), None);
    chat_event(
        &mut root,
        Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::Watched {
                    watch: watches.delegate.unwrap(),
                    event: c::WatchEvent::Delivered(c::Delivery::Task(Box::new(completed_question(DELEGATE)))),
                },
            },
        },
    );
    let after = run_frame(&mut view, &tui, &root, RUN_BEGAN).text();
    assert_eq!(frame_row(&after, "The question ended:").1, QUESTION_ENDED);
}

#[test]
fn an_unread_delegate_call_stays_in_the_run() {
    const NOT_ARRIVED: u64 = 8;
    let root = root(&Input {
        rows: Box::new([turn(&[f::delegate_call(1, &[NOT_ARRIVED]), c::Block::Text(text(b"I'll wait."))])]),
        ..Input::empty()
    });
    let chat = root.pages().chat().unwrap();
    assert!(chat.delegation(root.client(), NOT_ARRIVED).is_none());
    let mut tui = run_tui();
    tui.step(Told::Calls);
    let read = chat::read(&root, &tui, &f::words(), RUN_BEGAN, &[]);
    let [
        chat::TranscriptEntry { entry: Entry::Said(_), .. },
        chat::TranscriptEntry { entry: Entry::Call(call), .. },
        chat::TranscriptEntry { entry: Entry::Agent { .. }, .. },
    ] = read.entries.as_ref()
    else {
        panic!("expected a call between the request and reply: {:?}", read.entries);
    };
    assert_eq!(call.tool.as_ref(), b"delegate");
}

#[test]
fn showing_calls_keeps_delegate_lines_cards_and_text_but_not_their_calls_or_document_writes() {
    let key = c::ProposalKey { proposer: c::Proposer::Task(TASK), number: 13 };
    let mut proposed = call(2, b"propose", br#"{"reason":"Use plain conditions"}"#, false);
    if let c::Block::Call(call) = &mut proposed {
        call.objects = List::from_boxed(Box::new([c::ObjectKey::Proposal(key)]));
    }
    let root = root(&Input {
        proposal: true,
        asking: true,
        rows: Box::new([
            turn(&[
                f::delegation_call(),
                proposed,
                note_call(b"document", "Note 1 revision 1 written · 7 lines".as_bytes(), false),
                c::Block::Text(text(b"Please review the proposal.")),
            ]),
            line(
                2,
                c::Activity::Decided {
                    revision: 1,
                    proposal: Some(c::DecidedProposal { number: key.number, made: true }),
                    llm: None,
                },
            ),
        ]),
        ..Input::empty()
    });
    let mut view = view();
    let mut tui = run_tui();
    let folded = run_frame(&mut view, &tui, &root, RUN_BEGAN).text();
    tui.step(Told::Calls);
    let opened = run_frame(&mut view, &tui, &root, RUN_BEGAN).text();
    for words in ["Please review the proposal.", "Check the records", "Use plain conditions"] {
        let (folded_row, folded_words) = frame_row(&folded, words);
        assert!(folded_words.starts_with("✦ "));
        assert_eq!(frame_row(&opened, words), (folded_row, folded_words));
    }
    for absent in ["▸", "└", "Note 1 revision 1 written"] {
        assert_eq!(skein_lib::bytes::find(&opened, absent.as_bytes()), None);
    }
}
