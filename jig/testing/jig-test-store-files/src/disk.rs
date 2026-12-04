//! Directory stores on the simulated crashing disk (protocol/store/testing.md, 1).
use jig_protocol_store::host::{Drivers, Lane, Submission};
use jig_protocol_store::{Event, Limits, Request, Root, Seeded, Store};
use skein_fake_machine::{How, Machine};
use skein_io::kernel::Op;
use skein_lib::{Env, Queue, Token};
use skein_sim::{Ask, Config, Handle, Pid, Sim};

// The store world's file-driver queue capacity; each request settles before
// the next, with room for all completions of the eight driver flights.
const QUEUE: u32 = 128;

/// A component's directory file driver on a deterministic fake machine.
/// The calling shell owns the component and answers its events.
pub struct Disk {
    machine: Machine,
    sim: Sim,
    pid: Pid,
    root: Root,
    host: Drivers,
    pub(super) operations: u32,
    pub(super) mutations: Vec<u32>,
    pub(super) cut: Option<u32>,
    pub(super) reached: bool,
    pub(super) sweep: Vec<(crate::KillFrom, u32)>,
    pub(super) sweeping: Option<crate::KillFrom>,
    pub(super) fork_child: Option<(crate::KillFrom, u32)>,
    pub(super) forked: Vec<(crate::KillFrom, u32)>,
}
impl Disk {
    #[must_use]
    pub fn new(limits: &Limits) -> Self {
        let mut machine = Machine::for_user(0);
        let handle = machine.lay(&[]);
        Self::over(limits, machine, handle)
    }
    #[must_use]
    pub fn fork(&self, limits: &Limits) -> Self {
        Self::from_image(limits, self.image())
    }

    pub(super) fn image(&self) -> Machine {
        self.machine.fork()
    }
    pub(super) fn from_image(limits: &Limits, mut machine: Machine) -> Self {
        let handle = machine.reopen_root(0);
        Self::over(limits, machine, handle)
    }
    fn over(limits: &Limits, machine: Machine, handle: skein_fake_machine::Opened) -> Self {
        let (sim, pid, root, host) = drivers(limits, handle, 0);
        Self {
            machine,
            sim,
            pid,
            root,
            host,
            operations: 0,
            mutations: Vec::new(),
            cut: None,
            reached: false,
            sweep: Vec::new(),
            sweeping: None,
            fork_child: None,
            forked: Vec::new(),
        }
    }
    #[must_use]
    pub fn root(&self) -> Root {
        self.root
    }
    #[must_use]
    pub fn seeded(&self) -> Seeded {
        self.host.seeded()
    }
    pub fn crash(&mut self, limits: &Limits, seed: u64) {
        self.machine.crash(seed);
        let handle = self.machine.reopen_root(0);
        (self.sim, self.pid, self.root, self.host) = drivers(limits, handle, seed);
        self.operations = 0;
        self.mutations.clear();
        self.cut = None;
        self.reached = false;
        self.sweeping = None;
    }
    pub(super) fn unread_transcript(&mut self, task: u64) {
        let root = self.machine.reopen_root(0);
        let name = format!("transcripts/{:016x}/{task:016x}", task >> 12);
        let file = if let Ok(file) = self.machine.open(root, name.as_bytes(), How::Write) {
            file
        } else {
            let active = self.read(b"active").expect("active generation");
            let active = std::str::from_utf8(&active).expect("generation name").trim();
            let log = jig_protocol_store::logs::turns(task).expect("turns log");
            let name = format!("generations/{active}/store/logs/{:016x}/{log:016x}", log >> 12);
            self.machine.open(root, name.as_bytes(), How::Write).expect("kept turns log")
        };
        self.machine.truncate(file, 0).expect("writable transcript");
        self.machine.sync(file);
        self.machine.close(file);
        self.machine.close(root);
    }
    /// Stable file bytes beneath one directory, for generation-isolation stories.
    pub(super) fn contents(&mut self, name: &[u8]) -> std::collections::BTreeMap<Vec<u8>, Vec<u8>> {
        let root = self.machine.reopen_root(0);
        let mut result = std::collections::BTreeMap::new();
        collect(&mut self.machine, root, name, &mut result);
        self.machine.close(root);
        result
    }
    pub(super) fn read(&mut self, name: &[u8]) -> Option<Vec<u8>> {
        let root = self.machine.reopen_root(0);
        let bytes = self.machine.open(root, name, How::ReadNoFollow).ok().map(|file| {
            let bytes = self.machine.read(file, 0, u32::MAX).expect("scenario file");
            self.machine.close(file);
            bytes
        });
        self.machine.close(root);
        bytes
    }
    /// Typed requests pass through the production host; fixture faults stay above it.
    pub fn request(&mut self, store: &mut Store, env: &Env<Limits>, request: Request, above: &mut Queue<Event>) {
        match request {
            Request::Open { owner, root, installation, purpose } => {
                assert_eq!(purpose, jig_protocol_store::Purpose::Serve, "serving fixture adoption");
                self.host.adopt(root.fd, 0, owner, installation).expect("one fixture adoption");
            }
            request @ (Request::Checkpoint { .. }
            | Request::HoldCheckpoint { .. }
            | Request::RemoveCheckpoint { .. }
            | Request::Rehearse { .. }
            | Request::Back { .. }
            | Request::Close { .. }
            | Request::Switch { .. }
            | Request::Commit { .. }
            | Request::Restore { .. }
            | Request::Load { .. }
            | Request::Read { .. }
            | Request::Get { .. }
            | Request::Transcript { .. }
            | Request::Output { .. }
            | Request::Secrets { .. }
            | Request::Job { .. }) => self.host.down(store, env, request, above),
        }
        self.drive(store, env, above);
    }
    fn fork_boundary(&mut self) -> Result<(), String> {
        let Some(from) = self.sweeping else { return Ok(()) };
        let cut = (from, self.operations);
        let Some(index) = self.sweep.iter().position(|selected| *selected == cut) else { return Ok(()) };
        self.sweep.remove(index);
        match skein_fork::split() {
            skein_fork::Split::Child => {
                self.sweep.clear();
                self.forked.clear();
                self.fork_child = Some(cut);
                self.cut = Some(self.operations);
            }
            skein_fork::Split::Parent(skein_fork::Exit::Code(0)) => self.forked.push(cut),
            skein_fork::Split::Parent(exit) => return Err(format!("forked disk cut {cut:?} failed: {exit:?}")),
        }
        Ok(())
    }

    pub(super) fn drive(&mut self, store: &mut Store, env: &Env<Limits>, above: &mut Queue<Event>) {
        let mut idle = false;
        for _ in 0..100_000 {
            if self.reached {
                return;
            }
            self.host.iterate(store, env, above);
            let mut submissions = Queue::with_capacity(QUEUE);
            while let Some(Submission { lane, mut submit }) = self.host.pop_submission() {
                let tag = u8::try_from(lane.index() + 1).expect("three lanes");
                submit.op = Token::tagged(tag, submit.op.raw()).expect("local operation");
                if let Op::Cancel { target } = &mut submit.kind {
                    *target = Token::tagged(tag, target.raw()).expect("local cancellation");
                }
                submissions.push(submit);
            }
            self.sim.submit(self.pid, &mut submissions);
            let mut calls = Queue::with_capacity(QUEUE);
            let mut answers = Queue::with_capacity(QUEUE);
            self.sim.calls(&mut calls);
            while let Some(call) = calls.pop() {
                if self.sweeping.is_some() {
                    self.fork_boundary().unwrap_or_else(|finding| panic!("{finding}"));
                }
                if self.cut == Some(self.operations) {
                    self.reached = true;
                    return;
                }
                if matches!(&call.ask, Ask::Write { .. } | Ask::Append { .. } | Ask::Sync { .. } | Ask::Rename { .. }) {
                    self.mutations.push(self.operations);
                }
                self.operations = self.operations.checked_add(1).expect("bounded scenario operations");
                skein_fake_machine::step(&mut self.machine, call, &mut answers);
            }
            self.sim.answer(&mut answers);
            let mut completions = Queue::with_capacity(QUEUE);
            self.sim.reap(self.pid, &mut completions);
            while let Some(mut complete) = completions.pop() {
                let lane = *Lane::ALL.get(usize::from(complete.op.tag()) - 1).expect("driver tag");
                complete.op = Token::new(complete.op.untagged());
                if let Op::Cancel { target } = &mut complete.kind {
                    *target = Token::new(target.untagged());
                }
                self.host.complete(lane, complete);
            }
            // A terminal can make a recovery snapshot ready without queuing
            // IO. Give the component its next fire before declaring it settled.
            if self.host.idle() && !self.host.work_pending(env.now) {
                if idle {
                    // A complete commit may ask for no operation after its last.
                    // Such a cut continues just as the single-cut path does.
                    if self.sweeping.is_some() {
                        self.fork_boundary().unwrap_or_else(|finding| panic!("{finding}"));
                    }
                    return;
                }
                idle = true;
            } else {
                idle = false;
            }
        }
        panic!("calm directory host settles");
    }
}
fn drivers(limits: &Limits, handle: skein_fake_machine::Opened, seed: u64) -> (Sim, Pid, Root, Drivers) {
    let mut sim = Sim::new(seed, Config::calm());
    let pid = sim.spawn_process();
    let fd = sim.root(pid, Handle::new(handle.raw()));
    let host = Drivers::new(limits, seed);
    (sim, pid, Root { token: Token::new(1), fd }, host)
}

fn collect(
    machine: &mut Machine,
    root: skein_fake_machine::Opened,
    name: &[u8],
    into: &mut std::collections::BTreeMap<Vec<u8>, Vec<u8>>,
) {
    let file = machine.open(root, name, How::ReadNoFollow).expect("generation path");
    if machine.stat(file).is == skein_fake_machine::Is::Directory {
        let entries = machine.list(file, 32, 8192).expect("bounded fixture directory");
        assert!(entries.len() < 32, "fixture fits one directory page");
        for (_, entry_name) in entries {
            let mut child = name.to_vec();
            child.push(b'/');
            child.extend_from_slice(&entry_name);
            collect(machine, root, &child, into);
        }
    } else {
        into.insert(name.to_vec(), machine.read(file, 0, u32::MAX).expect("generation bytes"));
    }
    machine.close(file);
}

pub(super) mod testing {
    use super::{Disk, Limits};
    use crate::KillFrom;

    pub fn fork_first_operation(limits: &Limits, from: KillFrom) -> (Result<(), String>, bool) {
        let mut disk = Disk::new(limits);
        disk.sweep = vec![(from, 0)];
        disk.sweeping = Some(from);
        let result = disk.fork_boundary();
        (result, disk.fork_child.is_some())
    }
}
