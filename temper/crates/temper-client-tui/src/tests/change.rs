//! The change page's commands, project check, panel watch and rows.
use super::{fixtures as f, fixtures::conversation as chat};
use crate::{Event, Own, Told, Tui, View, words::Words};
use jig_client::{Down, UnlinkedRequest, Up, Watchable, contract as c};
use skein_lib::{List, Queue, Token, Wall};
use skein_ui::Role;
use temper_client_domain::{self as d, Address, Domain, Place, Request};
use temper_client_protocol_wire::{self as wire, v1 as w};

const TASK: u64 = 15;
const PROJECT: u32 = 1;
const TITLE: &[u8] = b"Retry a short read once";
const COMPARE: &[u8] = b"https://forge.example/acme/app/compare/1a2b3c4...89abcde";
const PULL: &[u8] = b"https://forge.example/acme/app/pulls/7";
const DRAFT: &[u8] = b"Keep this draft";
const HEAD: [u8; 32] =
    [0x89, 0xab, 0xcd, 0xe0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
const MERGE: [u8; 32] =
    [0x01, 0x23, 0x45, 0x60, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

fn launchpad() -> Domain {
    let (mut root, _) = f::live(Some(f::me(&[b"Hello", b"Other"])));
    f::event(&mut root, d::Event::Launchpad);
    f::event(&mut root, d::Event::Went { place: Place::Address(Address::Home { project: PROJECT }) });
    root
}

fn step(root: &mut Domain, event: Event) -> Queue<Request> {
    let act = if let Event::OpenChange { task, known } = event {
        d::Event::OpenTerminalChange { task, known }
    } else {
        assert_eq!(event, Event::CloseChange);
        d::Event::CloseTerminalChange
    };
    f::event(root, act)
}

fn up(root: &mut Domain, up: Up) -> Queue<Request> {
    f::client(root, jig_client::Event::Up { up })
}

fn document(root: &mut Domain, watch: Token, task: c::Task) -> Queue<Request> {
    up(root, Up::Watched { watch, event: c::WatchEvent::Delivered(c::Delivery::Task(Box::new(task))) })
}

fn task(root: &Domain) -> c::Task {
    let mut task = chat::task();
    task.chip.task = TASK;
    task.chip.title = c::DocumentText::complete(chat::text(TITLE));
    task.chip.executor = c::ChipExecutor::Procedure { connector: root.forge_number(), kind: 2 };
    task.result_contract = c::TaskContractDocument::Change { connector: root.forge_number(), kind: 2, words: 256 };
    task
}

fn panel(root: &Domain, direct: bool, step: w::Step) -> w::ChangePanel {
    let mut panel = temper_client_view_kit::panel::panel(TASK, step);
    panel.forge = root.forge_number();
    panel.owner = b"acme".as_slice().into();
    panel.name = b"app".as_slice().into();
    panel.branch = b"work/15".as_slice().into();
    panel.landing = b"main".as_slice().into();
    panel.direct = direct;
    panel.pull = if direct { None } else { Some(w::Pull { number: 7, address: PULL.into() }) };
    panel.hold = None;
    panel.runs = None;
    panel.head = Some(HEAD);
    panel.checks = Some(w::HeadChecks { head: HEAD, finish: w::FinishCheck::Passed, base: Some(MERGE) });
    panel.ci_required = false;
    panel.gates = List::from_boxed(Box::new([w::Gate {
        number: 1,
        kind: w::GateKind::Review,
        blocks: true,
        verdict: w::Verdict::Approved,
    }]));
    panel
}

fn deliver(root: &mut Domain, watch: Token, panel: &w::ChangePanel, digest: u8) {
    up(
        root,
        Up::FamilyDelivered {
            watch,
            record: jig_client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::change_panel(panel),
            },
            digest: [digest; 32],
        },
    );
}

fn opened(root: &mut Domain, out: Queue<Request>) -> (Option<Token>, Option<Token>) {
    let (mut doc, mut panel) = (None, None);
    for request in out.into_boxed() {
        let Request::Unlinked { request: UnlinkedRequest::Down { down: Down::Open { watch, subject, .. } } } = request
        else {
            continue;
        };
        match subject {
            Watchable::Jig(c::Subject::Task { task: TASK }) => assert!(doc.replace(watch).is_none()),
            Watchable::Family { scope, window, record } => {
                let watching = wire::decode_watching(&record.bytes, &w::CEILINGS).unwrap();
                if let w::Watch::Change(subject) = watching.watch {
                    assert_eq!(scope, c::Scope::Project(PROJECT));
                    assert_eq!(window.rows, 0);
                    assert_eq!(subject.task, TASK);
                    assert!(panel.replace(watch).is_none());
                }
            }
            Watchable::Jig(_) => {}
        }
        up(root, Up::Watched { watch, event: c::WatchEvent::Opened });
    }
    (doc, panel)
}

fn addressed() -> (Domain, Token) {
    let mut root = launchpad();
    let out = f::event(&mut root, d::Event::Went { place: Place::Address(Address::Task { task: TASK }) });
    let (doc, first) = opened(&mut root, out);
    assert!(first.is_none());
    let task = task(&root);
    let out = document(&mut root, doc.unwrap(), task);
    let (_, panel) = opened(&mut root, out);
    (root, panel.unwrap())
}

fn build(view: &mut View, tui: &Tui, root: &Domain, at: Wall) {
    crate::build(view, tui, root, at, &mut Queue::uncapped());
}

fn rows(view: &View) -> List<Box<[u8]>> {
    let tree = view.tree();
    let main = main_node(view);
    let at = f::index(tree, main.id);
    let end = at.checked_add(usize::try_from(main.size).unwrap()).unwrap();
    let mut rows = List::uncapped();
    for node in &tree.nodes()[at.checked_add(1).unwrap()..end] {
        if node.role == Role::Paragraph || node.role == (Role::Heading { level: 1 }) {
            rows.push(f::text(tree, node)).unwrap();
        }
    }
    rows
}

fn main_node(view: &View) -> &skein_ui::Node {
    for node in view.tree().nodes() {
        if node.role == Role::Main {
            return node;
        }
    }
    panic!("a main region")
}

fn assert_rows(actual: &[Box<[u8]>], expected: &[&str]) {
    assert_eq!(actual.len(), expected.len());
    for (row, want) in actual.iter().zip(expected) {
        assert_eq!(row.as_ref(), want.as_bytes(), "expected row: {want}");
    }
}

fn input(root: &Domain, tui: &Tui, words: &Words, value: &[u8]) -> Option<Event> {
    crate::command_for_input(root, tui, words, value)
}

#[test]
fn change_from_a_copy_chat_preserves_the_conversation_and_draft() {
    let words = f::words();
    let tui = Tui::new(f::ADDRESS);
    assert!(!crate::offered_own(&launchpad(), &tui).contains(&Own::Change));
    for known in [false, true] {
        let mut fixture = chat::Input::empty();
        fixture.copy = Some(chat::CopyFixture::new(
            chat::CopyRead::Held(super::copy::held_answer(&[], known)),
            Some((b"cowsql", Some(b"main"))),
        ));
        let mut root = chat::root(&fixture);
        assert_eq!(crate::offered_own(&root, &tui).contains(&Own::Change), known);
        let event = input(&root, &tui, &words, b"/change");
        if !known {
            assert_eq!(event, None);
            continue;
        }
        f::event(
            &mut root,
            d::Event::Act { action: d::Action::Pages(d::pages::Act::MessageWords { words: DRAFT.into() }) },
        );
        let mut view = super::chat::view();
        build(&mut view, &tui, &root, f::NOW);
        let address = root.pages().address().clone();
        let document = root.pages().chat().unwrap().document;
        assert!(view.conversation());
        assert_eq!(event, Some(Event::OpenChange { task: TASK, known: true }));
        step(&mut root, event.unwrap());
        build(&mut view, &tui, &root, f::NOW);
        assert!(!view.conversation());
        assert_eq!(crate::change_page(&root), Some(TASK));
        assert!(!crate::offered_own(&root, &tui).contains(&Own::Change));
        step(&mut root, crate::escape(&view).unwrap());
        build(&mut view, &tui, &root, f::NOW);
        assert!(view.conversation());
        assert_eq!(root.pages().address(), &address);
        let chat = root.pages().chat().unwrap();
        assert_eq!(chat.document, document);
        assert_eq!(chat.words.as_ref(), DRAFT);
    }
}

#[test]
fn change_by_number_checks_the_task_and_root_project_before_opening() {
    let mut root = launchpad();
    let tui = Tui::new(f::ADDRESS);
    let mut view = f::view();
    let command = input(&root, &tui, view.words(), b"/change 15").expect("numbered change command");
    assert_eq!(command, Event::OpenChange { task: TASK, known: false });
    for case in ["wrong project", "not a change", "unknown", "change"] {
        let out = step(&mut root, command.clone());
        let (doc, panel) = opened(&mut root, out);
        assert!(panel.is_none());
        assert_eq!(crate::change_page(&root), None);
        let doc = doc.unwrap();
        let mut task = task(&root);
        let out = match case {
            "wrong project" => {
                task.project = 2;
                document(&mut root, doc, task)
            }
            "not a change" => {
                task.result_contract = c::TaskContractDocument::Report { words: 256 };
                document(&mut root, doc, task)
            }
            "unknown" => up(&mut root, Up::WatchEnded { watch: doc, end: c::WatchEnd::Unknown }),
            "change" => document(&mut root, doc, task),
            _ => unreachable!(),
        };
        let (_, panel) = opened(&mut root, out);
        build(&mut view, &tui, &root, f::NOW);
        if case == "change" {
            assert!(panel.is_some());
            assert_eq!(crate::change_page(&root), Some(TASK));
            assert_rows(rows(&view).as_slice(), &["Reading the change…"]);
        } else {
            assert!(panel.is_none(), "{case}");
            assert_eq!(crate::change_page(&root), None, "{case}");
            assert_eq!(root.pages().address(), &Address::Home { project: PROJECT });
            let bottom = f::bottom_halves(view.tree());
            assert_eq!(f::text(view.tree(), bottom.1).as_ref(), b"T 15 is no change of this project", "{case}");
        }
    }
}

#[test]
fn change_page_watches_only_while_open_and_says_what_it_is_reading() {
    let mut root = launchpad();
    let tui = Tui::new(f::ADDRESS);
    let mut view = f::view();
    let out = step(&mut root, Event::OpenChange { task: TASK, known: true });
    let (doc, panel_watch) = opened(&mut root, out);
    let panel_watch = panel_watch.expect("opening sent the change watch");
    build(&mut view, &tui, &root, f::NOW);
    assert_rows(rows(&view).as_slice(), &["Reading the change…"]);
    let next = Wall::from_nanos(f::NOW.as_nanos() + 1_000_000_000);
    assert_eq!(view.tick(), Some(next));
    build(&mut view, &tui, &root, next);
    assert_rows(rows(&view).as_slice(), &["Reading the change · 1 s"]);
    up(&mut root, Up::WatchEnded { watch: panel_watch, end: c::WatchEnd::Unknown });
    build(&mut view, &tui, &root, next);
    assert_rows(rows(&view).as_slice(), &["Couldn't read the change."]);
    assert_eq!(view.tick(), None);
    step(&mut root, crate::escape(&view).unwrap());
    assert!(root.forge().panel().is_none());
    let out = step(&mut root, Event::OpenChange { task: TASK, known: true });
    let (again_doc, again_panel) = opened(&mut root, out);
    assert_ne!(again_doc.unwrap(), doc.unwrap());
    let again_panel = again_panel.expect("reopening started a new panel watch");
    build(&mut view, &tui, &root, next);
    let out = step(&mut root, crate::escape(&view).unwrap());
    let mut closed = List::uncapped();
    for request in out.into_boxed() {
        if let Request::Unlinked { request: UnlinkedRequest::Down { down: Down::Close { watch } } } = request {
            closed.push(watch).unwrap();
        }
    }
    assert!(closed.as_slice().contains(&again_panel));
    assert!(closed.as_slice().contains(&again_doc.unwrap()));
    assert!(root.forge().panel().is_none());
}

#[test]
fn direct_change_shows_its_landing_and_comparison_as_the_panel_changes() {
    let (mut root, watch) = addressed();
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Size { columns: 112 });
    tui.step(Told::Body { rows: 24 });
    let mut view = f::view();
    let mut record = panel(&root, true, w::Step::Landed(w::Landed { merge: MERGE }));
    record.compare = Some(w::Compare {
        base: MERGE,
        address: COMPARE.into(),
        changed: 4,
        files: List::from_boxed(Box::new([
            b"src/io/read.rs".as_slice().into(),
            b"tests/short_read.rs".as_slice().into(),
        ])),
    });
    deliver(&mut root, watch, &record, 1);
    build(&mut view, &tui, &root, f::NOW);
    assert_rows(
        rows(&view).as_slice(),
        &[
            "change T15 · acme/app · work/15 into main",
            "Retry a short read once",
            "Landed into main as 0123456.",
            "  no pull request · lands straight into its branch",
            "  finish hook passed at 89abcde",
            "  Gates at its head · 89abcde",
            "    Gate 1 · review · blocking · Approved",
            "  4 files changed · https://forge.example/acme/app/compare/1a2b3c4...89abcde",
            "    src/io/read.rs",
            "    tests/short_read.rs",
            "  and 2 more",
        ],
    );
    tui.step(Told::Body { rows: 9 });
    build(&mut view, &tui, &root, f::NOW);
    assert_eq!(rows(&view).last().unwrap().as_ref(), b"  and 4 more");
    tui.step(Told::Size { columns: 28 });
    build(&mut view, &tui, &root, f::NOW);
    assert!(rows(&view).get(0).unwrap().ends_with("…".as_bytes()));
    assert!(rows(&view).get(7).unwrap().ends_with("…".as_bytes()));
    tui.step(Told::Size { columns: 112 });
    record.compare.as_mut().unwrap().files.clear();
    record.compare.as_mut().unwrap().changed = 0;
    deliver(&mut root, watch, &record, 2);
    build(&mut view, &tui, &root, f::NOW);
    assert_rows(
        &rows(&view).as_slice()[7..],
        &["  https://forge.example/acme/app/compare/1a2b3c4...89abcde", "  files not read yet"],
    );
}

#[test]
fn queued_change_shows_its_pull_and_ci_instead_of_a_comparison() {
    let (mut root, watch) = addressed();
    let mut view = f::view();
    let tui = Tui::new(f::ADDRESS);
    let mut record =
        panel(&root, false, w::Step::Queued(w::Queued { place: 2, ahead: List::from_boxed(Box::new([12])) }));
    record.checks.as_mut().unwrap().finish = w::FinishCheck::NoHook;
    record.gates.get_mut(0).unwrap().verdict = w::Verdict::Changes;
    deliver(&mut root, watch, &record, 1);
    build(&mut view, &tui, &root, f::NOW);
    assert_rows(
        rows(&view).as_slice(),
        &[
            "change T15 · acme/app · work/15 into main",
            "Retry a short read once",
            "2nd in the queue for main, after T12.",
            "  pull request #7 · https://forge.example/acme/app/pulls/7",
            "  no finish hook at 89abcde",
            "  CI not required",
            "  Gates at its head · 89abcde",
            "    Gate 1 · review · blocking · Changes asked",
        ],
    );
    assert_eq!(input(&root, &tui, view.words(), b"/web"), Some(Event::Own { command: Own::Web }));
    assert!(crate::focus(&view).unwrap().ends_with(b"/tasks/15"));
}
