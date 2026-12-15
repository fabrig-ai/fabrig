use super::{Frame, USER};
use crate::calls::{Calls, Check, End, Number, Start};
use skein_io::kernel::{Fd, Op, Submit};
use skein_lib::{Time, Wall};
use temper_client_tools::jig::call::Source;

pub const PARENT: Fd = Fd::new(50);
pub(super) const FDS_PER_CALL: i32 = 1_000;

pub fn start(bytes: &[u8], json: bool) -> Start {
    let (call, _) = crate::arguments::decode_call(bytes, Source::Stdin).expect("decoded fixture call");
    let Check { parent, directory, user } = location();
    Start { call, json, parent, directory, user, pin: None, wait_most: None }
}

pub fn location() -> Check {
    Check { parent: PARENT, directory: b"directory".as_slice().into(), user: USER }
}

impl Frame {
    /// A port of the same fake kernel and engine, with this call's own descriptor range.
    pub fn value_port(mut self, port: i32) -> Self {
        self.descriptor_base = port * FDS_PER_CALL;
        self.next_socket += self.descriptor_base;
        self.deliver = Some(());
        self
    }

    pub fn value_story(calls: &mut Calls, ports: &mut [(Number, Self)], now: Time) -> Vec<(Number, End)> {
        let mut ends = Vec::new();
        for _ in 0..2000 {
            for (number, port) in &mut *ports {
                port.now = now;
                port.reap_held();
                while let Some(complete) = port.ready.pop() {
                    assert_eq!(Calls::owner(complete.op), Some(*number), "completion belongs to its issuing call");
                    calls.complete(complete);
                }
            }
            calls.iterate(now, Wall::EPOCH);
            while let Some(submit) = calls.submissions().pop() {
                let number = Calls::owner(submit.op).expect("a call's operation");
                let (_, port) = ports.iter_mut().find(|(owner, _)| *owner == number).expect("a call's kernel port");
                port.check_value_operation(number, &submit);
                port.submit(submit);
            }
            while let Some((number, end)) = calls.next_end() {
                if let Some((_, port)) = ports.iter().find(|(owner, _)| *owner == number) {
                    assert!(port.held.is_empty() && port.ready.is_empty(), "terminal with a kernel operation left");
                    assert!(port.sockets.values().all(|socket| socket.closed), "terminal with a socket open");
                }
                ends.push((number, end));
            }
            if ports.iter().all(|(_, port)| port.ready.is_empty()) && !calls.work_pending(now) {
                return ends;
            }
        }
        panic!("hosted calls did not settle");
    }

    pub(super) fn check_value_operation(&self, number: Number, submit: &Submit) {
        let owned = |fd: Fd| {
            assert!(
                (self.descriptor_base..self.descriptor_base + FDS_PER_CALL).contains(&fd.raw()),
                "call {number:?} used descriptor {fd:?} outside its port"
            );
        };
        match &submit.kind {
            Op::Open { root, .. } if *root == PARENT => {}
            Op::Open { root, .. } => owned(*root),
            Op::Close { fd }
            | Op::Connect { fd, .. }
            | Op::Recv { fd, .. }
            | Op::Send { fd, .. }
            | Op::Shutdown { fd }
            | Op::Read { fd, .. }
            | Op::Write { fd, .. }
            | Op::Sync { fd }
            | Op::Lock { fd }
            | Op::Stat { fd } => owned(*fd),
            Op::Rename { from_dir, to_dir, .. } => {
                owned(*from_dir);
                owned(*to_dir);
            }
            Op::Remove { dir, .. } => owned(*dir),
            Op::Socket { .. } => {}
            Op::Cancel { target } => assert_eq!(Calls::owner(*target), Some(number), "cancel stays in the call"),
            Op::PipeRead { .. } | Op::PipeWrite { .. } | Op::ReadSignal { .. } => {
                panic!("a call value has no process streams or signal subscription");
            }
            Op::Bind { .. }
            | Op::Listen { .. }
            | Op::Accept { .. }
            | Op::Append { .. }
            | Op::Truncate { .. }
            | Op::HardLink { .. }
            | Op::ReadLink { .. }
            | Op::MakeDirectory { .. }
            | Op::List { .. }
            | Op::Spawn { .. }
            | Op::Wait { .. }
            | Op::ReapWithUsage { .. }
            | Op::Signal { .. }
            | Op::Usage
            | Op::Window { .. } => panic!("unexpected call value operation"),
        }
    }

    pub fn stream_used_token(&self) -> bool {
        let socket = self.sockets.get(&self.stream.expect("opened stream")).expect("stream socket");
        let request = std::str::from_utf8(&socket.request).expect("stream request head");
        let Some(bearer) = request.lines().find_map(|line| line.strip_prefix("Authorization: Bearer ")) else {
            return false;
        };
        skein_lib::base64::decode(skein_lib::base64::Alphabet::Url, bearer.as_bytes(), 40)
            .is_ok_and(|bytes| bytes.as_ref() == self.token)
    }

    pub fn hold_store_after(&mut self, writes: u32) {
        self.hold_store_after = Some(writes);
    }
    pub fn allow_store(&mut self) {
        self.hold_stores = None;
    }
    pub fn store_in_flight(&self) -> bool {
        self.held.iter().any(|submit| matches!(submit.kind, Op::Sync { .. }))
    }
    pub fn next_task(&mut self) {
        self.deliver_task(true);
    }
    pub fn answer_replay(&mut self) {
        self.reply_to_restored();
        self.allow_store();
    }
    pub fn answer_acts(&mut self) {
        self.answer_kept = Some(());
        self.complete_acts = true;
    }
}
