//! A refused document through the shipping link and the client's watch state.
use super::{Command, Edge, ExchangeKind, Machine, Mode, World, hello};
use jig_client::{Asker, Client, Event, Handle, Latest, Link, State, Streamed, Told, TooLarge, contract as c};
use jig_client_protocol_wire::{self as w, Record as _};
use jig_client_scripted_engine::wire::delivery_record;
use jig_client_world::{stories, test};
use skein_lib::{Duration, Reader, sha256::Sha256};

const WATCH: Handle = Handle { asker: Asker::JIG, number: 111 };
const SIBLING: Handle = Handle { number: 112, ..WATCH };
const WATCH_TASK: u64 = 9;
const SIBLING_TASK: u64 = 10;
const REOPENED: [u8; 16] = [8; 16];
const ROUNDS_PER_STREAM: u32 = 3;

struct Document {
    record: Box<[u8]>,
    digest: [u8; 32],
}

impl Document {
    fn task(number: u64, priority: u32, spec_bytes: usize) -> Self {
        let mut task = stories::task();
        task.chip.task = number;
        task.priority = Some(priority);
        let words = c::Text::new(vec![b'x'; spec_bytes].into_boxed_slice(), w::CEILINGS.document_text_bytes)
            .expect("fixture specification");
        task.spec.specification.words = c::DocumentText::complete(words);
        let record = delivery_record(&c::Delivery::Task(Box::new(task))).expect("peer's document fits the wire");
        let mut digest = Sha256::new();
        digest.update(&w::LAYOUT);
        digest.update(&record);
        Self { record, digest: digest.finish() }
    }

    fn send(&self, world: &mut World, watch: u64) {
        let document = w::Owned { owner: w::Owner::Jig, version: w::VERSION, record: self.record.clone() };
        let record = w::StreamEvent::Delivery(w::Delivery { watch, document, digest: self.digest });
        world.deliver(Event::Streamed {
            message: Streamed::Record(record.encode(&w::CEILINGS).expect("wire delivery")),
        });
    }
}

fn client(world: &World) -> &Client {
    let Machine::Client(client) = &world.machine else { panic!("the linked client") };
    client
}

fn openings(world: &mut World, stream: [u8; 16], holds: [Option<[u8; 32]>; 2]) -> [u64; 2] {
    assert_eq!(world.exchanges.len(), 2, "both watches opened at the wire");
    let names = [WATCH_TASK, SIBLING_TASK].map(|task| {
        let subject = w::Subject::Task(w::SubjectTask { task });
        let open = world
            .exchanges
            .iter()
            .find_map(|exchange| {
                let ExchangeKind::Watch(open) = &exchange.kind else { panic!("watch opening") };
                assert_eq!(open.stream, stream);
                let asked =
                    w::Subject::decode(&w::CEILINGS, &mut Reader::new(&open.subject.record)).expect("task subject");
                (asked == subject).then_some(open)
            })
            .expect("opening for this task");
        let index = usize::from(task == SIBLING_TASK);
        assert_eq!(open.holds.as_ref().map(|held| held.bytes), holds[index]);
        open.watch
    });
    world.admit_watches();
    names
}

fn current(world: &World, handle: Handle) -> jig_client::Document<'_> {
    client(world).document(handle).expect("watch handle")
}

fn changed(world: &World, since: usize) -> Vec<Handle> {
    world.trace[since..]
        .iter()
        .filter_map(|(_, edge)| match edge {
            Edge::Told(Told::Changed { handle }) => Some(*handle),
            _ => None,
        })
        .collect()
}

fn assert_priority(world: &World, handle: Handle, priority: u32) {
    let document = current(world, handle);
    let Some(Latest::Jig(c::Delivery::Task(task))) = document.latest else { panic!("held task") };
    assert_eq!(task.priority, Some(priority));
    assert_eq!(document.state, State::Live);
    assert_eq!(document.too_large, None);
}

fn assert_no_stream_backoff(world: &World, heartbeat: Duration) {
    let client = client(world);
    assert_eq!(client.link().state, Link::Live);
    let silence = world.now.saturating_add(heartbeat.saturating_mul(2)).saturating_add(Duration::from_nanos(1));
    assert_eq!(client.next_deadline(), Some(silence), "only stream silence, not a backoff");
}

fn reopen(world: &mut World, first_backoff: Duration, holds: [[u8; 32]; 2]) -> [u64; 2] {
    let since = world.trace.len();
    world.deliver(Event::StreamGone);
    assert_eq!(client(world).link().state, Link::Offline);
    assert!(world.trace[since..].iter().any(|(_, edge)| *edge == Edge::CloseStream));
    let notices = changed(world, since);
    assert_eq!(notices.len(), 2);
    assert!(notices.contains(&WATCH) && notices.contains(&SIBLING));
    assert_eq!(current(world, WATCH).state, State::Behind);

    // Both watches and the stream are due by the end of their first backoff.
    let since = world.trace.len();
    world.execute(Command::Fire(world.now.saturating_add(first_backoff)));
    assert!(world.trace[since..].iter().any(|(_, edge)| *edge == Edge::OpenStream));
    world.deliver(Event::Streamed { message: Streamed::Record(hello(REOPENED)) });
    world.ack_all();
    let names = openings(world, REOPENED, holds.map(Some));
    assert!(changed(world, since).is_empty(), "reopening without a document does not wake the handles");
    names
}

#[test]
fn a_refusal_stays_with_its_watch_across_reopening_and_heals_on_delivery() {
    let limits = test::limits().client;
    let bound = limits.domain.document_bytes;
    let mut world = World::run(Mode::Linked(limits), vec![]);
    world.execute(Command::watch(WATCH, WATCH_TASK));
    world.execute(Command::watch(SIBLING, SIBLING_TASK));
    let first = openings(&mut world, super::STREAM, [None, None]);

    let initial = Document::task(WATCH_TASK, 1, 0);
    let sibling = Document::task(SIBLING_TASK, 0, 0);
    initial.send(&mut world, first[0]);
    sibling.send(&mut world, first[1]);
    let held = current(&world, WATCH).latest.expect("initial document").clone();
    let over = Document::task(WATCH_TASK, 2, usize::try_from(bound).expect("fixture size") + 1 - initial.record.len());
    assert_eq!(u64::try_from(over.record.len()).expect("document size"), bound + 1);
    assert_ne!(over.digest, initial.digest);
    let refusal = Some(TooLarge { field: "Owned.record", bound });

    let mut names = first;
    let mut sibling_digest = sibling.digest;
    for round in 1..=2 * ROUNDS_PER_STREAM {
        if round == ROUNDS_PER_STREAM + 1 {
            names = reopen(&mut world, limits.domain.backoff.first, [initial.digest, sibling_digest]);
            for (fresh, old) in names.into_iter().zip(first) {
                assert_ne!(fresh, old, "a reopened watch has a fresh wire name");
            }
        }
        let since = world.trace.len();
        over.send(&mut world, names[0]);
        assert_eq!(changed(&world, since), if round == 1 { vec![WATCH] } else { vec![] }, "round {round}");
        let document = current(&world, WATCH);
        assert_eq!(document.latest, Some(&held));
        assert_eq!(document.too_large, refusal);
        assert_eq!(document.state, if round <= ROUNDS_PER_STREAM { State::Live } else { State::Behind });
        assert_no_stream_backoff(&world, limits.domain.heartbeat);

        let since = world.trace.len();
        let delivery = Document::task(SIBLING_TASK, round, 0);
        sibling_digest = delivery.digest;
        delivery.send(&mut world, names[1]);
        assert_eq!(changed(&world, since), [SIBLING]);
        assert_priority(&world, SIBLING, round);
    }

    let since = world.trace.len();
    Document::task(WATCH_TASK, 3, 0).send(&mut world, names[0]);
    assert_eq!(changed(&world, since), [WATCH]);
    assert_priority(&world, WATCH, 3);
    assert_no_stream_backoff(&world, limits.domain.heartbeat);
    assert_eq!(world.trace.iter().filter(|(_, edge)| *edge == Edge::CloseStream).count(), 1);
    assert_eq!(world.trace.iter().filter(|(_, edge)| *edge == Edge::OpenStream).count(), 2);
}
