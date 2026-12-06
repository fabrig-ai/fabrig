//! Directory opens and restarts on the fake machine (jig protocol/store/jobs.md, 2–3).
use crate::{Service, store::Store};
use jig_protocol_store::{Event, Get, OwnerSet, OwnerSets, Request, Row};
use skein_fake_machine::{Machine, Opened, serve};
use skein_lib::{Queue, Time, Token, Wall};
use skein_sim::{Config, Handle, Pid, Sim};

pub const JOB: &str = "deleted-repository-forge-rows";
const PASSES: u32 = 10_000; // Bounded calm directory operations, including generation copying.

#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "ordinary Rust fixture builds a static owner set with only the pending job omitted"
)]
fn old_sets() -> OwnerSets {
    OwnerSets {
        sets: Box::leak(
            crate::store::OWNER_SETS
                .sets
                .iter()
                .map(|set| {
                    let jobs = Box::leak(
                        set.jobs.iter().copied().filter(|job| job.name != JOB).collect::<Vec<_>>().into_boxed_slice(),
                    );
                    OwnerSet { jobs, ..*set }
                })
                .collect::<Vec<_>>()
                .into_boxed_slice(),
        ),
    }
}

pub struct Directory {
    machine: Machine,
    sim: Sim,
    pid: Pid,
    fd: skein_io::kernel::Fd,
}
impl Directory {
    pub fn new() -> Self {
        let mut machine = Machine::for_user(0);
        let handle = machine.lay(&[]);
        Self::at(machine, handle)
    }
    pub fn disk(&mut self) -> &mut Machine {
        &mut self.machine
    }
    pub fn fork(&self) -> Self {
        let mut machine = self.machine.fork();
        let handle = machine.reopen_root(0);
        Self::at(machine, handle)
    }
    fn at(machine: Machine, handle: Opened) -> Self {
        let mut sim = Sim::new(1, Config::calm());
        let pid = sim.spawn_process();
        let fd = sim.root(pid, Handle::new(handle.raw()));
        Self { machine, sim, pid, fd }
    }
    pub fn service(&self) -> Service {
        self.service_with_sets(None)
    }
    fn service_with_sets(&self, sets: Option<OwnerSets>) -> Service {
        let settings = super::start_settings(super::engine(), &[(1, 100)]);
        let mut service = Service::engine(settings, &super::seeds(), None, super::forge_runtime()).expect("engine");
        let store = &mut service.engine.as_mut().expect("engine").store;
        if let Some(sets) = sets {
            store.owner_sets(sets);
        }
        self.adopt(store);
        service
    }
    pub fn adopt(&self, store: &mut Store) {
        store.adopt(self.fd, 0).expect("directory adopted");
    }
    pub fn open(&mut self, store: &mut Store) -> Event {
        self.adopt(store);
        for _ in 0..PASSES {
            self.io(store);
            if let Some(event) = store.events().pop() {
                return event;
            }
        }
        panic!("directory open answered");
    }
    /// Open the directory before settings resolution constructs the root.
    pub fn open_limits(&mut self, store: &mut Store) {
        let event = self.open(store);
        let Event::Opened { installation, pending, .. } = event else { panic!("directory open: {event:?}") };
        store.opened_limits(installation, pending);
    }
    /// Drive the whole service, including its listener and worker IO.
    pub fn full_turn(&mut self, service: &mut Service) {
        self.full_turn_at(service, Time::from_nanos(1), Wall::from_nanos(1));
    }
    pub fn full_turn_at(&mut self, service: &mut Service, now: Time, wall: Wall) {
        crate::iterate(service, now, wall);
        self.sim.submit(self.pid, service.submissions());
        serve(&mut self.machine, &mut self.sim);
        self.sim.reap(self.pid, service.completions());
    }
    pub fn spawn_peer(&mut self) -> Pid {
        self.sim.spawn_process()
    }
    pub fn turn_peer(&mut self, pid: Pid, peer: &mut impl skein_shell::Host, now: Time, wall: Wall) {
        self.sim.reap(pid, peer.completions());
        peer.iterate(now, wall);
        self.sim.submit(pid, peer.submissions());
    }
    /// Connect a separate peer that neither sends HTTP bytes nor half-closes.
    pub fn idle_client(&mut self) -> (Pid, skein_io::kernel::Fd) {
        use skein_io::kernel::{Done, Family, Op};
        let peer = self.sim.spawn_process();
        let addr = super::http::address().socket().expect("TCP client listener");
        let Done::Fd(fd) = self.peer_operation(peer, Token::new(1), Op::Socket { family: Family::of(&addr) }) else {
            panic!("peer socket")
        };
        assert_eq!(self.peer_operation(peer, Token::new(2), Op::Connect { fd, addr }), Done::Nothing);
        (peer, fd)
    }
    pub fn send_client(&mut self, peer: Pid, fd: skein_io::kernel::Fd, bytes: Box<[u8]>) {
        use skein_io::kernel::{Done, Op};
        let count = u32::try_from(bytes.len()).expect("small client request");
        assert_eq!(self.peer_operation(peer, Token::new(4), Op::Send { fd, bytes, from: 0 }), Done::Count(count));
    }
    pub fn submit_client_read(&mut self, peer: Pid, fd: skein_io::kernel::Fd) {
        use skein_io::kernel::{Op, Submit};
        let mut submissions = Queue::with_capacity(1);
        submissions.push(Submit { op: Token::new(5), kind: Op::Recv { fd, buf: Box::new([0; 4096]) } });
        self.sim.submit(peer, &mut submissions);
    }
    pub fn take_client_read(&mut self, peer: Pid) -> Option<Box<[u8]>> {
        use skein_io::kernel::{Done, Op};
        let mut completions = Queue::with_capacity(1);
        self.sim.reap(peer, &mut completions);
        let completion = completions.pop()?;
        assert_eq!(completion.op, Token::new(5));
        let (Op::Recv { buf, .. }, Ok(Done::Count(count))) = (completion.kind, completion.result) else {
            panic!("client read completes")
        };
        Some(buf[..usize::try_from(count).expect("short client reply")].into())
    }
    pub fn close_idle_client(&mut self, peer: Pid, fd: skein_io::kernel::Fd) {
        use skein_io::kernel::{Done, Op};
        assert_eq!(self.peer_operation(peer, Token::new(3), Op::Close { fd }), Done::Nothing);
    }
    fn peer_operation(&mut self, peer: Pid, op: Token, kind: skein_io::kernel::Op) -> skein_io::kernel::Done {
        let mut submissions = Queue::with_capacity(1);
        submissions.push(skein_io::kernel::Submit { op, kind });
        self.sim.submit(peer, &mut submissions);
        let mut completions = Queue::with_capacity(1);
        self.sim.reap(peer, &mut completions);
        let completion = completions.pop().expect("calm socket operation completes");
        assert_eq!(completion.op, op);
        completion.result.expect("calm socket operation succeeds")
    }
    pub fn turn(&mut self, service: &mut Service) {
        let engine = service.engine.as_mut().expect("engine");
        crate::engine::iterate(engine, Time::from_nanos(1), Wall::from_nanos(1));
        self.io(&mut engine.store);
    }
    pub fn io(&mut self, store: &mut Store) {
        store.iterate();
        self.sim.submit(self.pid, &mut store.submitted);
        serve(&mut self.machine, &mut self.sim);
        let mut completions = Queue::uncapped();
        self.sim.reap(self.pid, &mut completions);
        while let Some(complete) = completions.pop() {
            store.complete(complete);
        }
    }
    /// Keep a settings revision in the directory before the next engine starts.
    pub fn keep(&mut self, store: &mut Store, number: u64, writes: Box<[jig_protocol_store::Write]>) {
        store.host.ask(Request::Commit { number, writes });
        for _ in 0..PASSES {
            self.io(store);
            if let Some(event) = store.events().pop() {
                let Event::Committed { .. } = event else { panic!("directory commit: {event:?}") };
                assert!(store.idle(), "directory commit settled");
                return;
            }
        }
        panic!("directory commit answered");
    }
    pub fn reopen(&mut self, store: &mut Store) {
        store.close();
        for _ in 0..PASSES {
            self.io(store);
            if store.closed() {
                break;
            }
        }
        assert!(store.closed(), "directory closed");
        self.machine.crash(1);
        let handle = self.machine.reopen_root(0);
        self.sim = Sim::new(1, Config::calm());
        self.pid = self.sim.spawn_process();
        self.fd = self.sim.root(self.pid, Handle::new(handle.raw()));
    }
    /// Complete a first start under the old job list, append the story's rows, then close.
    pub fn seed(&mut self, rows: Box<[temper_engine_domain::Write]>) {
        self.seed_with_sets(rows, Some(old_sets()));
    }
    pub fn seed_with_sets(&mut self, rows: Box<[temper_engine_domain::Write]>, sets: Option<OwnerSets>) {
        let mut service = self.service_with_sets(sets);
        for _ in 0..PASSES {
            self.turn(&mut service);
            assert_eq!(service.end(), None, "first start");
            if service.engine.as_ref().expect("engine").domain.ready() {
                break;
            }
        }
        // Let the component finish the secret bootstrap that follows its startup mark.
        for _ in 0_u32..256 {
            self.turn(&mut service);
            assert_eq!(service.end(), None, "first start bootstrap");
        }
        let engine = service.engine.as_mut().expect("engine");
        assert!(engine.domain.ready(), "completed first start");
        assert!(engine.store.host.mark_durable());
        super::commit(&mut engine.store, 1, rows);
        let mut committed = false;
        for _ in 0..PASSES {
            self.io(&mut engine.store);
            if let Some(event) = engine.store.host.above.pop() {
                committed = true;
                let Event::Committed { .. } = event else { panic!("fixture commit: {event:?}") };
                break;
            }
        }
        assert!(committed, "fixture commit answered");
        assert!(engine.store.idle(), "fixture commit settled");
        engine.store.close();
        for _ in 0..PASSES {
            self.io(&mut engine.store);
            if engine.store.closed() {
                break;
            }
        }
        assert!(engine.store.closed(), "directory closed");
        drop(service);
        self.machine.crash(1);
        let handle = self.machine.reopen_root(0);
        self.sim = Sim::new(1, Config::calm());
        self.pid = self.sim.spawn_process();
        self.fd = self.sim.root(self.pid, Handle::new(handle.raw()));
    }
    pub fn get(&mut self, store: &mut Store, key: &temper_engine_domain_forge::Key) -> Option<Row> {
        let owner = Token::new(991);
        let key = temper_protocol_store::keys::encode(key, u32::MAX).expect("fixture key");
        store.host.ask(Request::Get { owner, key: Get::Application(key) });
        for _ in 0..PASSES {
            self.io(store);
            for _ in 0..store.host.above.len() {
                let event = store.host.above.pop().expect("store answer");
                if let Event::Got { owner: found, .. } = &event
                    && *found == owner
                {
                    let Event::Got { row, .. } = event else { unreachable!("matched get") };
                    return row;
                }
                store.host.above.push(event);
            }
        }
        panic!("directory get answered");
    }
}
