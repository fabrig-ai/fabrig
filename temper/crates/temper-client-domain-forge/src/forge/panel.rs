//! A procedure's whole panel, watched while its task page is open
//! (client/forge/served.md, 2; client/forge/records.md).
use super::{Limits, Request, Side, wire_limits};
use crate::delegation::State as DelegationState;
use alloc::boxed::Box;
use jig_client::{Client, Handle, Latest, Watchable, Why, contract as c};
use skein_lib::Queue;
use temper_client_protocol_wire::v1::Record;
use temper_client_protocol_wire::{self as wire, v1 as w};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Subject {
    pub task: u64,
    pub project: u32,
}
#[derive(Debug, PartialEq, Eq)]
pub enum State {
    Loading,
    Shown(Box<w::ChangePanel>),
    TooLarge(jig_client::TooLarge),
    Unknown,
    Ended(Why),
}
#[derive(Debug)]
pub struct Panel {
    pub subject: Subject,
    pub state: State,
    pub handle: Option<Handle>,
}
/// Progress keeps jig's retry; invalid deliveries and endings release the handle.
#[derive(Debug)]
pub enum Watched {
    Waiting,
    Delivered(Option<Box<w::ChangePanel>>),
    TooLarge(jig_client::TooLarge),
    Ended(Why),
}
/// A later document can recover a live change, or its landed result (client/forge/served.md, 2).
#[must_use]
pub fn refreshable(task: &c::Task, forge: u16) -> bool {
    let procedure = match task.chip.executor {
        c::ChipExecutor::Procedure { connector, kind } => connector == forge && kind == 2,
        c::ChipExecutor::Job { .. }
        | c::ChipExecutor::Agent { .. }
        | c::ChipExecutor::Party { .. }
        | c::ChipExecutor::Role { .. } => false,
    };
    let change = match task.result_contract {
        c::TaskContractDocument::Change { connector, .. } => connector == forge,
        c::TaskContractDocument::Job { .. }
        | c::TaskContractDocument::Report { .. }
        | c::TaskContractDocument::Verdict { .. }
        | c::TaskContractDocument::Approval { .. } => false,
    };
    let live = match task.chip.phase {
        c::Phase::Ended | c::Phase::Done | c::Phase::Failed | c::Phase::Cancelled => false,
        c::Phase::Waiting
        | c::Phase::Idle
        | c::Phase::Due
        | c::Phase::Preparing
        | c::Phase::Claimed
        | c::Phase::Running
        | c::Phase::Active
        | c::Phase::BackingOff
        | c::Phase::Closing
        | c::Phase::Held => true,
    };
    let ended = crate::delegation::facts(task).state;
    procedure
        && change
        && (live
            || ended == DelegationState::Landed
            || ended == DelegationState::Cleared
            || ended == DelegationState::Uncleared)
}
pub(super) fn refresh(side: &mut Side, limits: Limits, subject: Subject, out: &mut Queue<Request>) {
    let Some(panel) = &side.panel else { return };
    if !side.panel_retry || panel.subject != subject {
        return;
    }
    side.panel = None;
    self::subject(side, limits, Some(subject), out);
}
pub(super) fn subject(side: &mut Side, limits: Limits, subject: Option<Subject>, out: &mut Queue<Request>) {
    let current = match &side.panel {
        Some(panel) => Some(panel.subject),
        None => None,
    };
    if current == subject {
        return;
    }
    side.panel_retry = false;
    if let Some(panel) = side.panel.take()
        && let Some(handle) = panel.handle
    {
        out.push(Request::Client { asked: jig_client::Event::Unwatch { handle } });
    }
    if let Some(subject) = subject {
        side.serial = side.serial.checked_add(1).expect("forge handles fit");
        let handle = Handle { asker: crate::owner::Owner::Forge.asker(), number: side.serial };
        let limits = wire_limits(&limits).expect("checked forge limits");
        let change = w::ChangeSubject { task: subject.task };
        let record = w::Watching { watch: w::Watch::Change(change) };
        out.push(Request::Client {
            asked: jig_client::Event::Watch {
                handle,
                subject: Watchable::Family {
                    scope: c::Scope::Project(subject.project),
                    // The window is unused: every delivery is the whole panel (client/forge/served.md, 2).
                    window: c::Window { rows: 0, after: None },
                    record: jig_client::Family {
                        family: wire::FORGE,
                        version: wire::CLIENT_VERSION,
                        bytes: record.encode(&limits).expect("change watch fits"),
                    },
                },
            },
        });
        side.panel = Some(Panel { subject, state: State::Loading, handle: Some(handle) });
    }
    side.changed();
}
pub(super) fn decode(client: &Client, handle: Handle, limits: Limits) -> Watched {
    let Some(document) = client.document(handle) else { return Watched::Delivered(None) };
    if let Some(refused) = document.too_large {
        return Watched::TooLarge(refused);
    }
    // Changed also reports progress before the first record (jig's client/domain/client/watches.md, 1).
    let waiting = match document.state {
        jig_client::State::Opening | jig_client::State::Behind => document.latest.is_none(),
        jig_client::State::Live | jig_client::State::Ended => false,
    };
    if waiting {
        return Watched::Waiting;
    }
    Watched::Delivered(record(document.latest, limits))
}
fn record(latest: Option<&Latest>, limits: Limits) -> Option<Box<w::ChangePanel>> {
    let Latest::Family(record) = latest? else { return None };
    if record.family != wire::FORGE || record.version != wire::CLIENT_VERSION {
        return None;
    }
    Some(Box::new(wire::decode_change_panel(&record.bytes, &wire_limits(&limits)?)?))
}
pub(super) fn watched(side: &mut Side, handle: Handle, watched: Watched, out: &mut Queue<Request>) {
    let Some(panel) = &mut side.panel else { return };
    if panel.handle != Some(handle) {
        return;
    }
    let (state, retry) = match watched {
        Watched::Waiting => return,
        Watched::TooLarge(refused) => (State::TooLarge(refused), false),
        Watched::Delivered(Some(record)) if record.task == panel.subject.task => (State::Shown(record), false),
        Watched::Delivered(_) => {
            panel.handle = None;
            out.push(Request::Client { asked: jig_client::Event::Unwatch { handle } });
            (State::Unknown, false)
        }
        Watched::Ended(why) => {
            panel.handle = None;
            out.push(Request::Client { asked: jig_client::Event::Unwatch { handle } });
            // Only SubjectEnded may be refreshed by the root (client/forge/served.md, 2).
            match why {
                Why::SubjectEnded => (State::Unknown, true),
                Why::Unknown => (State::Unknown, false),
                Why::NotServed | Why::NotAllowed | Why::SignedOut | Why::Limit => (State::Ended(why), false),
            }
        }
    };
    side.panel_retry = retry;
    if side.panel_retry {
        out.push(Request::PanelEnded { subject: panel.subject });
    }
    if panel.state != state {
        panel.state = state;
        side.changed();
    }
}
