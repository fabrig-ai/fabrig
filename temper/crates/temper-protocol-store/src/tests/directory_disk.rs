//! Calm file drivers for directory-store job and floor fixtures.
use jig_protocol_store::{self as store, Arrived, Event, Io, Request, Root, Store};
use skein_fake_machine::{Machine, serve};
use skein_io::{
    file,
    file_layer::{FileIo, Limits, step},
    kernel::{Complete, Submit},
};
use skein_lib::{Env, Queue, Time, Token, Wall};
use skein_sim::{Config, Handle, Pid, Sim};

pub(in crate::tests) struct Disk {
    machine: Machine,
    sim: Sim,
    pid: Pid,
    root: Root,
    io: [FileIo; 4],
    files: Limits,
    env: Env<store::Limits>,
    seeded: store::Seeded,
}
impl Disk {
    pub fn new() -> Self {
        Self::with_items(&[])
    }
    pub fn with_items(items: &[skein_fake_machine::Item]) -> Self {
        Self::with_items_and_extra_commit_ops(items, 0)
    }
    pub fn with_extra_commit_ops(extra: u32) -> Self {
        Self::with_items_and_extra_commit_ops(&[], extra)
    }
    fn with_items_and_extra_commit_ops(items: &[skein_fake_machine::Item], extra: u32) -> Self {
        // The first commit writes the registry: the map and frame types,
        // plus the job spec's layout row, order row and schema text, and
        // OutputRecord's layout and order rows (it shares the core schema text).
        // The four chat-file types and ChatCard each add a layout and order row, sharing the temper-store text.
        // EndedWorkByProject adds its layout and order rows (sharing the tasks schema text)
        // and the ended-work-by-project job's done row.
        // Timeline and EndedTrackedByProject each add layout and order rows, sharing the tasks schema text.
        // The ended-tracked-by-project job also adds its done row.
        const FIRST_COMMIT_OPS: u32 = 260 + 3 + 2 + 5 * 2 + 3 + 2 + 2 + 1;
        let mut limits = jig_protocol_config_fixtures::small().store;
        limits.store.budget = 4_194_304;
        limits.store.ops = FIRST_COMMIT_OPS.checked_add(extra).unwrap();
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
        let files = Limits {
            files: 8,
            read: limits.store.chunk,
            whole: limits.store.chunk,
            entries: 32,
            timeout: limits.store.deadline,
        };
        let mut machine = Machine::for_user(0);
        let handle = machine.lay(items);
        let mut sim = Sim::new(1, Config::calm());
        let pid = sim.spawn_process();
        let fd = sim.root(pid, Handle::new(handle.raw()));
        let mut io = core::array::from_fn(|_| {
            let mut io = FileIo::with_limits(&files).with_effective_user(0);
            assert_eq!(io.adopt_root(fd), Some(Token::new(1)));
            io
        });
        let [a, b, c, d] = &mut io;
        let seeded = store::seed([a, b, c, d], 1);
        Self { machine, sim, pid, root: Root { token: Token::new(1), fd }, io, files, env, seeded }
    }
    pub fn restart(&mut self) {
        self.machine.crash(1);
        let handle = self.machine.reopen_root(0);
        self.sim = Sim::new(1, Config::calm());
        self.pid = self.sim.spawn_process();
        let fd = self.sim.root(self.pid, Handle::new(handle.raw()));
        self.root = Root { token: Token::new(1), fd };
        self.io = core::array::from_fn(|_| {
            let mut io = FileIo::with_limits(&self.files).with_effective_user(0);
            assert_eq!(io.adopt_root(fd), Some(Token::new(1)));
            io
        });
        let [a, b, c, d] = &mut self.io;
        self.seeded = store::seed([a, b, c, d], 1);
    }
    /// Inspect a copy, leaving the store's handles and directory cursors alone.
    pub fn bytes(&self, path: &[u8]) -> Vec<u8> {
        let mut machine = self.machine.fork();
        let root = machine.reopen_root(0);
        let file = machine.open(root, path, skein_fake_machine::How::Read).expect("stored file");
        let size = u32::try_from(machine.stat(file).size).expect("fixture file fits u32");
        machine.read(file, 0, size).expect("stored bytes")
    }
    pub fn snapshot(&self, path: &[u8]) -> alloc::collections::BTreeMap<Vec<u8>, Vec<u8>> {
        use skein_fake_machine::{How, Is};
        let mut machine = self.machine.fork();
        let root = machine.reopen_root(0);
        let mut directories = vec![path.to_vec()];
        let mut files = alloc::collections::BTreeMap::new();
        while let Some(path) = directories.pop() {
            let directory = machine.open(root, &path, How::Directory).expect("stored directory");
            files.insert([path.as_slice(), b"/"].concat(), Vec::new());
            loop {
                let entries = machine.list(directory, 32, 8192).expect("directory entries");
                if entries.is_empty() {
                    break;
                }
                for (kind, name) in entries {
                    let path = [path.as_slice(), b"/", name.as_ref()].concat();
                    match kind {
                        Is::Directory => directories.push(path),
                        Is::File => {
                            let file = machine.open(root, &path, How::Read).expect("stored file");
                            let size = u32::try_from(machine.stat(file).size).expect("fixture file fits u32");
                            let bytes = machine.read(file, 0, size).expect("stored bytes");
                            machine.close(file);
                            files.insert(path, bytes);
                        }
                        Is::Link | Is::Fifo | Is::Device => panic!("a generation holds files and directories"),
                    }
                }
            }
            machine.close(directory);
        }
        files
    }
    pub fn limits(&self) -> store::Limits {
        self.env.limits
    }
    pub fn seeded(&self) -> store::Seeded {
        self.seeded
    }
    pub fn open(&mut self, store: &mut Store) -> Vec<Event> {
        self.request(
            store,
            Request::Open {
                purpose: jig_protocol_store::Purpose::Serve,
                owner: Token::new(1),
                root: self.root,
                installation: [0; 16],
            },
        )
    }
    pub fn request(&mut self, store: &mut Store, request: Request) -> Vec<Event> {
        let mut above = Queue::uncapped();
        let mut below = store::Below {
            store: Queue::uncapped(),
            secrets: Queue::uncapped(),
            transcripts: Queue::uncapped(),
            checkpoints: Queue::uncapped(),
        };
        store::down(store, &self.env, request, &mut above, &mut below);
        for _ in 0_u32..10_000 {
            store::fire(store, &self.env, &mut above, &mut below);
            let next = below
                .store
                .pop()
                .map(|r| (0, r))
                .or_else(|| below.secrets.pop().map(|r| (1, r)))
                .or_else(|| below.transcripts.pop().map(|r| (2, r)))
                .or_else(|| below.checkpoints.pop().map(|r| (3, r)));
            if let Some((lane, request)) = next {
                let arrived = self.file(lane, request);
                let io = match lane {
                    0 => Io::Store(arrived),
                    1 => Io::Secrets(arrived),
                    2 => Io::Transcripts(arrived),
                    3 => Io::Checkpoints(arrived),
                    _ => unreachable!(),
                };
                store::up(store, &self.env, io, &mut above, &mut below);
            } else if !store::sizes::is_upgrading(store) {
                let mut events = Vec::new();
                while let Some(event) = above.pop() {
                    events.push(event);
                }
                return events;
            } else if !above.is_empty() {
                // A written job waits for its owner's answer.
                let mut events = Vec::new();
                while let Some(event) = above.pop() {
                    events.push(event);
                }
                return events;
            }
        }
        panic!("calm store settles");
    }
    fn file(&mut self, lane: usize, request: file::Request) -> Arrived {
        let io = &mut self.io[lane];
        assert!(io.takes());
        let env = self.env.with(self.files);
        let mut events = Queue::uncapped();
        let mut subs: Queue<Submit> = Queue::uncapped();
        let mut completions: Queue<Complete> = Queue::uncapped();
        step::down(io, &env, request, &mut events, &mut subs);
        for _ in 0_u32..100 {
            self.sim.submit(self.pid, &mut subs);
            serve(&mut self.machine, &mut self.sim);
            self.sim.reap(self.pid, &mut completions);
            while let Some(complete) = completions.pop() {
                step::up(io, &env, complete, &mut events, &mut subs);
            }
            if io.takes() {
                break;
            }
        }
        assert!(io.takes(), "calm file operation settles");
        let event = events.pop().expect("one file terminal");
        assert!(events.is_empty());
        let fd = if let file::Event::Opened { file, .. } = &event { io.descriptor(*file) } else { None };
        Arrived { event, fd }
    }
}
