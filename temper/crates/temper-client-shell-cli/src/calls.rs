//! Calls hosted on the owner's loop, with no standard streams (temper/docs/design/client/ctl/mcp.md, 5 and 8).
use crate::{
    arguments::{self, Class},
    directory::{Directory, Identity},
    host::{self, CallStartup, Invocation, OneShot},
    limits,
    output::error_line,
};
use skein_io::kernel::{Complete, Done, Fd, Op, OpenHow, Routes, Submit};
use skein_lib::{Duration, Queue, Rng, Time, Token, Wall};
use skein_shell::Host;
use temper_client_tools::{
    jig::call::{Call, Parsed, Value as Argument, Values},
    root::CallStyle,
    table,
};

// The parent reserves this bit. Below it are the never-reused call number and
// the Routes sequence within that call; zero in the latter names its parent open.
const TAG: u64 = 1 << 63;
const OP_BITS: u32 = 24;
const OP_MASK: u64 = (1 << OP_BITS) - 1;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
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
    pub pin: Option<Pin>,
    pub wait_most: Option<Duration>,
}

/// The DIRECTORY check uses the same parent and leaf as a call, but sends nothing.
pub struct Check {
    pub parent: Fd,
    pub directory: Box<[u8]>,
    pub user: u32,
}

/// DIRECTORY's identity, without its credential. Address is the line without its newline.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Pin {
    pub address: Box<[u8]>,
    pub party: u64,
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
    Checked(Result<Pin, Value>),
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
    style: CallStyle,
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
    Opening { location: Check, work: Work, seed: u64, sent: bool },
    Checking { directory: Box<Directory>, result: Option<Result<Pin, Value>> },
    Call(Box<OneShot>),
    Ended(End),
}

enum Work {
    Check,
    Call { call: Call, json: bool, pin: Option<Pin>, wait_most: Option<Duration> },
}

impl Work {
    fn refuse(&self, why: &[u8]) -> End {
        let value = Value::refused(1, why);
        match self {
            Self::Check => End::Checked(Err(value)),
            Self::Call { .. } => End::Answer(value),
        }
    }
}

impl Calls {
    #[must_use]
    pub fn new(room: u32, seed: u64) -> Self {
        Self::with_call_style(room, seed, CallStyle::Shell)
    }

    #[must_use]
    pub fn with_call_style(room: u32, seed: u64, style: CallStyle) -> Self {
        let operations_per_call = host::operations(&limits::native().io);
        Self {
            room,
            operations_per_call,
            style,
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
        if self.full() {
            return Err(Full);
        }
        let Start { mut call, json, parent, directory, user, pin, wait_most } = start;
        let refused = arguments::reject_call_files(&call).err().or_else(|| usage(&call));
        let stage = if let Some(value) = refused {
            Stage::Ended(End::Answer(value))
        } else if arguments::class(&call) == Class::SettingsUpgrade {
            let host = OneShot::capture(
                Invocation { directory: None, parsed: Parsed::Call { call, json } },
                CallStartup { parent: None, file_parent: None, user, seed: self.rng.next_u64() },
                None,
                None,
                self.style,
            );
            Stage::Call(Box::new(host))
        } else {
            if let Some(most) = wait_most {
                temper_client_tools::limits::cut_wait(&mut call, most);
            }
            self.open(Check { parent, directory, user }, Work::Call { call, json, pin, wait_most })
        };
        Ok(self.admit(stage))
    }

    /// Check DIRECTORY without locking it or connecting. The end is `End::Checked` unless cancelled.
    pub fn check(&mut self, location: Check) -> Result<Number, Full> {
        if self.full() {
            return Err(Full);
        }
        let stage = self.open(location, Work::Check);
        Ok(self.admit(stage))
    }

    fn full(&self) -> bool {
        self.running.len() == skein_lib::usize_of(self.room)
    }

    fn open(&mut self, location: Check, work: Work) -> Stage {
        Stage::Opening { location, work, seed: self.rng.next_u64(), sent: false }
    }

    fn admit(&mut self, stage: Stage) -> Number {
        assert!(self.next < (TAG >> OP_BITS), "call numbers");
        let number = Number(self.next);
        self.next += 1;
        self.running.push(Running { number, cancelled: false, stage, routes: Routes::new(self.operations_per_call) });
        number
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
        call.complete(complete, self.style);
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
                Stage::Checking { directory, .. } => directory.pending(now),
                Stage::Call(host) => host.work_pending(now),
                Stage::Ended(_) => true,
            })
    }
    #[must_use]
    pub fn next_mechanism_deadline(&self) -> Option<Time> {
        self.running
            .iter()
            .filter_map(|call| match &call.stage {
                Stage::Checking { directory, .. } => directory.deadline(),
                Stage::Call(host) => host.next_mechanism_deadline(),
                Stage::Opening { .. } | Stage::Ended(_) => None,
            })
            .min()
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
            Stage::Opening { .. } | Stage::Checking { .. } | Stage::Ended(_) => None,
        }
    }
    fn cancel(&mut self) {
        self.cancelled = true;
        match &mut self.stage {
            Stage::Call(host) => host.cancel(),
            Stage::Checking { directory, .. } => directory.close(),
            Stage::Opening { sent: false, .. } => self.stage = Stage::Ended(End::Cancelled),
            Stage::Opening { sent: true, .. } | Stage::Ended(_) => {}
        }
    }
    fn complete(&mut self, complete: Complete, style: CallStyle) {
        if complete.op.raw() == 0 {
            let Stage::Opening { location, work, seed, sent: true } =
                core::mem::replace(&mut self.stage, Stage::Ended(End::Cancelled))
            else {
                unreachable!("only a parent open uses operation zero");
            };
            self.stage = match complete.result {
                Ok(Done::Fd(parent)) => work.start(location, parent, seed, style),
                Err(error) => Stage::Ended(work.refuse(format!("DIRECTORY parent: {error:?}").as_bytes())),
                Ok(_) => unreachable!("a parent open returns a descriptor"),
            };
            if self.cancelled {
                self.cancel();
            }
        } else {
            match &mut self.stage {
                Stage::Checking { directory, .. } => {
                    let complete = self.routes.complete(complete, &directory.submissions);
                    directory.complete(complete);
                }
                Stage::Call(host) => {
                    let complete = self.routes.complete(complete, host.submissions());
                    host.completions().push(complete);
                }
                Stage::Opening { .. } | Stage::Ended(_) => unreachable!("only live work submits operations"),
            }
        }
    }
    fn iterate(&mut self, now: Time, wall: Wall, routed: &mut Queue<Submit>, out: &mut Queue<Submit>) {
        match &mut self.stage {
            Stage::Opening { location, sent, .. } => {
                if !*sent {
                    out.push(Submit {
                        op: self.number.tagged(Token::new(0)),
                        kind: Op::Open {
                            root: location.parent,
                            path: Box::from(&b"."[..]),
                            how: OpenHow::DirectoryNoFollow,
                        },
                    });
                    *sent = true;
                }
            }
            Stage::Checking { directory, result } => {
                directory.progress(now);
                if let Some(error) = directory.error.take() {
                    *result = Some(Err(Value::refused(1, &error)));
                } else if result.is_none() && !self.cancelled && directory.ready() {
                    let address = directory.address.take().expect("checked address");
                    let party = directory.party.expect("checked party");
                    *result = Some(Ok(Pin { address, party }));
                    directory.close();
                }
                self.routes.publish(&mut directory.submissions, routed);
                if directory.is_empty() && self.routes.is_empty() {
                    self.stage = Stage::Ended(if self.cancelled {
                        End::Cancelled
                    } else {
                        End::Checked(result.take().expect("directory check result"))
                    });
                }
            }
            Stage::Call(host) => {
                host.iterate(now, wall);
                self.routes.publish(host.submissions(), routed);
                if host.is_empty() && self.routes.is_empty() {
                    self.stage =
                        Stage::Ended(if self.cancelled { End::Cancelled } else { End::Answer(host.take_value()) });
                }
            }
            Stage::Ended(_) => {}
        }
        while let Some(mut submit) = routed.pop() {
            submit.op = self.number.tagged(submit.op);
            if let Op::Cancel { target } = &mut submit.kind {
                *target = self.number.tagged(*target);
            }
            out.push(submit);
        }
    }
}

impl Work {
    fn start(self, location: Check, parent: Fd, seed: u64, style: CallStyle) -> Stage {
        let Check { directory, user, .. } = location;
        match self {
            Self::Check => {
                let mut directory = Directory::new(
                    CallStartup { parent: Some(parent), file_parent: None, user, seed },
                    directory,
                    Class::Read,
                    Vec::new(),
                    limits::ADDRESS,
                    false,
                );
                directory.require_identity(Identity::Check);
                Stage::Checking { directory: Box::new(directory), result: None }
            }
            Self::Call { call, json, pin, wait_most } => {
                let parsed = Parsed::Call { call, json };
                let host = OneShot::capture(
                    Invocation { directory: Some(directory), parsed },
                    CallStartup { parent: Some(parent), file_parent: None, user, seed },
                    pin,
                    wait_most,
                    style,
                );
                Stage::Call(Box::new(host))
            }
        }
    }
}

impl Value {
    pub(crate) fn refused(status: u8, why: &[u8]) -> Self {
        Self { status, stdout: Box::new([]), stderr: error_line(why) }
    }
}

fn usage(call: &Call) -> Option<Value> {
    let row = table::TOOLS[usize::from(call.tool)];
    let external = !matches!(
        arguments::class(call),
        Class::Read | Class::Wait | Class::Act | Class::Pending | Class::SettingsUpgrade
    ) || call.values.iter().flatten().any(|values| {
        let values = match values {
            Values::One(value) => core::slice::from_ref(value),
            Values::Many(values) => values,
        };
        values.iter().any(|value| matches!(value, Argument::File(_) | Argument::Stdin))
    });
    external.then(|| Value::refused(1, &[row.name, b" requires the shell; temper ctl help ", row.name].concat()))
}
