#[expect(clippy::module_inception, reason = "Keep the existing test paths under the suite file module.")]
mod records {
    use jig_engine_workers_world::{
        World,
        fixtures::{self, SECRET_A, WORKER_A},
    };
    use jig_protocol_engine_workers::Request;
    use jig_protocol_worker_wire::Record as _;
    use skein_lib::Token;
    fn world() -> World {
        World::new(&fixtures::limits(), &fixtures::workers(), 1)
    }
    fn reporting() -> skein_fake_channel::ScriptedPeer {
        fixtures::reporting_worker(WORKER_A, SECRET_A)
    }
    #[derive(Debug, PartialEq, Eq)]
    enum Record {
        Ask,
        Hello,
        Turn,
        Call,
        Answer,
        Activity,
        Piece,
        Background,
        Unauthorized,
        Limited,
        Guides,
        AccountRefused,
        Lost,
        Logins,
        Draining,
        SignedOut,
        ListRead,
    }
    fn record(request: &Request) -> Option<Record> {
        use jig_domain_host::LinkUp;
        Some(match request {
            Request::Hello { .. } => Record::Hello,
            Request::Up { up, .. } => match up {
                LinkUp::Part { .. } => panic!("parts are acknowledged below the domain"),
                LinkUp::Output { .. } => return None,
                LinkUp::Ask { .. } => Record::Ask,
                LinkUp::UsageRead { .. } | LinkUp::ListRead { .. } => Record::ListRead,
                // jig/docs/design/domain/engine/fleet.md, A paused worker leaves placement too.
                LinkUp::Paused { .. } => panic!("pause has its own scenario"),
                LinkUp::Draining => Record::Draining,
                LinkUp::Logins { .. } => Record::Logins,
                LinkUp::SignedOut { .. } => Record::SignedOut,
                LinkUp::Turn { .. } => Record::Turn,
                LinkUp::Call { .. } | LinkUp::Model { .. } => Record::Call,
                LinkUp::JobAnswer { .. } | LinkUp::Answer { .. } => Record::Answer,
                LinkUp::Piece { .. } => Record::Piece,
                LinkUp::Background { .. } => Record::Background,
                LinkUp::Activity { .. } => Record::Activity,
                LinkUp::Unauthorized { .. } => Record::Unauthorized,
                LinkUp::Usage { .. } | LinkUp::Limited { .. } => Record::Limited,
                LinkUp::Guides { .. } => Record::Guides,
                LinkUp::AccountRefused { .. } => Record::AccountRefused,
            },
            Request::Lost { .. } => Record::Lost,
            Request::Unsent { .. }
            | Request::Unread { .. }
            | Request::Convert
            | Request::Take { .. }
            | Request::TurnAway { .. }
            | Request::Lower { .. }
            | Request::Close { .. }
            | Request::Abort { .. }
            | Request::Unpaused { .. }
            | Request::Told { .. }
            | Request::Opened { .. }
            | Request::Refused { .. }
            | Request::Ended { .. }
            | Request::FiguresTaken { .. }
            | Request::Closed => panic!("an up record"),
        })
    }
    fn observed(world: &World) -> Vec<Record> {
        world.root().iter().filter_map(record).collect()
    }
    #[test]
    fn an_unencodable_assignment_returns_a_terminal_refusal() {
        use jig_domain_host as host;
        use jig_protocol_engine_workers::Event;
        for detail in [0, fixtures::SIZES.detail, 128] {
            let mut limits = fixtures::limits();
            limits.sizes.detail = detail;
            let mut world = World::new(&limits, &fixtures::workers(), 1);
            let codec = jig_protocol_worker_wire::sizes::limits(&limits.sizes).expect("fixture codec");
            let schema = jig_protocol_worker_wire::schema(&codec).expect("fixture schema");
            let mut peer = fixtures::peer(schema, WORKER_A, SECRET_A, fixtures::APPLICATION_VERSION);
            peer.play(fixtures::hello_frame());
            let connection = world.connect(peer);
            world.run();
            let Request::Hello { channel, .. } = world.root().last().expect("hello") else { panic!("hello") };
            let channel = *channel;
            let mut valid = fixtures::assignment_down(channel);
            let jig_protocol_engine_workers::Event::Down { down: host::LinkDown::Assign { assignment }, .. } =
                &mut valid
            else {
                panic!("assignment");
            };
            assignment.assignment.charter =
                vec![0; usize::try_from(limits.sizes.charter).expect("fixture charter bound")].into();
            world.down(valid);
            world.run();
            assert_eq!(world.observed_with_accept(connection).len(), 2, "assignment at the bound crosses the wire");
            let Event::Down { mut down, parts, values, .. } = fixtures::assignment_down(channel) else {
                panic!("assignment event");
            };
            let host::LinkDown::Assign { assignment } = &mut down else { panic!("assignment") };
            assignment.assignment.run = Token::new(83);
            assignment.assignment.attempt = Token::new(97);
            assignment.assignment.charter =
                vec![0; usize::try_from(limits.sizes.charter).expect("fixture charter bound") + 1].into();
            world.down(Event::Down { channel, down, parts, values });
            world.run();
            assert_eq!(world.root().len(), 2, "one terminal answer follows hello");
            let Request::Up { channel: answered, up: host::LinkUp::Answer { run, attempt, answer }, parts } =
                &world.root()[1]
            else {
                panic!("terminal answer");
            };
            assert_eq!((*answered, *run, *attempt), (channel, Token::new(83), Token::new(97)));
            assert_eq!((answer.turns, answer.spent, answer.read), (0, 0, None));
            assert!(answer.refused.is_empty() && parts.is_empty());
            let host::Ending::Refused(host::Refusal::Invalid(host::Invalid::Start { cause, why })) = &answer.ending
            else {
                panic!("invalid start refusal");
            };
            assert_eq!(*cause, host::StartCause::Other);
            let words = b"assignment cannot encode: Assignment.charter 17, bound 16, wire ceiling 67,108,864";
            assert_eq!(why.as_ref(), &words[..words.len().min(usize::try_from(detail).expect("fixture detail bound"))]);
            assert_eq!(world.observed_with_accept(connection).len(), 2, "invalid assignment never reaches worker");
            world.down(fixtures::assignment_down(channel));
            world.run();
            assert_eq!(world.observed_with_accept(connection).len(), 3, "channel remains available");
            assert_eq!(world.root().len(), 2, "no duplicate refusal");
        }
    }
    #[test]
    fn each_up_record_reaches_the_root_in_order() {
        let mut peer = reporting();
        for frame in fixtures::up_frames() {
            peer.play(frame);
        }
        let mut world = world();
        world.connect(peer);
        world.run();
        let records = observed(&world);
        assert_eq!(
            records,
            [
                Record::Hello,
                Record::Turn,
                Record::Call,
                Record::Answer,
                Record::Activity,
                Record::Unauthorized,
                Record::Limited,
                Record::AccountRefused
            ]
        );
    }
    #[test]
    fn a_piece_fact_reaches_the_root_as_a_piece_with_every_field() {
        use jig_domain_host as host;
        use jig_protocol_worker_wire as wire;
        for (kind, expected) in [
            (wire::LiveKind::Text, host::LiveKind::Text),
            (wire::LiveKind::Reasoning, host::LiveKind::Reasoning),
            (
                wire::LiveKind::Input(wire::InputCall { id: Box::from(&b"call"[..]), tool: Box::from(&b"tool"[..]) }),
                host::LiveKind::Input { call: Box::from(&b"call"[..]), tool: Box::from(&b"tool"[..]) },
            ),
        ] {
            let piece = wire::Piece { turn: 17, retry: 23, kind, offset: u64::MAX, bytes: Box::from([0xff, 0, 0x80]) };
            let fact = wire::Fact { task: 83, attempt: 97, value: wire::FactValue::Piece(piece) };
            let mut body = skein_lib::Writer::new(skein_lib::length::usize_of(
                fact.measure(&jig_protocol_worker_wire::CEILINGS).expect("record within limits"),
            ));
            fact.write(&jig_protocol_worker_wire::CEILINGS, &mut body).expect("body");
            let mut peer = reporting();
            peer.play(fixtures::frame(wire::Kind::Fact.number(), &body.finish()));
            let mut world = world();
            world.connect(peer);
            world.run();
            assert_eq!(observed(&world), [Record::Hello, Record::Piece]);
            let Request::Up { up, parts, .. } = &world.root()[1] else { panic!("piece") };
            assert!(parts.is_empty());
            assert_eq!(
                *up,
                host::LinkUp::Piece {
                    run: Token::new(83),
                    attempt: Token::new(97),
                    piece: host::Piece {
                        turn: 17,
                        retry: 23,
                        kind: expected,
                        offset: u64::MAX,
                        bytes: Box::from([0xff, 0, 0x80])
                    }
                }
            );
        }
    }
    #[test]
    fn an_undecodable_turn_body_is_refused_as_framing() {
        let mut peer = reporting();
        peer.play(fixtures::frame(0x0101, b"bad"));
        let mut world = world();
        let connection = world.connect(peer);
        world.run();
        assert_eq!(world.refusal(connection), Some((3, Box::from(b"".as_slice()))));
        let records = observed(&world);
        assert_eq!(records, [Record::Hello, Record::Lost]);
        let Request::Lost { channel } = world.root()[1] else {
            panic!("lost");
        };
        assert_eq!(channel, Token::new(1));
    }
    fn answering() -> skein_fake_channel::ScriptedPeer {
        let mut peer = reporting();
        peer.play(fixtures::answer_frame());
        peer
    }
    fn application_parts(world: &World) -> Vec<(Token, Token, Vec<u8>)> {
        let mut collected = Vec::new();
        for request in world.root() {
            if let Request::Up { channel, up: jig_domain_host::LinkUp::Answer { answer, .. }, parts } = request {
                let jig_domain_host::Ending::Ended { work, .. } = &answer.ending else {
                    panic!("the fixture ended");
                };
                assert_eq!(parts.len(), 2);
                assert_eq!(work.left, Some(parts[0].token));
                assert_eq!(work.saved, Some(parts[1].token));
                for part in parts {
                    collected.push((*channel, part.token, part.bytes.to_vec()));
                }
            }
        }
        collected
    }
    #[test]
    fn application_part_tokens_never_repeat_when_a_worker_is_replaced() {
        let mut world = world();
        for _ in 0..3 {
            world.connect(answering());
            world.run();
        }
        assert_eq!(
            application_parts(&world),
            vec![
                (Token::new(1), Token::new(1), b"left".to_vec()),
                (Token::new(1), Token::new(2), b"saved".to_vec()),
                (Token::new(2), Token::new(3), b"left".to_vec()),
                (Token::new(2), Token::new(4), b"saved".to_vec()),
                (Token::new(3), Token::new(5), b"left".to_vec()),
                (Token::new(3), Token::new(6), b"saved".to_vec()),
            ]
        );
    }
}

mod down_records {
    use jig_domain_host::LinkDown;
    use jig_domain_link::{Form, Scheme};
    use jig_engine_workers_world::{World, fixtures};
    use jig_protocol_engine_workers::{Event, Request};
    use skein_lib::Token;

    fn world() -> World {
        World::new(&fixtures::limits(), &fixtures::workers(), 1)
    }
    fn joined() -> (World, Token, Token) {
        let mut world = world();
        let connection = world.connect(fixtures::reporting_worker(fixtures::WORKER_A, fixtures::SECRET_A));
        world.run();
        let Request::Hello { channel, .. } = world.root()[0] else {
            panic!("hello first");
        };
        (world, connection, channel)
    }
    fn send(world: &mut World, channel: Token, down: LinkDown) {
        world.down(Event::Down { channel, down, parts: Box::new([]), values: Box::new([]) });
    }
    fn records() -> [LinkDown; 5] {
        let run = Token::new(7);
        let attempt = Token::new(2);
        [
            LinkDown::Message {
                run,
                attempt,
                name: Token::new(8),
                sender: Box::from(b"sender".as_slice()),
                words: Box::from(b"message".as_slice()),
                finish_requested: false,
            },
            LinkDown::Relayed { run, attempt, call: Box::from([0, 2, 7]), answer: jig_domain_host::Relayed::Busy },
            LinkDown::TurnKept { run, attempt, turn: 3 },
            LinkDown::Acknowledge { run, attempt },
            LinkDown::Cancel { run, attempt },
        ]
    }
    #[test]
    fn each_down_record_reaches_the_worker_in_order() {
        let (mut world, connection, channel) = joined();
        world.down(fixtures::assignment_down(channel));
        for record in records() {
            send(&mut world, channel, record);
        }
        world.down(turn_busy(channel));
        world.down(Event::Down {
            channel,
            down: LinkDown::Grant {
                run: Token::new(7),
                attempt: Token::new(2),
                grant: fixtures::grant(Form::Credential(Scheme::Bearer)),
            },
            parts: Box::new([]),
            values: Box::new([fixtures::values()[0].take()]),
        });
        world.run();
        let kinds: Vec<_> = world.observed(connection).iter().map(|record| record.kind).collect();
        assert_eq!(kinds, [0x0180, 0x0181, 0x0182, 0x0183, 0x0185, 0x0186, 0x0184, 0x0187]);
    }
    #[test]
    fn a_replaced_channel_receives_no_later_down_record() {
        let (mut world, older, channel) = joined();
        let newer = world.connect(fixtures::reporting_worker(fixtures::WORKER_A, fixtures::SECRET_A));
        world.run();
        world.down(fixtures::assignment_down(channel));
        world.run();
        for connection in [older, newer] {
            assert!(world.observed(connection).iter().all(|record| record.kind != 0x0180));
        }
        assert_eq!(world.dropped_down(), 1);
    }
    fn turn_busy(channel: Token) -> Event {
        Event::TurnBusy { channel, run: Token::new(7), attempt: Token::new(2), turn: 3 }
    }
    fn busy(world: &mut World, channel: Token) {
        world.down(turn_busy(channel));
        world.run();
    }
    #[test]
    fn a_turn_busy_reaches_the_worker_with_its_attempt_and_turn() {
        let (mut world, connection, channel) = joined();
        busy(&mut world, channel);
        let record = world.observed(connection).iter().find(|record| record.kind == 0x0184).expect("busy crossed");
        assert_eq!(record.body.as_ref(), &[0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 3]);
    }
    #[test]
    fn a_turn_busy_for_a_lost_channel_is_dropped() {
        let (mut world, connection, channel) = joined();
        world.down(Event::Gone { connection });
        busy(&mut world, channel);
        assert!(world.observed(connection).iter().all(|record| record.kind != 0x0184));
        assert_eq!(world.dropped_down(), 1);
    }
    #[test]
    fn a_turn_busy_before_the_hello_is_dropped() {
        let mut world = world();
        let connection =
            world.connect(fixtures::worker(fixtures::WORKER_A, fixtures::SECRET_A, fixtures::APPLICATION_VERSION));
        world.run();
        busy(&mut world, Token::new(1));
        assert!(world.observed(connection).iter().all(|record| record.kind != 0x0184));
        assert_eq!(world.dropped_down(), 1);
    }
}
