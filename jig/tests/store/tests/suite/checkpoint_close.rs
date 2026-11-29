//! The production host's close on the store world's simulated disk.
use jig_protocol_store::{
    Event, Get, Request, Row, SecretOwner, SecretValue, Secrets, Write,
    host::{Hosted, Lane, NotReady},
};
use jig_store_world::root;
use skein_fake_machine::{How, Machine, serve};
use skein_io::kernel::{Complete, Error, Op, Submit};
use skein_lib::{Queue, Token};
use skein_sim::{Config, Handle, Pid, Sim};
struct World {
    host: Hosted,
    machine: Machine,
    sim: Sim,
    pid: Pid,
    pending: Queue<Submit>,
}
impl World {
    fn new() -> Self {
        let mut machine = Machine::for_user(0);
        let root = machine.lay(&[]);
        let mut world = Self::on(machine, root);
        world.settle();
        world.drain();
        world.host.ask(Request::Commit {
            number: 1,
            writes: Box::new([
                Write::Save(root::header(1)),
                Write::Wires,
                Write::Save(root::run_proof(root::LIVE)),
                Write::Save(root::run_proof(root::LIVE + 1)),
            ]),
        });
        world.settle();
        let events = world.drain();
        assert!(events.iter().any(|event| matches!(event, Event::Committed { number: 1, .. })));
        world
    }
    fn on(machine: Machine, root: skein_fake_machine::Opened) -> Self {
        let mut sim = Sim::new(44, Config::calm());
        let pid = sim.spawn_process();
        let fd = sim.root(pid, Handle::new(root.raw()));
        let mut host = Hosted::new(
            &jig_protocol_store::check(&root::limits()).expect("fixture store limits"),
            root::APPLICATION,
            &[],
            44,
            NotReady::Above,
        );
        host.adopt(fd, 0, [1; 16]).expect("adopt");
        Self { host, machine, sim, pid, pending: Queue::uncapped() }
    }
    fn reopen(self, last: u64) -> Self {
        assert!(self.host.closed());
        self.sim.assert_no_open_fds(self.pid);
        let mut machine = self.machine;
        assert_eq!(machine.open_handles(), 0);
        machine.crash(1);
        let fd = machine.reopen_root(0);
        let mut world = Self::on(machine, fd);
        world.settle();
        assert!(
            matches!(world.drain().as_slice(), [Event::Opened { last: found, .. }, Event::Census { .. }] if *found == last)
        );
        world
    }
    fn mark(&mut self, number: u64) {
        self.host.ask(Request::Commit { number, writes: Box::new([Write::Save(root::header(number)), Write::Wires]) });
        self.settle();
        assert!(matches!(self.drain().as_slice(), [Event::Committed { number: found, .. }] if *found == number));
    }
    fn checkpoint(&mut self) {
        self.host.ask(Request::Checkpoint { owner: Token::new(99), draw: [0; 16] });
    }
    fn checkpoint_copy(&mut self) {
        self.checkpoint();
        for _ in 0..10000 {
            self.prepare();
            if self
                .pending
                .iter()
                .any(|request| lane(request) == Lane::Checkpoints && matches!(request.kind, Op::Read { .. }))
            {
                return;
            }
            self.complete();
        }
        panic!("copy reaches an in-flight read");
    }
    fn prepare(&mut self) {
        self.host.iterate();
        while let Some(jig_protocol_store::host::Submission { lane, mut submit }) = self.host.pop_submission() {
            let tag = u8::try_from(lane.index() + 1).expect("four lanes");
            submit.op = Token::tagged(tag, submit.op.raw()).expect("local operation");
            if let Op::Cancel { target } = &mut submit.kind {
                *target = Token::tagged(tag, target.raw()).expect("local cancel");
            }
            self.pending.push(submit);
        }
    }
    fn complete(&mut self) {
        self.sim.submit(self.pid, &mut self.pending);
        serve(&mut self.machine, &mut self.sim);
        let mut completed = Queue::<Complete>::uncapped();
        self.sim.reap(self.pid, &mut completed);
        while let Some(mut complete) = completed.pop() {
            let index = usize::from(complete.op.tag()).checked_sub(1).expect("one based tag");
            complete.op = Token::new(complete.op.untagged());
            if let Op::Cancel { target } = &mut complete.kind {
                *target = Token::new(target.untagged());
            }
            self.host.complete(*Lane::ALL.get(index).expect("lane"), complete);
        }
    }
    fn settle(&mut self) {
        for _ in 0..10000 {
            self.prepare();
            self.complete();
            if self.host.closing() && self.host.closed()
                || !self.host.closing() && !self.host.work_pending(skein_lib::Time::ZERO)
            {
                return;
            }
            if !self.host.closing()
                && self.pending.is_empty()
                && self.host.submissions() == 0
                && !self.host.component.work_pending()
                && !self.host.above.is_empty()
            {
                return;
            }
        }
        panic!("host did not settle");
    }
    fn drain(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        while let Some(event) = self.host.above.pop() {
            events.push(event);
        }
        events
    }
    fn snapshot(&mut self, map: &[u8], next: u64) {
        let root = self.machine.reopen_root(0);
        let dir = self.machine.open(root, map, How::Directory).expect("map directory");
        let snapshot = self.machine.open(dir, b"snapshot", How::Read).expect("snapshot");
        let header = self.machine.read(snapshot, 0, 14).expect("snapshot header");
        assert_eq!(&header[..4], b"SKVS");
        assert_eq!(u64::from_be_bytes(header[6..14].try_into().expect("snapshot start")), next);
        self.machine.close(snapshot);
        for (_, name) in self.machine.list(dir, 64, 4096).expect("small map directory") {
            if name.starts_with(b"log-") {
                let log = self.machine.open(dir, &name, How::Read).expect("segment");
                assert_eq!(self.machine.stat(log).size, 0, "segment {name:?} holds no frame");
                self.machine.close(log);
            }
        }
        self.machine.close(dir);
        self.machine.close(root);
    }
    fn unavailable(&mut self) {
        let events = self.drain();
        assert_eq!(events.iter().filter(|event| matches!(event, Event::CheckpointRefused { owner, why: jig_protocol_store::CheckpointRefusal::Unavailable } if *owner == Token::new(99))).count(), 1, "{events:?}");
        assert!(!events.iter().any(|event| matches!(event, Event::Checkpointed { .. })));
        assert!(self.host.closed());
    }
}
const STORE: &[u8] = b"generations/1/store";
const SECRETS: &[u8] = b"generations/1/secrets";
const DIGEST: [u8; 32] = [13; 32];
const OWNER: Token = Token::new(100);

fn keep_secret(world: &mut World, number: u64) {
    world.host.ask(Request::Secrets {
        owner: OWNER,
        request: Secrets::Keep {
            owner: SecretOwner::Service,
            number,
            value: SecretValue::Digest { expiry: u64::MAX, digest: DIGEST },
        },
    });
    world.settle();
    assert!(matches!(world.drain().as_slice(), [Event::Kept { owner: OWNER, .. }]));
}

#[test]
fn settled_close_releases_checkpoint_holds_and_waits_for_both_maps() {
    let mut world = World::new();
    keep_secret(&mut world, 1);
    world.host.close_settled();
    world.settle();
    world.snapshot(STORE, 2);
    world.snapshot(SECRETS, 2);
    let mut world = world.reopen(1);
    world.mark(2);
    keep_secret(&mut world, 2);
    world.checkpoint_copy();
    world.host.close_settled();
    assert!(world.host.closing());
    assert!(!world.host.closed());
    world.host.ask(Request::Checkpoint { owner: OWNER, draw: [0; 16] });
    assert!(matches!(
        world.drain().as_slice(),
        [Event::CheckpointRefused { owner: OWNER, why: jig_protocol_store::CheckpointRefusal::Unavailable }]
    ));

    world.host.ask(Request::Commit { number: 3, writes: Box::new([Write::Save(root::header(3))]) });
    let mut delayed = None;
    let mut terminals = Vec::new();
    for _ in 0..100 {
        world.prepare();
        for _ in 0..world.pending.len() {
            let submit = world.pending.pop().expect("submitted operation");
            match lane(&submit) {
                Lane::Store => world.pending.push(submit),
                Lane::Secrets => assert!(delayed.replace(submit).is_none(), "single-flight secrets"),
                Lane::Checkpoints => {
                    assert!(matches!(submit.kind, Op::Read { .. }), "only the canceled copy's read");
                    world.pending.push(submit);
                }
                Lane::Transcripts => panic!("the drivers must not close while secrets wait"),
            }
        }
        world.complete();
        terminals.extend(world.drain());
        if !world.host.work_pending(skein_lib::Time::ZERO) {
            break;
        }
    }
    for terminal in terminals {
        world.host.above.push(terminal);
    }
    world.snapshot(STORE, 3);
    assert!(!world.host.closed());
    world.pending.push(delayed.expect("secrets also asked to snapshot"));
    world.complete();
    world.settle();
    world.unavailable();
    world.snapshot(SECRETS, 3);

    let mut world = world.reopen(2);
    for record in [root::header(2), root::run_proof(root::LIVE), root::run_proof(root::LIVE + 1)] {
        world.host.ask(Request::Get { owner: OWNER, key: Get::Jig(record.key()) });
        world.settle();
        assert!(
            matches!(world.drain().as_slice(), [Event::Got { owner: OWNER, row: Some(Row::Jig(row)) }] if *row == record)
        );
    }
    // The reopened store gates secrets until this start's mark.
    world.mark(3);
    for number in [1, 2] {
        let answer = world.host.secrets(OWNER, Secrets::Get { owner: SecretOwner::Service, number });
        assert!(matches!(
            answer,
            Some(Event::Secret { owner: OWNER, value: Some(SecretValue::Digest { digest: DIGEST, .. }) })
        ));
    }
    world.host.close();
    world.settle();
}

#[test]
fn a_failed_snapshot_ends_the_wait_and_closes_the_drivers() {
    let mut world = World::new();
    keep_secret(&mut world, 1);
    world.host.close_settled();
    let mut failed = false;
    for _ in 0..100 {
        world.prepare();
        for _ in 0..world.pending.len() {
            let submit = world.pending.pop().expect("submitted operation");
            if lane(&submit) == Lane::Secrets
                && matches!(&submit.kind, Op::Open { path, .. } if path.as_ref() == b"snapshot.tmp")
            {
                world.host.complete(
                    Lane::Secrets,
                    Complete {
                        op: Token::new(submit.op.untagged()),
                        kind: submit.kind,
                        result: Err(Error::Permission),
                    },
                );
                failed = true;
            } else {
                world.pending.push(submit);
            }
        }
        world.complete();
        if failed {
            break;
        }
    }
    assert!(failed, "the secrets snapshot hit the file failure");
    world.settle();
    assert!(world.host.closed());
    assert!(world.drain().is_empty(), "no commit failure reported for the snapshot");
    world.sim.assert_no_open_fds(world.pid);
    assert_eq!(world.machine.open_handles(), 0);
}

fn lane(submit: &Submit) -> Lane {
    Lane::ALL[usize::from(submit.op.tag()) - 1]
}

#[test]
fn close_waits_for_the_checkpoint_copy_in_flight_and_answers_unavailable_once() {
    let mut world = World::new();
    world.checkpoint_copy();
    world.host.close();
    assert!(world.host.above.is_empty(), "no terminal before its in-flight file request finishes");
    world.complete();
    world.settle();
    world.unavailable();
    let root = world.machine.reopen_root(0);
    assert!(matches!(
        world.machine.open(root, b"generations/1/store/snapshot", How::Read),
        Err(skein_fake_machine::Refusal::NotFound)
    ));
    world.machine.close(root);
}
#[test]
fn close_at_the_checkpoint_barrier_answers_unavailable_and_closes_the_store() {
    let mut world = World::new();
    world.checkpoint();
    let mut found = false;
    for _ in 0..10000 {
        world.prepare();
        if world.pending.is_empty() && world.host.component.work_pending() {
            found = true;
            break;
        }
        world.complete();
    }
    assert!(found, "selection yields with no file request in flight");
    world.host.close();
    assert!(world.host.above.iter().any(|event| matches!(
        event,
        Event::CheckpointRefused { why: jig_protocol_store::CheckpointRefusal::Unavailable, .. }
    )));
    world.settle();
    world.unavailable();
}
