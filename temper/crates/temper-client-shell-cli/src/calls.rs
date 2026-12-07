//! Calls hosted on the owner's loop, with no standard streams (temper/docs/design/client/ctl/mcp.md, 5 and 8).
use crate::{
    arguments::{self, Class},
    host::{self, Invocation, OneShot},
    limits,
    output::error_line,
};
use skein_io::kernel::{Complete, Done, Fd, Op, OpenHow, Routes, Submit};
use skein_lib::{Queue, Rng, Time, Token, Wall};
use skein_shell::Host;
use temper_client_tools::{
    jig::call::{Call, Parsed, Value as Argument, Values},
    table,
};

// The parent reserves this bit. Below it are the never-reused call number and
// the Routes sequence within that call; zero in the latter names its parent open.
const TAG: u64 = 1 << 63;
const OP_BITS: u32 = 24;
const OP_MASK: u64 = (1 << OP_BITS) - 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Number(u64);
impl Number {
    fn tagged(self, op: Token) -> Token {
        assert!(op.raw() <= OP_MASK, "call operation number");
        Token::new(TAG | (self.0 << OP_BITS) | op.raw())
    }
}

/// Inputs to a call. `call` must have been checked against the tools' table,
/// including temper's application checks. The host keeps `parent` open while
/// this part makes a separate open of it for each call. `directory` is the leaf.
pub struct Start {
    pub call: Call,
    pub json: bool,
    pub parent: Fd,
    pub directory: Box<[u8]>,
    pub user: u32,
}

#[derive(Debug, Eq, PartialEq)]
pub struct Value {
    pub status: u8,
    pub stdout: Box<[u8]>,
    pub stderr: Box<[u8]>,
}

#[derive(Debug, Eq, PartialEq)]
pub enum End {
    Answer(Value),
    Cancelled,
}

#[derive(Debug, Eq, PartialEq)]
pub struct Full;

/// A part of a skein host. The owner routes its completions here before
/// `iterate`, and takes its submissions to the shared kernel. No loop, clock,
/// descriptor of the owner's, or kernel is driven by this part.
pub struct Calls {
    room: u32,
    operations_per_call: u32,
    rng: Rng,
    next: u64,
    running: Vec<Running>,
    submissions: Queue<Submit>,
    routed: Queue<Submit>,
}

struct Running {
    number: Number,
    cancelled: bool,
    stage: Stage,
    routes: Routes,
}

enum Stage {
    Opening { start: Start, seed: u64, sent: bool },
    Call(Box<OneShot>),
    Ended(End),
}

impl Calls {
    #[must_use]
    pub fn new(room: u32, seed: u64) -> Self {
        let operations_per_call = host::operations(&limits::native().io);
        Self {
            room,
            operations_per_call,
            rng: Rng::new(seed),
            next: 1,
            running: Vec::new(),
            submissions: Queue::uncapped(),
            routed: Queue::with_capacity(operations_per_call),
        }
    }

    /// Admit a call, or refuse for lack of a slot. Usage refusals are answers
    /// with status 1, delivered without opening anything.
    pub fn start(&mut self, start: Start) -> Result<Number, Full> {
        if self.running.len() == skein_lib::usize_of(self.room) {
            return Err(Full);
        }
        assert!(self.next < (TAG >> OP_BITS), "call numbers");
        let number = Number(self.next);
        self.next += 1;
        let stage = match usage(&start.call) {
            Some(why) => Stage::Ended(End::Answer(refused(&why))),
            None => Stage::Opening { start, seed: self.rng.next_u64(), sent: false },
        };
        self.running.push(Running { number, cancelled: false, stage, routes: Routes::new(self.operations_per_call) });
        Ok(number)
    }

    /// Cut a call. Its slot and terminal event wait for its outstanding
    /// operations and closes. A cut before the terminal is taken wins a race
    /// with an answer; an unknown number has no effect.
    pub fn cancel(&mut self, number: Number) {
        if let Some(call) = self.running.iter_mut().find(|call| call.number == number) {
            call.cancel();
        }
    }

    /// Cancel each active call and suppress queued answers, e.g. at stdin's end.
    pub fn cancel_all(&mut self) {
        for call in &mut self.running {
            call.cancel();
        }
    }

    /// The call owning a tagged kernel record. The enclosing host reserves bit 63.
    #[must_use]
    pub const fn owner(op: Token) -> Option<Number> {
        if op.raw() & TAG == 0 { None } else { Some(Number((op.raw() & !TAG) >> OP_BITS)) }
    }
    pub fn complete(&mut self, mut complete: Complete) {
        let number = Self::owner(complete.op).expect("completion belongs to Calls");
        let call = self.running.iter_mut().find(|call| call.number == number).expect("live operation owner");
        complete.op = Token::new(complete.op.raw() & OP_MASK);
        if let Op::Cancel { target } = &mut complete.kind {
            assert_eq!(Self::owner(*target), Some(number), "cancel stays in its own call");
            *target = Token::new(target.raw() & OP_MASK);
        }
        call.complete(complete);
    }

    pub fn iterate(&mut self, now: Time, wall: Wall) {
        for call in &mut self.running {
            call.iterate(now, wall, &mut self.routed, &mut self.submissions);
        }
    }
    pub fn submissions(&mut self) -> &mut Queue<Submit> {
        &mut self.submissions
    }
    /// Take one settled call's end and release its slot.
    pub fn next_end(&mut self) -> Option<(Number, End)> {
        let index = self.running.iter().position(|call| matches!(call.stage, Stage::Ended(_)))?;
        let call = self.running.remove(index);
        assert!(call.routes.is_empty(), "the ended call has no operations left");
        let Stage::Ended(end) = call.stage else { unreachable!("call has ended") };
        Some((call.number, if call.cancelled { End::Cancelled } else { end }))
    }
    #[must_use]
    pub fn work_pending(&self, now: Time) -> bool {
        !self.submissions.is_empty()
            || self.running.iter().any(|call| match &call.stage {
                Stage::Opening { sent, .. } => !sent,
                Stage::Call(host) => host.work_pending(now),
                Stage::Ended(_) => true,
            })
    }
    #[must_use]
    pub fn next_mechanism_deadline(&self) -> Option<Time> {
        self.running.iter().filter_map(Running::host).filter_map(Host::next_mechanism_deadline).min()
    }
    #[must_use]
    pub fn next_policy_deadline(&self) -> Option<Time> {
        self.running.iter().filter_map(Running::host).filter_map(Host::next_policy_deadline).min()
    }
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.running.is_empty() && self.submissions.is_empty()
    }
    #[must_use]
    pub fn operations(&self) -> u32 {
        self.operations_per_call.checked_mul(self.room).expect("operation limit")
    }
}

impl Running {
    fn host(&self) -> Option<&OneShot> {
        match &self.stage {
            Stage::Call(host) => Some(host),
            Stage::Opening { .. } | Stage::Ended(_) => None,
        }
    }
    fn cancel(&mut self) {
        self.cancelled = true;
        match &mut self.stage {
            Stage::Call(host) => host.cancel(),
            Stage::Opening { sent: false, .. } => self.stage = Stage::Ended(End::Cancelled),
            Stage::Opening { sent: true, .. } | Stage::Ended(_) => {}
        }
    }
    fn complete(&mut self, complete: Complete) {
        if complete.op.raw() == 0 {
            let Stage::Opening { start, seed, sent: true } =
                core::mem::replace(&mut self.stage, Stage::Ended(End::Cancelled))
            else {
                unreachable!("only a parent open uses operation zero");
            };
            self.stage = match complete.result {
                Ok(Done::Fd(parent)) => {
                    let parsed = Parsed::Call { call: start.call, json: start.json };
                    let mut host = OneShot::capture(
                        Invocation { directory: Some(start.directory), parsed },
                        parent,
                        start.user,
                        seed,
                    );
                    if self.cancelled {
                        host.cancel();
                    }
                    Stage::Call(Box::new(host))
                }
                Err(error) => Stage::Ended(End::Answer(refused(format!("DIRECTORY parent: {error:?}").as_bytes()))),
                Ok(_) => unreachable!("a parent open returns a descriptor"),
            };
        } else {
            let Stage::Call(host) = &mut self.stage else { unreachable!("only live calls submit operations") };
            let complete = self.routes.complete(complete, host.submissions());
            host.completions().push(complete);
        }
    }
    fn iterate(&mut self, now: Time, wall: Wall, routed: &mut Queue<Submit>, out: &mut Queue<Submit>) {
        match &mut self.stage {
            Stage::Opening { start, sent, .. } => {
                if !*sent {
                    out.push(Submit {
                        op: self.number.tagged(Token::new(0)),
                        kind: Op::Open {
                            root: start.parent,
                            path: Box::from(&b"."[..]),
                            how: OpenHow::DirectoryNoFollow,
                        },
                    });
                    *sent = true;
                }
            }
            Stage::Call(host) => {
                host.iterate(now, wall);
                self.routes.publish(host.submissions(), routed);
                while let Some(mut submit) = routed.pop() {
                    submit.op = self.number.tagged(submit.op);
                    if let Op::Cancel { target } = &mut submit.kind {
                        *target = self.number.tagged(*target);
                    }
                    out.push(submit);
                }
                if host.is_empty() && self.routes.is_empty() {
                    self.stage =
                        Stage::Ended(if self.cancelled { End::Cancelled } else { End::Answer(host.take_value()) });
                }
            }
            Stage::Ended(_) => {}
        }
    }
}

fn refused(why: &[u8]) -> Value {
    Value { status: 1, stdout: Box::new([]), stderr: error_line(why) }
}

fn usage(call: &Call) -> Option<Vec<u8>> {
    let row = table::TOOLS[usize::from(call.tool)];
    let external = !matches!(arguments::class(call), Class::Read | Class::Wait | Class::Act)
        || matches!(call.tool, table::CHARTER_COPY_AT | table::WAY_COPY_AT)
        || temper_client_tools::chat_files::paths(call).is_some()
        || temper_client_tools::chat_files::destination(call).is_some()
        || call.values.iter().flatten().any(|values| {
            let values = match values {
                Values::One(value) => core::slice::from_ref(value),
                Values::Many(values) => values,
            };
            values.iter().any(|value| matches!(value, Argument::File(_) | Argument::Stdin))
        });
    external.then(|| [row.name, b" requires the shell; temper ctl help ", row.name].concat())
}
