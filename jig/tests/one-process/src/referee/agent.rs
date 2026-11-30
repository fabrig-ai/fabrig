//! The worker's actual agent pipe bytes, decoded independently of its root.
//! Agent ACKs attest hub retention, not engine durability (domain/hosts/hub.md, 4).
use jig_channel_kit::world::store::Store;
use jig_conformance::referee::Observed;
use jig_domain_core::{CoreKey, CoreRecord, Key, Record};
use jig_test_domain as root;
use skein_io::kernel::{Complete, Done, Op};
use skein_lib::Reader;
use smith_channel::Record as _;
use std::{cell::Cell, collections::BTreeMap, rc::Rc};

const CHAT: u64 = 1;

/// The single chat's first durable claim names its conversation (jig/docs/design/protocol/channel/README.md, 6).
#[derive(Clone, Copy)]
pub(crate) struct Claim {
    first: u64,
    identity: [u8; 16],
}

impl Claim {
    fn new(store: &Store, first: u64) -> Self {
        let key = root::Key::Core(Key::Core(CoreKey::Deployment));
        let Some(root::Record::Core(Record::Core(CoreRecord::Deployment(deployment)))) = store.rows.get(&key) else {
            panic!("a durable claim needs the deployment record");
        };
        let mut names = [0; 32];
        names[..16].copy_from_slice(&deployment.id);
        names[16..24].copy_from_slice(&CHAT.to_be_bytes());
        names[24..].copy_from_slice(&first.to_be_bytes());
        let identity = skein_lib::sha256::digest(&names)[..16].try_into().expect("identity length");
        Self { first, identity }
    }

    pub(super) fn restored(store: &Store) -> Option<Self> {
        let key = root::Key::Core(Key::Core(CoreKey::RunProof(CHAT)));
        let root::Record::Core(Record::Core(CoreRecord::RunProof(proof))) = store.rows.get(&key)? else { return None };
        Some(Self::new(store, proof.conversation))
    }
}

pub(super) enum Frame {
    Start { attempt: u64, identity: Option<[u8; 16]>, resumed: bool, budget: u64 },
    Turn { attempt: u64, turn: smith_channel::Turn },
    Parked { attempt: u64 },
    Finished { attempt: u64, result: Box<[u8]> },
}

#[derive(Default)]
pub(crate) struct Wire {
    pipes: BTreeMap<i32, (bool, Vec<u8>)>,
    attempt: u64,
    pub events: Vec<Observed>,
    pub(super) chat_claim: Rc<Cell<Option<Claim>>>,
    pub(super) park_frames: Option<Vec<Frame>>,
    pub answers: Vec<smith_channel::RunResult>,
    pub mode: Option<smith_charter::Mode>,
}
impl Wire {
    pub(crate) fn for_park() -> Self {
        Self { park_frames: Some(Vec::new()), ..Self::default() }
    }

    pub(crate) fn committed<'a>(&self, store: &Store, mut writes: impl Iterator<Item = &'a root::Write>) {
        if self.park_frames.is_some() || self.chat_claim.get().is_some() {
            return;
        }
        // A reservation has no proof; only a committed claim can name the chat.
        if let Some(first) = writes.find_map(|write| match write {
            root::Write::Save(root::Record::Core(Record::Core(CoreRecord::RunProof(proof)))) if proof.task == CHAT => {
                Some(proof.attempt)
            }
            _ => None,
        }) {
            self.chat_claim.set(Some(Claim::new(store, first)));
        }
    }

    pub fn complete(&mut self, complete: &Complete) {
        match (&complete.kind, &complete.result) {
            (Op::Spawn { spawn }, Ok(Done::Spawned { .. })) => {
                for pipe in spawn.pipes.iter().filter(|pipe| pipe.child < 2) {
                    self.pipes.insert(pipe.parent.expect("real agent pipe").raw(), (pipe.child == 0, Vec::new()));
                }
            }
            (Op::Write { fd, bytes, from, .. } | Op::PipeWrite { fd, bytes, from }, Ok(Done::Count(count))) => {
                self.bytes(fd.raw(), &bytes[*from as usize..(*from + *count) as usize]);
            }
            (Op::Read { fd, buf, .. } | Op::PipeRead { fd, buf }, Ok(Done::Count(count))) => {
                self.bytes(fd.raw(), &buf[..*count as usize]);
            }
            (Op::Close { fd }, _) => {
                self.pipes.remove(&fd.raw());
            }
            _ => {}
        }
    }
    fn bytes(&mut self, fd: i32, bytes: &[u8]) {
        let Some((down, buffer)) = self.pipes.get_mut(&fd) else { return };
        buffer.extend_from_slice(bytes);
        let mut frames = Vec::new();
        while buffer.len() >= 8 {
            let kind = u16::from_be_bytes(buffer[..2].try_into().expect("frame kind"));
            assert_eq!(&buffer[2..4], &[0, 0], "agent frame flags");
            let length = u32::from_be_bytes(buffer[4..8].try_into().expect("frame length")) as usize;
            if buffer.len() < 8 + length {
                break;
            }
            frames.push((*down, kind, buffer[8..8 + length].to_vec()));
            buffer.drain(..8 + length);
        }
        for (down, kind, body) in frames {
            self.frame(down, kind, &body);
        }
    }
    fn frame(&mut self, down: bool, kind: u16, bytes: &[u8]) {
        let limits = crate::fixtures::agent_limits();
        if down && kind == 0x0100 {
            let start = smith_channel::Start::decode(&limits, &mut Reader::new(bytes)).expect("agent Start bytes");
            let charter = smith_charter::Charter::decode(&smith_charter::CEILINGS, &mut Reader::new(&start.charter))
                .expect("agent charter bytes");
            self.mode = Some(charter.mode.clone());
            self.attempt = start.activation;
            if let Some(frames) = &mut self.park_frames {
                frames.push(Frame::Start {
                    attempt: start.activation,
                    identity: start.identity,
                    resumed: !start.transcript.is_empty(),
                    budget: charter.budget.spend,
                });
                return;
            }
            let claim = self.chat_claim.get().expect("agent Start follows the chat's first durable claim");
            assert_eq!(start.identity, Some(claim.identity), "logical chat identity");
            self.events.push(Observed::Assigned {
                task: CHAT,
                attempt: self.attempt,
                conversation: claim.first,
                resumed: !start.transcript.is_empty(),
                budget: charter.budget.spend,
                // These byte-level scenarios use fixed first-start settings.
                settings: 1,
            });
        } else if !down && kind == 0x0110 {
            let answer = smith_channel::Answer::decode(&limits, &mut Reader::new(bytes)).expect("agent Answer bytes");
            if let Some(frames) = &mut self.park_frames {
                match &answer.result {
                    smith_channel::RunResult::Parked => frames.push(Frame::Parked { attempt: self.attempt }),
                    smith_channel::RunResult::Accepted(accepted) => {
                        frames.push(Frame::Finished { attempt: self.attempt, result: accepted.result.clone() });
                    }
                    smith_channel::RunResult::Failed(_) | smith_channel::RunResult::Refused(_) => {}
                }
            }
            self.answers.push(answer.result);
        } else if !down && kind == 0x0109 {
            let turn = smith_channel::Turn::decode(&limits, &mut Reader::new(bytes)).expect("agent Turn bytes");
            if let Some(frames) = &mut self.park_frames {
                frames.push(Frame::Turn { attempt: self.attempt, turn });
            } else {
                self.events.push(Observed::Completion { task: CHAT, attempt: self.attempt, cumulative: turn.spent });
            }
        }
    }
}
