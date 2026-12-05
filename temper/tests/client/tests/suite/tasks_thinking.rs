//! The Tasks detail's committed display projection (temper/docs/design/client/pages/tasks.md, 3–4).
use jig_client_kit::harness::{ClientId, Until, World};
use jig_client_protocol_wire::{self as w, Record as _};
use skein_fake_person::{Find, Step};
use skein_lib::{List, Reader, Writer, bytes};
use skein_ui::{Role, State, Tree};
use skein_world::domain::Verdict;
use smith_transcript::v8 as s;
use temper_client_domain::{Action, Address, Event, address::TasksView, pages::Act};
use temper_client_view::look;
use temper_client_view_kit as view;
use temper_client_world::{app::Temper, fixtures, front::Joint};

const MARKER: &[u8] = b"earlier private result marker";
const PUBLIC: &[u8] = b"The count is ready.";
const REPLAY: &[u8] = br#"{"type":"reasoning","id":"rs_one","encrypted_content":"fixture ciphertext","summary":[{"type":"summary_text","text":"earlier private result marker"}]}"#;
const TURN: u32 = 1;
const SPEND: u64 = 0;
const PROJECT: u32 = 1;

fn commit(front: &mut Joint, task: u64) {
    // As in the transcript link fixture, the synthetic summary echoes an earlier private result.
    let mut envelope = Writer::new(7 + REPLAY.len());
    envelope.put(&[0, 1, 3]).expect("Responses reasoning replay header");
    envelope.put(&u32::try_from(REPLAY.len()).expect("small payload").to_be_bytes()).expect("length");
    envelope.put(REPLAY).expect("summary payload");
    let template = temper_worker_domain_world::protocol::transcript_turn(TURN, 0, true);
    let mut turn = smith_transcript::decode_archived(&s::CEILINGS, &template).expect("worker turn");
    turn.messages = List::from_boxed(Box::new([s::Message {
        role: s::Role::Assistant,
        blocks: List::from_boxed(Box::new([
            s::Block::Opaque(s::Opaque { dialect: 3, bytes: envelope.finish() }),
            s::Block::Text(s::Text { text: Box::from(PUBLIC), replay: None }),
        ])),
    }]));
    let body = turn.encode(&s::CEILINGS).expect("bounded committed turn");
    let attempt = front.engine.last_assignment().attempt;
    front.engine.send(temper_engine_domain_world::protocol::turn(
        fixtures::QUESTION_WORKER,
        task,
        attempt,
        TURN,
        SPEND,
        None,
        &body,
    ));
    front.engine.settle();
}

fn address(task: u64) -> Address {
    Address::Tasks { project: PROJECT, task: Some(task), view: TasksView::all(), raw: false }
}

fn open(world: &mut World<Temper, Joint>, party: u64, task: u64) -> ClientId {
    let reader = world.client(party, address(task));
    world.person(reader, vec![Step::See { find: Find::text(PUBLIC), within: fixtures::WITHIN }]);
    assert_eq!(world.run(Until::Done).verdict, Verdict::Passed);
    reader
}

fn transcript(tree: &Tree, raw: bool, requester: bool) {
    let raw_chip = view::find(tree, Role::Button, b"Raw").expect("detail mode control");
    let chip = tree.nodes().iter().find(|node| node.id == raw_chip).expect("mode chip");
    assert_eq!(chip.states.as_slice().contains(&State::Pressed), raw);
    let words = view::text(tree);
    assert!(bytes::find(&words, PUBLIC).is_some());
    assert_eq!(bytes::find(&words, MARKER).is_some(), requester);
    let thinking: Vec<_> = tree
        .nodes()
        .iter()
        .enumerate()
        .filter(|(_, node)| node.styles.as_slice().contains(&look::TASKS_TURN_THINKING))
        .collect();
    if requester {
        let [(at, node)] = thinking.as_slice() else { panic!("one reasoning disclosure: {thinking:?}") };
        assert_eq!(node.role, Role::Disclosure);
        assert_eq!(view::node_text(tree, *at).as_ref(), MARKER);
    } else {
        assert!(thinking.is_empty(), "the withheld reader has no reasoning row");
    }
}

fn archive(front: &mut Joint, reader: ClientId, task: u64, requester: bool) {
    let trace = front.trace_reads().activity_wire.as_ref().expect("capture enabled");
    let mut turns = 0;
    for (client, page) in trace {
        if *client != reader {
            continue;
        }
        let mut rows = Reader::new(&page.rows);
        while !rows.is_empty() {
            let length = rows.u32().expect("activity row length");
            let body = rows.bytes(length).expect("whole activity row");
            let row = w::DecodedActivityLine::decode(&w::CEILINGS, &mut Reader::new(body)).expect("wire row");
            if let Some(archive) = row.decoded {
                assert_eq!(archive.task, task);
                let w::TurnBytes::Carried(carried) = archive.turn else { panic!("ordinary turn still carried") };
                assert!(bytes::find(&carried.bytes, b"fixture ciphertext").is_some(), "replay was not discarded");
                assert_eq!(bytes::find(&carried.bytes, MARKER).is_some(), requester);
                turns += 1;
            }
        }
    }
    assert_eq!(turns, 1, "one committed turn reached this reader before projection");
}

#[test]
fn tasks_shows_committed_thinking_only_to_the_requester_in_both_modes() {
    // Two members of one project: the configured caller requests the task, then
    // the owner also opens it, with permission to read the turn but not its private parts.
    let mut world = fixtures::asking_world(fixtures::SEED, true);
    let task = fixtures::chat(world.front(), b"Count the items.");
    commit(world.front(), task);
    world.front().trace_reads().activity_wire = Some(Vec::new());

    let requester_party = world.front().caller;
    let requester = open(&mut world, requester_party, task);
    world.front().asking_owner();
    assert_ne!(requester_party, fixtures::PARTY);
    let withheld = open(&mut world, fixtures::PARTY, task);

    for (reader, gets_summary) in [(requester, true), (withheld, false)] {
        transcript(world.tree(reader), false, gets_summary);
        world.event(reader, Event::Act { action: Action::Pages(Act::TasksRaw) }.into());
        assert_eq!(world.run(Until::Done).verdict, Verdict::Passed);
        transcript(world.tree(reader), true, gets_summary);
        archive(world.front(), reader, task, gets_summary);
    }
}
