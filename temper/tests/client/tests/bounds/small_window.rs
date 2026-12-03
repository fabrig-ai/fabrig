//! Whole engine text at the shell's receiving bounds, independent of its conversation window.
use jig_client::contract as c;
use jig_client_protocol_link::{Limits, translate};
use jig_client_protocol_wire::{self as w, Record as _};
use jig_domain_core::{documents as d, notes, reads, tasks as t, views};
use jig_protocol_engine_clients::{Private, translate as engine};
use skein_lib::{List, Queue, Reader, Wall};
use temper_client_domain::pages::chat::document::Mode;
use temper_client_shell_web::limits::{client_for, view};
use temper_client_view_kit::{document as fixture, node_text};
use temper_service_core::derived;

const TASK: u64 = 7;
const RUN_TEXT: usize = 65_536;
const NOTE_BODY: usize = 65_536;
const GOAL_WORDS: usize = 131_072;
const MESSAGE: usize = 106_462;

fn shells() -> [(&'static str, Limits); 4] {
    [
        ("web small window", client_for(true)),
        ("web", client_for(false)),
        ("terminal", temper_client_shell_terminal::limits::native().client),
        ("tools", temper_client_tools::limits::client()),
    ]
    .map(|(name, limits)| {
        (name, Limits::new(limits.client.domain, limits.client.exchanges).expect("shipped shell limits"))
    })
}

fn stock() -> jig_protocol_config::Limits {
    let mut stock = derived::stock();
    derived::engine(&mut stock, derived::STOCK).expect("temper stock derives");
    stock
}

fn text(length: usize) -> Box<[u8]> {
    let mut bytes = vec![b'x'; length];
    *bytes.last_mut().expect("nonempty text fixture") = b'!';
    bytes.into_boxed_slice()
}

#[test]
fn a_whole_run_delivery_is_received_by_each_shell() {
    let stock = stock();
    let text = text(RUN_TEXT);
    let value = views::Writing {
        turn: views::TurnName { attempt: 9, turn: 1, retry: 0 },
        from: 0,
        to: u32::try_from(text.len()).expect("run text length"),
        text: text.clone(),
        cut: false,
        call: None,
        writing: None,
    };
    let encoded = engine::live::writing(&value)
        .expect("engine run translation")
        .encode(&stock.clients.wire)
        .expect("engine encodes its retained text");
    for (name, limits) in shells() {
        let record = w::RunText::decode(limits.receiving(), &mut Reader::new(&encoded))
            .unwrap_or_else(|error| panic!("{name} run text decoding: {error:?}"));
        let run = translate::live::run_text(record, &limits)
            .unwrap_or_else(|error| panic!("{name} run text conversion: {error:?}"));
        assert_eq!(run.text.bytes(), &*text, "{name}");
        assert!(!run.cut, "{name}");
    }
}

fn page(read: &reads::Read, row: reads::PageRow, wire: &w::Limits) -> Box<[u8]> {
    let page = reads::Page {
        rows: List::from_boxed(Box::new([row])),
        before: None,
        next: None,
        cut: false,
        inbox_selection: None,
    };
    engine::pages::page(&[], read, &page, &Private::none(), wire)
        .expect("engine translates page")
        .encode(wire)
        .expect("engine encodes page")
}

fn received(name: &str, encoded: &[u8], limits: &Limits) -> c::ReadValue {
    translate::reads::value(encoded, limits).unwrap_or_else(|error| panic!("{name}: {error:?}"))
}

fn note_body(text: Box<[u8]>) -> Box<[u8]> {
    let stock = stock();
    let scope = notes::Scope::Goal { project: 1, goal: TASK };
    let note = d::Note {
        acts: List::with_capacity(0),
        number: 2,
        scope: d::NoteLocation::Goal { project: 1, task: TASK },
        description: d::Text { bytes: Box::from(b"Project context".as_slice()), cut: false },
        body: d::Text { bytes: text, cut: false },
        writer: notes::Author::Party { party: 1 },
        tasks: List::with_capacity(0),
        changed: None,
        revision: 1,
        cut: false,
    };
    page(
        &reads::Read::ScopedNotes { scope, description: None, from: None },
        reads::PageRow::Note(note),
        &stock.clients.wire,
    )
}

#[test]
fn a_whole_note_body_is_received_by_each_shell() {
    let text = text(NOTE_BODY);
    let encoded = note_body(text.clone());
    for (name, limits) in shells() {
        let c::ReadValue::Notes(page) = received(name, &encoded, &limits) else { panic!("{name}: notes page") };
        let note = page.rows.get(0).expect("one note");
        assert_eq!(note.body.bytes.bytes(), &*text, "{name}");
        assert!(!note.body.cut, "{name}");
    }
}

#[test]
fn a_note_body_is_kept_whole_but_drawn_within_the_small_window() {
    const BODY: usize = 40_000;
    const WINDOW: usize = 32_768;
    const PREFIX: usize = WINDOW - 1;
    let limits = client_for(true);
    assert_eq!(limits.window_bytes, Some(u64::try_from(WINDOW).expect("window size")));
    let mut body = Vec::from(text(BODY));
    // The window ends inside a character, not on a Markdown boundary.
    body[PREFIX..PREFIX + 3].copy_from_slice("€".as_bytes());
    let link = Limits::new(limits.client.domain, limits.client.exchanges).expect("small window link bounds");
    let c::ReadValue::Notes(notes) = received("web small window", &note_body(Box::from(body.as_slice())), &link) else {
        panic!("small window notes page")
    };
    let note = notes.rows.get(0).expect("one note");
    let root = fixture::activity_root_at_limits(
        Some(note.body.bytes()),
        Mode::Draft,
        fixture::activity(&[]),
        fixture::ProposalState::Ordinary,
        limits,
    );
    let draft = root.pages().chat().expect("chat page").draft.as_ref().expect("note loaded as draft");
    assert_eq!(draft.body.len(), BODY);
    assert!(&*draft.body == body.as_slice());

    let (bounds, words) = view(&limits).expect("small window view bounds");
    let mut view = temper_client_view::View::new(&bounds, &limits, words, temper_client_protocol_wire::FORGE);
    temper_client_view::build(&mut view, &root, Wall::EPOCH, &mut Queue::uncapped());
    let tree = view.tree();
    let section = tree
        .nodes()
        .iter()
        .position(|node| node.styles.as_slice().contains(&temper_client_view::look::DOC_SEC))
        .expect("one draft section drawn");
    let drawn = node_text(tree, section);
    assert_eq!(drawn.len(), PREFIX);
    assert!(*drawn == body[..PREFIX]);
}

fn goal(words: Box<[u8]>) -> t::New {
    t::New {
        recipe: None,
        recipes: None,
        symbols: Box::new([]),
        charter: None,
        charter_scope: t::CharterScope::Project,
        label: 0,
        flags: t::Flags::PLAIN,
        number: TASK,
        project: 1,
        deadline: t::Deadline::Named,
        executor: t::Executor::Person(t::PersonAddress::Person(1)),
        llm: None,
        spec: t::Spec { job: None, asks: false, words, parameters: Box::new([]), inputs: Box::new([]) },
        contract: t::Contract::Report { words: 512 },
        authority: t::Authority {
            models: t::Models::ALL,
            tools: t::Tools(0),
            grants: Box::new([]),
            delegation: t::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 },
            budget: t::Budget { spend: 0, deadline: None },
            notes: t::Scopes(0),
            note_resources: Box::new([]),
        },
        numbers: t::Numbers { budget: 0, spent: 0, spent_below: 0, reserved: 0 },
        funder: t::Funder::Task(6),
        dependencies: Box::new([]),
        holdings: Box::new([]),
        wake: t::WakePolicy::DEFAULT,
        recurring: None,
        tracked: Some(3),
    }
}

#[test]
fn a_whole_goal_specification_is_received_by_each_shell() {
    let stock = stock();
    let text = text(GOAL_WORDS);
    let answer = reads::Answer::Ended(Box::new(reads::Ended {
        value: reads::EndedValue::PersonProposal {
            proposal: Box::new(t::PersonProposal {
                number: 3,
                proposer: 1,
                project: 1,
                action: t::PersonAction::Batch(Box::new([goal(text.clone())])),
                reason: Box::default(),
                state: t::PersonProposalState::Accepted { by: t::Party::Person(1) },
            }),
            decision: None,
        },
        by: Some(t::Party::Person(1)),
        at: Some(Wall::EPOCH),
    }));
    let wire = &stock.clients.wire;
    let encoded = engine::document(&answer, &[], &Private::none(), wire)
        .expect("engine translates goal")
        .encode(wire)
        .expect("engine encodes goal");
    for (name, limits) in shells() {
        let c::ReadValue::Ended(ended) = received(name, &encoded, &limits) else { panic!("{name}: ended document") };
        let c::EndedValue::PersonProposal { proposal, .. } = ended.value else { panic!("{name}: person proposal") };
        assert_eq!(proposal.goal.spec.words.bytes(), &*text, "{name}");
    }
}

fn activity(line: t::Line) -> Box<[u8]> {
    let row = reads::PageRow::Activity {
        line: t::ActivityLine { task: TASK, position: 1, at: Wall::EPOCH, line },
        turn: None,
    };
    page(&reads::Read::Activity { task: TASK, before: None }, row, &stock().clients.wire)
}

#[test]
fn a_whole_activity_words_line_is_received_by_each_shell() {
    let text = text(MESSAGE);
    let encoded = activity(t::Line::Words {
        message: 17,
        by: t::Party::Person(1),
        kind: t::MessageKind::Words,
        words: text.clone(),
    });
    for (name, limits) in shells() {
        let c::ReadValue::Activity(page) = received(name, &encoded, &limits) else { panic!("{name}: activity page") };
        let c::Activity::Words { words, .. } = &page.rows.get(0).expect("one line").source.line else {
            panic!("{name}: words line")
        };
        assert_eq!(words.bytes(), &*text, "{name}");
    }
}

#[test]
fn a_whole_word_heard_is_received_by_each_shell() {
    let text = text(MESSAGE);
    let encoded = activity(t::Line::Heard(t::Word {
        number: 19,
        from: t::Party::Task(11),
        kind: t::MessageKind::Result(t::ResultKind::Report),
        words: text.clone(),
        at: Wall::EPOCH,
        hits: 1,
        eligible: true,
        each: false,
        passed: None,
    }));
    for (name, limits) in shells() {
        let c::ReadValue::Activity(page) = received(name, &encoded, &limits) else { panic!("{name}: activity page") };
        let c::Activity::Heard(word) = &page.rows.get(0).expect("one line").source.line else {
            panic!("{name}: heard line")
        };
        assert_eq!(word.words.bytes(), &*text, "{name}");
    }
}
