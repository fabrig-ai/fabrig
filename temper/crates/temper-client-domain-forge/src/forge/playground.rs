//! Playground lifecycle (temper/docs/design/client/pages/README.md and temper/docs/design/client/forge/family.md, 7).
use super::{Limits, Request, Side, family, wire_limits};
pub use super::{Playground, PlaygroundState};
use crate::generated::client_wire as maps;
use alloc::boxed::Box;
use jig_client::{Handle, Link, Readable, Readout, Told, contract as c};
use skein_lib::{Duration, Queue, Time, Token};
use temper_client_protocol_wire::v1::Record;
use temper_client_protocol_wire::{self as wire, v1 as w};

const READ_RETRY: Duration = Duration::from_secs(1);
const READ_RETRY_MOST: Duration = Duration::from_secs(30);

#[derive(Debug)]
#[expect(clippy::partial_pub_fields, reason = "the playground reader owns retry timing")]
pub(super) struct State {
    pub answer: Option<Playground>,
    pub pending: Option<PendingRead>,
    pub live: bool,
    pub read_status: ReadStatus,
    retry_at: Option<Time>,
    refresh_wait: Duration,
    pub forges_revision: u32,
    pub start: Option<Starting>,
    pub start_answer: Option<StartAnswer>,
    pub end: Option<Token>,
    pub leaving: bool,
    pub deployment: Option<(Handle, u32)>,
}
#[derive(Debug)]
pub(super) struct PendingRead {
    handle: Handle,
    retried: bool,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum ReadStatus {
    Skipped,
    Unread,
    Absent,
    Answered,
}
#[derive(Debug)]
pub(super) struct Starting {
    pub request: Token,
}
impl State {
    pub const fn new() -> Self {
        Self {
            answer: None,
            pending: None,
            live: false,
            read_status: ReadStatus::Unread,
            retry_at: None,
            refresh_wait: READ_RETRY,
            forges_revision: 0,
            start: None,
            start_answer: None,
            end: None,
            leaving: false,
            deployment: None,
        }
    }

    fn clear_retry(&mut self) {
        self.retry_at = None;
        self.refresh_wait = READ_RETRY;
    }
}
/// A credential boundary ends pending family reads before telling us the new link state.
/// Its empty terminal does not confirm absence on the deployment.
#[must_use]
pub fn cancelled_read(side: &mut Side, told: &Told, link: Link) -> bool {
    if link != Link::Live
        && let Told::Page { handle, page: Readout::Family { family: wire::FORGE, record: None } } = told
        && let Some(pending) = &side.playground.pending
        && *handle == pending.handle
    {
        side.playground.pending = None;
        return true;
    }
    false
}

pub fn told(side: &mut Side, told: &Told, now: Time, limits: Limits, out: &mut Queue<Request>) -> bool {
    match told {
        Told::Link { link } => {
            if *link == Link::Live && !side.playground.live {
                side.playground.live = true;
                read(side, out);
            } else if *link != Link::Live {
                side.playground.live = false;
                side.playground.pending = None;
                side.playground.clear_retry();
            }
            false
        }
        Told::Page { handle, page }
            if let Some(pending) = &side.playground.pending
                && pending.handle == *handle =>
        {
            let retried = pending.retried;
            side.playground.pending = None;
            let answer = match page {
                Readout::Family { family: number, record: Some(record) } if *number == wire::FORGE => {
                    match wire_limits(&limits) {
                        Some(bounds) => family::playground(record, &bounds),
                        None => None,
                    }
                }
                Readout::Family { .. } | Readout::NotServed { .. } | Readout::Limit | Readout::Jig(_) => None,
            };
            let empty = match page {
                Readout::Family { family, record: None } => *family == wire::FORGE,
                Readout::Family { .. } | Readout::NotServed { .. } | Readout::Limit | Readout::Jig(_) => false,
            };
            // Only a record or a confirmed absence can replace the last answer.
            if answer.is_none() && !empty {
                failed_read(side, now, retried, out);
                return true;
            }
            side.playground.clear_retry();
            let status = if empty { ReadStatus::Absent } else { ReadStatus::Answered };
            let changed = side.playground.read_status != status || side.playground.answer != answer;
            let was_leaving = side.playground.leaving;
            if empty && side.playground.leaving {
                reset(side, out);
            }
            if let Some(answer) = &answer {
                match answer.state {
                    PlaygroundState::Resetting => side.playground.leaving = true,
                    // A terminal without Reset leaves the result to this read.
                    // Do not reopen setup while the end request is still in flight.
                    PlaygroundState::Running if side.playground.end.is_none() => side.playground.leaving = false,
                    PlaygroundState::Running | PlaygroundState::Starting => {}
                }
            }
            side.playground.answer = answer;
            side.playground.read_status = status;
            if changed || was_leaving != side.playground.leaving {
                side.changed();
            }
            if read_transition(side) {
                read(side, out);
            }
            true
        }
        Told::Answered { key, outcome } if owns(side, *key, true) => {
            side.playground.start = None;
            side.playground.start_answer = match outcome {
                jig_client::Outcome::Answered(value) => answer(value, &limits),
                jig_client::Outcome::Unknown
                | jig_client::Outcome::Limit
                | jig_client::Outcome::Held
                | jig_client::Outcome::NotKept
                | jig_client::Outcome::Unsent
                | jig_client::Outcome::Full { .. }
                | jig_client::Outcome::Lost
                | jig_client::Outcome::Unconfirmed => None,
            };
            read(side, out);
            side.changed();
            true
        }
        Told::Answered { key, outcome } if owns(side, *key, false) => {
            side.playground.end = None;
            match end_answer(outcome, limits) {
                Some(EndAnswer::Reset) => reset(side, out),
                Some(EndAnswer::NotOffered) => side.playground.leaving = false,
                None => {}
            }
            read(side, out);
            side.changed();
            true
        }
        Told::Page { handle, .. } if handle.asker == crate::owner::Owner::Forge.asker() => true,
        Told::Page { .. }
        | Told::Changed { .. }
        | Told::Ended { .. }
        | Told::Text { .. }
        | Told::Pending { .. }
        | Told::Answered { .. }
        | Told::Kept { .. }
        | Told::Dropped { .. } => false,
    }
}
fn failed_read(side: &mut Side, now: Time, retried: bool, out: &mut Queue<Request>) {
    if !side.playground.live {
        return;
    }
    if side.playground.read_status == ReadStatus::Unread || side.playground_running() {
        // The watch may already have reported the last revision.
        let wait = side.playground.refresh_wait;
        side.playground.retry_at = Some(now.saturating_add(wait));
        side.playground.refresh_wait = wait.saturating_mul(2).min(READ_RETRY_MOST);
    } else if !retried
        && let Some(previous) = &side.playground.answer
        && previous.state == PlaygroundState::Resetting
    {
        // A reset may finish without another watch invalidation. Retry
        // once, then let Start over offer Retry.
        send_read(side, true, out);
    }
}

fn read_transition(side: &Side) -> bool {
    let Some(answer) = &side.playground.answer else { return false };
    match answer.state {
        // Our own start's answer will read again. Do not spin on the same
        // Starting row while that request is pending, or after it failed.
        PlaygroundState::Starting => side.playground.start.is_none() && side.playground_failure().is_none(),
        PlaygroundState::Resetting => true,
        PlaygroundState::Running => false,
    }
}

fn owns(side: &Side, key: jig_client::Key, start: bool) -> bool {
    if key.asker != crate::owner::Owner::Forge.asker() {
        return false;
    }
    let token = if start {
        let Some(start) = &side.playground.start else { return false };
        start.request
    } else {
        let Some(end) = side.playground.end else { return false };
        end
    };
    token.raw() == key.number
}
fn reset(side: &mut Side, out: &mut Queue<Request>) {
    side.playground.leaving = false;
    side.playground.end = None;
    side.playground.start = None;
    side.playground.start_answer = None;
    side.playground.answer = None;
    side.playground.pending = None;
    side.playground.clear_retry();
    side.playground.read_status = ReadStatus::Absent;
    out.push(Request::PlaygroundReset);
}
/// Do not let a previous credential's reads or outcomes complete a restart.
pub fn forget(side: &mut Side) {
    side.playground.answer = None;
    side.playground.pending = None;
    side.playground.clear_retry();
    side.playground.live = false;
    if side.playground.read_status != ReadStatus::Skipped {
        side.playground.read_status = ReadStatus::Unread;
    }
    side.playground.start = None;
    side.playground.start_answer = None;
    side.playground.end = None;
    side.playground.leaving = false;
    side.changed();
}

/// A Forges change invalidates a confirmed absence, not a held row.
pub(super) fn invalidated(side: &mut Side, out: &mut Queue<Request>) {
    if side.playground.read_status == ReadStatus::Absent {
        side.playground.read_status = ReadStatus::Unread;
    }
    read(side, out);
}

/// Invalidate the previous read and request the current playground.
pub fn read(side: &mut Side, out: &mut Queue<Request>) {
    if side.playground.read_status != ReadStatus::Skipped {
        send_read(side, false, out);
    }
}

/// The deadline for a new attempt after an unconfirmed read.
#[must_use]
pub const fn next_deadline(side: &Side) -> Option<Time> {
    side.playground.retry_at
}

/// Retry at the scheduled pace without replacing the held playground.
pub fn fire(side: &mut Side, now: Time, out: &mut Queue<Request>) {
    if let Some(at) = side.playground.retry_at
        && now >= at
    {
        read(side, out);
    }
}

fn send_read(side: &mut Side, retried: bool, out: &mut Queue<Request>) {
    side.playground.retry_at = None;
    side.serial = side.serial.checked_add(1).expect("forge handles fit");
    let handle = Handle { asker: crate::owner::Owner::Forge.asker(), number: side.serial };
    side.playground.pending = Some(PendingRead { handle, retried });
    out.push(Request::Client { asked: jig_client::Event::Read { handle, read: readable() } });
}
/// The deployment's playground row (temper/docs/design/client/engine.md, 6).
#[must_use]
pub fn readable() -> Readable {
    let record = w::Reading { read: w::Read::Playground };
    Readable::Family {
        scope: c::Scope::Deployment,
        window: c::Window { rows: 0, after: None },
        record: jig_client::Family {
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            bytes: record.encode(&w::CEILINGS).expect("fieldless playground read"),
        },
    }
}
pub(crate) fn start(side: &mut Side, limits: Limits, out: &mut Queue<Request>) {
    if side.party.is_none()
        || side.served == super::Served::OutOfDate
        || side.playground.start.is_some()
        || (side.playground.answer.is_some() && side.playground_failure().is_none())
        || side.playground.leaving
    {
        return;
    }
    let Some(ask) = ask(&limits) else { return };
    side.serial = side.serial.checked_add(1).expect("forge request serial fits");
    let request = Token::new(side.serial);
    side.playground.start = Some(Starting { request });
    side.playground.start_answer = None;
    out.push(Request::Send { request, name: None, ask });
    side.changed();
}
/// Send the keyed tour arm; the root owns its browser-local continuation.
#[must_use]
pub fn start_tour(
    side: &mut Side,
    limits: Limits,
    project: u32,
    name: Box<[u8]>,
    out: &mut Queue<Request>,
) -> Option<Token> {
    if side.party.is_none() || side.served == super::Served::OutOfDate || side.playground.leaving {
        return None;
    }
    let ask = family::scoped_request(c::Scope::Own, w::Request::StartTour(w::StartTour { project, name }), &limits)?;
    side.serial = side.serial.checked_add(1).expect("forge request serial fits");
    let request = Token::new(side.serial);
    out.push(Request::Send { request, name: None, ask });
    Some(request)
}

pub(crate) fn end(side: &mut Side, limits: Limits, out: &mut Queue<Request>) {
    if side.party.is_none()
        || side.served == super::Served::OutOfDate
        || side.playground.answer.is_none()
        || side.playground.leaving
    {
        return;
    }
    send_end(side, limits, out);
}

/// Await the authoritative reset again, after a held restart's end could not be confirmed.
pub fn retry_end(side: &mut Side, limits: Limits, out: &mut Queue<Request>) {
    if side.party.is_some() && side.served != super::Served::OutOfDate && side.playground.end.is_none() {
        send_end(side, limits, out);
    }
}

fn send_end(side: &mut Side, limits: Limits, out: &mut Queue<Request>) {
    let Some(ask) = end_ask(&limits) else { return };
    side.serial = side.serial.checked_add(1).expect("forge request serial fits");
    let request = Token::new(side.serial);
    side.playground.end = Some(request);
    side.playground.leaving = true;
    out.push(Request::Send { request, name: None, ask });
    side.changed();
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndAnswer {
    Reset,
    NotOffered,
}
#[must_use]
pub fn end_ask(limits: &Limits) -> Option<jig_client::Ask> {
    let record = w::Requesting { request: w::Request::EndPlayground };
    Some(jig_client::Ask::Family {
        scope: c::Scope::Deployment,
        record: jig_client::Family {
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            bytes: record.encode(&wire_limits(limits)?).ok()?,
        },
    })
}
fn end_answer(outcome: &jig_client::Outcome, limits: Limits) -> Option<EndAnswer> {
    let record = match outcome {
        jig_client::Outcome::Answered(value) => match value {
            jig_client::Answered::Family(record) => record,
            jig_client::Answered::Jig(_) => return None,
        },
        jig_client::Outcome::Unknown
        | jig_client::Outcome::Limit
        | jig_client::Outcome::Held
        | jig_client::Outcome::NotKept
        | jig_client::Outcome::Unsent
        | jig_client::Outcome::Full { .. }
        | jig_client::Outcome::Lost
        | jig_client::Outcome::Unconfirmed => return None,
    };
    if record.family != wire::FORGE || record.version != wire::CLIENT_VERSION {
        return None;
    }
    let mut reader = skein_lib::Reader::new(&record.bytes);
    let answer = w::Answer::decode(&wire_limits(&limits)?, &mut reader).ok()?;
    if !reader.is_empty() {
        return None;
    }
    match answer.outcome {
        w::Outcome::Reset => Some(EndAnswer::Reset),
        w::Outcome::EndRefused(why) => match why.why {
            w::EndRefusal::NotOffered => Some(EndAnswer::NotOffered),
        },
        w::Outcome::MakeKept
        | w::Outcome::MakeRefused(_)
        | w::Outcome::Adopted(_)
        | w::Outcome::CoreRefused(_)
        | w::Outcome::ForgeRefused(_)
        | w::Outcome::Unknown
        | w::Outcome::SettingUp
        | w::Outcome::SetUpRefused(_)
        | w::Outcome::Running
        | w::Outcome::StartRefused(_)
        | w::Outcome::StartFailed(_)
        | w::Outcome::Connecting
        | w::Outcome::Link(_)
        | w::Outcome::ConnectRefused(_)
        | w::Outcome::WelcomeRepository(_)
        | w::Outcome::Page(_)
        | w::Outcome::Accepted(_)
        | w::Outcome::Removed
        | w::Outcome::Looked
        | w::Outcome::Dismissed
        | w::Outcome::DeviceAdded(_)
        | w::Outcome::DeviceRemoved
        | w::Outcome::DeviceRefused(_)
        | w::Outcome::Dial
        | w::Outcome::Tried
        | w::Outcome::Filed(_)
        | w::Outcome::Handed
        | w::Outcome::Triaged(_)
        | w::Outcome::FindingRefused(_)
        | w::Outcome::Follow(_)
        | w::Outcome::Opened(_)
        | w::Outcome::OpenRefused(_)
        | w::Outcome::WaysRefused(_)
        | w::Outcome::WaysPushed(_)
        | w::Outcome::TourStarted
        | w::Outcome::FileSent(_)
        | w::Outcome::FileRefused(_)
        | w::Outcome::TourRefused
        | w::Outcome::OfferLanding(_)
        | w::Outcome::Attended
        | w::Outcome::OfferStarted(_)
        | w::Outcome::LandRefused(_)
        | w::Outcome::Tier(_)
        | w::Outcome::NotTheirs
        | w::Outcome::Overturned
        | w::Outcome::OverturnRefused(_)
        | w::Outcome::Checkpointed(_)
        | w::Outcome::CheckpointRefused(_)
        | w::Outcome::Started(_)
        | w::Outcome::WorkRefused(_)
        | w::Outcome::Unread
        | w::Outcome::LinkClientKept
        | w::Outcome::Linked(_)
        | w::Outcome::LinkRefused(_)
        | w::Outcome::WorkMoved(_)
        | w::Outcome::RemoveRefused(_) => None,
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartFailure {
    Group(Box<[u8]>),
    Account,
    Adoption,
    NotConnected,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartAnswer {
    Running,
    NotOffered,
    Failed(StartFailure),
    Unknown,
    EntranceRefused(c::EntranceRefusal),
}
#[must_use]
pub fn ask(limits: &Limits) -> Option<jig_client::Ask> {
    let limits = wire_limits(limits)?;
    let record = w::Requesting { request: w::Request::StartPlayground };
    Some(jig_client::Ask::Family {
        scope: c::Scope::Deployment,
        record: jig_client::Family {
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            bytes: record.encode(&limits).ok()?,
        },
    })
}
/// Outcomes belonging to another operation are undecodable here.
#[must_use]
pub fn answer(value: &jig_client::Answered, limits: &Limits) -> Option<StartAnswer> {
    let record = match value {
        jig_client::Answered::Family(record) => record,
        jig_client::Answered::Jig(c::Answer::Refused { refusal, .. }) => {
            return Some(StartAnswer::EntranceRefused(c::EntranceRefusal::new(refusal.clone()).ok()?));
        }
        jig_client::Answered::Jig(c::Answer::Done(_)) => return None,
    };
    if record.family != wire::FORGE || record.version != wire::CLIENT_VERSION {
        return None;
    }
    let mut reader = skein_lib::Reader::new(&record.bytes);
    let value = w::Answer::decode(&wire_limits(limits)?, &mut reader).ok()?;
    if !reader.is_empty() {
        return None;
    }
    Some(match value.outcome {
        w::Outcome::Running => StartAnswer::Running,
        w::Outcome::Unknown => StartAnswer::Unknown,
        w::Outcome::StartRefused(value) => match value.why {
            w::StartRefusal::NotOffered => StartAnswer::NotOffered,
        },
        w::Outcome::StartFailed(value) => StartAnswer::Failed(maps::start_failure_to_domain(value.why)),
        w::Outcome::Removed
        | w::Outcome::Looked
        | w::Outcome::Dismissed
        | w::Outcome::RemoveRefused(_)
        | w::Outcome::Reset
        | w::Outcome::DeviceAdded(_)
        | w::Outcome::DeviceRemoved
        | w::Outcome::DeviceRefused(_)
        | w::Outcome::Dial
        | w::Outcome::Tried
        | w::Outcome::Filed(_)
        | w::Outcome::Handed
        | w::Outcome::Triaged(_)
        | w::Outcome::FindingRefused(_)
        | w::Outcome::Follow(_)
        | w::Outcome::Opened(_)
        | w::Outcome::OpenRefused(_)
        | w::Outcome::WaysRefused(_)
        | w::Outcome::WaysPushed(_)
        | w::Outcome::TourStarted
        | w::Outcome::FileSent(_)
        | w::Outcome::FileRefused(_)
        | w::Outcome::TourRefused
        | w::Outcome::OfferLanding(_)
        | w::Outcome::Attended
        | w::Outcome::OfferStarted(_)
        | w::Outcome::LandRefused(_)
        | w::Outcome::Tier(_)
        | w::Outcome::NotTheirs
        | w::Outcome::Overturned
        | w::Outcome::OverturnRefused(_)
        | w::Outcome::Checkpointed(_)
        | w::Outcome::CheckpointRefused(_)
        | w::Outcome::Started(_)
        | w::Outcome::WorkRefused(_)
        | w::Outcome::Unread
        | w::Outcome::LinkClientKept
        | w::Outcome::Linked(_)
        | w::Outcome::LinkRefused(_)
        | w::Outcome::WorkMoved(_)
        | w::Outcome::EndRefused(_)
        | w::Outcome::Connecting
        | w::Outcome::Link(_)
        | w::Outcome::ConnectRefused(_)
        | w::Outcome::WelcomeRepository(_)
        | w::Outcome::Page(_)
        | w::Outcome::Accepted(_)
        | w::Outcome::MakeKept
        | w::Outcome::MakeRefused(_)
        | w::Outcome::Adopted(_)
        | w::Outcome::CoreRefused(_)
        | w::Outcome::ForgeRefused(_)
        | w::Outcome::SettingUp
        | w::Outcome::SetUpRefused(_) => return None,
    })
}
