//! Memory-only changes provenance and archive continuations
//! (temper/docs/design/client/forge/records.md, Where each row came from).
#[cfg(test)]
mod tests;
use alloc::boxed::Box;
use jig_domain_core::Core;
use jig_domain_tasks as tasks;
use skein_lib::{List, Map, Queue, Token};
use temper_engine_domain_forge as forge;

const KEPT: u32 = 4096;
const ATTENDING: u32 = 32;

#[derive(Clone, Hash, Debug)]
struct From {
    goal: Option<forge::ChangeFrom>,
    chat: Option<forge::ChangeFrom>,
    milestone: Option<forge::ChangeFrom>,
    requester: Option<u64>,
}

impl From {
    fn empty() -> Self {
        Self { goal: None, chat: None, milestone: None, requester: None }
    }
}

#[derive(Hash, Debug)]
struct Entry {
    project: u32,
    task: u64,
    used: u64,
    next: Option<u64>,
    milestone: Option<u64>,
    from: From,
}

impl Entry {
    fn new(project: u32, task: u64) -> Self {
        Self { project, task, used: 0, next: Some(task), milestone: None, from: From::empty() }
    }

    fn accept(&mut self, core: &Core, text_bytes: u32, row: &tasks::TaskRecord) {
        if row.project != self.project {
            self.fail();
            return;
        }
        if row.number == self.task
            && let tasks::Party::Person(person) = row.requester
        {
            self.from.requester = Some(person);
        }
        let title = jig_domain_core::documents::chip_title(row, text_bytes.min(256));
        let named = forge::ChangeFrom { task: row.number, title: title.bytes };
        if self.milestone == Some(row.number) && tasks::gathering::executor(row.executor) {
            self.from.milestone = Some(named.clone());
        }
        if self.from.goal.is_none() && row.tracked.is_some() {
            self.from.goal = Some(named.clone());
            self.milestone = match row.requester {
                tasks::Party::Task(parent) => Some(parent),
                tasks::Party::Person(_) | tasks::Party::Deployment { .. } => None,
            };
        }
        self.next = match row.requester {
            tasks::Party::Task(parent) => Some(parent),
            tasks::Party::Person(_) | tasks::Party::Deployment { .. } => {
                if is_chat(core, row) {
                    self.from.chat = Some(named);
                }
                None
            }
        };
    }

    fn fail(&mut self) {
        self.next = None;
        self.from = From::empty();
    }
}

/// At most 4,096 change tasks, touched in document order; eviction discards no durable fact.
#[derive(Hash, Debug)]
pub struct Memory {
    rows: Map<u64, Entry>,
    clock: u64,
}

impl Memory {
    #[must_use]
    #[expect(clippy::new_without_default, reason = "step code uses an explicit constructor for the provenance cache")]
    pub fn new() -> Self {
        Self { rows: Map::with_capacity(KEPT), clock: 0 }
    }

    fn touch(&mut self, task: u64) {
        self.clock = self.clock.saturating_add(1);
        if let Some(entry) = self.rows.get_mut(&task) {
            entry.used = self.clock;
            return;
        }
        if self.rows.len() < KEPT {
            return;
        }
        let mut oldest = None;
        for (task, entry) in &self.rows {
            let candidate = (entry.used, *task);
            oldest = Some(match oldest {
                Some(previous) => candidate.min(previous),
                None => candidate,
            });
        }
        let (_, task) = oldest.expect("full provenance table");
        self.rows.remove(&task);
    }
}

/// Changes and row-part marks name a lineage root by the project's chat template.
fn is_chat(core: &Core, root: &tasks::TaskRecord) -> bool {
    for template in core.project_templates(root.project) {
        if template.number == 1 {
            return match template.executor {
                jig_domain_people::TemplateExecutor::Charter(charter) => {
                    root.executor == tasks::Executor::Agent { charter }
                }
                jig_domain_people::TemplateExecutor::Chosen => false,
            };
        }
    }
    false
}

pub(crate) fn live_chat(core: &Core, project: u32, task: u64) -> Option<u64> {
    let row = crate::task_lineage::live(core, task)?;
    let root = crate::task_lineage::live(core, row.root)?;
    if row.project == project
        && root.project == project
        && crate::task_lineage::requester(root).is_none()
        && is_chat(core, root)
    {
        Some(root.number)
    } else {
        None
    }
}

fn fit(bytes: &[u8]) -> Box<[u8]> {
    skein_lib::bytes::copy_of(skein_lib::bytes::utf8_prefix(bytes, 256))
}

fn live(core: &Core, depth: u32, text_bytes: u32, project: u32, task: u64) -> Option<Entry> {
    let mut entry = Entry::new(project, task);
    for _ in 0..=depth {
        let Some(next) = entry.next else { return Some(entry) };
        entry.accept(core, text_bytes, core.tasks.task(next)?);
    }
    if entry.next.is_none() { Some(entry) } else { None }
}

/// Live reads and archive continuations used to fill a changes document.
#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    pub live_depth: u32,
    pub read_depth: u32,
    pub text_bytes: u32,
}

fn get(memory: &mut Memory, core: &Core, bounds: Bounds, project: u32, task: u64, reads: &mut Queue<u64>) -> From {
    memory.touch(task);
    if let Some(entry) = live(core, bounds.live_depth, bounds.text_bytes, project, task) {
        memory.rows.insert(task, entry).expect("touched provenance slot");
    }
    if !memory.rows.contains_key(&task) {
        memory.rows.insert(task, Entry::new(project, task)).expect("touched provenance slot");
    }
    let entry = memory.rows.get_mut(&task).expect("provenance inserted");
    entry.used = memory.clock;
    advance(core, bounds.read_depth, bounds.text_bytes, entry, reads);
    if entry.next.is_none() { entry.from.clone() } else { From::empty() }
}

fn advance(core: &Core, depth: u32, text_bytes: u32, entry: &mut Entry, reads: &mut Queue<u64>) {
    for _ in 0..=depth {
        let Some(task) = entry.next else { return };
        if let Some(row) = core.tasks.task(task) {
            entry.accept(core, text_bytes, row);
        } else {
            reads.push(task);
            return;
        }
    }
    entry.fail();
}

/// Archive read intents followed by the subjects whose documents need rebuilding.
#[derive(Debug)]
#[must_use]
pub struct Loaded {
    pub reads: Queue<u64>,
    pub subjects: List<Token>,
}

/// Resume every change waiting for this ancestor; an absent or failed row leaves no names.
pub fn loaded(
    memory: &mut Memory,
    core: &Core,
    depth: u32,
    text_bytes: u32,
    task: u64,
    row: Option<Box<tasks::TaskRecord>>,
) -> Loaded {
    let mut reads = Queue::uncapped();
    let mut waiting = List::with_capacity(KEPT);
    for (change, entry) in &memory.rows {
        if entry.next == Some(task) {
            waiting.push(*change).expect("one continuation per held change");
        }
    }
    let mut subjects = List::with_capacity(KEPT);
    for change in waiting.into_boxed() {
        let entry = memory.rows.get_mut(&change).expect("held continuation");
        match &row {
            Some(row) if row.number == task => {
                entry.accept(core, text_bytes, row);
                advance(core, depth, text_bytes, entry, &mut reads);
            }
            Some(_) | None => entry.fail(),
        }
        let subject = Token::new(forge::changes_subject(entry.project));
        if !subjects.as_slice().contains(&subject) {
            subjects.push(subject).expect("no more projects than changes");
        }
    }
    Loaded { reads, subjects }
}

/// Name each change’s related tasks and its signers, returning archive read intents in document order.
#[must_use]
#[expect(clippy::manual_map, reason = "step code matches optional names without closures")]
pub fn fill(memory: &mut Memory, core: &Core, bounds: Bounds, party: u64, view: &mut forge::ChangesView) -> Queue<u64> {
    let mut reads = Queue::uncapped();
    for queue in &mut view.queues {
        for row in &mut queue.changes {
            let from = get(memory, core, bounds, view.project, row.task, &mut reads);
            row.goal = from.goal;
            row.chat = from.chat;
            row.milestone = from.milestone;
        }
        if let Some(row) = &mut queue.in_flight {
            let from = get(memory, core, bounds, view.project, row.member, &mut reads);
            row.goal = from.goal;
            row.chat = from.chat;
            row.milestone = from.milestone;
        }
    }
    for rows in [&mut view.landed, &mut view.landed_default] {
        for row in rows.iter_mut() {
            let from = get(memory, core, bounds, view.project, row.task, &mut reads);
            row.goal = from.goal;
            row.chat = from.chat;
            row.milestone = from.milestone;
            for sign in &mut row.signed {
                sign.name = match core.people.member_name(view.project, sign.person) {
                    Some(name) => Some(fit(name)),
                    None => None,
                };
            }
        }
    }
    let mut attending = List::with_capacity(ATTENDING);
    let mut more = 0_u32;
    for row in core::mem::replace(&mut view.attending, Box::new([])) {
        let from = get(memory, core, bounds, view.project, row.task, &mut reads);
        if from.goal.is_some() || from.chat.is_some() {
            continue;
        }
        if let temper_client_protocol_wire::v1::Attention::ForgeHeld(_) = &row.attention
            && from.requester != Some(party)
        {
            continue;
        }
        if attending.push(row).is_err() {
            more = more.checked_add(1).expect("attending rows bounded by changes");
        }
    }
    view.attending = attending.into_boxed();
    view.attending_more = more;
    reads
}
