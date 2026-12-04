//! Drop transcripts and sweep their orphan places (protocol/store/transcripts.md, 5, and protocol/store/output.md, 5).
use super::{
    File, Stage,
    cut::{self, Arrival},
};
use crate::{
    Arrived, Below, CommitCheck, CommitFailure, Event, Limits, Root, Store, keys, logs, open, pages, transcripts,
};
use alloc::boxed::Box;
use skein_io::file;
use skein_kv::{KeyWriter, Range};
use skein_lib::{Env, List, Queue, Token};
pub(crate) const OWNER: Token = Token::new(0x5455);
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Places {
    File,
    Turns,
    Output,
}

impl Places {
    fn prefix(self) -> [u8; 2] {
        [
            keys::COMPONENT,
            match self {
                Self::File => 2,
                Self::Turns => 12,
                Self::Output => keys::OUTPUT_PLACES,
            },
        ]
    }

    fn task_range(self, task: u64) -> Range {
        if self == Self::Output {
            return crate::output::places(task);
        }
        let [component, tag] = self.prefix();
        let mut writer = KeyWriter::new(10);
        writer.tag(component).tag(tag).u64(task);
        Range::prefix(&writer.finish().expect("fixed task prefix"))
    }
}

#[derive(Debug)]
struct Orphan {
    task: u64,
    places: Places,
    range: Range,
    through: u64,
}
#[derive(Debug)]
enum Step {
    Idle,
    FileClose,
    Opening,
    Removing,
    Syncing,
    DirectoryClose,
}
#[derive(Debug)]
pub(crate) struct State {
    task: u64,
    directory: Option<Root>,
    step: Step,
    orphans: Queue<Orphan>,
    deferred: Queue<u64>,
}
impl State {
    pub fn new() -> State {
        State { task: 0, directory: None, step: Step::Idle, orphans: Queue::uncapped(), deferred: Queue::uncapped() }
    }
}
// Bound a sweep's work by the disk budget and admitted transcript reservations.
fn capacity(limits: &Limits) -> Option<u32> {
    // An orphan place key occupies at least 18 bytes.
    u32::try_from(limits.store.budget.checked_div(18)?).ok()?.checked_add(super::reservation_count(limits)?)
}
fn first_key(store: &mut Store, range: &Range) -> Result<Option<Box<[u8]>>, CommitCheck> {
    let page = pages::load(store, range.clone()).or(Err(CommitCheck::Reads))?;
    let Some(row) = page.rows.into_iter().next() else { return Ok(None) };
    Ok(Some(row.key))
}
fn place_task(key: &[u8]) -> Option<u64> {
    match keys::decode_own(key)? {
        keys::Own::Attempt { task, .. } | keys::Own::LogAttempt { task, .. } | keys::Own::OutputPlace { task, .. } => {
            Some(task)
        }
        keys::Own::History { .. }
        | keys::Own::TurnLog { .. }
        | keys::Own::Format
        | keys::Own::Floor
        | keys::Own::Wires
        | keys::Own::Opening(_)
        | keys::Own::Job { .. }
        | keys::Own::Layout { .. }
        | keys::Own::Text(_)
        | keys::Own::Transcript { .. } => None,
    }
}
pub(crate) fn queue_transcript(store: &mut Store, task: u64, through: u64) -> Result<(), CommitCheck> {
    queue_source(store, task, through, Places::File)?;
    queue_source(store, task, through, Places::Turns)
}
pub(crate) fn queue_output(store: &mut Store, task: u64, through: u64) -> Result<(), CommitCheck> {
    queue_source(store, task, through, Places::Output)
}
fn queue_source(store: &mut Store, task: u64, through: u64, places: Places) -> Result<(), CommitCheck> {
    for orphan in &store.transcripts.drop.orphans {
        if orphan.task == task && orphan.places == places {
            return Ok(());
        }
    }
    let pending = match places {
        Places::Output => store.transcripts.output.has_places(task),
        Places::File | Places::Turns => store.transcripts.attempts.range((task, 0)..=(task, u64::MAX)).next().is_some(),
    };
    let range = places.task_range(task);
    if !pending {
        let Some(key) = first_key(store, &range)? else { return Ok(()) };
        if place_task(&key) != Some(task) {
            return Err(CommitCheck::Reads);
        }
    }
    store.transcripts.drop.orphans.push(Orphan { task, places, range, through });
    Ok(())
}
pub(crate) fn erases(store: &mut Store, ops: &mut List<skein_kv::Op>) -> Result<(), CommitCheck> {
    for _ in 0..store.limits.orphan_erases {
        let Some(mut orphan) = store.transcripts.drop.orphans.pop() else { break };
        if orphan.through > store.stores.store.last() {
            store.transcripts.drop.orphans.push(orphan);
            break;
        }
        if let Some(key) = first_key(store, &orphan.range)? {
            if place_task(&key) != Some(orphan.task) {
                return Err(CommitCheck::Reads);
            }
            orphan.range.start = pages::past(&key).ok_or(CommitCheck::Reads)?;
            ops.push(skein_kv::Op::Erase { key }).or(Err(CommitCheck::Capacity))?;
            if first_key(store, &orphan.range)?.is_some() {
                store.transcripts.drop.orphans.push(orphan);
            }
        }
    }
    Ok(())
}
pub(crate) fn restore(store: &mut Store) -> Result<(), ()> {
    for places in [Places::File, Places::Turns, Places::Output] {
        restore_source(store, places)?;
    }
    Ok(())
}
fn restore_source(store: &mut Store, places: Places) -> Result<(), ()> {
    let mut range = Range::prefix(&places.prefix());
    for _ in 0..=capacity(&store.limits).ok_or(())? {
        let Some(key) = first_key(store, &range).or(Err(()))? else { return Ok(()) };
        let task = place_task(&key).ok_or(())?;
        if !kept(store, task, places)? {
            queue_source(store, task, 0, places).or(Err(()))?;
        }
        range.start = pages::past(&key).ok_or(())?;
    }
    Err(())
}
fn kept(store: &mut Store, task: u64, places: Places) -> Result<bool, ()> {
    let place = match places {
        Places::File => keys::Own::Transcript { task },
        Places::Turns => keys::Own::TurnLog { task },
        Places::Output => keys::Own::History { task },
    };
    let key = keys::encode_own(&place, store.limits.store.key).ok_or(())?;
    if open::get(store, OWNER, key).or(Err(()))?.is_some() {
        return Ok(true);
    }
    let log = match places {
        Places::Turns => logs::turns(task),
        Places::File | Places::Output => None,
    };
    match log {
        Some(log) => Ok(open::get(store, OWNER, logs::extent_key(log)).or(Err(()))?.is_some()),
        None => Ok(false),
    }
}
pub(crate) fn begin(
    store: &mut Store,
    number: u64,
    tasks: &[u64],
    _above: &mut Queue<Event>,
    below: &mut Below,
) -> bool {
    assert!(tasks.len() == 1, "the writer removes one queued task at a time");
    assert!(
        store.transcripts.current.as_ref().expect("active commit").number == number,
        "drop belongs to active commit"
    );
    let task = *tasks.first().expect("one dropped task");
    if crate::checkpoints::taking::defer(store, task) {
        return false;
    }
    start(store, task, below);
    true
}
pub(crate) fn released(store: &mut Store, tasks: Queue<u64>) {
    for task in &tasks {
        store.transcripts.drop.deferred.push(*task);
    }
}
pub(crate) fn ready(store: &Store) -> bool {
    !store.transcripts.drop.deferred.is_empty()
}
pub(crate) fn fire(store: &mut Store, below: &mut Below) -> bool {
    if let Some(task) = store.transcripts.drop.deferred.pop() {
        start(store, task, below);
        true
    } else {
        false
    }
}
fn start(store: &mut Store, task: u64, below: &mut Below) {
    store.transcripts.drop.task = task;
    store.transcripts.stage = Stage::Dropping;
    if let Some(file) = store.transcripts.files.get(&task) {
        store.transcripts.drop.step = Step::FileClose;
        below.transcripts.push(file::Request::Close { owner: OWNER, file: file.token });
    } else {
        opening(store, below);
    }
}
fn opening(store: &mut Store, below: &mut Below) {
    store.transcripts.drop.step = Step::Opening;
    below.transcripts.push(file::Request::OpenDirectory {
        owner: OWNER,
        root: store.directory.transcripts.expect("transcripts root").fd,
        name: super::name(store.transcripts.drop.task >> 12),
        no_follow: true,
    });
}
pub(crate) fn arrived(
    store: &mut Store,
    env: &Env<Limits>,
    arrived: Arrived,
    above: &mut Queue<Event>,
    below: &mut Below,
) {
    let fd = arrived.fd;
    let Some(event) = cut::arrival(arrived.event) else {
        transcripts::failed(store, None, CommitFailure::Transcript, above);
        return;
    };
    let step = core::mem::replace(&mut store.transcripts.drop.step, Step::Idle);
    let result = match step {
        Step::FileClose => match event {
            Arrival::Closed => {
                let _: Option<File> = store.transcripts.files.remove(&store.transcripts.drop.task);
                opening(store, below);
                Some(false)
            }
            Arrival::Opened(_) | Arrival::Missing | Arrival::Cut | Arrival::Synced | Arrival::Removed => None,
        },
        Step::Opening => match event {
            Arrival::Opened(token) => match fd {
                Some(fd) => {
                    store.transcripts.drop.directory = Some(Root { token, fd });
                    store.transcripts.drop.step = Step::Removing;
                    below.transcripts.push(file::Request::Remove {
                        owner: OWNER,
                        root: fd,
                        name: super::name(store.transcripts.drop.task),
                        directory: false,
                    });
                    Some(false)
                }
                None => None,
            },
            Arrival::Missing => Some(true),
            Arrival::Cut | Arrival::Synced | Arrival::Closed | Arrival::Removed => None,
        },
        Step::Removing => match event {
            Arrival::Removed | Arrival::Missing => {
                store.transcripts.drop.step = Step::Syncing;
                below.transcripts.push(file::Request::SyncDirectory {
                    owner: OWNER,
                    root: store.transcripts.drop.directory.expect("opened directory").fd,
                });
                Some(false)
            }
            Arrival::Opened(_) | Arrival::Cut | Arrival::Synced | Arrival::Closed => None,
        },
        Step::Syncing => match event {
            Arrival::Synced => {
                store.transcripts.drop.step = Step::DirectoryClose;
                below.transcripts.push(file::Request::Close {
                    owner: OWNER,
                    file: store.transcripts.drop.directory.expect("synced directory").token,
                });
                Some(false)
            }
            Arrival::Opened(_) | Arrival::Missing | Arrival::Cut | Arrival::Closed | Arrival::Removed => None,
        },
        Step::DirectoryClose => match event {
            Arrival::Closed => {
                store.transcripts.drop.directory = None;
                Some(true)
            }
            Arrival::Opened(_) | Arrival::Missing | Arrival::Cut | Arrival::Synced | Arrival::Removed => None,
        },
        Step::Idle => None,
    };
    match result {
        Some(true) => {
            store.transcripts.stage = Stage::Idle;
            super::write::fire(store, env, above, below);
        }
        Some(false) => {}
        None => transcripts::failed(store, None, CommitFailure::Transcript, above),
    }
}
