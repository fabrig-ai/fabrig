//! Process output on the engine's worker channel (protocol/channel/output.md, 2 and 6).
use jig_domain_host as host;
use jig_domain_link as link;
use jig_engine_workers_world::{World, fixtures};
use jig_protocol_engine_workers::{Event, Request};
use jig_protocol_worker_wire::{self as wire, Record, v22};
use skein_lib::{List, Reader, Token, Wall};

const RUN: Token = Token::new(7);
const ATTEMPT: Token = Token::new(2);
const NUMBER: u32 = 3;

#[test]
fn the_owner_receives_the_whole_output_record_without_an_early_receipt() {
    let mut world = World::new(&fixtures::limits(), &fixtures::workers(), 1);
    let (connection, _) = world.reporting(fixtures::WORKER_A, fixtures::SECRET_A);
    let codec = wire::sizes::limits(&fixtures::SIZES).unwrap();
    let started = 2_345;
    let ended = 3_456;
    let bytes: Box<[u8]> = Box::from([0, 0x80, 0xff]);
    let cases = [
        (
            v22::OutputPart::Begin(v22::OutputBegin { label: b"check".as_slice().into(), started }),
            link::OutputPart::Begin(link::OutputBegin {
                label: b"check".as_slice().into(),
                started: Wall::from_nanos(started * 1_000_000),
            }),
        ),
        (
            v22::OutputPart::Chunk(v22::OutputChunk {
                bytes: bytes.clone(),
                runs: List::from_boxed(Box::new([
                    v22::OutputRun { pipe: v22::OutputPipe::Stdout, length: 1 },
                    v22::OutputRun { pipe: v22::OutputPipe::Stderr, length: 2 },
                ])),
            }),
            link::OutputPart::Chunk(link::OutputChunk {
                bytes,
                runs: Box::new([
                    link::OutputRun { pipe: link::OutputPipe::Stdout, length: 1 },
                    link::OutputRun { pipe: link::OutputPipe::Stderr, length: 2 },
                ]),
            }),
        ),
        (v22::OutputPart::Gap(v22::OutputGap { bytes: 7 }), link::OutputPart::Gap(link::OutputGap { bytes: 7 })),
        (
            v22::OutputPart::End(v22::OutputEnd {
                ending: v22::OutputEnding::Signalled(v22::OutputSignalled { signal: 9 }),
                ended,
                read: 10,
                dropped: 7,
            }),
            link::OutputPart::End(link::OutputEnd {
                ending: link::OutputEnding::Signalled { signal: 9 },
                ended: Wall::from_nanos(ended * 1_000_000),
                read: 10,
                dropped: 7,
            }),
        ),
    ];
    let sent = world.observed(connection).len();
    for (part, expected) in cases {
        let part = v22::Output { task: RUN.raw(), attempt: ATTEMPT.raw(), number: NUMBER, process: 2, at: 9, part };
        let before = world.root().len();
        world.play(connection, fixtures::frame(wire::Kind::Output.number(), &part.encode(&codec).unwrap()));
        world.run();
        let [Request::Up { up: host::LinkUp::Output { run, attempt, output }, parts, .. }] = &world.root()[before..]
        else {
            panic!("one output record handed to the owner")
        };
        assert!(parts.is_empty());
        assert_eq!((*run, *attempt), (RUN, ATTEMPT));
        assert_eq!(*output, link::Output { number: NUMBER, process: 2, at: 9, part: expected });
        assert_eq!(world.observed(connection).len(), sent, "the component does not settle the record itself");
    }
}

#[test]
fn output_receipts_are_sent_only_to_a_worker_that_has_the_kind() {
    let codec = wire::sizes::limits(&fixtures::SIZES).unwrap();
    for kind in [wire::Kind::OutputKept, wire::Kind::OutputBusy] {
        for supported in [true, false] {
            let mut world = World::new(&fixtures::limits(), &fixtures::workers(), 1);
            let mut peer = if supported {
                fixtures::worker(fixtures::WORKER_A, fixtures::SECRET_A, fixtures::APPLICATION_VERSION)
            } else {
                fixtures::worker_without(kind)
            };
            peer.play(fixtures::hello_frame());
            let connection = world.connect(peer);
            world.run();
            let channel = super::pause::channel(&world);
            let sent = world.observed(connection).len();
            let before = world.root().len();
            world.down(match kind {
                wire::Kind::OutputKept => Event::Down {
                    channel,
                    down: host::LinkDown::OutputKept { run: RUN, attempt: ATTEMPT, output: NUMBER },
                    parts: Box::new([]),
                    values: Box::new([]),
                },
                wire::Kind::OutputBusy => Event::OutputBusy { channel, run: RUN, attempt: ATTEMPT, output: NUMBER },
                _ => panic!("output receipt"),
            });
            world.run();
            assert!(world.root()[before..].is_empty(), "no diagnostic for an absent optional kind");
            let records = &world.observed(connection)[sent..];
            if !supported {
                assert!(records.is_empty(), "unsupported {kind:?}");
                continue;
            }
            let [record] = records else { panic!("one {kind:?} frame") };
            assert_eq!(record.kind, kind.number());
            let reader = &mut Reader::new(&record.body);
            match kind {
                wire::Kind::OutputKept => assert_eq!(
                    v22::OutputKept::decode(&codec, reader).unwrap(),
                    v22::OutputKept { task: RUN.raw(), attempt: ATTEMPT.raw(), number: NUMBER }
                ),
                wire::Kind::OutputBusy => assert_eq!(
                    v22::OutputBusy::decode(&codec, reader).unwrap(),
                    v22::OutputBusy { task: RUN.raw(), attempt: ATTEMPT.raw(), number: NUMBER }
                ),
                _ => panic!("output receipt"),
            }
        }
    }
}
