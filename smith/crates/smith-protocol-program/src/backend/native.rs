//! Native whole-file observations (domain/tools.md, 10; protocol/programs-claude-code.md, 1.4).
//! Keeps one bounded load, separately owned from private startup files. Whole
//! reads hold Allow; allowed writes and edits hold their result. Failed loads
//! teach nothing. Closing or dropping a prompt still waits for a submitted
//! load's terminal; neither reports its observation.

use super::Complete;
use super::Owner;
use super::{Backend, Below, State, policy};
use crate::mcp::{self, json};
use alloc::boxed::Box;
use skein_io::{digest, file};
use skein_lib::{Env, Queue, Time, Token};
use smith_domain::tools::{Place, Version};
use smith_protocol_llm::{self as protocol, ToDomain};

pub(super) enum After {
    Allow { call: mcp::CallId, input: Box<[u8]> },
    Result(ToDomain),
    Discard,
    Stopped,
}

pub(super) struct Snapshot {
    owner: Token,
    place: Place,
    after: After,
    submitted: bool,
    deadline: Time,
}

impl Backend {
    pub(super) fn native_permission(
        &mut self,
        index: u32,
        name: &[u8],
        input: &[u8],
        call: mcp::CallId,
        updated_input: Box<[u8]>,
        below: &mut Queue<Below>,
    ) {
        let place = policy::place(input, &self.mounts, self.settings.path_bytes);
        if let Some(place) = place {
            match policy::Builtin::named(name) {
                Some(policy::Builtin::Read) if whole(input) => {
                    let entry = self.ledger.get_mut(index).expect("permitted call");
                    let owner = entry.owner.expect("completed call");
                    entry.rpc = Some(call);
                    self.begin_snapshot(owner, place, After::Allow { call, input: updated_input });
                    return;
                }
                Some(policy::Builtin::Write | policy::Builtin::Edit) => {
                    let id = self.ledger.get(index).expect("permitted call").id.clone();
                    self.native_writes.insert(id, place).expect("allowed calls fit the ledger");
                }
                Some(policy::Builtin::Read | policy::Builtin::Glob | policy::Builtin::Grep | policy::Builtin::Bash)
                | None => {}
            }
        }
        self.startup.server_mut().expect("permission server").verdict(
            call,
            mcp::Verdict::Allow { updated_input },
            below,
        );
    }

    pub(super) fn begin_snapshot(&mut self, owner: Token, place: Place, after: After) {
        assert!(self.native.is_none(), "one native snapshot at a time");
        let deadline = match self.current.request() {
            Some(Complete { deadlines, .. }) => deadlines.whole,
            None => {
                unreachable!("snapshot belongs to an allowed completion")
            }
        };
        self.native = Some(Snapshot { owner, place, after, submitted: false, deadline });
    }

    pub(super) fn cancel_native(&mut self) {
        if let Some(snapshot) = &mut self.native {
            snapshot.after = After::Stopped;
        }
    }

    pub(super) fn drop_native_prompt(&mut self, call: mcp::CallId, up: &mut Queue<ToDomain>, below: &mut Queue<Below>) {
        let Some(snapshot) = &mut self.native else {
            return;
        };
        match &snapshot.after {
            After::Allow { call: pending, .. } if *pending == call => {
                if snapshot.submitted {
                    snapshot.after = After::Discard;
                } else {
                    self.native = None;
                    self.resume_after_native(up, below);
                }
            }
            After::Allow { .. } | After::Result(_) | After::Discard | After::Stopped => {}
        }
    }

    pub(super) fn load_native(&mut self, below: &mut Queue<Below>) {
        let owner = self.token(Owner::Native);
        if let Some(snapshot) = &mut self.native {
            if snapshot.submitted {
                return;
            }
            snapshot.submitted = true;
            let path = if snapshot.place.path.is_empty() { b".".as_slice() } else { &snapshot.place.path };
            below.push(Below::File {
                request: file::Request::Load {
                    owner,
                    root: snapshot.place.root,
                    path: path.into(),
                    max: self.settings.translation.stated.file_bytes,
                    no_follow: false,
                },
                deadline: snapshot.deadline,
            });
        }
    }

    pub(super) fn native_event(
        &mut self,
        env: &Env<protocol::ComponentLimits>,
        event: file::Event,
        up: &mut Queue<ToDomain>,
        below: &mut Queue<Below>,
    ) {
        let snapshot = match &self.native {
            Some(snapshot) if snapshot.submitted => self.native.take().expect("one submitted native file terminal"),
            Some(_) | None => {
                self.unasked(env, up, below);
                return;
            }
        };
        if self.startup.phase() == State::Ending || self.stopping.waiting() {
            return;
        }
        match &snapshot.after {
            After::Stopped => return,
            After::Discard => {
                self.resume_after_native(up, below);
                return;
            }
            After::Allow { .. } | After::Result(_) => {}
        }
        match event {
            file::Event::Loaded { bytes, .. } => up.push(ToDomain::ReadVersion {
                owner: snapshot.owner,
                place: snapshot.place,
                version: Version::new(digest::digest(&bytes).0),
            }),
            file::Event::Locked { .. }
            | file::Event::Busy { .. }
            | file::Event::Made { .. }
            | file::Event::Opened { .. }
            | file::Event::Refused { .. }
            | file::Event::Scanned { .. }
            | file::Event::Stored { .. }
            | file::Event::Conflict { .. }
            | file::Event::TooLarge { .. }
            | file::Event::Stated { .. }
            | file::Event::Written { .. }
            | file::Event::Read { .. }
            | file::Event::Cut { .. }
            | file::Event::Synced { .. }
            | file::Event::Closed { .. }
            | file::Event::Linked { .. }
            | file::Event::Renamed { .. }
            | file::Event::Removed { .. }
            | file::Event::Listed { .. }
            | file::Event::Failed { .. }
            | file::Event::Cancelled { .. } => {}
        }
        match snapshot.after {
            After::Allow { call, input } => {
                for entry in self.ledger.iter_mut() {
                    if entry.rpc == Some(call) {
                        entry.rpc = None;
                        break;
                    }
                }
                self.startup.server_mut().expect("snapshot permission server").verdict(
                    call,
                    mcp::Verdict::Allow { updated_input: input },
                    below,
                );
            }
            After::Result(result) => up.push(result),
            After::Discard | After::Stopped => unreachable!("checked snapshot terminal"),
        }
        self.resume_after_native(up, below);
    }

    fn resume_after_native(&mut self, up: &mut Queue<ToDomain>, below: &mut Queue<Below>) {
        self.flush_builtins(up);
        self.match_calls(below);
    }
}

fn whole(input: &[u8]) -> bool {
    match json::collect(input) {
        Some(document) => {
            json::field(&document, 0, b"offset").is_none() && json::field(&document, 0, b"limit").is_none()
        }
        None => false,
    }
}
