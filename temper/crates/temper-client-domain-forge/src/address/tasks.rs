//! The census view and transcript mode in Tasks addresses (temper/docs/design/client/pages/tasks.md, 1–2).
use super::Address;
use alloc::boxed::Box;
use core::cmp::Ordering;
use jig_domain_contract::summary::Phase;
use skein_lib::{Decimal, List, Overflow, Set, Writer, bytes};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TasksView {
    pub kinds: Box<[Box<[u8]>]>,
    pub states: Box<[Phase]>,
    pub order: TasksOrder,
}

impl TasksView {
    #[must_use]
    pub fn all() -> Self {
        Self { kinds: Box::default(), states: Box::default(), order: TasksOrder::State }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TasksOrder {
    State,
    Kind,
    Recent,
}

pub const TASKS_STATES: [Phase; 7] =
    [Phase::Stuck, Phase::Running, Phase::Queued, Phase::Idle, Phase::Waiting, Phase::Closing, Phase::Paused];

#[must_use]
pub const fn tasks_state_name(phase: Phase) -> &'static [u8] {
    match phase {
        Phase::Stuck => b"stuck",
        Phase::Running => b"running",
        Phase::Queued => b"queued",
        Phase::Idle => b"idle",
        Phase::Waiting => b"waiting",
        Phase::Closing => b"closing",
        Phase::Paused => b"paused",
    }
}

#[must_use]
pub fn tasks_kind_cmp(left: &[u8], right: &[u8]) -> Ordering {
    tasks_kind_key(left).cmp(&tasks_kind_key(right))
}

/// The same order as `tasks_kind_cmp`, as a borrowed key for ordered collections.
#[must_use]
pub fn tasks_kind_key(kind: &[u8]) -> (bool, &[u8]) {
    (kind == b"job", kind)
}

pub(super) fn parse(project: u32, task: Option<u64>, query: &[u8]) -> Address {
    let mut kinds = Set::with_capacity(u32::try_from(query.len()).unwrap_or(u32::MAX));
    let mut states = List::with_capacity(7);
    let mut order = None;
    let mut raw = false;
    let mut rest = query;
    for _ in 0..query.len() {
        if rest.is_empty() {
            break;
        }
        let end = bytes::find(rest, b"&").unwrap_or(rest.len());
        let (field, tail) = rest.split_at_checked(end).expect("separator in query");
        rest = tail.strip_prefix(b"&").unwrap_or(b"");
        if let Some(value) = field.strip_prefix(b"kind=") {
            if let Some(kind) = decode_kind(value) {
                // The input bounds the number of fields; no more than u32::MAX picks can be kept.
                drop(kinds.insert((tasks_kind_key(&kind).0, kind)));
            }
        } else if let Some(value) = field.strip_prefix(b"state=") {
            for phase in TASKS_STATES {
                if value == tasks_state_name(phase) && !states.as_slice().contains(&phase) {
                    states.push(phase).expect("each of the seven states is kept once");
                }
            }
        } else if field == b"raw" {
            raw = task.is_some();
        } else if order.is_none() {
            order = match field {
                b"order=kind" => Some(TasksOrder::Kind),
                b"order=recent" => Some(TasksOrder::Recent),
                _ => None,
            };
        }
    }
    let count = kinds.len();
    let mut sorted_kinds = List::with_capacity(count);
    for _ in 0..count {
        let (_, kind) = kinds.pop_first().expect("one key per counted pick");
        sorted_kinds.push(kind).expect("one key per counted pick");
    }
    let mut sorted_states = List::with_capacity(states.len());
    for phase in TASKS_STATES {
        if states.as_slice().contains(&phase) {
            sorted_states.push(phase).expect("one entry per counted state");
        }
    }
    let view = TasksView {
        kinds: sorted_kinds.into_boxed(),
        states: sorted_states.into_boxed(),
        order: order.unwrap_or(TasksOrder::State),
    };
    Address::Tasks { project, task, view, raw }
}

fn decode_kind(value: &[u8]) -> Option<Box<[u8]>> {
    if value.is_empty() {
        return None;
    }
    let mut size = Writer::measure(value.len());
    write_decoded(value, &mut size)?;
    let mut out = Writer::new(size.written());
    write_decoded(value, &mut out)?;
    Some(out.finish())
}

fn write_decoded(value: &[u8], out: &mut Writer) -> Option<()> {
    let mut rest = value;
    for _ in 0..value.len() {
        let Some((&byte, tail)) = rest.split_first() else { break };
        rest = tail;
        let byte = if byte == b'%' {
            let (&[high, low], tail) = rest.split_first_chunk::<2>()?;
            rest = tail;
            bytes::hex_value(high)?.saturating_mul(16).saturating_add(bytes::hex_value(low)?)
        } else {
            byte
        };
        out.put(&[byte]).ok()?;
    }
    Some(())
}

pub(super) fn print(project: u32, task: Option<u64>, view: &TasksView, raw: bool) -> Box<[u8]> {
    let mut kinds = Set::with_capacity(u32::try_from(view.kinds.len()).expect("Tasks picks fit u32"));
    for kind in &view.kinds {
        if !kind.is_empty() {
            let _: bool = kinds.insert(tasks_kind_key(kind)).expect("one slot per pick");
        }
    }
    let mut size = Writer::measure(usize::MAX);
    write_path(project, task, view, raw, &kinds, &mut size).expect("Tasks path fits usize");
    let mut path = Writer::new(size.written());
    write_path(project, task, view, raw, &kinds, &mut path).expect("measured Tasks path fits");
    path.finish()
}

fn write_path(
    project: u32,
    task: Option<u64>,
    view: &TasksView,
    raw: bool,
    kinds: &Set<(bool, &[u8])>,
    path: &mut Writer,
) -> Result<(), Overflow> {
    path.put(b"/projects/")?;
    path.put(Decimal::of(u64::from(project)).as_bytes())?;
    path.put(b"/tasks")?;
    if let Some(task) = task {
        path.put(b"/")?;
        path.put(Decimal::of(task).as_bytes())?;
    }
    let mut separator = b"?";
    for (_, kind) in kinds {
        path.put(separator)?;
        path.put(b"kind=")?;
        for byte in *kind {
            if byte.is_ascii_alphanumeric() || b"-._~".contains(byte) {
                path.put(&[*byte])?;
            } else {
                path.put(&[
                    b'%',
                    bytes::hex_digit(byte.saturating_div(16)).to_ascii_uppercase(),
                    bytes::hex_digit(byte.checked_rem(16).expect("nonzero radix")).to_ascii_uppercase(),
                ])?;
            }
        }
        separator = b"&";
    }
    for phase in TASKS_STATES {
        if view.states.contains(&phase) {
            path.put(separator)?;
            path.put(b"state=")?;
            path.put(tasks_state_name(phase))?;
            separator = b"&";
        }
    }
    let order = match view.order {
        TasksOrder::State => None,
        TasksOrder::Kind => Some(b"order=kind".as_slice()),
        TasksOrder::Recent => Some(b"order=recent".as_slice()),
    };
    if let Some(order) = order {
        path.put(separator)?;
        path.put(order)?;
        separator = b"&";
    }
    if raw && task.is_some() {
        path.put(separator)?;
        path.put(b"raw")?;
    }
    Ok(())
}
