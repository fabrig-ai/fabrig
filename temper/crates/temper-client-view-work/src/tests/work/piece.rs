//! The four Work page states through the page's ordinary watches and reads.
mod timeline;

use super::{
    Fixture, NOW, RECENT, change_part_with_word, ended_page, f, family_part, has, limits, line, list, styled,
    subtree_text, text, title_link,
};
use crate::{
    bindings::Bindings,
    look,
    pages::work::piece,
    words::{Times, Words},
};
use jig_client::{Down, Readable, UnlinkedRequest, Up, Watchable, contract as c};
use skein_lib::{List, Token, Wall};
use skein_ui::{Builder, Fraction, Node, Role, Run, State, Style, Tree};
use temper_client_domain::{Action, Address, Event, Request, pages::Act};
use temper_client_protocol_wire::{
    self as wire,
    v1::{self as w, Record},
};
use temper_fixtures::client_documents::{entry, offered_ways};

const MILESTONE: u64 = 101;
const GOAL: u64 = 104;
const FORGE_CHANGE: c::ChipExecutor = c::ChipExecutor::Procedure { connector: wire::FORGE, kind: 2 };
const CLOSER: u64 = 111;
const ASK: u64 = 77;
const AT: Wall = Wall::from_nanos(RECENT);
const MILESTONE_TITLE: &[u8] = b"Files between a chat and its person";
const GOAL_TITLE: &[u8] = b"Files in the terminal";
const QUESTION: &[u8] = b"Leave reading a pasted path for later?";
const WAY: &[u8] = b"test-by-area";
const FULL_COMMIT: &[u8] = b"235bded58146884494f367838f1cbba2afe64239\nLanded";

fn document(number: u64, title: &[u8], way: &[u8]) -> c::Task {
    let mut task = f::goal::document();
    task.chip.task = number;
    task.chip.title = text(title);
    task.work = number;
    task.made = AT;
    task.acts = f::goal::offers(&[c::ActKind::Stop, c::ActKind::Cancel, c::ActKind::Message]);
    task.recipes =
        Some(c::WorkRecipes { name: way.into(), source: b"test".as_slice().into(), revision: 1, shown: way.into() });
    task
}

fn act(page: &mut Fixture, act: Action) {
    page.event(Event::Act { action: act });
}

fn requested_watch(page: &Fixture, wanted: &Watchable) -> Token {
    for request in &page.out {
        if let Request::Unlinked { request: UnlinkedRequest::Down { down: Down::Open { watch, subject, .. } } } =
            request
            && subject == wanted
        {
            return *watch;
        }
    }
    panic!("expected {wanted:?}");
}

fn open(task: &c::Task) -> Fixture {
    let mut page = Fixture::at(Address::Work { task: task.chip.task });
    let watch = requested_watch(&page, &Watchable::Jig(c::Subject::Task { task: task.chip.task }));
    page.up(Up::Watched { watch, event: c::WatchEvent::Delivered(c::Delivery::Task(Box::new(task.clone()))) });
    page
}

// The header and timeline clock examples use different making times.
fn timeline_document(page: &mut Fixture, made: Wall) {
    let mut task = page.root.pages().piece().unwrap().document().unwrap().clone();
    task.made = made;
    let watch = requested_watch(page, &Watchable::Jig(c::Subject::Task { task: task.chip.task }));
    page.up(Up::Watched { watch, event: c::WatchEvent::Delivered(c::Delivery::Task(Box::new(task))) });
}

fn table(page: &mut Fixture, task: u64, live: &[c::TaskLine], ended: &[c::TaskLine]) {
    let mut kids = None;
    let mut endings = None;
    for request in &page.out {
        if let Request::Unlinked { request: UnlinkedRequest::Down { down } } = request {
            match down {
                Down::Open { watch, subject: Watchable::Jig(c::Subject::Tasks { query, .. }), .. }
                    if query.parent == Some(task) =>
                {
                    kids = Some(*watch);
                }
                Down::Read { read, what: Readable::Jig(c::Read::Tasks { query, .. }) }
                    if query.parent == Some(task) && query.phase == Some(c::PhaseClass::Ended) =>
                {
                    endings = Some(*read);
                }
                Down::Save { .. }
                | Down::Erase { .. }
                | Down::Send { .. }
                | Down::Open { .. }
                | Down::Continue { .. }
                | Down::Close { .. }
                | Down::Read { .. } => {}
            }
        }
    }
    page.live(kids.expect("direct parts watch"), live);
    page.answer(endings.expect("ended parts read"), ended_page(ended));
}

fn read(page: &Fixture, wanted: &c::Read) -> Token {
    for request in &page.out {
        if let Request::Unlinked {
            request: UnlinkedRequest::Down { down: Down::Read { read, what: Readable::Jig(what) } },
        } = request
            && what == wanted
        {
            return *read;
        }
    }
    panic!("expected {wanted:?}");
}

fn questions(page: &mut Fixture, parent: u64, askers: &[&c::Chip]) {
    let mut rows = List::uncapped();
    for (index, asker) in askers.iter().enumerate() {
        let at = if index == 0 { AT } else { NOW };
        let message = ASK.checked_add(u64::try_from(index).unwrap()).unwrap();
        let mut row = entry(c::ObjectKey::Question { task: asker.task, message }, f::PROJECT, 1, at, None);
        row.task = c::TaskLink::Live((*asker).clone());
        rows.push(row).unwrap();
    }
    let token = read(
        page,
        &c::Read::Inbox {
            group: c::InboxReadGroup::Needs,
            project: Some(f::PROJECT),
            kind: None,
            goal: Some(parent),
            after: None,
        },
    );
    page.answer(
        token,
        c::ReadValue::Inbox(Box::new(c::InboxPage { selection: None, cut: false, rows, before: None, after: None })),
    );
    // Scoped reads fetch the exact question, using the normal cards.
    for (index, asker) in askers.iter().enumerate().rev() {
        let at = if index == 0 { AT } else { NOW };
        let message = ASK.checked_add(u64::try_from(index).unwrap()).unwrap();
        let token = read(page, &c::Read::Question { task: asker.task, message });
        page.answer(
            token,
            c::ReadValue::Question(Box::new(c::Question {
                task: (*asker).clone(),
                from: Some(c::Requester::Task(asker.task)),
                message,
                words: text(QUESTION),
                since: at,
                acts: f::goal::offers(&[c::ActKind::Answer]),
                ending: None,
            })),
        );
    }
}

fn family(page: &mut Fixture, watch: Token, bytes: Box<[u8]>) {
    page.up(Up::FamilyDelivered {
        watch,
        record: jig_client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes },
        digest: [0; 32],
    });
}

fn ways(page: &mut Fixture, names: &[&[u8]], position: u32, headline: &[u8], line: Option<&[u8]>) {
    let subject = temper_client_domain::pages::project_ways::watch(f::PROJECT, &limits().forge).unwrap();
    let watch = requested_watch(page, &subject);
    let mut panel = offered_ways(f::PROJECT, names);
    let way = panel.offered.get_mut(position).unwrap();
    way.headline = headline.into();
    way.line = match line {
        Some(line) => Some(line.into()),
        None => None,
    };
    family(page, watch, wire::ways_panel(&panel));
}

fn reds(page: &mut Fixture, task: u64) {
    finding_rows(page, task, &[], 1);
}

fn finding_rows(page: &mut Fixture, task: u64, rows: &[w::FindingRow], count: u32) {
    let wanted = w::Watch::Findings(w::FindingsSubject {
        project: f::PROJECT,
        filter: w::FindingsFilter::Piece(w::FindingsPiece { task }),
    });
    let bounds = temper_client_domain::forge::wire_limits(&limits().forge).unwrap();
    let mut found = None;
    for request in &page.out {
        if let Request::Unlinked {
            request: UnlinkedRequest::Down { down: Down::Open { watch, subject: Watchable::Family { record, .. }, .. } },
        } = request
            && let Ok(value) = w::Watching::decode(&bounds, &mut skein_lib::Reader::new(&record.bytes))
            && value.watch == wanted
        {
            found = Some(*watch);
            break;
        }
    }
    let watch = found.expect("piece reds watch");
    let mut panel = f::goal::reds(f::PROJECT, rows, false);
    panel.reds_owed = count;
    family(page, watch, wire::findings(&panel));
}

fn report(page: &mut Fixture, task: u64) {
    let scope = c::NoteScope::Task { project: f::PROJECT, task };
    let token = read(
        page,
        &c::Read::Notes {
            scope: scope.clone(),
            description: Some(c::Text::new(b"report: ".as_slice().into(), 1024).unwrap()),
            after: None,
        },
    );
    page.answer(
        token,
        c::ReadValue::Notes(Box::new(c::NotePage {
            cut: false,
            before: None,
            after: None,
            rows: list(&[c::Note {
                number: 1,
                revision: c::Revision { value: 1 },
                scope,
                description: text(b"report: The other two parts have landed."),
                body: text(b"PRIVATE REPORT BODY, PR #938105, task 1000041, model hidden-test-model, 992991 budget"),
                writer: c::NoteAuthor::Task { task, attempt: 1 },
                tasks: List::uncapped(),
                acts: List::uncapped(),
                changed: Some(AT),
                cut: false,
            }]),
        })),
    );
}

fn part(number: u64, parent: u64, title: &[u8], recipe: &[u8]) -> c::TaskLine {
    let mut row = line(number, title);
    row.requester = c::Requester::Task(parent);
    row.flags.conversation = false;
    row.work = MILESTONE;
    row.recipe = Some(recipe.into());
    row.tracked = None;
    row.ordinary_delegates = c::OrdinaryDelegates::ZERO;
    row.chip.phase = c::Phase::Running;
    row.chip.details.phase = c::ChipPhase::Active(c::RunStage::Idle);
    row
}

fn change_part(number: u64, title: &[u8], step: Option<w::ChangeStep>) -> c::TaskLine {
    let mut row = part(number, GOAL, title, b"change");
    row.chip.executor = FORGE_CHANGE;
    row.chip.phase = c::Phase::Idle;
    row.chip.details.details.live_delegates = 0;
    let change = w::ChangePart { recipe: None, goal_branch_landing: None, step, attention: None, doing: None };
    row.parts = list(&[family_part(change.encode(&w::CEILINGS).unwrap())]);
    row
}

fn landed() -> c::ChipEnding {
    c::ChipEnding::Done(c::ResultValue::Change {
        kind: 1,
        part: c::Part { connector: f::FORGE, kind: c::PartKind::Result, key: c::PartKey::Number(938_105) },
        words: text(FULL_COMMIT),
    })
}

fn end(row: &mut c::TaskLine, ending: c::ChipEnding) {
    row.ended_at = Some(AT);
    row.chip.phase = c::Phase::Done;
    row.chip.details.phase = c::ChipPhase::Ended;
    row.chip.details.details.ending = Some(ending);
}

fn tree(page: &Fixture) -> (Tree, Bindings) {
    tree_at(page, &mut Times::new(NOW))
}

fn tree_at(page: &Fixture, times: &mut Times) -> (Tree, Bindings) {
    tree_for(page, &f::browser_words(), times)
}

fn tree_for(page: &Fixture, words: &Words, times: &mut Times) -> (Tree, Bindings) {
    let mut b = Builder::new(&f::tree_limits());
    let mut bindings = Bindings::new(f::tree_limits().bindings);
    b.open(Role::Page);
    piece::main(&mut b, &page.root, words, &mut bindings, 40, times, &crate::forge_sign_in::Forges::new());
    b.close();
    let tree = b.finish();
    assert_eq!(skein_ui::outline::check(&tree), None);
    (tree, bindings)
}

fn one(tree: &Tree, style: Style, role: Role) -> &Node {
    let nodes = styled(tree, style);
    let [node] = nodes.as_ref() else { panic!("one {style:?}, found {}", nodes.len()) };
    assert_eq!(node.role, role);
    node
}

fn children<'a>(tree: &'a Tree, parent: &Node) -> Box<[&'a Node]> {
    let mut found = None;
    for (index, node) in tree.nodes().iter().enumerate() {
        if core::ptr::eq(node, parent) {
            found = Some(index);
            break;
        }
    }
    let from = found.unwrap();
    let limit = from.checked_add(usize::try_from(parent.size).unwrap()).unwrap();
    let mut children = List::uncapped();
    let mut index = from.checked_add(1).unwrap();
    while index < limit {
        let child = &tree.nodes()[index];
        children.push(child).unwrap();
        index = index.checked_add(usize::try_from(child.size).unwrap()).unwrap();
    }
    children.into_boxed()
}

fn classes(node: &Node) -> Box<[&[u8]]> {
    let mut names = List::uncapped();
    for style in &node.styles {
        names.push(look::NAMES.style(*style).unwrap()).unwrap();
    }
    names.into_boxed()
}

fn bound(bindings: &Bindings, node: &Node, event: skein_ui::Act) -> Action {
    bindings.decode(node.binding.expect("bound node").token, event).unwrap()
}

fn href(page: &Fixture, tree: &Tree, bindings: &Bindings, node: &Node, expected: &[u8]) {
    assert_eq!(node.role, Role::Link);
    let me = page.root.pages().me(page.root.client());
    let action = bound(bindings, node, skein_ui::Act::Press);
    let actual = if let Action::Pages(Act::Go { address }) = action {
        assert!(core::ptr::eq(title_link(tree, bindings, address.clone()), node));
        temper_client_domain::address::print(&address, me)
    } else if let Action::Pages(Act::OpenDashboard { project }) = action {
        temper_client_domain::address::print_dashboard(project, me)
    } else {
        panic!("not navigation: {action:?}");
    };
    assert_eq!(actual.as_deref(), Some(expected));
}

fn head(tree: &Tree, parts: bool) -> &Node {
    let main = one(tree, look::PIECE, Role::Main);
    assert_eq!(
        classes(main).as_ref(),
        ["temper-main".as_bytes(), "temper-work-page".as_bytes(), "temper-piece".as_bytes()]
    );
    let head = one(tree, look::PIECE_HEAD, Role::Slot);
    assert!(look::ELEMENTS.contains(&(look::owner(), Role::Slot, look::PIECE_HEAD, "header")));
    assert!(core::ptr::eq(children(tree, main)[0], head));
    let header = children(tree, head);
    assert!(header.len() == 3 || header.len() == 4);
    assert_eq!(classes(header[0]).as_ref(), ["temper-piece-top".as_bytes()]);
    assert_eq!(classes(header[1]).as_ref(), ["temper-piece-title".as_bytes()]);
    if header.len() == 4 {
        assert_eq!(classes(header[2]).as_ref(), ["temper-piece-now".as_bytes()]);
    }
    let last = header.last().unwrap();
    let top = children(tree, header[0]);
    assert_eq!(top.len(), 2);
    assert_eq!(top[0].role, Role::Navigation);
    assert_eq!(classes(top[0]).as_ref(), ["temper-piece-trail".as_bytes()]);
    assert_eq!(top[0].name.as_deref(), Some(b"Where it is".as_slice()));
    assert_eq!(classes(top[1]).as_ref(), ["temper-piece-acts".as_bytes()]);
    if parts {
        let progress = children(tree, last);
        assert_eq!(classes(last).as_ref(), ["temper-piece-progress".as_bytes()]);
        assert_eq!(progress.len(), 2);
        assert_eq!(progress[0].role, Role::Progress);
        assert_eq!(classes(progress[1]).as_ref(), ["temper-piece-facts".as_bytes()]);
    } else {
        assert_eq!(classes(last).as_ref(), ["temper-piece-facts".as_bytes()]);
        assert!(styled(tree, look::FLIGHT_BAR).is_empty());
    }
    head
}

fn head_bar(tree: &Tree) -> &Node {
    children(tree, one(tree, look::PIECE_PROGRESS, Role::Slot))[0]
}

fn empty_track(track: &Node, light: bool) {
    let label = b"no parts yet".as_slice();
    let [value] = track.text.as_slice() else { panic!("one accessible value") };
    let styles = if light {
        &[look::FLIGHT_BAR, look::FLIGHT_EMPTY, look::FLIGHT_SWEEP][..]
    } else {
        &[look::FLIGHT_BAR, look::FLIGHT_EMPTY][..]
    };
    assert_eq!(track.role, Role::Progress);
    assert_eq!(track.styles.as_slice(), styles);
    assert_eq!((track.name.as_deref(), track.fraction, track.size), (Some(label), None, 1));
    assert_eq!((value.run, value.text.as_ref()), (Run::ValueText, label));
}

fn box_for<'a>(tree: &'a Tree, node: &Node, kicker: &[u8], when: &[u8]) -> &'a Node {
    assert_eq!(node.role, Role::Region);
    assert_eq!(node.name.as_deref(), Some(b"Needs you".as_slice()));
    let boxes = children(tree, node);
    assert_eq!(boxes.len(), 3);
    assert_eq!(classes(boxes[0]).as_ref(), ["temper-piece-need-kicker".as_bytes()]);
    assert_eq!(classes(children(tree, boxes[0])[0]).as_ref(), ["temper-piece-need-dot".as_bytes()]);
    assert_eq!(subtree_text(tree, boxes[0]).as_ref(), kicker);
    assert_eq!(classes(boxes[1]).as_ref(), ["temper-piece-need-row".as_bytes()]);
    let row = children(tree, boxes[1]);
    assert_eq!(row.len(), 2);
    assert_eq!(row[0].role, Role::Paragraph);
    assert_eq!(classes(row[0]).as_ref(), ["temper-piece-need-q".as_bytes()]);
    assert_eq!(subtree_text(tree, row[0]).as_ref(), QUESTION);
    assert_eq!(classes(row[1]).as_ref(), ["temper-piece-answer".as_bytes()]);
    assert_eq!(row[1].name.as_deref(), Some(b"Answer".as_slice()));
    assert_eq!(classes(boxes[2]).as_ref(), ["temper-piece-need-when".as_bytes()]);
    assert_eq!(subtree_text(tree, boxes[2]).as_ref(), when);
    row[1]
}

fn section_named<'a>(tree: &'a Tree, name: &[u8]) -> &'a Node {
    let mut section = None;
    for node in styled(tree, look::WORK_SECTION) {
        if node.name.as_deref() == Some(name) {
            assert!(section.replace(node).is_none());
        }
    }
    let section = section.expect("named Work region");
    assert_eq!(section.role, Role::Region);
    section
}

fn parts<'a>(tree: &'a Tree, heading: &[u8]) -> Box<[&'a Node]> {
    let section = section_named(tree, b"Parts");
    let children_of_section = children(tree, section);
    assert_eq!(children_of_section.len(), 2);
    assert_eq!(classes(children_of_section[0]).as_ref(), ["temper-work-section-head".as_bytes()]);
    let head = children(tree, children_of_section[0])[0];
    assert_eq!(head.role, Role::Heading { level: 2 });
    assert_eq!(classes(head).as_ref(), ["temper-goals-section-title".as_bytes()]);
    assert_eq!(subtree_text(tree, head).as_ref(), heading);
    assert_eq!(classes(children_of_section[1]).as_ref(), ["temper-flight-rows".as_bytes()]);
    let rows = children(tree, children_of_section[1]);
    for row in rows.as_ref() {
        assert_eq!(classes(row).as_ref(), ["temper-flight-line".as_bytes()]);
    }
    rows
}

fn waiting_milestone(made: Wall) -> Fixture {
    let mut task = document(MILESTONE, MILESTONE_TITLE, b"milestone");
    task.spec.specification.words = text(b"PRIVATE WORK BRIEF");
    task.made = made;
    task.requester = c::Requester::Task(timeline::CHAT);
    let mut page = open(&task);
    let mut chat = document(timeline::CHAT, b"Hand files back from a chat", b"chat");
    chat.flags.conversation = true;
    let source = read(&page, &c::Read::Task { task: timeline::CHAT });
    page.answer(source, c::ReadValue::Task(Box::new(chat)));
    let mut engine = part(timeline::ENGINE, MILESTONE, b"Files on the engine", b"goal");
    engine.tracked = Some(1);
    end(&mut engine, landed());
    let mut web = part(timeline::WEB, MILESTONE, b"Files on the web", b"goal");
    web.tracked = Some(2);
    end(&mut web, landed());
    let mut terminal = part(GOAL, MILESTONE, GOAL_TITLE, b"goal");
    terminal.ordinary_delegates = c::OrdinaryDelegates { done: 3, running: 0, waiting: 1, total: 4 };
    let mut closer = part(CLOSER, MILESTONE, b"Final check", b"close");
    closer.closer = true;
    closer.chip.phase = c::Phase::Held;
    closer.chip.details.phase = c::ChipPhase::Held { reason: c::HoldCategory::Stopped, revision: 2 };
    table(&mut page, MILESTONE, &[closer.clone(), terminal.clone()], &[engine, web]);
    questions(&mut page, MILESTONE, &[&terminal.chip, &closer.chip]);
    ways(
        &mut page,
        &[b"land", b"change", b"goal", b"milestone"],
        3,
        b"A milestone:",
        Some(b"each part is a goal that lands on its own."),
    );
    report(&mut page, MILESTONE);
    reds(&mut page, MILESTONE);
    reds(&mut page, timeline::ENGINE);
    timeline::milestone(&mut page);
    page
}

#[test]
fn a_waiting_milestone_has_the_work_head_and_parts_but_no_closer_row() {
    let mut page = waiting_milestone(AT);
    let (tree, bindings) = tree(&page);
    head(&tree, true);
    let main = one(&tree, look::PIECE, Role::Main);
    let regions = children(&tree, main);
    let expected: [&[&[u8]]; 6] = [
        &["temper-piece-head".as_bytes()],
        &["temper-piece-need".as_bytes()],
        &["temper-piece-need".as_bytes()],
        &["temper-work-section".as_bytes()],
        &["temper-work-section".as_bytes()],
        &["temper-ask-line".as_bytes(), "temper-piece-tell".as_bytes()],
    ];
    assert_eq!(regions.len(), expected.len());
    for (region, names) in regions.into_iter().zip(expected) {
        assert_eq!(classes(region).as_ref(), names);
    }
    let trail = one(&tree, look::PIECE_TRAIL, Role::Navigation);
    let [home] = children(&tree, trail).as_ref().try_into().unwrap();
    assert_eq!(home.name.as_deref(), Some("Shop · Work".as_bytes()));
    href(&page, &tree, &bindings, home, b"/Shop/work");
    let title = children(&tree, one(&tree, look::PIECE_TITLE, Role::Slot));
    assert_eq!(title[0].role, Role::Button);
    assert_eq!(
        classes(title[0]).as_ref(),
        [b"temper-flight-tag".as_slice(), b"temper-flight-way-4", b"temper-piece-way"]
    );
    assert_eq!(
        title[0].description.as_deref(),
        Some(b"A milestone:\neach part is a goal that lands on its own.".as_slice())
    );
    assert_eq!(title[2].role, Role::Heading { level: 1 });
    assert_eq!(subtree_text(&tree, title[2]).as_ref(), MILESTONE_TITLE);
    assert_eq!(
        subtree_text(&tree, one(&tree, look::PIECE_NOW, Role::Paragraph)).as_ref(),
        b"The other two parts have landed."
    );
    let b = styled(&tree, look::FLIGHT_BAR)[0];
    assert_eq!(b.fraction, Some(Fraction { done: 2, total: 3 }));
    assert_eq!(b.name.as_deref(), Some(b"2 / 3".as_slice()));
    assert_eq!(classes(b).as_ref(), ["temper-flight-bar".as_bytes(), "temper-flight-segments".as_bytes()]);
    let f = one(&tree, look::PIECE_FACTS, Role::Paragraph);
    assert_eq!(subtree_text(&tree, f).as_ref(), "waiting on you·1 red·2 of 3 landed·since 07:54·Task".as_bytes());

    let needs = styled(&tree, look::PIECE_NEED);
    let [closer, terminal] = needs.as_ref() else { panic!("both open needs") };
    for (node, title, when, to) in [
        (*closer, "Needs you · Final check", "asked at 08:00", "/Shop/needs/111?at=question-78"),
        (*terminal, "Needs you · Files in the terminal", "asked at 07:54", "/Shop/needs/104?at=question-77"),
    ] {
        let answer = box_for(&tree, node, title.as_bytes(), when.as_bytes());
        href(&page, &tree, &bindings, answer, to.as_bytes());
    }
    let rows = parts(&tree, "Parts · 3".as_bytes());
    for (index, url) in [b"/work/102", b"/work/103", b"/work/104"].into_iter().enumerate() {
        let cells = children(&tree, rows[index]);
        assert_eq!(cells.len(), 5);
        assert_eq!(classes(cells[0]).as_ref(), ["temper-flight-tag".as_bytes(), "temper-flight-way-3".as_bytes()]);
        assert_eq!(classes(cells[1]).as_ref(), ["temper-flight-name".as_bytes()]);
        let name = children(&tree, cells[1])[0];
        assert_eq!(classes(name).as_ref(), ["temper-flight-link".as_bytes()]);
        href(&page, &tree, &bindings, name, url);
        let (bar, count, state) = (cells[2], cells[3], cells[4]);
        assert_eq!(classes(count).as_ref(), ["temper-flight-count".as_bytes()]);
        if index < 2 {
            assert!(bar.styles.is_empty() && bar.role == Role::Text && bar.text.is_empty());
            assert_eq!(subtree_text(&tree, count).as_ref(), b"07:54");
            assert_eq!(subtree_text(&tree, state).as_ref(), "✓ landed".as_bytes());
            assert_eq!(classes(children(&tree, state)[0]).as_ref(), ["temper-flight-good".as_bytes()]);
        } else {
            assert_eq!(bar.fraction, Some(Fraction { done: 3, total: 4 }));
            assert_eq!(subtree_text(&tree, count).as_ref(), b"3 / 4");
            assert_eq!(classes(state).as_ref(), ["temper-flight-state".as_bytes(), "temper-flight-signal".as_bytes()]);
        }
    }
    assert_eq!(styled(&tree, look::FLIGHT_REDS).len(), 2);
    href(&page, &tree, &bindings, one(&tree, look::PIECE_RUN, Role::Link), b"/Shop/tasks/101");
    for absent in [
        "PRIVATE WORK BRIEF",
        "PRIVATE REPORT BODY",
        "938105",
        "1000041",
        "hidden-test-model",
        "992991",
        "31 of 40 spent",
    ] {
        assert!(!has(&tree, absent), "unexpected {absent}");
    }
    timeline_document(&mut page, timeline::ago(36_000));
    let (shown, bindings) = self::tree(&page);
    timeline::milestone_lines(&page, &shown, &bindings);
}

fn project_live_watch(page: &Fixture) -> Token {
    let mut watch = None;
    for request in &page.out {
        if let Request::Unlinked {
            request:
                UnlinkedRequest::Down {
                    down: Down::Open { watch: found, subject: Watchable::Jig(c::Subject::Tasks { query, .. }), .. },
                },
        } = request
            && query.parent.is_none()
            && query.parts.is_empty()
            && query.project == Some(f::PROJECT)
        {
            assert_eq!(watch.replace(*found), None);
        }
    }
    watch.expect("Work's live tasks watch")
}

#[test]
fn live_now_shows_the_kind_of_a_milestones_goal_agent() {
    let mut page = open(&document(MILESTONE, MILESTONE_TITLE, b"milestone"));
    let watch = project_live_watch(&page);
    let mut goal = part(GOAL, MILESTONE, GOAL_TITLE, b"goal");
    goal.chip.executor = c::ChipExecutor::Agent {
        charter: 3,
        scope: Some(b"goal".as_slice().into()),
        kind: Some(b"designer".as_slice().into()),
    };
    page.live(watch, &[goal]);
    let (shown, _) = tree(&page);
    let live = section_named(&shown, b"Live now");
    let sections = children(&shown, live);
    let rows = children(&shown, sections[1]);
    let cells = children(&shown, rows[0]);
    assert_eq!(subtree_text(&shown, cells[0]).as_ref(), b"designer");
}

#[test]
fn live_now_follows_requesters_and_keeps_census_state_order() {
    let mut page = waiting_milestone(AT);
    let watch = project_live_watch(&page);
    let mut chat = part(timeline::CHAT, 999, b"The starting chat", b"chat");
    chat.flags.conversation = true;
    chat.chip.executor = c::ChipExecutor::Agent { charter: 3, scope: Some(b"chat".as_slice().into()), kind: None };
    chat.requester = c::Requester::Person(f::chat::PARTY);
    chat.waits_on = c::WaitsOn::Delegates;
    chat.wait = None;
    let myself = part(MILESTONE, timeline::CHAT, MILESTONE_TITLE, b"milestone");
    let mut goal = part(GOAL, MILESTONE, GOAL_TITLE, b"goal");
    goal.tracked = Some(1);
    goal.chip.executor = c::ChipExecutor::Agent { charter: 3, scope: Some(b"goal".as_slice().into()), kind: None };
    goal.work = GOAL;
    goal.recipes = document(GOAL, GOAL_TITLE, b"goal").recipes;
    let mut worker = part(155, GOAL, b"Fix the headers", b"build");
    worker.chip.executor = c::ChipExecutor::Agent { charter: 3, scope: Some(b"build".as_slice().into()), kind: None };
    worker.chip.details.phase = c::ChipPhase::Held { reason: c::HoldCategory::Stalled, revision: 1 };
    worker.chip.phase = c::Phase::Held;
    let mut job = part(156, GOAL, b"", b"merge");
    job.chip.executor = c::ChipExecutor::Job { kind: 3 };
    job.chip.details.phase = c::ChipPhase::Active(c::RunStage::Running { attempt: 1 });
    let outside = part(157, timeline::CHAT, b"Other work in this chat", b"goal");
    page.live(watch, &[outside, chat, myself, goal, worker, job]);
    let (shown, bindings) = tree(&page);
    let live = section_named(&shown, b"Live now");
    let main = children(&shown, one(&shown, look::PIECE, Role::Main));
    assert_eq!(main[2].styles.as_slice(), [look::PIECE_NEED]);
    assert_eq!(main[3].id, live.id);
    assert_eq!(main[4].name.as_deref(), Some(b"Parts".as_slice()));
    let sections = children(&shown, live);
    assert_eq!(subtree_text(&shown, sections[0]).as_ref(), "Live now · 4".as_bytes());
    let rows = children(&shown, sections[1]);
    let links = [
        (b"/Shop/tasks/155".as_slice(), b"stuck".as_slice()),
        (b"/Shop/tasks/156", b"running"),
        (b"/Shop/tasks/12", b"idle"),
        (b"/Shop/tasks/104", b"idle"),
    ];
    for (row, (url, phase)) in rows.into_iter().zip(links) {
        let cells = children(&shown, row);
        assert_eq!(subtree_text(&shown, cells.last().unwrap()).as_ref(), phase);
        href(&page, &shown, &bindings, children(&shown, cells[1])[0], url);
    }
    assert!(has(&shown, "in Files in the terminal"));
    assert!(has(&shown, "waits on its sub-tasks"));
    assert!(!has(&shown, "Other work in this chat"));
    page.live(watch, &[]);
    assert!(styled(&tree(&page).0, look::PIECE_LIVE).is_empty());
}

#[test]
fn an_untitled_job_uses_its_kind_in_parts_and_the_timeline() {
    let mut page = open(&document(MILESTONE, MILESTONE_TITLE, b"milestone"));
    let mut finished = part(155, MILESTONE, b"", b"");
    finished.chip.executor = c::ChipExecutor::Job { kind: 5 };
    end(&mut finished, c::ChipEnding::Done(c::ResultValue::Report(text(b"Pushed"))));
    table(&mut page, MILESTONE, &[], &[finished]);
    timeline::no_more_history(&mut page, MILESTONE, &[MILESTONE, 155]);
    let (shown, bindings) = tree(&page);
    let rows = parts(&shown, "Parts · 1".as_bytes());
    let cells = children(&shown, rows[0]);
    assert_eq!(subtree_text(&shown, cells[0]).as_ref(), b"finish");
    let title = children(&shown, cells[1])[0];
    assert_eq!(title.name.as_deref(), Some(b"Check and push the offered commit".as_slice()));
    href(&page, &shown, &bindings, title, b"/Shop/tasks/155");
    let events = section_named(&shown, b"Timeline");
    assert!(skein_lib::bytes::find(&subtree_text(&shown, events), b"Check and push the offered commit").is_some());
}

#[test]
fn a_part_has_its_own_need_and_routes_titles_by_kind() {
    const PERSON: u64 = 106;
    const JOB: u64 = 107;
    const AGENT: u64 = 108;
    let mut task = document(GOAL, GOAL_TITLE, b"goal");
    task.work = MILESTONE;
    task.requester = c::Requester::Task(MILESTONE);
    task.made = timeline::ago(660);
    task.recipes = None;
    task.recipe = Some(b"goal".as_slice().into());
    let mut page = open(&task);
    let read = read(&page, &c::Read::Task { task: MILESTONE });
    page.answer(read, c::ReadValue::Task(Box::new(document(MILESTONE, MILESTONE_TITLE, b"milestone"))));
    let mut person = part(PERSON, GOAL, b"Check the wording", b"check");
    person.chip.executor = c::ChipExecutor::Party { party: f::chat::PARTY };
    let mut job = part(JOB, GOAL, b"Check the files", b"check");
    job.chip.executor = c::ChipExecutor::Job { kind: 1 };
    let mut agent = part(AGENT, GOAL, b"Review the headings", b"check");
    agent.chip.executor = c::ChipExecutor::Agent { charter: 3, scope: None, kind: None };
    let mut change = change_part(timeline::LEAF_ASIDE, b"Change the headings", None);
    end(&mut change, c::ChipEnding::Done(c::ResultValue::Report(text(b"No change"))));
    let mut leaves = [person, job, agent];
    for row in &mut leaves {
        row.parts = list(&[c::RowPart::Nothing]);
        end(row, c::ChipEnding::Done(c::ResultValue::Report(text(b"SECRET LEAF REPORT"))));
    }
    let [person, job, agent] = leaves;
    let rows = [change, person, job, agent];
    table(&mut page, GOAL, &[], &rows);
    questions(&mut page, GOAL, &[&task.chip]);
    ways(
        &mut page,
        &[b"land", b"change", b"goal", b"milestone"],
        3,
        b"A milestone:",
        Some(b"each part is a goal that lands on its own."),
    );
    timeline::nested(&mut page);
    let (tree, bindings) = tree(&page);
    head(&tree, true);
    let trail = children(&tree, one(&tree, look::PIECE_TRAIL, Role::Navigation));
    assert_eq!(trail.len(), 3);
    assert_eq!(trail[1].role, Role::Text);
    assert_eq!(subtree_text(&tree, trail[1]).as_ref(), "›".as_bytes());
    assert_eq!(trail[2].name.as_deref(), Some(MILESTONE_TITLE));
    href(&page, &tree, &bindings, trail[2], b"/work/101");
    let need = one(&tree, look::PIECE_NEED, Role::Region);
    href(
        &page,
        &tree,
        &bindings,
        box_for(&tree, need, b"Needs you", b"asked at 07:54"),
        b"/Shop/needs/104?at=question-77",
    );
    let rows = parts(&tree, "Parts · 4".as_bytes());
    for (row, (path, state)) in rows.into_iter().zip([
        (b"/work/105".as_slice(), "– set aside"),
        (b"/Shop/tasks/106", "✓ done"),
        (b"/Shop/tasks/107", "✓ done"),
        (b"/Shop/tasks/108", "✓ done"),
    ]) {
        let cells = children(&tree, row);
        href(&page, &tree, &bindings, children(&tree, cells[1])[0], path);
        assert_eq!(subtree_text(&tree, cells[4]).as_ref(), state.as_bytes());
    }
    timeline::nested_lines(&page, &tree, &bindings);
    assert!(has(&tree, "3 of 4 parts done."));
    let bar = one(&tree, look::FLIGHT_BAR, Role::Progress);
    assert_eq!(bar.fraction, Some(Fraction { done: 3, total: 4 }));
    assert!(!has(&tree, "SECRET LEAF REPORT"));
}

#[test]
fn a_paused_piece_offers_resume_and_keeps_its_progress() {
    let mut task = document(MILESTONE, MILESTONE_TITLE, b"milestone");
    let paused = f::goal::paused_document();
    task.chip.phase = paused.chip.phase;
    task.chip.details.phase = paused.chip.details.phase;
    let mut hold = paused.chip.details.details.hold.unwrap();
    hold.placed.as_mut().unwrap().scope = c::HoldScope::Subtree { task: MILESTONE };
    task.chip.details.details.hold = Some(hold);
    task.acts = f::goal::offers(&[c::ActKind::Stop, c::ActKind::Release, c::ActKind::Cancel]);
    let mut page = open(&task);
    let mut done = part(102, MILESTONE, b"First part", b"goal");
    end(&mut done, c::ChipEnding::Done(c::ResultValue::Report(text(b"Done"))));
    let running = part(103, MILESTONE, b"Second part", b"goal");
    let mut waiting = part(GOAL, MILESTONE, b"Third part", b"goal");
    waiting.chip.phase = c::Phase::Held;
    waiting.chip.details.phase = c::ChipPhase::Held { reason: c::HoldCategory::Stopped, revision: 1 };
    table(&mut page, MILESTONE, &[running, waiting], &[done]);
    let (tree, bindings) = tree(&page);
    let controls = children(&tree, one(&tree, look::PIECE_ACTS, Role::Slot));
    let [resume, close] = controls.as_ref() else { panic!("Resume replaces Pause") };
    assert_eq!(resume.name.as_deref(), Some(b"Resume".as_slice()));
    assert_eq!(bound(&bindings, resume, skein_ui::Act::Press), Action::Pages(Act::Resume));
    assert_eq!(close.name.as_deref(), Some(b"Close".as_slice()));
    assert!(styled(&tree, look::PIECE_NEED).is_empty());
    let facts = one(&tree, look::PIECE_FACTS, Role::Paragraph);
    let state = children(&tree, facts)[0];
    assert_eq!(subtree_text(&tree, state).as_ref(), b"paused");
    assert!(state.styles.as_slice().contains(&look::FLIGHT_MUTED));
    let bar = head_bar(&tree);
    assert_eq!(bar.fraction, Some(Fraction { done: 1, total: 3 }));
    let shares = children(&tree, children(&tree, bar)[0]);
    let [done, live, waiting] = shares.as_ref() else { panic!("one segment per part") };
    for (segment, look) in [(done, look::FLIGHT_DONE), (live, look::FLIGHT_LIVE), (waiting, look::FLIGHT_WAITING)] {
        assert_eq!(segment.styles.as_slice(), [look::FLIGHT_SHARE, look]);
    }
}

#[test]
fn parts_keep_a_persons_close_and_a_failure_but_not_a_requesters_cancellation() {
    let mut page = open(&document(MILESTONE, MILESTONE_TITLE, b"milestone"));
    let mut failed = part(102, MILESTONE, b"Failed part", b"goal");
    end(&mut failed, c::ChipEnding::Failed(text(b"Private reason")));
    failed.chip.phase = c::Phase::Failed;
    let closed_at = timeline::ago(20 * 60);
    let mut closed = part(103, MILESTONE, b"Closed part", b"goal");
    end(
        &mut closed,
        c::ChipEnding::Cancelled {
            by: c::Requester::Person(f::chat::PARTY),
            at: closed_at,
            reason: text(b"Private reason"),
            result: None,
        },
    );
    closed.ended_at = Some(closed_at);
    closed.chip.phase = c::Phase::Cancelled;
    let mut cancelled = part(GOAL, MILESTONE, b"Cancelled part", b"goal");
    end(
        &mut cancelled,
        c::ChipEnding::Cancelled {
            by: c::Requester::Task(MILESTONE),
            at: AT,
            reason: text(b"Private reason"),
            result: None,
        },
    );
    cancelled.chip.phase = c::Phase::Cancelled;
    let mut generated = part(CLOSER, MILESTONE, b"Generated closer", b"close");
    generated.closer = true;
    table(&mut page, MILESTONE, &[generated], &[failed, closed, cancelled]);
    let (tree, bindings) = tree(&page);
    let rows = parts(&tree, "Parts · 2".as_bytes());
    assert_eq!(rows.len(), 2);
    for (row, (url, at, outcome, mark)) in rows.into_iter().zip([
        (b"/Shop/tasks/102", b"07:54", "✕ failed", look::FLIGHT_SIGNAL),
        (b"/Shop/tasks/103", b"07:40", "– closed", look::FLIGHT_MUTED),
    ]) {
        let cells = children(&tree, row);
        assert_eq!(cells.len(), 5);
        href(&page, &tree, &bindings, children(&tree, cells[1])[0], url);
        assert!(cells[2].styles.is_empty() && cells[2].text.is_empty());
        assert_eq!(cells[3].styles.as_slice(), [look::FLIGHT_COUNT]);
        assert_eq!(subtree_text(&tree, cells[3]).as_ref(), at);
        assert_eq!(cells[4].styles.as_slice(), [look::FLIGHT_STATE]);
        assert_eq!(subtree_text(&tree, cells[4]).as_ref(), outcome.as_bytes());
        assert_eq!(children(&tree, cells[4])[0].styles.as_slice(), [mark]);
    }
}

#[test]
fn change_rows_and_the_piece_bar_agree_on_progress() {
    const LAY: u64 = 121;
    const A: u64 = 122;
    const B: u64 = 123;
    const C: u64 = 124;
    const LINK: u64 = 125;
    const BROWSER: u64 = 126;
    const AFTER_LAY: u64 = 127;
    const AFTER_LAY_AND_LINK: u64 = 128;
    const AFTER_THREE: u64 = 129;
    const AFTER_UNLISTED: u64 = 130;
    const UNKNOWN: u64 = 910;
    const DONE: u64 = 4;
    const LIVE: u64 = 2;
    const WAITING: u64 = 4;
    const TOTAL: u64 = 10;
    const NESTED: c::OrdinaryDelegates = c::OrdinaryDelegates { done: 1, running: 1, waiting: 0, total: 2 };
    let ended =
        [(LAY, b"Lay at the service's stop".as_slice()), (A, b"A"), (B, b"B"), (C, b"C")].map(|(task, title)| {
            let mut row = change_part(task, title, None);
            end(&mut row, landed());
            row
        });
    let building = [(LINK, b"No sign-in link on restart".as_slice()), (BROWSER, b"The browser's world lays")].map(
        |(task, title)| {
            let mut row = change_part(task, title, Some(w::ChangeStep::Building));
            row.waits_on = c::WaitsOn::Delegates;
            row.chip.details.details.live_delegates = NESTED.running;
            row.ordinary_delegates = NESTED;
            row
        },
    );
    let waits = [
        (AFTER_LAY, &[LAY][..], 1, b"after Lay at the service's stop".as_slice()),
        (AFTER_LAY_AND_LINK, &[LAY, LINK], 2, b"after Lay at the service's stop and No sign-in link on restart"),
        (AFTER_THREE, &[A, B, C], 3, b"after A, B and C"),
        (AFTER_UNLISTED, &[B, UNKNOWN], 4, b"after B, task 910 and 2 more"),
    ];
    let waiting = waits.map(|(task, pending, count, _)| {
        let mut row = change_part(task, b"Kept by its dependencies", Some(w::ChangeStep::Building));
        row.waits_on = c::WaitsOn::Dependencies { pending: list(pending), count };
        row
    });
    let mut living = List::with_capacity(u32::try_from(TOTAL).unwrap());
    for row in building.into_iter().chain(waiting) {
        living.push(row).unwrap();
    }
    let mut page = open(&document(GOAL, GOAL_TITLE, b"goal"));
    table(&mut page, GOAL, living.as_slice(), &ended);
    let (tree, _) = tree(&page);
    let bar = head_bar(&tree);
    assert_eq!(bar.name.as_deref(), Some(b"4 / 10".as_slice()));
    assert_eq!(bar.fraction, Some(Fraction { done: DONE, total: TOTAL }));
    let shares = children(&tree, children(&tree, bar)[0]);
    assert_eq!(shares.len(), 3);
    for (share, (style, done)) in
        shares.into_iter().zip([(look::FLIGHT_DONE, DONE), (look::FLIGHT_LIVE, LIVE), (look::FLIGHT_WAITING, WAITING)])
    {
        assert_eq!(share.styles.as_slice(), [look::FLIGHT_SHARE, style]);
        assert_eq!(share.fraction, Some(Fraction { done, total: TOTAL }));
    }
    let rows = parts(&tree, "Parts · 10".as_bytes());
    let [landed @ .., build_a, build_b, wait_a, wait_b, wait_c, wait_d] = rows.as_ref() else {
        panic!("the ten parts")
    };
    assert_eq!(landed.len(), usize::try_from(DONE).unwrap());
    for row in landed {
        assert_eq!(subtree_text(&tree, children(&tree, row)[4]).as_ref(), "✓ landed".as_bytes());
    }
    for row in [build_a, build_b] {
        assert_change_cells(&tree, row, b"building", None);
    }
    for (row, (_, _, _, hint)) in [wait_a, wait_b, wait_c, wait_d].into_iter().zip(waits) {
        assert_change_cells(&tree, row, b"waiting", Some(hint));
    }
}

fn assert_change_cells(tree: &Tree, row: &Node, word: &[u8], hint: Option<&[u8]>) {
    let cells = children(tree, row);
    let [_, _, bar, count, state] = cells.as_ref() else { panic!("a five-cell change row") };
    assert_eq!((bar.role, bar.size), (Role::Text, 1));
    assert!(bar.styles.is_empty() && bar.text.is_empty());
    assert_eq!(count.styles.as_slice(), [look::FLIGHT_COUNT]);
    assert_eq!(count.hint.as_deref(), Some(b"".as_slice()));
    assert!(count.text.is_empty());
    assert_eq!(state.styles.as_slice(), [look::FLIGHT_STATE]);
    assert_eq!(subtree_text(tree, state).as_ref(), word);
    assert_eq!(state.hint.as_deref(), hint);
}

#[test]
fn empty_part_tracks_sweep_only_while_the_row_runs() {
    const WORKING: u64 = 121;
    const WAITING: u64 = 122;
    let running = part(WORKING, GOAL, b"Running part", b"worker");
    let mut waiting = part(WAITING, GOAL, b"Waiting part", b"worker");
    waiting.chip.phase = c::Phase::Waiting;
    waiting.chip.details.phase = c::ChipPhase::Waiting { dependencies: list(&[]), more: false, holds: false };
    let mut page = open(&document(GOAL, GOAL_TITLE, b"goal"));
    table(&mut page, GOAL, &[running, waiting], &[]);
    let (tree, _) = tree(&page);
    let rows = parts(&tree, "Parts · 2".as_bytes());
    let [running, waiting] = rows.as_ref() else { panic!("both ordinary parts") };
    for (row, word, light) in [(running, b"running", true), (waiting, b"waiting", false)] {
        let cells = children(&tree, row);
        let [_, _, bar, count, state] = cells.as_ref() else { panic!("a five-cell part row") };
        empty_track(bar, light);
        assert_eq!(count.styles.as_slice(), [look::FLIGHT_COUNT]);
        assert!(count.text.is_empty());
        assert_eq!(subtree_text(&tree, state).as_ref(), word);
    }
}

#[test]
fn a_changes_producer_says_its_way_word_without_changing_progress() {
    const PRODUCER: u64 = 121;
    let mut change = document(GOAL, b"Change the reader", b"change");
    change.chip.executor = FORGE_CHANGE;
    let mut producer = part(PRODUCER, GOAL, b"Write the change", b"build");
    producer.parts = list(&[change_part_with_word(None, Some(b"implementing"))]);
    let mut page = open(&change);
    table(&mut page, GOAL, &[producer], &[]);

    for words in [f::browser_words(), f::words()] {
        let (tree, _) = tree_for(&page, &words, &mut Times::new(NOW));
        let rows = parts(&tree, "Parts · 1".as_bytes());
        let [row] = rows.as_ref() else { panic!("the producer's row") };
        let cells = children(&tree, row);
        let [_, _, track, count, state] = cells.as_ref() else { panic!("a five-cell producer row") };
        assert_eq!(subtree_text(&tree, state).as_ref(), b"implementing");
        assert_eq!(state.styles.as_slice(), [look::FLIGHT_STATE]);
        empty_track(track, true);
        assert!(count.text.is_empty());
        let bar = head_bar(&tree);
        assert_eq!(bar.name.as_deref(), Some(b"0 / 1".as_slice()));
        let shares = children(&tree, children(&tree, bar)[0]);
        assert_eq!(shares.len(), 1);
        assert_eq!(shares[0].styles.as_slice(), [look::FLIGHT_SHARE, look::FLIGHT_LIVE]);
    }
}

#[test]
fn a_waiting_pieces_empty_head_track_does_not_sweep() {
    let mut task = document(GOAL, GOAL_TITLE, b"goal");
    f::task::phase(&mut task, c::ChipPhase::Waiting { dependencies: list(&[MILESTONE]), more: false, holds: false });
    let (tree, _) = tree(&open(&task));
    head(&tree, true);
    empty_track(head_bar(&tree), false);
    assert!(has(&tree, "waiting·since 07:54"));
}

#[test]
fn leaf_work_links_to_tasks_after_its_facts() {
    const RUN: u64 = 21;
    const AGENT: c::ChipExecutor = c::ChipExecutor::Agent { charter: 3, scope: None, kind: None };
    const JOB: c::ChipExecutor = c::ChipExecutor::Job { kind: 3 };
    let waiting = c::ChipPhase::Waiting { dependencies: list(&[MILESTONE]), more: false, holds: false };
    let paused = f::goal::paused_document();
    let cases = [
        (AGENT, paused.chip.details.phase, paused.chip.phase),
        (AGENT, c::ChipPhase::Held { reason: c::HoldCategory::Stalled, revision: 1 }, c::Phase::Held),
        (AGENT, c::ChipPhase::Active(c::RunStage::Running { attempt: 1 }), c::Phase::Running),
        (AGENT, waiting, c::Phase::Waiting),
        (JOB, c::ChipPhase::Ended, c::Phase::Done),
        (JOB, c::ChipPhase::Ended, c::Phase::Failed),
        (JOB, c::ChipPhase::Ended, c::Phase::Cancelled),
    ];
    let name = b"Task".as_slice();
    for (index, (executor, phase, compact)) in cases.into_iter().enumerate() {
        let mut task = document(RUN, b"A run", b"worker");
        if index == 0 {
            let mut hold = paused.chip.details.details.hold.clone().unwrap();
            hold.placed.as_mut().unwrap().scope = c::HoldScope::Subtree { task: RUN };
            task.chip.details.details.hold = Some(hold);
        }
        task.priority = None;
        task.chip.executor = executor;
        f::task::phase(&mut task, phase);
        task.chip.phase = compact;
        let page = open(&task);
        let (drawn, bindings) = tree(&page);
        let facts = one(&drawn, look::PIECE_FACTS, Role::Paragraph);
        // A core hold with neither a placed stop nor a need keeps the existing running word.
        let outcome = [b"paused".as_slice(), b"running", b"running", b"waiting", b"done", b"failed", b"closed"][index];
        assert!(skein_lib::bytes::find(&subtree_text(&drawn, facts), outcome).is_some(), "{compact:?}");
        let fields = children(&drawn, facts);
        let [.., separator, link] = fields.as_ref() else { panic!("a separated last fact") };
        assert_eq!(subtree_text(&drawn, separator).as_ref(), "·".as_bytes());
        assert_eq!(classes(link).as_ref(), [b"temper-piece-fact".as_slice(), b"temper-piece-run"]);
        assert_eq!(link.name.as_deref(), Some(name));
        assert_eq!(subtree_text(&drawn, link).as_ref(), name);
        href(&page, &drawn, &bindings, link, b"/Shop/tasks/21");
        empty_track(head_bar(&drawn), outcome == b"running");
        let (terminal, bindings) = tree_for(&page, &f::words(), &mut Times::new(NOW));
        let link = one(&terminal, look::PIECE_RUN, Role::Link);
        let mut print = skein_ui_text::Print::new(&f::tree_limits()).unwrap();
        skein_ui_text::render(&terminal, b"temper", None, &mut print);
        assert!(print.numbers.as_slice().contains(&link.id));
        assert!(skein_lib::bytes::find(print.text.as_slice(), name).is_some());
        href(&page, &terminal, &bindings, link, b"/Shop/tasks/21");
    }
}

#[test]
fn work_facts_link_to_tasks_only_when_the_project_has_a_name() {
    const RUN: u64 = 21;
    const AGENT: c::ChipExecutor = c::ChipExecutor::Agent { charter: 3, scope: None, kind: None };
    for (executor, tracking, named) in [
        (AGENT, Some(1), true),
        (AGENT, None, false),
        (FORGE_CHANGE, None, true),
        (c::ChipExecutor::Procedure { connector: wire::FORGE, kind: 1 }, None, true),
        (c::ChipExecutor::Party { party: f::chat::PARTY }, None, true),
    ] {
        let mut task = document(RUN, b"Not a run link", b"worker");
        task.priority = tracking;
        task.chip.executor = executor;
        if !named {
            task.project = u32::MAX;
        }
        let mut page = open(&task);
        table(&mut page, RUN, &[], &[]);
        let (drawn, bindings) = tree(&page);
        let facts = one(&drawn, look::PIECE_FACTS, Role::Paragraph);
        let children = children(&drawn, facts);
        if named {
            href(&page, &drawn, &bindings, one(&drawn, look::PIECE_RUN, Role::Link), b"/Shop/tasks/21");
        } else {
            assert!(styled(&drawn, look::PIECE_RUN).is_empty());
        }
        assert_ne!(subtree_text(&drawn, children.last().unwrap()).as_ref(), "·".as_bytes());
    }
}

#[test]
fn a_changes_empty_head_shows_only_its_facts_line() {
    let mut task = document(GOAL, GOAL_TITLE, b"change");
    task.chip.executor = FORGE_CHANGE;
    let (tree, _) = tree(&open(&task));
    head(&tree, false);
    assert!(has(&tree, "running·since 07:54"));
}

#[test]
fn a_long_requester_title_has_an_ellipsis_and_a_full_hint() {
    const TITLE: &[u8; 45] = b"123456789012345678901234567890123456789012345";
    let mut task = document(GOAL, GOAL_TITLE, b"goal");
    task.work = MILESTONE;
    task.requester = c::Requester::Task(MILESTONE);
    let mut page = open(&task);
    let read = read(&page, &c::Read::Task { task: MILESTONE });
    page.answer(read, c::ReadValue::Task(Box::new(document(MILESTONE, TITLE, b"milestone"))));
    let (tree, bindings) = tree(&page);
    let trail = children(&tree, one(&tree, look::PIECE_TRAIL, Role::Navigation));
    let ancestor = trail[2];
    assert_eq!(subtree_text(&tree, ancestor).as_ref(), "123456789012345678901234567890123456789…".as_bytes());
    assert_eq!(ancestor.hint.as_deref(), Some(TITLE.as_slice()));
    href(&page, &tree, &bindings, ancestor, b"/work/101");
}

#[test]
fn an_ended_land_keeps_the_commit_but_not_its_live_controls() {
    let mut task = document(timeline::LAND, b"Hand over the files", b"land");
    task.made = timeline::ago(840);
    task.chip.executor = FORGE_CHANGE;
    f::task::phase(&mut task, c::ChipPhase::Ended);
    task.chip.phase = c::Phase::Done;
    task.chip.details.details.ending = Some(landed());
    task.chip.details.details.ended_at = Some(AT);
    let mut page = open(&task);
    table(&mut page, timeline::LAND, &[], &[]);
    ways(&mut page, &[b"land"], 0, b"Land:", Some(b"one change, landed once its checks pass."));
    timeline::land(&mut page);
    assert!(styled(&tree(&page).0, look::PIECE_PULL).is_empty());
    let subject = temper_client_domain::forge::history::change_watching(f::PROJECT, timeline::LAND).unwrap();
    let watch = requested_watch(&page, &subject);
    let mut panel = f::panel::panel(timeline::LAND, w::Step::Ended);
    panel.owner = b"work".as_slice().into();
    panel.name = b"hello".as_slice().into();
    panel.pull = Some(w::Pull { number: 41, address: b"http://127.0.0.1:3000/work/hello/pulls/41".as_slice().into() });
    family(&mut page, watch, wire::change_panel(&panel));
    let (tree, bindings) = tree(&page);
    head(&tree, false);
    assert_eq!(one(&tree, look::PIECE_ACTS, Role::Slot).size, 1);
    for style in [look::PIECE_TELL, look::PIECE_NEED, look::FLIGHT_ROWS] {
        assert!(styled(&tree, style).is_empty());
    }
    let facts = one(&tree, look::PIECE_FACTS, Role::Paragraph);
    let children = children(&tree, facts);
    assert_eq!(children.len(), 7);
    assert_eq!(classes(children[0]).as_ref(), ["temper-flight-good".as_bytes()]);
    assert_eq!(subtree_text(&tree, children[1]).as_ref(), b"landed at 07:53");
    assert_eq!(children[3].text.as_slice()[0].run, Run::Code);
    assert_eq!(subtree_text(&tree, children[3]).as_ref(), b"abababa");
    let pull = one(&tree, look::PIECE_PULL, Role::Text);
    assert_eq!(subtree_text(&tree, pull).as_ref(), b"Pull request #41");
    assert!(pull.external.is_none());
    timeline::land_lines(&page, &tree, &bindings);
    assert!(styled(&tree, look::PIECE_NOW).is_empty());
    assert!(!has(&tree, "Details"));
    assert!(!has(&tree, "235bded5814688"));
    href(&page, &tree, &bindings, one(&tree, look::PIECE_RUN, Role::Link), b"/Shop/tasks/109");
}

#[test]
fn a_new_piece_uses_the_way_offer_and_task_bindings() {
    let mut task = document(timeline::NEW, b"Start with an area", WAY);
    let mut page = open(&task);
    let (unoffered, _) = tree(&page);
    head(&unoffered, true);
    empty_track(head_bar(&unoffered), true);
    assert_eq!(
        classes(one(&unoffered, look::FLIGHT_TAG, Role::Text)).as_ref(),
        ["temper-flight-tag".as_bytes(), "temper-flight-way-other".as_bytes()]
    );
    assert!(styled(&unoffered, look::PIECE_WAY_CARD).is_empty());
    ways(&mut page, &[b"land", WAY], 1, b"Check by area.", None);
    timeline::new_piece(&mut page);
    let (shown, bindings) = tree(&page);
    assert_eq!(
        classes(one(&shown, look::FLIGHT_TAG, Role::Button)).as_ref(),
        [b"temper-flight-tag".as_slice(), b"temper-flight-way-2", b"temper-piece-way"]
    );
    assert!(has(&shown, "Getting started: reading what was asked."));
    assert!(has(&shown, "running·since 07:54"));
    assert_eq!(one(&shown, look::PIECE_WAY, Role::Button).description.as_deref(), Some(b"Check by area.".as_slice()));
    assert!(styled(&shown, look::PIECE_NEED).is_empty());
    let acts = children(&shown, one(&shown, look::PIECE_ACTS, Role::Slot));
    let [pause, close] = acts.as_ref() else { panic!("the two live controls") };
    assert_eq!(pause.name.as_deref(), Some(b"Pause".as_slice()));
    assert_eq!(bound(&bindings, pause, skein_ui::Act::Press), Action::Pages(Act::Pause));
    assert_eq!(close.name.as_deref(), Some(b"Close".as_slice()));
    assert_eq!(bound(&bindings, close, skein_ui::Act::Press), Action::Pages(Act::Close));
    let composer = children(&shown, one(&shown, look::PIECE_TELL, Role::Slot));
    let [field, send] = composer.as_ref() else { panic!("labelled input and Send") };
    assert_eq!(field.role, Role::TextField);
    assert_eq!(field.name.as_deref(), Some(b"Tell it".as_slice()));
    assert_eq!(field.placeholder.as_deref(), Some(b"Add to it, change its plan, or ask it something".as_slice()));
    assert_eq!(field.states.as_slice(), [State::SubmitsOnEnter]);
    assert_eq!(send.role, Role::Button);
    assert_eq!(send.name.as_deref(), Some(b"Send".as_slice()));
    assert_eq!(send.states.as_slice(), [State::Disabled]);
    let words = b"Check the other area too".as_slice();
    let input = bound(&bindings, field, skein_ui::Act::Input { value: words.into() });
    assert_eq!(input, Action::Pages(Act::MessageWords { words: words.into() }));
    timeline_document(&mut page, timeline::ago(480));
    let (timeline, timeline_bindings) = tree(&page);
    timeline::new_lines(&page, &timeline, &timeline_bindings);
    act(&mut page, input);
    let (typed, bindings) = tree(&page);
    let composer = children(&typed, one(&typed, look::PIECE_TELL, Role::Slot));
    let [field, send] = composer.as_ref() else { panic!("composer") };
    assert_eq!(field.value.as_ref().unwrap().text.as_ref(), words);
    assert!(send.states.is_empty());
    assert_eq!(bound(&bindings, field, skein_ui::Act::Submit), Action::Pages(Act::Send));
    assert_eq!(bound(&bindings, send, skein_ui::Act::Press), Action::Pages(Act::Send));
    act(&mut page, Action::Pages(Act::Close));
    let (confirm, bindings) = tree(&page);
    let sheet = one(&confirm, look::CONFIRM, Role::Dialog);
    let buttons = one(&confirm, look::CONFIRM_ACTS, Role::Slot);
    assert!(super::subtree_contains(&confirm, sheet, buttons));
    let confirm_button = one(&confirm, look::CONFIRM_DO, Role::Button);
    assert_eq!(bound(&bindings, confirm_button, skein_ui::Act::Press), Action::Pages(Act::Confirm));

    // A held task only offers Resume when the owner may release that hold.
    let paused = f::goal::paused_document();
    task.chip.details = paused.chip.details;
    task.chip.phase = c::Phase::Held;
    task.chip.details.details.hold.as_mut().unwrap().placed.as_mut().unwrap().scope =
        c::HoldScope::Subtree { task: timeline::NEW };
    task.acts = f::goal::offers(&[c::ActKind::Release]);
    let page = open(&task);
    let (shown, bindings) = tree(&page);
    let [resume] = children(&shown, one(&shown, look::PIECE_ACTS, Role::Slot)).as_ref().try_into().unwrap();
    assert_eq!(resume.name.as_deref(), Some(b"Resume".as_slice()));
    assert_eq!(bound(&bindings, resume, skein_ui::Act::Press), Action::Pages(Act::Resume));
    assert!(styled(&shown, look::PIECE_TELL).is_empty(), "no offered message");
}
