//! Live call inputs through the engine and link (temper/docs/design/client/testing.md, 5).
use jig_client_kit::harness::{ClientId, Until, World};
use jig_client_protocol_link::{Limits, translate::live};
use jig_client_protocol_wire::{self as wire, Record as _};
use jig_domain_host::{LinkUp, LiveKind, Piece};
use jig_domain_views as views;
use jig_protocol_engine_clients::translate::live as engine_live;
use skein_fake_person::{Find, Step};
use skein_lib::{Reader, Token};
use skein_ui::Role;
use skein_world::domain::Verdict;
use temper_client_world::{app::Temper, fixtures, front::Joint};
use temper_engine_domain_world::protocol;

// The terminal's field bound, and the first size it used to refuse.
const FIELD_BYTES: usize = 512;
const PAST_FIELD: usize = FIELD_BYTES + 1;
// A real read's JSON, padded with whitespace to the story's live input size.
const READ_INPUT_BYTES: usize = 4_000;
const READ: &[u8] = b"read_task";
const CALL_ID: &[u8] = b"provider-call";
const TURN: u32 = 1;
const WATCH: u64 = 1;

type CallsWorld = World<Temper, Joint>;

fn terminal_chat() -> (CallsWorld, u64, ClientId) {
    let mut world = fixtures::terminal::world(fixtures::SEED);
    let task = fixtures::chat(world.front(), b"Check this task");
    let person = fixtures::terminal::client(&mut world, task);
    see(&mut world, person, Find::exactly_named(Role::TextArea, b"Message"));
    (world, task, person)
}

fn see(world: &mut CallsWorld, person: ClientId, find: Find) {
    world.person(person, vec![Step::See { find, within: fixtures::WITHIN }]);
    settle(world, Until::Done);
}

fn settle(world: &mut CallsWorld, until: Until) {
    let outcome = world.run(until);
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
}

fn live_link(world: &CallsWorld, person: ClientId) {
    let link = world.root(person).person().client().link();
    assert_eq!(link.state, jig_client::Link::Live, "{link:?}");
    assert!(!link.unreadable, "{link:?}");
}

#[test]
fn a_long_current_call_draws_and_keeps_the_link_live() {
    let (mut world, task, person) = terminal_chat();
    // Start the provisional turn so the watch sends the call in live text, not just the run snapshot.
    write_call_input(world.front(), task, 0, b"{");
    settle(&mut world, Until::Done);
    let input = read_input(task, READ_INPUT_BYTES);
    world.front().hold_host_read(task, TURN, READ, &input);
    settle(&mut world, Until::Done);
    live_link(&world, person);

    let mut screen = fixtures::terminal::Screen::chat();
    let page = screen.printed(&world, person);
    let branch = format!("└  task {task}");
    let mut rows = page.lines().skip_while(|row| !row.ends_with("read_task…"));
    assert!(rows.next().is_some(), "{page}");
    assert_eq!(rows.next().map(str::trim_start), Some(branch.as_str()), "{page}");

    let backoff = fixtures::terminal::limits().client.domain.backoff.first;
    let after_retry = world.now().saturating_add(backoff).saturating_add(fixtures::WITHIN);
    settle(&mut world, Until::Time(after_retry));
    live_link(&world, person);
    let chat = world.root(person).person().pages().chat().expect("chat page");
    let call = chat.current_call().expect("the read is still under way");
    assert_eq!(call.input.bytes().len(), READ_INPUT_BYTES);
    assert_eq!(call.input.bytes(), input.as_slice());
    assert!(!call.cut);
    world.front().release_host_read(b"The chat's task");
}

fn read_input(task: u64, size: usize) -> Vec<u8> {
    let mut input = format!(r#"{{"task":{task}}}"#).into_bytes();
    input.resize(size, b' ');
    input
}

fn write_call_input(front: &mut Joint, task: u64, offset: usize, bytes: &[u8]) {
    let attempt = front.engine.task(task).expect("running chat").attempt;
    front.engine.send(protocol::up(
        fixtures::QUESTION_WORKER,
        LinkUp::Piece {
            run: Token::new(task),
            attempt: Token::new(attempt),
            piece: Piece {
                turn: TURN,
                retry: 0,
                kind: LiveKind::Input { call: CALL_ID.into(), tool: READ.into() },
                offset: u64::try_from(offset).expect("input offset"),
                bytes: bytes.into(),
            },
        },
        temper_engine_domain::Parts::none(),
    ));
    front.engine.settle();
}

#[test]
fn a_call_being_written_keeps_its_whole_input_live() {
    const WORDS: &[u8] = b"Checking the task now.";
    let (mut world, task, person) = terminal_chat();
    let input = read_input(task, PAST_FIELD);
    let (first, rest) = input.split_at(FIELD_BYTES);
    write_call_input(world.front(), task, 0, first);
    settle(&mut world, Until::Done);
    write_call_input(world.front(), task, first.len(), rest);
    settle(&mut world, Until::Done);
    live_link(&world, person);

    fixtures::reading_piece(world.front(), task, WORDS);
    see(&mut world, person, Find::text(WORDS));
    live_link(&world, person);
    let root = world.root(person).person();
    let handle = root.pages().chat().expect("chat page").run.expect("run watch");
    let text = root.client().text(handle).expect("live run text");
    let call = text.writing.as_ref().expect("the call is still being written");
    assert_eq!(call.id.bytes(), CALL_ID);
    assert_eq!(call.input.bytes(), input.as_slice());
    assert_eq!((call.from, call.through, call.cut), (0, u32::try_from(PAST_FIELD).expect("input bytes"), false));
}

fn shells() -> [(&'static str, temper_client_domain::Limits); 4] {
    [
        ("terminal", temper_client_shell_terminal::limits::native().client),
        ("web", temper_client_shell_web::limits::client_for(false)),
        ("web small window", temper_client_shell_web::limits::client_for(true)),
        ("tools", temper_client_tools::limits::client()),
    ]
}

fn writing() -> views::Writing {
    views::Writing {
        turn: views::TurnName { attempt: 1, turn: TURN, retry: 0 },
        from: 0,
        to: 0,
        text: Box::new([]),
        cut: false,
        call: None,
        writing: None,
    }
}

fn encode(writing: &views::Writing, stock: &jig_protocol_config::profile::Limits) -> Box<[u8]> {
    let value = engine_live::writing(writing).expect("engine translates retained input");
    wire::StreamEvent::Text(wire::StreamText { watch: WATCH, value })
        .encode(&stock.clients.wire)
        .expect("engine encodes retained input")
}

fn link_limits(preset: temper_client_domain::Limits) -> Limits {
    Limits::new(preset.client.domain, preset.client.exchanges).expect("shell link limits")
}

fn receive(bytes: &[u8], shell: &str, preset: temper_client_domain::Limits) -> jig_client::contract::RunText {
    let limits = link_limits(preset);
    let mut reader = Reader::new(bytes);
    let event = wire::StreamEvent::read(limits.receiving(), &mut reader)
        .unwrap_or_else(|problem| panic!("{shell}: stream decode: {problem:?}"));
    assert!(reader.is_empty(), "{shell}: complete stream record");
    let wire::StreamEvent::Text(text) = event else { panic!("{shell}: run text event") };
    live::run_text(text.value, &limits).unwrap_or_else(|problem| panic!("{shell}: run text conversion: {problem:?}"))
}

#[test]
fn live_call_members_keep_their_wire_ceilings() {
    let ceilings = &wire::CEILINGS;
    for (shell, preset) in shells() {
        let limits = link_limits(preset);
        let receive = limits.receiving();
        let moved: Vec<_> = [
            ("Call.tool", receive.call_tool, ceilings.call_tool),
            ("Call.input", receive.call_input, ceilings.call_input),
            ("Call.outcome", receive.call_outcome_some, ceilings.call_outcome_some),
            ("Call.objects", receive.call_objects, ceilings.call_objects),
            ("Call.parts", receive.call_parts, ceilings.call_parts),
            ("CurrentCall.input", receive.current_call_input, ceilings.current_call_input),
            ("WritingCall.input", receive.writing_call_input, ceilings.writing_call_input),
            ("ChipWorkTool.call", receive.chip_work_tool_call, ceilings.chip_work_tool_call),
            ("ChipWorkTool.tool", receive.chip_work_tool_tool, ceilings.chip_work_tool_tool),
        ]
        .into_iter()
        .filter(|&(_, bound, ceiling)| bound != ceiling)
        .collect();
        assert!(moved.is_empty(), "{shell}: members below their wire ceilings (member, bound, ceiling): {moved:?}");
    }
}

#[test]
fn shells_receive_current_call_input_at_the_engine_bound() {
    let stock = jig_protocol_config::profile::stock();
    // The engine spends the shared views budget on id, tool, and input in that order.
    let input = vec![b'x'; skein_lib::usize_of(stock.core.views.text_bytes) - CALL_ID.len() - READ.len()];
    let bytes = encode(
        &views::Writing {
            call: Some(views::Call {
                identity: views::CallIdentity { owner: Token::new(1), sequence: TURN, retry: 0, id: CALL_ID.into() },
                tool: READ.into(),
                input: input.clone().into_boxed_slice(),
                cut: false,
                began: None,
            }),
            ..writing()
        },
        &stock,
    );
    for (shell, preset) in shells() {
        let text = receive(&bytes, shell, preset);
        let Some(jig_client::contract::LiveCall::Raw(call)) = text.call else { panic!("{shell}: current call") };
        assert_eq!(call.input.bytes(), input.as_slice(), "{shell}: whole current call input");
    }
}

#[test]
fn shells_receive_writing_call_input_at_the_engine_bound() {
    let stock = jig_protocol_config::profile::stock();
    let input = vec![b'x'; skein_lib::usize_of(stock.core.views.text_bytes) - CALL_ID.len() - READ.len()];
    let bytes = encode(
        &views::Writing {
            writing: Some(views::WritingCall {
                id: CALL_ID.into(),
                tool: READ.into(),
                input: input.clone().into_boxed_slice(),
                from: 0,
                through: u32::try_from(input.len()).expect("input bytes"),
                cut: false,
            }),
            ..writing()
        },
        &stock,
    );
    for (shell, preset) in shells() {
        let text = receive(&bytes, shell, preset);
        let call = text.writing.expect("call being written");
        assert_eq!(call.input.bytes(), input.as_slice(), "{shell}: whole written call input");
    }
}
