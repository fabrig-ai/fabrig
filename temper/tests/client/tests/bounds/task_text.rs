//! Task source text at the shells' receiving bounds (jig/docs/design/client/domain/contract/reads.md, 1).
use jig_client::{Down, Readable, Readout, UnlinkedRequest, contract as c};
use jig_client_kit::harness::{ClientId, Front, Settings, Until, World};
use skein_lib::{Time, Token, Wall};
use skein_ui::Role;
use skein_world::domain::Verdict;
use temper_client_domain::{Limits, Request};
use temper_client_world::{
    app::{Root, View},
    fixtures as f,
    front::{Joint, account_acts::party_ask},
};
use temper_engine_domain_world::{forge_routes, store::Store, walking};

const PERSON: ClientId = ClientId(0);
const PROJECT: u32 = 1; // walking's seeded project, with charter one.
const CHARTER: u32 = 1;
const GOAL_ASK: u8 = 58;
const SOURCE_READ: Token = Token::new(1);
// An authenticated exchange verifies the session before the engine serves the read.
const EXCHANGE_PASSES: usize = 4;
const START: u64 = 0;
const STOCK_CHUNK: u32 = 8_192; // jig's Standard documents.text_bytes.
const GOAL_BYTES: u32 = 3_000;
// Make the goal page need a second piece without cutting the first to the shell's text knob.
const GOAL_CHUNK: u32 = 2_048;
const UTF8_END: usize = 2_047; // The following two-byte é straddles the chunk boundary.
// The Draft link needs both the chat in the first piece and the path in the last.
const GOAL_OPENING: &[u8] = b"Read the whole brief\n\nChat: T4\n";
const DRAFT: &[u8] = b"docs/a-draft.md";
const DRAFT_LINE: &[u8] = b"\nDraft: docs/a-draft.md";

fn goal_words() -> Vec<u8> {
    let mut words = GOAL_OPENING.to_vec();
    words.resize(UTF8_END, b'a');
    words.extend_from_slice("é\n".as_bytes());
    words.resize(skein_lib::length::usize_of(GOAL_BYTES) - DRAFT_LINE.len(), b'b');
    words.extend_from_slice(DRAFT_LINE);
    words
}

fn goal(words: &[u8], chunk: u32, shell: Limits) -> (Joint, u64) {
    // Use the stock create carrier so the spec fits without enlarging a tiny world's ask limit.
    let mut engine = forge_routes::box_limits();
    engine.documents.text_bytes = chunk;
    // Joint::with_engine otherwise clamps the engine's projection to the builder's text knob.
    // The person's link below uses the unchanged shell bounds instead.
    let mut builder = f::terminal::limits();
    builder.client.domain.text = chunk;
    let [boot, restart] = std::array::from_fn(|_| walking::config(f::SEED));
    let mut front = Joint::with_engine(f::SEED, &builder, Store::with_limits(&engine), [boot, restart], &engine, 1);
    front.next_client_limits(shell);
    front.bind(PERSON, f::PARTY);
    drop(front.poll(Time::ZERO, Wall::EPOCH));
    let ask = walking::goal_from(
        front.engine.chat_ask(PROJECT, words),
        jig_domain_people::TaskExecutor::Agent { charter: CHARTER },
        jig_test_profile::fixtures::Goal { budget: 0, priority: 1, deadline: None },
    );
    let answer = party_ask(&mut front, GOAL_ASK, ask);
    let jig_domain_people::Outcome::Created { first, .. } = answer else { panic!("goal creation: {answer:?}") };
    (front, first)
}

fn terminal_person(seed: u64) -> (Root, View) {
    let limits = f::terminal::limits();
    let words = f::phrasebooks(&limits);
    let bounds = f::view_bounds(&limits, &words);
    (
        Root::Person(Box::new(temper_client_domain::unlinked(&limits, seed))),
        View::Person(Box::new(temper_client_view::View::new(&bounds, &limits, words, f::FORGE))),
    )
}

#[test]
fn a_goal_page_reads_its_specification_whole_in_order() {
    let words = goal_words();
    let shell = f::terminal::limits();
    let (mut front, goal) = goal(&words, GOAL_CHUNK, shell);
    front.trace_reads();
    let mut world = World::new(Settings { seed: f::SEED, words: f::decision_words(), ..Settings::default() }, front);
    world.front().next_client_limits(shell);
    let person = world.client_with(f::PARTY, f::task_page(goal), shell, terminal_person);
    let outcome = world.run(Until::Time(world.now().saturating_add(f::WITHIN)));

    let trace = world.front().trace_reads();
    let malformed = trace.answers.iter().filter(|(who, _, result)| {
        *who == person && *result == Readout::Jig(c::ReadResult::None(c::ReadNone::Malformed))
    });
    assert_eq!(malformed.count(), 0, "the goal page must not get a malformed read answer");
    assert!(trace.undecodable_documents.is_empty(), "the link must not report UndecodableDocument");
    let chunks: Vec<_> = trace
        .answers
        .iter()
        .filter_map(|(who, _, result)| {
            let Readout::Jig(c::ReadResult::Value(c::ReadValue::TaskText(page))) = result else { return None };
            (*who == person && page.task == goal && page.field == c::TaskTextField::Specification).then_some((
                page.from,
                page.total,
                page.next,
                page.text.bytes(),
            ))
        })
        .collect();
    let (first, last) = words.split_at(UTF8_END);
    let middle = skein_lib::len_u64(UTF8_END);
    let total = u64::from(GOAL_BYTES);
    assert!(
        chunks == [(START, total, Some(middle), first), (middle, total, None, last)],
        "the goal must receive both exact chunks in order at UTF-8 byte offsets"
    );
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
    // The goal page reads its cut specification for the Draft link, not to draw the brief.
    let page = world.root(person).person().pages().task().expect("goal page");
    assert_eq!(page.goal.as_ref().expect("loaded goal").draft.0.as_deref(), Some(DRAFT));
    assert!(
        world.tree(person).nodes().iter().any(|node| node.role == Role::Link && node.name.as_deref() == Some(b"Draft"))
    );
}

#[test]
fn a_stock_task_text_piece_round_trips_at_each_shells_limits() {
    let stock = jig_protocol_config::stock();
    let words = vec![b'x'; skein_lib::length::usize_of(STOCK_CHUNK)];
    for (name, shell) in [
        ("terminal", temper_client_shell_terminal::limits::native().client),
        ("web", temper_client_shell_web::limits::client_for(false)),
        ("web small window", temper_client_shell_web::limits::client_for(true)),
        ("tools", temper_client_tools::limits::client()),
    ] {
        let (mut front, task) = goal(&words, stock.core.documents.text_bytes, shell);
        front.trace_reads();
        let what = Readable::Jig(c::Read::TaskText { task, field: c::TaskTextField::Specification, from: START });
        let request =
            Request::Unlinked { request: UnlinkedRequest::Down { down: Down::Read { read: SOURCE_READ, what } } };
        front.wire(PERSON, Time::ZERO, Wall::EPOCH, request);
        for _ in 0..EXCHANGE_PASSES {
            drop(front.poll(Time::ZERO, Wall::EPOCH));
        }

        let trace = front.trace_reads();
        let replies: Vec<_> =
            trace.answers.iter().filter(|(who, read, _)| *who == PERSON && *read == SOURCE_READ).collect();
        let [(_, _, Readout::Jig(c::ReadResult::Value(c::ReadValue::TaskText(piece))))] = replies.as_slice() else {
            panic!("{name}: expected one decoded task text piece, got {replies:?}");
        };
        assert_eq!(
            (piece.task, piece.field, piece.from, piece.total, piece.next),
            (task, c::TaskTextField::Specification, START, u64::from(STOCK_CHUNK), None),
            "{name}"
        );
        assert!(piece.text.bytes() == words.as_slice(), "{name}: all stock piece bytes are kept");
        assert!(trace.undecodable_documents.is_empty(), "{name}: the included task text is decodable");

        let limits = jig_client_protocol_link::Limits::new(shell.client.domain, shell.client.exchanges)
            .expect("shell link bounds");
        let ceiling = jig_client_protocol_wire::CEILINGS.task_text_words;
        assert_eq!(
            (limits.wire().task_text_words, limits.receiving().task_text_words),
            (ceiling, ceiling),
            "{name}: TaskText.words keeps the engine's wire ceiling"
        );
    }
}
