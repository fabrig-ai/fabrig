//! The playground's start and recovery read (temper/docs/design/client/ctl/areas-forges.md, 1).
use crate::{
    jig::{
        self,
        render::{self, Text},
        runner::{Called, Out},
    },
    root::Limits,
};
use alloc::boxed::Box;
use jig_client::{Client, Event, Handle, Key, Link, Outcome, Readout, contract as c};
use skein_json::writer::Encoder;
use skein_lib::{Env, List, Queue, Time};
use temper_client_domain_forge::forge::{
    family,
    playground::{self as demo, PlaygroundState, StartAnswer, StartFailure},
    wire_limits, words,
};
use temper_client_protocol_wire::FORGE;

#[derive(Debug)]
pub(crate) struct Reads {
    calls: List<Reading>,
}
#[derive(Debug)]
struct Reading {
    handle: Handle,
    called: Called,
    phase: Phase,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Reconnecting,
    InFlight,
    Poll(Time),
}
impl Phase {
    fn poll_at(self) -> Option<Time> {
        match self {
            Self::Poll(at) => Some(at),
            Self::Reconnecting | Self::InFlight => None,
        }
    }
}
impl Reads {
    pub(crate) fn new() -> Self {
        Self { calls: List::uncapped() }
    }
    pub(crate) fn len(&self) -> usize {
        usize::try_from(self.calls.len()).expect("bounded calls")
    }
    pub(crate) fn pending(&self) -> bool {
        !self.calls.is_empty()
    }
    pub(crate) fn next_deadline(&self) -> Option<Time> {
        let mut next = None;
        for reading in &self.calls {
            if let Some(at) = reading.phase.poll_at() {
                next = Some(match next {
                    Some(old) => at.min(old),
                    None => at,
                });
            }
        }
        next
    }
    pub(crate) fn start(&mut self, key: Key, called: Called, live: bool, out: &mut Queue<Out>) {
        let handle = Handle { asker: key.asker, number: key.number };
        let mut reading = Reading { handle, called, phase: Phase::Reconnecting };
        if live {
            read(&mut reading, out);
        }
        self.calls.push(reading).expect("bounded calls");
    }
    pub(crate) fn ready(&mut self, out: &mut Queue<Out>) {
        for reading in self.calls.iter_mut() {
            if reading.phase == Phase::Reconnecting {
                read(reading, out);
            }
        }
    }
    pub(crate) fn fire(&mut self, now: Time, live: bool, out: &mut Queue<Out>) {
        for reading in self.calls.iter_mut() {
            if let Some(at) = reading.phase.poll_at()
                && now >= at
            {
                if live {
                    read(reading, out);
                } else {
                    reading.phase = Phase::Reconnecting;
                }
            }
        }
    }
    pub(crate) fn page(
        &mut self,
        handle: Handle,
        page: &Readout,
        client: &Client,
        env: &Env<Limits>,
        out: &mut Queue<Out>,
    ) {
        let Some(index) = self.in_flight(handle) else { return };
        let reading = self.calls.get_mut(index).expect("active playground read");
        let json = reading.called.json;
        let printed = match page {
            Readout::Family { family: FORGE, record: Some(record) } => {
                let limits = wire_limits(&env.limits.domain.forge).expect("checked forge limits");
                match family::playground(record, &limits) {
                    Some(row) => match row.state {
                        PlaygroundState::Running => print(&StartAnswer::Running, json, false, &env.limits),
                        PlaygroundState::Starting | PlaygroundState::Resetting => {
                            poll(reading, env);
                            return;
                        }
                    },
                    None => render::failure(b"playground read decoding failed", json, 1),
                }
            }
            Readout::Jig(c::ReadResult::None(c::ReadNone::Busy | c::ReadNone::Unreachable)) => {
                poll(reading, env);
                return;
            }
            Readout::Family { family: FORGE, record: None } => {
                let why = if client.link().state == Link::SignedOut {
                    b"signed out".as_slice()
                } else {
                    b"the playground was reset"
                };
                render::failure(why, json, 1)
            }
            Readout::NotServed { .. } => render::failure(b"version not served", json, 1),
            Readout::Limit => render::failure(b"read limit", json, 1),
            Readout::Family { .. } | Readout::Jig(_) => render::failure(b"playground read decoding failed", json, 1),
        };
        let reading = self.calls.swap_remove(index).expect("active playground read");
        out.push(Out::Printed { number: reading.called.number, printed });
    }
    fn in_flight(&self, handle: Handle) -> Option<u32> {
        for index in 0..self.calls.len() {
            let reading = self.calls.get(index).expect("active playground call");
            if reading.handle == handle && reading.phase == Phase::InFlight {
                return Some(index);
            }
        }
        None
    }
}
fn read(reading: &mut Reading, out: &mut Queue<Out>) {
    reading.phase = Phase::InFlight;
    out.push(Out::Client { event: Event::Read { handle: reading.handle, read: demo::readable() } });
}
fn poll(reading: &mut Reading, env: &Env<Limits>) {
    reading.phase = Phase::Poll(env.now.saturating_add(env.limits.domain.client.domain.backoff.first));
}

fn text(answer: &StartAnswer, kept: bool, limits: &Limits, out: &mut Text) {
    if kept {
        out.put(b"kept: playground-start ");
    }
    match answer {
        StartAnswer::EntranceRefused(why) => {
            render::acts::refusal(why.refusal(), &render::document::phrasebook(limits.tools.text), out);
            out.put(b"\n");
        }
        StartAnswer::Running => out.put(b"running\n"),
        StartAnswer::NotOffered => out.put(b"refused: not offered\n"),
        StartAnswer::Unknown => out.put(b"unknown\n"),
        StartAnswer::Failed(why) => {
            match why {
                StartFailure::Group(why) => {
                    out.put(b"the fakes did not start (");
                    out.put(&words::lossy(why));
                    out.put(b")");
                }
                StartFailure::Account => out.put(b"the account refused"),
                StartFailure::Adoption => out.put(b"the adoption refused"),
                StartFailure::NotConnected => out.put(b"the forge not connected in time"),
                StartFailure::Prelude { act } => {
                    out.put(b"the prelude act ");
                    out.put(&words::lossy(act));
                    out.put(b" was refused");
                }
                StartFailure::History => out.put(b"its history did not finish"),
            }
            out.put(b"\n");
        }
    }
}
fn json(answer: &StartAnswer, kept: bool, out: &mut Encoder) {
    if kept {
        out.object_start();
        out.key(b"operation");
        out.string(b"playground-start");
        out.key(b"outcome");
    }
    out.object_start();
    out.key(match answer {
        StartAnswer::EntranceRefused(_) => b"entrance_refused",
        StartAnswer::Running => b"running",
        StartAnswer::NotOffered => b"start_refused",
        StartAnswer::Failed(_) => b"start_failed",
        StartAnswer::Unknown => b"unknown",
    });
    out.object_start();
    match answer {
        StartAnswer::EntranceRefused(why) => {
            out.key(b"refusal");
            render::document::refusal_json(why.refusal(), out);
        }
        StartAnswer::NotOffered => {
            out.key(b"why");
            out.string(b"not_offered");
        }
        StartAnswer::Failed(why) => {
            out.key(b"why");
            match why {
                StartFailure::Group(why) => {
                    out.object_start();
                    out.key(b"group");
                    out.object_start();
                    out.key(b"why");
                    out.string(&words::lossy(why));
                    out.object_end();
                    out.object_end();
                }
                StartFailure::Account => out.string(b"account"),
                StartFailure::Adoption => out.string(b"adoption"),
                StartFailure::NotConnected => out.string(b"not_connected"),
                StartFailure::Prelude { act } => {
                    out.object_start();
                    out.key(b"prelude");
                    out.object_start();
                    out.key(b"act");
                    out.string(&words::lossy(act));
                    out.object_end();
                    out.object_end();
                }
                StartFailure::History => out.string(b"history"),
            }
        }
        StartAnswer::Running | StartAnswer::Unknown => {}
    }
    out.object_end();
    out.object_end();
    if kept {
        out.object_end();
    }
}
pub(crate) fn answer(outcome: &Outcome, limits: &Limits) -> Option<StartAnswer> {
    match outcome {
        Outcome::Answered(answer) => demo::answer(answer, &limits.domain.forge),
        Outcome::Unknown => Some(StartAnswer::Unknown),
        Outcome::Full { .. }
        | Outcome::Held
        | Outcome::Limit
        | Outcome::Unconfirmed
        | Outcome::NotKept
        | Outcome::Unsent
        | Outcome::Lost => None,
    }
}
pub(crate) fn unanswered(outcome: &Outcome, as_json: bool, kept: bool, limits: &Limits) -> jig::Printed {
    match outcome {
        Outcome::Full { held, room_at } => render::answers_full(crate::root::DIAGNOSTIC_PREFIX, *held, *room_at),
        Outcome::Answered(_) | Outcome::Unknown => {
            render::failure(b"playground start answer decoding failed", as_json, 1)
        }
        Outcome::Held | Outcome::Limit | Outcome::Unconfirmed | Outcome::NotKept | Outcome::Unsent | Outcome::Lost => {
            let mut operation =
                render::outcome::Operation::of(&demo::ask(&limits.domain.forge).expect("checked limits"));
            operation.word = b"playground-start";
            if kept {
                return jig::Printed {
                    file: jig::FileEnd::Keep,
                    status: 1,
                    stdout: Box::default(),
                    stderr: render::outcome::kept(
                        &operation,
                        outcome,
                        as_json,
                        None,
                        &limits.tools,
                        crate::root::DIAGNOSTIC_PREFIX,
                    ),
                };
            }
            render::outcome::print(&operation, outcome, as_json, None, &limits.tools, crate::root::DIAGNOSTIC_PREFIX)
        }
    }
}
pub(crate) fn print(answer: &StartAnswer, as_json: bool, kept: bool, limits: &Limits) -> jig::Printed {
    let status = match answer {
        StartAnswer::Running => 0,
        StartAnswer::NotOffered | StartAnswer::EntranceRefused(_) => 2,
        StartAnswer::Failed(_) | StartAnswer::Unknown => 1,
    };
    let bytes = if as_json {
        let bounds = skein_json::writer::Limits { depth: 8, length: limits.tools.text };
        let mut measure = Encoder::measure(&bounds);
        json(answer, kept, &mut measure);
        let Ok(size) = measure.measured() else { return render::failure(b"result limit", true, 1) };
        let mut out = Encoder::write(size, &bounds);
        json(answer, kept, &mut out);
        let bytes = out.finish();
        if kept { render::outcome::newline(&bytes) } else { bytes }
    } else {
        let mut measure = Text::measure();
        text(answer, kept, limits, &mut measure);
        let mut out = Text::writing_exact(measure);
        text(answer, kept, limits, &mut out);
        out.finish()
    };
    if bytes.len() > usize::try_from(limits.tools.text).expect("text fits") {
        return render::failure(b"result limit", as_json, 1);
    }
    if status == 0 {
        jig::Printed { file: jig::FileEnd::Keep, status, stdout: bytes, stderr: Box::default() }
    } else {
        jig::Printed { file: jig::FileEnd::Keep, status, stdout: Box::default(), stderr: bytes }
    }
}
