//! Rows beyond the card window, including standing-role person questions.
use super::{c, d, f, has, look, main, styled};
use d::{Address, Event, pages};
use jig_client::{Down, Readable, Readout, Up, contract::Read};
use skein_lib::{Duration, Env, List, Queue, Time, Token, Wall};
use skein_ui::{Act, Role};
use temper_client_protocol_wire::{self as wire, v1 as w};
use temper_fixtures::client_documents as documents;

const TOTAL: u64 = 29;
const STANDING: u64 = 55;
const CARD: u64 = 121; // Page three; the watch delivers only page one.
const ASKED_BY_CHANGE: u64 = 61;
const ASKED_BY_GOAL: u64 = 62;
const MILESTONE: u64 = 63;
const RELAYED_QUESTION: u64 = 3;
const GOAL_TITLE: &[u8] = b"Export manifest";
const MILESTONE_TITLE: &[u8] = b"Ship the export";
const RETRY_FIRST: Duration = Duration::from_secs(1);
const RETRY_SECOND: Duration = Duration::from_secs(2);
const GROUP: &str = "Start a goal for each?\n\nNone blocks a landing.\nGroup: bugs · in temper\nFindings: 1/2 1/8 1/10\nChoice: One goal for all\nChoice: A goal for each (recommended)";

fn limits() -> d::Limits {
    let mut limits = f::needs::limits();
    limits.client.domain.reads = 16;
    limits.client.domain.rows = 8;
    limits
}
fn event(root: &mut d::Domain, event: Event, out: &mut Queue<d::Request>) {
    d::step(root, &Env { now: Time::ZERO, wall: f::NOW, limits: limits() }, event, out);
}
fn object(number: u64) -> c::ObjectKey {
    if number <= 14 {
        c::ObjectKey::Question { task: number.checked_add(100).unwrap(), message: number }
    } else {
        c::ObjectKey::PersonTask(number.checked_add(100).unwrap())
    }
}
fn title(number: u64) -> Box<[u8]> {
    skein_lib::bytes::concat(&[b"Need ", skein_lib::Decimal::of(number).as_bytes()])
}
fn entries(start: u64, end: u64) -> List<c::InboxEntry> {
    let mut rows = List::uncapped();
    for number in start..end {
        let mut row = documents::entry(object(number), f::PROJECT, number, Wall::from_nanos(number), None);
        let mut chip = f::task::document().chip;
        chip.task = number.checked_add(100).unwrap();
        chip.title = f::task::document_words(&title(number));
        row.task = if number == 29 {
            c::TaskLink::Stored { number: chip.task, status: None }
        } else if number == 28 {
            c::TaskLink::Retained { chip, at: None }
        } else {
            c::TaskLink::Live(chip)
        };
        rows.push(row).unwrap();
    }
    rows
}
fn question(task: u64, message: u64) -> c::ReadValue {
    let mut chip = f::task::document().chip;
    chip.task = task;
    chip.title = f::task::document_words(&title(message));
    c::ReadValue::Question(Box::new(c::Question {
        task: chip,
        from: None,
        message,
        words: f::needs::words(if message == 1 {
            "One medium finding?\nFindings: 1/10\nChoice: Yes"
        } else {
            "Choose?\nChoice: Yes\nChoice: No"
        }),
        since: Wall::from_nanos(message),
        acts: f::needs::offers(&[c::ActKind::Answer]),
        ending: None,
    }))
}
fn person(task: u64) -> c::ReadValue {
    let mut person = f::needs::person();
    person.task.task = task;
    person.task.title = f::task::document_words(&title(task.checked_sub(100).unwrap()));
    person.requester = c::Requester::Task(STANDING);
    person.spec.specification.words = f::needs::words(GROUP);
    person.contract = c::TaskContractDocument::Report { words: 4096 };
    person.since = Some(Wall::from_nanos(task.checked_sub(100).unwrap()));
    person.acts = f::needs::offers(&[c::ActKind::Answer]);
    c::ReadValue::PersonTask(Box::new(person))
}
fn answer(root: &mut d::Domain, read: Token, value: c::ReadValue, out: &mut Queue<d::Request>) {
    event(
        root,
        Event::Client {
            event: jig_client::Event::Up {
                up: Up::ReadDone { read, result: Readout::Jig(c::ReadResult::Value(value)) },
            },
        },
        out,
    );
}
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "the fixture answers its independent needs reads and findings and decisions watches together"
)]
#[expect(clippy::too_many_lines, reason = "the paging fixture settles each scripted read and findings filter together")]
fn settle(root: &mut d::Domain, out: &mut Queue<d::Request>, size: u64, total: u64) -> u32 {
    let mut pages = 0_u32;
    while let Some(request) = out.pop() {
        match request {
            d::Request::Unlinked {
                request: jig_client::UnlinkedRequest::Down { down: Down::Read { read, what: Readable::Jig(what) } },
            } => {
                let value = match what {
                    Read::Inbox { group: c::InboxReadGroup::Needs, after, .. } => {
                        let start = match after {
                            Some(cursor) => u64::from(*cursor.value.bytes().first().unwrap()),
                            None => 1,
                        };
                        let end = start.checked_add(size).unwrap().min(total.checked_add(1).unwrap());
                        pages = pages.checked_add(1).unwrap();
                        c::ReadValue::Inbox(Box::new(c::InboxPage {
                            rows: entries(start, end),
                            before: None,
                            after: if end <= total {
                                Some(c::Cursor::new(Box::new([u8::try_from(end).unwrap()]), 1).unwrap())
                            } else {
                                None
                            },
                            cut: false,
                            selection: None,
                        }))
                    }
                    Read::Inbox { group: c::InboxReadGroup::Updates, .. } => {
                        c::ReadValue::Inbox(Box::new(c::InboxPage {
                            rows: List::uncapped(),
                            before: None,
                            after: None,
                            cut: false,
                            selection: None,
                        }))
                    }
                    Read::Question { task, message } => question(task, message),
                    Read::PersonTask { task } => person(task),
                    Read::Task { task } => asker_document(task),
                    _ => continue,
                };
                answer(root, read, value, out);
            }
            d::Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down { down: Down::Read { read, what: Readable::Family { record, .. } } },
            } => {
                if let Some(w::Reading { read: w::Read::Need(_) }) = wire::decode_reading(&record.bytes, &w::CEILINGS) {
                    f::playground_record(root, read, None);
                }
            }
            d::Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down {
                        down: Down::Open { watch, subject: jig_client::Watchable::Family { record, .. }, .. },
                    },
            } => {
                let Some(watching) = wire::decode_watching(&record.bytes, &w::CEILINGS) else { continue };
                let bytes = match watching.watch {
                    w::Watch::Decided(subject) => wire::decisions(&w::Decisions {
                        project: subject.project,
                        rows: List::with_capacity(0),
                        asked: List::with_capacity(0),
                        cut: false,
                    }),
                    w::Watch::Findings(subject) => wire::findings(&w::Findings {
                        reds_owed: 0,
                        project: subject.project,
                        rows: List::from_boxed(
                            if subject.project == f::PROJECT
                                && !match subject.filter {
                                    w::FindingsFilter::Triage(filter) => filter.mine,
                                    w::FindingsFilter::Goal(_)
                                    | w::FindingsFilter::Milestone(_)
                                    | w::FindingsFilter::Piece(_) => false,
                                }
                            {
                                f::groups::bugs()
                            } else {
                                Box::default()
                            },
                        ),
                        areas: List::with_capacity(0),
                        triager: None,
                        holder: w::Holder::Party(w::HolderParty { number: 1 }),
                        cut: false,
                        areas_from: None,
                        roles_from: None,
                    }),
                    _ => continue,
                };
                event(
                    root,
                    Event::Client {
                        event: jig_client::Event::Up {
                            up: Up::FamilyDelivered {
                                watch,
                                record: jig_client::Family {
                                    family: wire::FORGE,
                                    version: wire::CLIENT_VERSION,
                                    bytes,
                                },
                                digest: [0; 32],
                            },
                        },
                    },
                    out,
                );
            }
            _ => {}
        }
    }
    pages
}
fn asker_document(task: u64) -> c::ReadValue {
    let mut document = f::task::document();
    document.chip.task = task;
    document.project = f::PROJECT;
    document.chip.details.details.project = f::PROJECT;
    document.chip.title = f::task::document_words(match task {
        STANDING => b"Standing triager",
        ASKED_BY_GOAL => GOAL_TITLE,
        _ => b"Worker",
    });
    document.lineage.clear();
    document.lineage_chips.clear();
    document.goal = None;
    if task == ASKED_BY_CHANGE {
        document.chip.executor = c::ChipExecutor::Procedure { connector: wire::FORGE, kind: 2 };
        document.chip.details.details.executor = c::Executor::Procedure { connector: wire::FORGE, code: 2 };
    } else if task == ASKED_BY_GOAL {
        document.goal = Some(task);
        document.requester = c::Requester::Task(MILESTONE);
        let mut milestone = document.chip.clone();
        milestone.task = MILESTONE;
        milestone.title = f::task::document_words(MILESTONE_TITLE);
        milestone.details.details.executor =
            c::Executor::Procedure { connector: jig_client::shapes::RECURRING, code: jig_client::shapes::GATHERING };
        document.lineage_chips = List::from_boxed(Box::new([milestone]));
    }
    c::ReadValue::Task(Box::new(document))
}

fn paged() -> (d::Domain, Token) {
    let (root, watch, _) = paged_with(super::Filter::ALL, None);
    // The global list has an eight-card window but keeps all the paged rows.
    let inbox = root.pages().inbox().unwrap();
    assert_eq!(inbox.cards.len(), 8);
    assert_eq!(inbox.rows.len(), 29);
    (root, watch)
}

fn paged_with(
    filter: super::Filter,
    playground: Option<(u32, bool, w::PlaygroundState)>,
) -> (d::Domain, Token, Option<Token>) {
    let (mut root, _, _, _, _, forges, _, standing) = f::root_at_with_values(
        Address::Settings { project: f::PROJECT },
        &limits(),
        b"Shop",
        playground,
        None,
        None,
        Some(&[]),
        true,
    );
    let mut out = Queue::uncapped();
    event(&mut root, Event::Went { place: d::Place::Address(Address::Inbox { filter }) }, &mut out);
    let cards = f::needs::cards_watch(&out).expect("the page opens its card watch");
    let inbox =
        documents::inbox(entries(1, 9), u32::try_from(TOTAL).unwrap(), c::Count { value: 0, limited: false }, 0, true);
    for watch in [standing.unwrap(), cards] {
        event(
            &mut root,
            Event::Client { event: jig_client::Event::Up { up: documents::inbox_delivery(watch, inbox.clone()) } },
            &mut out,
        );
    }
    assert_eq!(settle(&mut root, &mut out, 8, TOTAL), 4);
    (root, cards, forges)
}
fn view(root: &d::Domain, browser: bool) -> crate::View {
    let words = if browser { f::browser_words() } else { f::words() };
    let domain = limits();
    let envelope = crate::Limits::of(&domain, &words).unwrap();
    let mut view = crate::View::new(&envelope, &domain, words, f::FORGE);
    crate::build(&mut view, root, f::NOW, &mut Queue::with_capacity(envelope.tree.patches));
    view
}
fn rows(view: &crate::View) -> Vec<&skein_ui::Node> {
    main(view).iter().filter(|n| n.styles.as_slice().contains(&look::NEED_ROW)).collect()
}

#[test]
fn every_paged_need_has_a_row_and_the_terminal_keeps_its_task_link() {
    let (root, _) = paged();
    let mut view = view(&root, true);
    assert!(has(&view, "Needs you · 29".as_bytes()));
    assert_eq!(rows(&view).len(), 29);
    let all = root.pages().needs().all(root.pages().inbox().unwrap(), root.forge().approvals());
    for (index, need) in all.iter().enumerate() {
        let number = if index == 28 { 1 } else { u64::try_from(index).unwrap() + 2 };
        let expected = object(number);
        let actual = match need {
            pages::findings::Need::Existing(need) => need.object().expect("fixture has an object"),
            pages::findings::Need::Row(row) => row.card_key(),
        };
        assert_eq!(actual, expected);
    }
    assert_eq!(all.len(), 29);
    let closed: Vec<_> = rows(&view).iter().map(|row| row.id).collect();
    for (index, row) in closed.iter().enumerate().skip(7).take(21) {
        let at = view.tree().nodes().iter().position(|n| n.id == *row).unwrap();
        let nodes = super::super::inbox::subtree(view.tree(), at);
        let number = u64::try_from(index).unwrap() + 2;
        let name = title(number);
        let short =
            nodes.iter().find(|node| node.styles.as_slice().contains(&look::NEED_UNREAD)).expect("unread title");
        assert_eq!(short.name.as_deref(), Some(if number == 29 { b"T129".as_slice() } else { name.as_ref() }));
        assert!(nodes.iter().any(|node| node.styles.as_slice().contains(&look::NEED_ROW_SOURCE)
            && node.name.as_deref().unwrap().starts_with("in Shop › ".as_bytes())));
        assert!(
            nodes
                .iter()
                .any(|node| node.name.as_deref() == Some(if number > 14 { b"person task" } else { b"question" }))
        );
        assert!(skein_lib::bytes::find(&f::nodes_text(nodes), b"0 s").is_some());
        let key = if number > 14 {
            super::NeedKey::Task { task: number + 100, at: Some(super::TaskNeed::PersonTask) }
        } else {
            super::NeedKey::Task { task: number + 100, at: Some(super::TaskNeed::Question(number)) }
        };
        super::check_link(&mut view, &root, *row, &super::need_address(super::Filter::ALL, key));
    }
    let mut terminal = self::view(&root, false);
    let tree = terminal.tree();
    let list =
        tree.nodes().iter().position(|n| n.role == Role::List && n.name.as_deref() == Some(b"Needs you")).unwrap();
    let items = super::super::inbox::subtree(tree, list);
    assert_eq!(items.iter().filter(|n| n.role == Role::Item).count(), 29);
    let item =
        items.iter().find(|n| n.role == Role::Item && n.name.as_deref() == Some(b"Person task from T120")).unwrap();
    let text =
        f::nodes_text(super::super::inbox::subtree(tree, tree.nodes().iter().position(|n| n.id == item.id).unwrap()));
    assert!(skein_lib::bytes::find(&text, "Shop › T120 Need 20".as_bytes()).is_some());
    assert!(skein_lib::bytes::find(&text, b"Person task").is_some());
    assert!(skein_lib::bytes::find(&text, b"under 1 min").is_some());
    let open = f::find(tree, Role::Link, "Open T120 ↗".as_bytes()).unwrap();
    assert_eq!(
        crate::act(&mut terminal, open, Act::Press),
        Some(d::Action::Pages(pages::Act::Go { address: Address::Task { task: 120 } }))
    );
}

fn open_chat_card() -> (d::Domain, Token, Queue<d::Request>) {
    let (root, _) = paged();
    open_relay(root)
}

fn open_relay(mut root: d::Domain) -> (d::Domain, Token, Queue<d::Request>) {
    let key = super::NeedKey::Task { task: CARD, at: Some(super::TaskNeed::PersonTask) };
    let address = super::need_address(super::filter(&root), key);
    let mut out = Queue::uncapped();
    event(&mut root, Event::Went { place: d::Place::Address(address) }, &mut out);
    let (card, provenance) = card_reads(&out, CARD);
    let c::ReadValue::PersonTask(mut person) = person(CARD) else { panic!("person task fixture") };
    person.address = c::PersonAddress::Party(1);
    person.spec.specification.words = f::needs::words(
        "Which checksum should it use?\n\nThe export needs a checksum.\n\nYour work asks: Which checksum belongs in the manifest?\n\nChoice: BLAKE3\nChoice: SHA-256",
    );
    // These are the only two reads the detail asks of this card. Consume the
    // outgoing fixtures first so they cannot overwrite the supplied answers.
    out = Queue::uncapped();
    answer(&mut root, card, c::ReadValue::PersonTask(person), &mut out);
    (root, provenance, out)
}

fn chat_card_part(asker: u64, path: List<w::NeedNode>) -> Readout {
    use w::Record;
    let part = w::NeedPart {
        requester: None,
        milestone: None,
        goal: None,
        path,
        card: Some(w::NeedCard {
            asker,
            question: RELAYED_QUESTION,
            reach: w::Reach {
                kind: w::ReachKind::Dependency,
                class: w::ReachClass::Ask,
                reason: w::ReachReason::Always,
                under: 0,
                sets: 0,
                matched: 0,
                dial: w::ReachDial::AsSet,
                words: Box::default(),
            },
        }),
    };
    Readout::Family { family: wire::FORGE, record: Some(part.encode(&w::CEILINGS).unwrap()) }
}

fn read_result(root: &mut d::Domain, now: Time, read: Token, result: Readout, out: &mut Queue<d::Request>) {
    d::step(
        root,
        &Env { now, wall: f::NOW, limits: limits() },
        Event::Client { event: jig_client::Event::Up { up: Up::ReadDone { read, result } } },
        out,
    );
}

#[test]
fn a_paged_chat_card_draws_the_original_asker_without_a_watch_part() {
    let goal_path = List::from_boxed(Box::new([
        w::NeedNode { task: ASKED_BY_GOAL, kind: w::NeedNodeKind::Goal },
        w::NeedNode { task: STANDING, kind: w::NeedNodeKind::Chat },
    ]));
    // A relay longer than four nodes keeps the card facts but has no path.
    let long_relay_path = List::with_capacity(0);
    for (asker, title, path, why, quote) in [
        (
            ASKED_BY_GOAL,
            GOAL_TITLE,
            goal_path,
            b"This goal always asks you".as_slice(),
            "The goal asked: “Which checksum belongs in the manifest?”",
        ),
        (
            ASKED_BY_CHANGE,
            b"Worker".as_slice(),
            long_relay_path,
            b"This change always asks you".as_slice(),
            "The change asked: “Which checksum belongs in the manifest?”",
        ),
    ] {
        let (mut root, provenance, mut out) = open_chat_card();
        read_result(&mut root, Time::ZERO, provenance, chat_card_part(asker, path), &mut out);
        settle(&mut root, &mut out, 8, TOTAL);
        let mut view = view(&root, true);
        super::detail(&view);
        assert!(has(&view, why));
        assert!(has(&view, quote.as_bytes()));
        assert!(!has(&view, b"Your work asks:"));
        let link = f::find(view.tree(), Role::Link, title).expect("the asker's title");
        super::check_link(&mut view, &root, link, &Address::Work { task: asker });
        assert!(f::find(view.tree(), Role::Button, b"SHA-256").is_some());
    }
}

#[test]
fn a_tour_recognizes_its_question_on_a_paged_chat_card() {
    let filter = super::Filter { project: Some(f::PROJECT), ..super::Filter::ALL };
    let (root, _, forges) = paged_with(filter, Some((f::PROJECT, true, w::PlaygroundState::Running)));
    let (mut root, provenance, mut out) = open_relay(root);
    // The part names the question even when a long relay omits the path.
    read_result(&mut root, Time::ZERO, provenance, chat_card_part(ASKED_BY_GOAL, List::with_capacity(0)), &mut out);
    settle(&mut root, &mut out, 8, TOTAL);
    let reached = w::TourReached {
        step: 2,
        revision: 1,
        focus: Some(w::TourFocus::Need(w::TourNeed { task: STANDING, message: RELAYED_QUESTION })),
        since: None,
    };
    let mut tour = f::playground::answer(Some(reached), false);
    let pair = tour.tours.get_mut(0).unwrap();
    pair.chat = Some(STANDING);
    pair.steps.get_mut(1).unwrap().when = w::TourWhen::Question;
    f::playground::refresh(&mut root, &limits(), forges.unwrap(), 1, &tour);
    let view = f::browser_page_view(&root);
    let panel = super::styled_nodes(&view, look::PLAYGROUND_PANEL);
    assert!(skein_lib::bytes::find(&f::nodes_text(panel), b"This page: choose an answer").is_some());
    assert!(f::find(view.tree(), Role::Button, b"Answer on Needs you").is_none());
    assert!(f::find(view.tree(), Role::Button, b"SHA-256").is_some());
}

fn open_relay_with_asker_pending() -> (d::Domain, Token) {
    let (mut root, provenance, mut out) = open_chat_card();
    settle(&mut root, &mut out, 8, TOTAL);
    read_result(&mut root, Time::ZERO, provenance, chat_card_part(ASKED_BY_GOAL, List::with_capacity(0)), &mut out);
    (root, asker_read(&out).expect("ordinary task read for the original asker"))
}

#[test]
fn a_paged_chat_card_recovers_asker_links_after_busy_and_limit() {
    let (mut root, mut read) = open_relay_with_asker_pending();
    let mut now = Time::ZERO;
    let mut out = Queue::uncapped();
    for (failure, wait) in TRANSIENT_READS {
        read_result(&mut root, now, read, failure, &mut out);
        assert_eq!(asker_read(&out), None, "no immediate read");
        let at = now.saturating_add(wait);
        assert_eq!(pages::next_deadline(root.pages()), Some(at));
        d::fire(&mut root, &Env { now, wall: f::NOW, limits: limits() }, &mut out);
        assert_eq!(asker_read(&out), None, "no early read");
        now = at;
        d::fire(&mut root, &Env { now, wall: f::NOW, limits: limits() }, &mut out);
        read = asker_read(&out).expect("retry of the same asker");
        out = Queue::uncapped();
    }
    let result = Readout::Jig(c::ReadResult::Value(asker_document(ASKED_BY_GOAL)));
    read_result(&mut root, now, read, result, &mut out);
    let mut view = view(&root, true);
    for (title, task) in [(GOAL_TITLE, ASKED_BY_GOAL), (MILESTONE_TITLE, MILESTONE)] {
        let link = f::find(view.tree(), Role::Link, title).expect("the recovered title");
        super::check_link(&mut view, &root, link, &Address::Work { task });
    }
    assert_eq!(pages::next_deadline(root.pages()), None);
}

#[test]
fn a_refused_asker_read_is_not_retried() {
    let (mut root, read) = open_relay_with_asker_pending();
    let mut out = Queue::uncapped();
    let refused = Readout::Jig(c::ReadResult::None(c::ReadNone::Refused));
    read_result(&mut root, Time::ZERO, read, refused, &mut out);
    let now = Time::ZERO.saturating_add(RETRY_FIRST);
    d::fire(&mut root, &Env { now, wall: f::NOW, limits: limits() }, &mut out);
    assert_eq!(asker_read(&out), None);
    assert_eq!(pages::next_deadline(root.pages()), None);
    let view = view(&root, true);
    assert!(f::find(view.tree(), Role::Link, GOAL_TITLE).is_none());
    assert!(f::find(view.tree(), Role::Button, b"SHA-256").is_some());
}

fn asker_read(out: &Queue<d::Request>) -> Option<Token> {
    let mut asker = None;
    for request in out {
        if let d::Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down: Down::Read { read, what: Readable::Jig(Read::Task { task: ASKED_BY_GOAL }) },
                },
        } = request
        {
            assert!(asker.replace(*read).is_none());
        }
    }
    asker
}

const TRANSIENT_READS: [(Readout, Duration); 2] =
    [(Readout::Jig(c::ReadResult::None(c::ReadNone::Busy)), RETRY_FIRST), (Readout::Limit, RETRY_SECOND)];

#[test]
fn a_paged_chat_card_recovers_provenance_after_busy_and_limit() {
    let (mut root, mut read, mut out) = open_chat_card();
    let mut now = Time::ZERO;
    for (failure, wait) in TRANSIENT_READS {
        read_result(&mut root, now, read, failure, &mut out);
        assert_eq!(need_read(&out, CARD), None, "no immediate read");
        let at = now.saturating_add(wait);
        assert_eq!(pages::next_deadline(root.pages()), Some(at));
        d::fire(&mut root, &Env { now, wall: f::NOW, limits: limits() }, &mut out);
        assert_eq!(need_read(&out, CARD), None, "no early read");
        now = at;
        d::fire(&mut root, &Env { now, wall: f::NOW, limits: limits() }, &mut out);
        read = need_read(&out, CARD).expect("retry of the same scoped card");
        out = Queue::uncapped();
    }
    read_result(&mut root, now, read, chat_card_part(ASKED_BY_CHANGE, List::with_capacity(0)), &mut out);
    settle(&mut root, &mut out, 8, TOTAL);
    let view = view(&root, true);
    assert!(has(&view, b"This change always asks you"));
    assert_eq!(pages::next_deadline(root.pages()), None);
}

#[test]
fn an_absent_card_part_is_not_retried() {
    for unavailable in
        [Readout::Family { family: wire::FORGE, record: None }, Readout::Jig(c::ReadResult::None(c::ReadNone::Refused))]
    {
        let (mut root, read, mut out) = open_chat_card();
        read_result(&mut root, Time::ZERO, read, unavailable, &mut out);
        let now = Time::ZERO.saturating_add(RETRY_FIRST);
        d::fire(&mut root, &Env { now, wall: f::NOW, limits: limits() }, &mut out);
        assert_eq!(need_read(&out, CARD), None);
        assert_eq!(pages::next_deadline(root.pages()), None);
        let view = view(&root, true);
        super::detail(&view);
        assert!(f::find(view.tree(), Role::Button, b"SHA-256").is_some());
    }
}

fn card_reads(out: &Queue<d::Request>, wanted: u64) -> (Token, Token) {
    let mut card = None;
    for request in out {
        let d::Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down: Down::Read { read, what } } } =
            request
        else {
            continue;
        };
        if let Readable::Jig(Read::PersonTask { task }) = what
            && *task == wanted
        {
            assert!(card.replace(*read).is_none());
        }
    }
    (
        card.expect("the addressed card read"),
        need_read(out, wanted).expect("a point read not limited to the watch rows"),
    )
}

fn need_read(out: &Queue<d::Request>, wanted: u64) -> Option<Token> {
    let mut provenance = None;
    for request in out {
        if let d::Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down: Down::Read { read, what: Readable::Family { scope, window, record } },
                },
        } = request
            && let Some(w::Reading { read: w::Read::Need(point) }) = wire::decode_reading(&record.bytes, &w::CEILINGS)
        {
            assert_eq!((*scope, window), (c::Scope::Project(f::PROJECT), &c::Window { rows: 0, after: None }));
            assert_eq!((point.project, point.task), (f::PROJECT, wanted));
            assert!(provenance.replace(*read).is_none());
        }
    }
    provenance
}

#[test]
#[expect(clippy::wildcard_enum_match_arm, reason = "the test extracts only outgoing card reads")]
fn opening_the_twentieth_row_reads_once_then_draws_the_standing_tasks_group() {
    let (mut root, watch) = paged();
    let mut view = view(&root, true);
    let id = rows(&view)[19].id;
    let action = crate::act(&mut view, id, Act::Press).unwrap();
    let key = super::NeedKey::Task { task: 121, at: Some(super::TaskNeed::PersonTask) };
    let address = super::need_address(super::Filter::ALL, key);
    assert_eq!(action, super::go(address.clone()));
    let mut out = Queue::uncapped();
    event(&mut root, Event::Went { place: d::Place::Address(address.clone()) }, &mut out);
    let reads: Vec<_> = out
        .iter()
        .filter_map(|request| match request {
            d::Request::Unlinked {
                request: jig_client::UnlinkedRequest::Down { down: Down::Read { read, what: Readable::Jig(what) } },
            } => Some((*read, what.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(reads.len(), 1);
    assert_eq!(reads[0].1, Read::PersonTask { task: 121 });
    let pending = self::view(&root, true);
    super::detail(&pending);
    assert!(has(&pending, b"Need 21"));
    assert!(has(&pending, "Reading need…".as_bytes()));
    assert!(f::find(pending.tree(), Role::Button, b"A goal for each").is_none());
    super::assert_place(&pending, b"20 of 29");
    settle(&mut root, &mut out, 8, TOTAL);
    let view = self::view(&root, true);
    super::detail(&view);
    super::assert_place(&view, b"20 of 29");
    assert!(has(&view, b"Standing triager"));
    assert!(has(&view, b"3 bugs"));
    assert!(has(&view, b"in temper"));
    assert!(f::find(view.tree(), Role::Button, b"A goal for each").is_some());
    // Repaginate a shorter delivery; the same URL and its card survive both the partial and whole answer.
    let total = TOTAL - 2;
    let list =
        documents::inbox(entries(1, 7), u32::try_from(total).unwrap(), c::Count { value: 0, limited: false }, 0, true);
    event(
        &mut root,
        Event::Client { event: jig_client::Event::Up { up: documents::inbox_delivery(watch, list) } },
        &mut out,
    );
    assert_eq!(root.pages().address(), &address);
    super::assert_place(&self::view(&root, true), b"20 of 29");
    assert_eq!(settle(&mut root, &mut out, 6, total), 5);
    assert_eq!(root.pages().address(), &address);
    let refreshed = self::view(&root, true);
    super::assert_place(&refreshed, b"20 of 27");
    assert!(f::find(refreshed.tree(), Role::Button, b"A goal for each").is_some());
    let inbox = root.pages().inbox().unwrap();
    assert_eq!(inbox.cards.len(), 8);
    assert!(!inbox.cards.iter().any(|card| card.object == object(8)));
    assert_eq!(root.pages().needs().all(inbox, root.forge().approvals()).len(), usize::try_from(total).unwrap());
    let pages::home::Needs::Count { count, .. } = root.pages().needs().counted(inbox, root.forge().approvals()) else {
        panic!("known count")
    };
    assert_eq!(count, u32::try_from(total).unwrap());
    let pages::home::Needs::Count { count, .. } = pages::all_home::facts(&root, f::NOW).needs else {
        panic!("Home's count is known")
    };
    assert_eq!(count, u32::try_from(total).unwrap());
    let group = styled(&view, look::FINDING_ROWS);
    let index = view.tree().nodes().iter().position(|n| n.id == group.id).unwrap();
    assert_eq!(super::super::inbox::subtree(view.tree(), index).iter().filter(|n| n.role == Role::Item).count(), 3);
}
