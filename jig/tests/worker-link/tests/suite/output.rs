//! Output receipts and retries on the worker's link (protocol/channel/output.md, 6).
use jig_domain_host as host;
use jig_domain_link as link;
use jig_protocol_worker_link::{Event, Request};
use jig_protocol_worker_wire::{self as wire, v22};
use jig_worker_link_world::{World, fixtures};
use skein_lib::{Duration, Reader};
use wire::Record;

const CHUNK: u32 = 1_024;
const NUMBER: u32 = 1;
const BACKOFF: Duration = Duration::from_millis(200);

fn ready(peer: skein_fake_channel::ScriptedPeer) -> World {
    let mut world = World::new(&fixtures::limits(), 1);
    world.engine(peer);
    world.run();
    world.down(Event::Hello { hello: fixtures::hello() });
    world
}

fn chunk(world: &mut World, bytes: Vec<u8>) {
    let length = u32::try_from(bytes.len()).expect("chunk fixture");
    world.down(Event::Up {
        up: host::LinkUp::Output {
            run: fixtures::RUN_SEVEN,
            attempt: fixtures::ATTEMPT_TWO,
            output: link::Output {
                number: NUMBER,
                process: 2,
                at: 3,
                part: link::OutputPart::Chunk(link::OutputChunk {
                    bytes: bytes.into_boxed_slice(),
                    runs: Box::new([link::OutputRun { pipe: link::OutputPipe::Stderr, length }]),
                }),
            },
        },
        parts: Box::new([]),
    });
}

fn answer(world: &mut World, kind: wire::Kind, record: &impl Record<Limits = wire::v22::Limits>) {
    world.play(fixtures::frame(kind.number(), &fixtures::encoded(record)));
}

fn assert_kept(world: &World, before: usize) {
    let [Request::Down { down, parts }] = &world.root()[before..] else {
        panic!("one kept receipt: {:?}", &world.root()[before..]);
    };
    assert!(parts.is_empty());
    assert_eq!(
        *down,
        host::LinkDown::OutputKept { run: fixtures::RUN_SEVEN, attempt: fixtures::ATTEMPT_TWO, output: NUMBER }
    );
}

#[test]
fn a_chunk_at_the_link_bound_goes_up_and_kept_goes_to_the_hub() {
    let mut world = ready(fixtures::engine_accepting());
    let before = world.root().len();
    let bytes = vec![0x80; usize::try_from(CHUNK).unwrap()];
    chunk(&mut world, bytes.clone());
    assert_eq!(world.root().len(), before, "no local acknowledgement for a sent chunk");
    let records = world.records();
    let [hello, record] = records[0].as_slice() else { panic!("hello and output") };
    assert_eq!(hello.kind, wire::Kind::Hello.number());
    assert_eq!(record.kind, wire::Kind::Output.number());
    let codec = wire::sizes::limits(&fixtures::SIZES).unwrap();
    let record = v22::Output::decode(&codec, &mut Reader::new(&record.body)).unwrap();
    assert_eq!((record.task, record.attempt, record.number, record.process, record.at), (7, 2, NUMBER, 2, 3));
    let v22::OutputPart::Chunk(chunk) = record.part else { panic!("chunk") };
    assert_eq!(chunk.bytes.as_ref(), bytes);
    assert_eq!(chunk.runs.as_slice(), [v22::OutputRun { pipe: v22::OutputPipe::Stderr, length: CHUNK }]);
    answer(&mut world, wire::Kind::OutputKept, &v22::OutputKept { task: 7, attempt: 2, number: NUMBER });
    assert_kept(&world, before);
}

#[test]
fn a_chunk_is_settled_locally_if_the_term_is_missing_or_the_chunk_is_too_large() {
    for (peer, length) in
        [(fixtures::engine_without_term(wire::Kind::Output), 4), (fixtures::engine_accepting(), 2_000)]
    {
        let mut world = ready(peer);
        let before = world.root().len();
        chunk(&mut world, vec![b'x'; length]);
        assert_kept(&world, before);
        let kinds: Vec<_> = world.records()[0].iter().map(|record| record.kind).collect();
        assert_eq!(kinds, [wire::Kind::Hello.number()]);
    }
}

fn busy(world: &mut World, number: u32) {
    answer(world, wire::Kind::OutputBusy, &v22::OutputBusy { task: 7, attempt: 2, number });
}

fn resends(world: &World) -> Vec<u32> {
    world
        .root()
        .iter()
        .filter_map(|r| match r {
            Request::ResendOutput { run, attempt, output } => {
                assert_eq!((*run, *attempt), (fixtures::RUN_SEVEN, fixtures::ATTEMPT_TWO));
                Some(*output)
            }
            _ => None,
        })
        .collect()
}

#[test]
fn output_busy_backs_off_and_cumulative_kept_cancels_the_timers() {
    let mut world = ready(fixtures::engine_accepting());
    chunk(&mut world, b"log".to_vec());
    let before = world.root().len();
    busy(&mut world, NUMBER);
    assert_eq!(world.root().len(), before, "busy stays below the hub");
    world.advance(Duration::from_millis(99));
    assert_eq!(resends(&world), [] as [u32; 0]);
    world.advance(Duration::from_millis(101));
    assert_eq!(resends(&world), [NUMBER]);
    busy(&mut world, NUMBER);
    answer(&mut world, wire::Kind::OutputKept, &v22::OutputKept { task: 7, attempt: 2, number: 2 });
    world.advance(BACKOFF);
    assert_eq!(resends(&world), [NUMBER]);
}

#[test]
fn acknowledging_the_attempt_or_losing_the_link_cancels_output_retries() {
    for lost in [false, true] {
        let mut world = ready(fixtures::engine_accepting());
        busy(&mut world, NUMBER);
        if lost {
            world.lose_channel();
        } else {
            answer(&mut world, wire::Kind::Acknowledge, &wire::Acknowledge { task: 7, attempt: 2 });
        }
        world.advance(BACKOFF);
        assert!(resends(&world).is_empty(), "lost: {lost}");
    }
}
