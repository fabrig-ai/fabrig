//! Version-fourteen order and resume boundaries, through both channel halves.
use super::*;
use skein_lib::Duration;
use smith_domain_session::record;

fn inject(peer: &mut Peer, body: smith_channel::Body) {
    let frame = smith_channel::frame(body).expect("scripted frame");
    peer.incoming.extend(frame.bytes().iter().copied());
}

fn rules(why: Closed) -> bool {
    matches!(why, Closed::RefusedHere(reason) if reason == smith_channel::reason::RULES)
}

#[test]
fn a_whole_turn_uses_display_only_when_its_carrier_fits() {
    use smith_domain_session::llm;
    fn replay(block: u32) -> Box<[llm::DisplayReplay]> {
        Box::new([llm::DisplayReplay { block, bytes: Box::from(*b"ordinary replay and display") }])
    }
    let mut turn = window_turn_fixture();
    turn.messages = Box::new([llm::Message {
        role: llm::Role::Assistant,
        content: Box::new([llm::Block::Opaque { bytes: Box::from(*b"ordinary replay") }]),
    }]);
    let ordinary = smith_protocol_translate::encode_turn(&turn, &smith_transcript::CEILINGS, &test_endpoints())
        .expect("ordinary carrier");
    let mut rich = turn.clone();
    assert!(record::TurnDisplay::new(0, replay(0), &turn.messages[0].content).expect("target").exchange(&mut rich));
    let archive = smith_protocol_translate::encode_turn(&rich, &smith_transcript::CEILINGS, &test_endpoints())
        .expect("rich carrier");
    for expected in [ordinary, archive] {
        let bodies = smith_channel::Limits {
            turn_body: u32::try_from(expected.len()).expect("small carrier"),
            ..smith_channel::CEILINGS
        };
        let mut world = World::new(bodies, bodies, StreamMode::Two);
        world.settle();
        world.send_start(smallest_charter());
        world.settle();
        world.agent_admits();
        world.settle();
        let Half::Agent(agent) = &mut world.agent.half else { panic!("agent half") };
        let mut source = turn.clone();
        let display = record::TurnDisplay::new(0, replay(0), &source.messages[0].content);
        agent
            .send_archive_turn(
                1,
                None,
                smith_domain::run::Spend::ZERO,
                true,
                &mut source,
                display,
                Token::new(28),
                &mut world.agent.agent_events,
                &mut world.agent.below,
            )
            .expect("ordinary always fits");
        assert_eq!(source, turn, "handoff preserves the ordinary source on either branch");
        world.settle();
        let told: Vec<_> = world
            .observations()
            .iter()
            .filter_map(|event| match event {
                Observation::HostTurn { number: 1, body, .. } => Some(body.as_ref()),
                _ => None,
            })
            .collect();
        assert_eq!(told, [expected.as_ref()]);
        world.host_acknowledges(1);
        world.settle();
        assert!(world.observations().contains(&Observation::AgentAcknowledged { turn: 1 }));
    }
}

#[test]
fn an_unasked_part_is_a_rule_fault() {
    let mut world = World::admitted();
    let body =
        smith_protocol_translate::encode_turn(&window_turn_fixture(), &smith_transcript::CEILINGS, &test_endpoints())
            .expect("bounded fixture");
    inject(
        &mut world.host,
        smith_channel::Body::Part(smith_channel::Part {
            number: 1,
            turn: 1,
            thread: 0,
            call: 0,
            kind: smith_channel::PartKind::Answer,
            body,
        }),
    );
    world.settle();
    assert!(world.observations().iter().any(|event| matches!(event, Observation::HostEnded(why) if rules(*why))));
}

#[test]
fn keeping_an_untold_part_is_a_rule_fault() {
    let mut world = World::admitted();
    inject(&mut world.agent, smith_channel::Body::PartKept(smith_channel::PartKept { number: 1 }));
    world.settle();
    assert!(world.observations().iter().any(|event| matches!(event, Observation::AgentEnded(why) if rules(*why))));
}

#[test]
fn grace_without_asking_for_parts_is_a_rule_fault() {
    let mut world = World::admitted();
    inject(&mut world.agent, smith_channel::Body::Drain(smith_channel::Drain { grace: Some(Duration::from_secs(3)) }));
    world.settle();
    assert!(world.observations().iter().any(|event| matches!(event, Observation::AgentEnded(why) if rules(*why))));
}

fn start(parts: Box<[u8]>, transcript: Box<[u8]>) -> smith_channel::Start {
    smith_channel::Start {
        identity: None,
        activation: 7,
        charter: smallest_charter(),
        workspace: None,
        transcript,
        tell_parts: true,
        parts,
        answered: skein_lib::List::with_capacity(0),
        grants: skein_lib::List::with_capacity(0),
        window: smith_channel::Window { turns: 2, bytes: 1_000_000 },
        messages: skein_lib::List::with_capacity(0),
        live: None,
    }
}

fn resume(source: smith_channel::Start, turns: u32, bytes: u32) -> Box<smith_protocol_translate::DecodedStart> {
    receive_start(source, &resume_limits(turns, bytes)).expect("parts cannot refuse the start")
}

fn resume_limits(turns: u32, bytes: u32) -> agent::Limits {
    let mut limits = smith_protocol_channel_fixtures::small();
    limits.resume_turns = turns;
    limits.endpoints = 1;
    limits.turns = 2;
    limits.bodies.start_transcript = bytes;
    limits.start_bytes = u32::try_from(smith_channel::Start::encoded_bound(&limits.bodies).expect("bounded fixture"))
        .expect("bounded fixture");
    limits
}

fn receive_start(
    source: smith_channel::Start,
    limits: &agent::Limits,
) -> Option<Box<smith_protocol_translate::DecodedStart>> {
    let mut world = World::with_agent_limits(*limits, StreamMode::Two);
    world.settle();
    inject(&mut world.agent, smith_channel::Body::Start(source));
    world.settle();
    world.take_agent_start()
}

#[test]
fn malformed_resumed_parts_are_dropped_whole() {
    let source = start(Box::new([0, 0, 0, 1, 255]), Box::default());
    let decoded = resume(source, 2, 4096);
    assert!(decoded.tell_parts);
    assert!(decoded.parts.is_empty());
}

#[test]
fn resumed_parts_share_the_transcripts_exact_count_and_byte_limit() {
    let body =
        smith_protocol_translate::encode_turn(&window_turn_fixture(), &smith_transcript::CEILINGS, &test_endpoints())
            .expect("bounded fixture");
    let kept = smith_channel::KeptPart {
        activation: 6,
        turn: 1,
        thread: 0,
        call: 0,
        kind: smith_channel::PartKind::Answer,
        body: body.clone(),
    };
    let piece =
        smith_protocol_translate::transcript_piece(&[kept.encode(&smith_channel::CEILINGS).expect("bounded fixture")])
            .expect("bounded fixture");
    let transcript = smith_protocol_translate::transcript_piece(&[body]).expect("bounded fixture");
    let bytes = u32::try_from(transcript.len() + piece.len()).expect("bounded fixture");
    let decoded = resume(start(piece.clone(), transcript.clone()), 2, bytes);
    assert!(decoded.tell_parts);
    assert_eq!(decoded.parts.len(), 1);
    assert_eq!(decoded.parts[0].activation, 6);
    assert_eq!(decoded.parts[0].part.body, window_turn_fixture());
    assert!(resume(start(piece.clone(), transcript.clone()), 1, bytes).parts.is_empty());
    assert!(resume(start(piece, transcript), 2, bytes - 1).parts.is_empty());
}

#[test]
fn a_told_part_its_acknowledgement_and_grace_cross_both_halves() {
    let mut world = World::new(smith_channel::CEILINGS, smith_channel::CEILINGS, StreamMode::Two);
    world.settle();
    world.send_domain_start(
        smith_host_domain::Start {
            tell_parts: true,
            parts: Box::default(),
            live: None,
            identity: None,
            messages: Box::default(),
            logical_run: Token::new(1),
            activation: 1,
            workspace: None,
            charter: typed_charter(&smallest_charter()),
            transcript: None,
            answered: Box::default(),
            directories: Box::default(),
            grants: Box::default(),
        },
        smith_host_domain::Window { turns: 2, bytes: 1_000_000 },
        host::Values { paths: Box::default(), credentials: Box::default() },
    );
    world.settle();
    world.agent_admits();
    world.settle();
    let part = record::Part { thread: 0, call: 0, kind: record::PartKind::Answer, body: window_turn_fixture() };
    let Half::Agent(agent) = &mut world.agent.half else { unreachable!() };
    agent
        .send_part(1, 1, &part, Token::new(40), &mut world.agent.agent_events, &mut world.agent.below)
        .expect("bounded fixture");
    world.settle();
    assert!(world.observations().contains(&Observation::HostPart { number: 1, turn: 1 }));
    let Half::Host(host) = &mut world.host.half else { unreachable!() };
    host.send_part_kept(1, Token::new(41), &mut world.host.host_events, &mut world.host.below)
        .expect("bounded fixture");
    let grace = Duration::from_secs(3);
    host.send_drain(Some(grace), Token::new(42), &mut world.host.host_events, &mut world.host.below)
        .expect("bounded fixture");
    world.settle();
    assert!(world.observations().contains(&Observation::AgentPartKept(1)));
    assert!(world.observations().contains(&Observation::AgentDrainGrace(grace)));
    let part = record::Part { thread: 0, call: 0, kind: record::PartKind::Result, body: first_result() };
    let Half::Agent(agent) = &mut world.agent.half else { unreachable!() };
    agent
        .send_part(2, 1, &part, Token::new(43), &mut world.agent.agent_events, &mut world.agent.below)
        .expect("first turn result part");
    world.settle();
    assert!(world.observations().contains(&Observation::HostPart { number: 2, turn: 1 }));
}

fn first_result() -> record::Turn {
    use smith_domain_session::llm;
    let mut result = window_turn_fixture();
    result.kind = record::Kind::Ordinary;
    result.sequence = 1;
    result.messages = Box::new([llm::Message {
        role: llm::Role::User,
        content: Box::new([llm::Block::ToolResult {
            id: b"finish".as_slice().into(),
            result: llm::Returned::Text { text: b"accepted".as_slice().into(), error: false, replay: None },
        }]),
    }]);
    result
}

#[test]
fn a_host_start_preserves_kept_parts_and_the_results_path() {
    let mut world = World::new(smith_channel::CEILINGS, smith_channel::CEILINGS, StreamMode::Two);
    world.settle();
    let body = window_turn_fixture();
    let kept = smith_host_domain::channel::KeptPart {
        activation: 6,
        turn: 3,
        thread: 2,
        call: 4,
        kind: record::PartKind::Window,
        body: smith_host_domain::TurnValue::new(body.clone(), u64::MAX).expect("bounded turn"),
    };
    let result = first_result();
    let kept_result = smith_host_domain::channel::KeptPart {
        activation: 6,
        turn: 3,
        thread: 0,
        call: 0,
        kind: record::PartKind::Result,
        body: smith_host_domain::TurnValue::new(result.clone(), u64::MAX).expect("bounded result"),
    };
    world.send_domain_start(
        smith_host_domain::Start {
            tell_parts: true,
            parts: Box::new([kept, kept_result]),
            live: None,
            identity: None,
            messages: Box::default(),
            logical_run: Token::new(1),
            activation: 7,
            workspace: Some(Token::new(2)),
            charter: typed_charter(&smallest_charter()),
            transcript: None,
            answered: Box::default(),
            grants: Box::default(),
            directories: Box::new([smith_host_domain::Directory {
                root: Token::new(2),
                name: b"repo".as_slice().into(),
                host: b"/repo".as_slice().into(),
                writable: true,
                git: false,
                conflicts: Box::default(),
                results: Some(b"/results".as_slice().into()),
                hooks: None,
            }]),
        },
        smith_host_domain::Window { turns: 2, bytes: 1_000_000 },
        host::Values { paths: Box::new([b"/repo".as_slice().into()]), credentials: Box::default() },
    );
    world.settle();
    let decoded = world.take_agent_start().expect("start decoded");
    assert_eq!(
        decoded.parts,
        Box::new([
            record::Resumed {
                activation: 6,
                turn: 3,
                part: record::Part { thread: 2, call: 4, kind: record::PartKind::Window, body },
            },
            record::Resumed {
                activation: 6,
                turn: 3,
                part: record::Part { thread: 0, call: 0, kind: record::PartKind::Result, body: result },
            },
        ]) as Box<[record::Resumed]>
    );
    assert_eq!(decoded.mounts.as_ref().expect("workspace")[0].results.as_deref(), Some(b"/results".as_slice()));
}

fn display_carry(payload: &[u8]) -> (smith_channel::Start, record::Turn, record::Turn) {
    use smith_domain_session::llm;
    use smith_protocol_translate::{encode_part, encode_turn, transcript_piece};
    use smith_transcript::CEILINGS;
    let mut replay = skein_lib::Writer::new(7 + payload.len());
    replay.put(&[0, 1, 3]).expect("Responses envelope version and provider");
    replay.put(&u32::try_from(payload.len()).expect("synthetic length").to_be_bytes()).expect("length");
    replay.put(payload).expect("synthetic replay");
    let mut full = window_turn_fixture();
    let answer = llm::Message {
        role: llm::Role::Assistant,
        content: Box::new([
            llm::Block::Opaque { bytes: replay.finish() },
            llm::Block::Text { text: b"answer".as_slice().into(), replay: None },
        ]),
    };
    full.messages = Box::new([full.messages[0].clone(), answer.clone()]);
    let partial = record::Turn { messages: Box::new([answer]), kind: record::Kind::Ordinary, ..full.clone() };
    let endpoints = test_endpoints();
    let body = encode_turn(&full, &CEILINGS, &endpoints).expect("whole turn");
    let part_body = encode_part(&partial, &CEILINGS, &endpoints).expect("answer without first-turn opening");
    let kept = smith_channel::KeptPart {
        activation: 6,
        turn: 1,
        thread: 0,
        call: 0,
        kind: smith_channel::PartKind::Answer,
        body: part_body,
    };
    let transcript = transcript_piece(&[body]).expect("whole turn piece");
    let parts = transcript_piece(&[kept.encode(&smith_channel::CEILINGS).expect("kept answer")]).expect("part piece");
    (start(parts, transcript), full, partial)
}

const POPULATED: &[u8] = br#"{"type":"reasoning","id":"r1","summary":[{"type":"summary_text","text":"synthetic"}]}"#;
const ORDINARY: &[u8] = br#"{"type":"reasoning","id":"r1","summary":[]}"#;

#[test]
fn incoming_resume_clears_display_before_the_shared_parts_fit() {
    let (source, _, _) = display_carry(POPULATED);
    let (ordinary, turn, part) = display_carry(ORDINARY);
    let bound = u32::try_from(ordinary.transcript.len() + ordinary.parts.len()).expect("exact ordinary byte fit");
    assert!(source.transcript.len() + source.parts.len() > usize::try_from(bound).expect("byte bound"));
    let decoded = resume(source.clone(), 2, bound);
    assert_eq!(decoded.transcript.expect("whole working history").turns.as_ref(), &[turn]);
    assert_eq!(decoded.parts.len(), 1);
    assert_eq!(decoded.parts[0].part.kind, record::PartKind::Answer);
    assert_eq!(decoded.parts[0].part.body, part);
    assert!(resume(source, 2, bound - 1).parts.is_empty());
}

#[test]
fn raw_start_and_kept_part_envelopes_must_fit_before_clearing_display() {
    let (source, _, _) = display_carry(POPULATED);
    let (ordinary, _, part) = display_carry(ORDINARY);
    let raw = u32::try_from(source.transcript.len() + source.parts.len()).expect("ample joint room");
    let mut limits = resume_limits(2, raw);
    limits.bodies.kept_part_body = u32::try_from(
        smith_protocol_translate::encode_part(&part, &smith_transcript::CEILINGS, &test_endpoints())
            .expect("ordinary part")
            .len(),
    )
    .expect("ordinary kept-part limit");
    assert_eq!(receive_start(ordinary.clone(), &limits).expect("ordinary part fits").parts.len(), 1);
    assert!(receive_start(source.clone(), &limits).expect("raw part cannot refuse the start").parts.is_empty());

    let transcript_limit = u32::try_from(source.transcript.len()).expect("raw transcript length") - 1;
    let limits = resume_limits(2, transcript_limit);
    assert!(receive_start(ordinary.clone(), &limits).is_some());
    assert!(receive_start(source.clone(), &limits).is_none(), "raw transcript cannot enter the Start");

    let mut limits = resume_limits(2, raw);
    limits.bodies.start_parts = u32::try_from(source.parts.len()).expect("raw parts length") - 1;
    limits.start_bytes = u32::try_from(smith_channel::Start::encoded_bound(&limits.bodies).expect("bounded start"))
        .expect("bounded start");
    assert!(receive_start(ordinary, &limits).is_some());
    assert!(receive_start(source, &limits).is_none(), "raw parts cannot enter the Start");
}
