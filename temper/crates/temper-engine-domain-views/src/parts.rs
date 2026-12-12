//! Make row parts from the ask and bounded note loads
//! (temper/docs/design/client/forge/parts.md, 2–4).
use alloc::boxed::Box;
use jig_domain_contract::parts::TaskFacts;
use jig_domain_core as core;
use jig_domain_core::documents::{self as d, MadePart, PartFailure, TaskLine};
use jig_domain_core_vocabulary::notes;
use jig_domain_core_vocabulary::tasks;
use skein_lib::{List, Map, Queue, Set, Token, Wall};
use temper_client_protocol_wire::{self as wire, v1::NeedNode};
use temper_engine_domain_forge as forge;
use temper_engine_domain_forge::parts as encode;
use temper_engine_domain_store::{CoreRange, Range};

mod attention;
pub(crate) mod doing;
#[cfg(test)]
pub(crate) use attention::doing_tests;
mod load;
mod milestones;
mod need;
mod work;
pub use attention::{change_erased, change_saved, restored};
pub use load::{failed, loaded};
use milestones::milestone;
pub use need::{card_path, make as need_part};
pub use temper_client_protocol_wire::v1::NeedPart;

const KEPT: u32 = 4096;

#[derive(Hash, Debug)]
pub struct Memory {
    tick: u64,
    epoch: u64,
    entries: Map<u64, Entry>,
    attention: attention::Marks,
    refused: Full,
}

/// The admission pools with no room for a part load.
#[derive(Clone, Copy, Hash, Debug)]
pub struct Full {
    pub archive: bool,
    pub loads: bool,
}
impl Full {
    const NONE: Self = Self { archive: false, loads: false };

    const fn any(self) -> bool {
        self.archive || self.loads
    }

    fn include(&mut self, other: Self) {
        self.archive |= other.archive;
        self.loads |= other.loads;
    }
}

#[derive(Hash, Debug)]
struct Entry {
    project: u32,
    used: u64,
    notes: Option<Notes>,
}
#[derive(Clone, Hash, Debug)]
struct Notes {
    report: Option<(Box<[u8]>, Wall)>,
    document: Option<Box<[u8]>>,
}
impl Memory {
    #[must_use]
    #[expect(clippy::new_without_default, reason = "step code uses an explicit constructor for the kept parts")]
    pub fn new() -> Self {
        Self {
            tick: 0,
            epoch: 0,
            entries: Map::with_capacity(KEPT),
            attention: attention::Marks::new(),
            refused: Full::NONE,
        }
    }

    /// Report room once all pools that refused a completed parts answer have room.
    #[must_use]
    pub fn reclaimed(&mut self, full: Full) -> bool {
        if !self.refused.any() || (self.refused.archive && full.archive) || (self.refused.loads && full.loads) {
            return false;
        }
        self.refused = Full::NONE;
        true
    }

    fn entry(&mut self, project: u32, task: u64) -> &mut Entry {
        self.tick = self.tick.checked_add(1).expect("part use counter");
        if !self.entries.contains_key(&task) {
            if self.entries.len() == KEPT {
                let mut oldest = None;
                for (number, entry) in &self.entries {
                    let key = (entry.used, *number);
                    if oldest.is_none() || Some(key) < oldest {
                        oldest = Some(key);
                    }
                }
                self.entries.remove(&oldest.expect("full kept table").1);
            }
            self.entries.insert(task, Entry { project, used: self.tick, notes: None }).expect("kept room");
        }
        let entry = self.entries.get_mut(&task).expect("kept entry");
        assert!(entry.project == project, "task numbers name one project");
        entry.used = self.tick;
        entry
    }
}

#[derive(Hash, Debug)]
pub struct Inputs {
    pub card_paths: Map<u64, List<NeedNode>>,
    pub recipe_words: Map<u64, Box<[u8]>>,
}

#[derive(Hash, Debug)]
pub struct Flight {
    connector: u16,
    ask: core::PartsAsk,
    inputs: Inputs,
    made: List<MadePart>,
    refused: Full,
    row: u32,
    kind: u32,
    phase: Phase,
}
#[derive(Hash, Debug)]
enum Phase {
    Making,
    Index(NoteLoad),
    Note(NoteLoad, u64),
}
#[derive(Hash, Debug)]
struct NoteLoad {
    project: u32,
    task: u64,
    epoch: u64,
    after: Option<u64>,
    next: bool,
    names: Queue<u64>,
    best: Option<(Wall, u64)>,
    kept: Notes,
}

enum Making {
    Made(MadePart),
    Load(Phase, Range),
}

/// The result of advancing a parts read. The root owns the load slot and all delivery.
#[derive(Debug)]
#[must_use]
pub enum Next {
    Lines { connector: u16, token: Token, parts: List<MadePart> },
    Load { flight: Box<Flight>, range: Range },
}

pub fn ask(
    memory: &mut Memory,
    forge: &forge::Domain,
    forge_connector: u16,
    connector: u16,
    ask: core::PartsAsk,
    inputs: Inputs,
    full: Full,
) -> Next {
    let flight = Flight {
        connector,
        ask,
        inputs,
        made: List::uncapped(),
        refused: Full::NONE,
        row: 0,
        kind: 0,
        phase: Phase::Making,
    };
    drive(memory, forge, forge_connector, full, Box::new(flight))
}

fn push(flight: &mut Flight, part: MadePart) {
    flight.made.push(part).expect("ask shape");
    flight.kind = flight.kind.checked_add(1).expect("bounded kinds");
    if flight.kind == flight.ask.kinds.len() {
        flight.kind = 0;
        flight.row = flight.row.checked_add(1).expect("bounded rows");
    }
}
fn drive(
    memory: &mut Memory,
    forge: &forge::Domain,
    forge_connector: u16,
    full: Full,
    mut flight: Box<Flight>,
) -> Next {
    let kinds = flight.ask.kinds.len();
    let rows = flight.ask.rows.len();
    let first_row = if kinds == 0 { rows } else { flight.row };
    for row in first_row..rows {
        for kind in flight.kind..kinds {
            let row = flight.ask.rows.get(row).expect("ask row");
            let facts = flight.ask.facts.get(flight.row).expect("ask row facts");
            assert_eq!(facts.task, row.chip.number, "facts follow their row");
            let kind = flight.ask.kinds.get(kind).expect("ask kind");
            let made = if flight.connector == forge_connector
                && kind.owner == wire::FORGE
                && kind.version == wire::CLIENT_VERSION
            {
                make(memory, forge, row, facts, &flight.inputs, kind.kind)
            } else {
                unreadable()
            };
            match made {
                Making::Made(part) => push(&mut flight, part),
                Making::Load(phase, range) if !full.any() => {
                    flight.phase = phase;
                    return Next::Load { flight, range };
                }
                Making::Load(..) => {
                    flight.refused.include(full);
                    push(&mut flight, MadePart::Failed(PartFailure::Busy));
                }
            }
        }
    }
    // Do not advertise room before all Busy answers from the flight are queued.
    memory.refused.include(flight.refused);
    Next::Lines { connector: flight.connector, token: flight.ask.token, parts: flight.made }
}

fn encoded(value: Option<Box<[u8]>>) -> Making {
    Making::Made(match value {
        Some(bytes) => MadePart::Made(bytes),
        None => MadePart::Failed(PartFailure::TooLarge),
    })
}
fn nothing() -> Making {
    Making::Made(MadePart::Nothing)
}
fn unreadable() -> Making {
    Making::Made(MadePart::Failed(PartFailure::Unreadable))
}
fn note_load(memory: &Memory, project: u32, task: u64) -> Making {
    Making::Load(
        Phase::Index(NoteLoad {
            project,
            task,
            epoch: memory.epoch,
            after: None,
            next: false,
            names: Queue::uncapped(),
            best: None,
            kept: Notes { report: None, document: None },
        }),
        Range::Core(CoreRange::ApplicationNotes(notes::Range::Lines {
            scope: notes::Scope::Goal { project, goal: task },
            after: None,
        })),
    )
}
fn make(
    memory: &mut Memory,
    forge: &forge::Domain,
    row: &TaskLine,
    facts: &TaskFacts,
    inputs: &Inputs,
    kind: u32,
) -> Making {
    let task = row.chip.number;
    match kind {
        wire::GOAL_PART | wire::CHAT_PART => {
            let Some(kept) = memory.entry(row.project, task).notes.clone() else {
                return note_load(memory, row.project, task);
            };
            if kind == wire::CHAT_PART {
                return encoded(encode::chat(kept.document.as_deref()));
            }
            let milestone = match row.requester {
                tasks::Party::Task(parent) => {
                    let live = facts.requester_chain.get(0);
                    let is_milestone = match live {
                        Some(row) if row.number == parent => tasks::gathering::executor(row.executor),
                        Some(_) | None => match forge.milestone(parent) {
                            Some(parent) => parent.project == row.project,
                            None => false,
                        },
                    };
                    if is_milestone { Some(parent) } else { None }
                }
                tasks::Party::Person(_) | tasks::Party::Deployment { .. } => None,
            };
            let own_branch = forge.holds_goal_branch(task);
            let reds_owed = forge.goal_reds_owed(row.project, task);
            encoded(encode::goal(
                kept.report.as_ref(),
                milestone,
                own_branch,
                attention::goal(forge, row, facts, reds_owed),
                forge.goal_closing(task),
                reds_owed,
                facts.root.is_some().then_some(facts.live_delegates),
            ))
        }
        wire::MILESTONE_PART => milestone(memory, forge, row, facts),
        wire::CHANGE_PART => {
            let child = change_child(forge, row);
            #[expect(clippy::manual_map, reason = "step code borrows the child name without a closure")]
            let recipe = match child {
                Some(child) => Some(child.name.as_ref()),
                None => None,
            };
            let (landing, step, word) = match attention::change_in(forge, task, row.project) {
                Some(change) => {
                    let (step, word) = doing::display(forge, change, None);
                    (change.goal_branch_landing, step, word)
                }
                None => {
                    #[expect(clippy::manual_map, reason = "step code borrows the supplied word without a closure")]
                    let word = match child {
                        Some(child) => child.doing.as_deref(),
                        None => match inputs.recipe_words.get(&task) {
                            Some(word) => Some(word.as_ref()),
                            None => None,
                        },
                    };
                    (None, None, word)
                }
            };
            encoded(encode::change(attention::change(forge, row, facts), landing, recipe, step, word))
        }
        wire::NEED_PART => match need::of(forge, row, facts, inputs.card_paths.get(&task)) {
            Some(part) => encoded(encode::need(&part)),
            None => nothing(),
        },
        wire::WORK_PART => work::make(forge, row, facts),
        _ => unreadable(),
    }
}

fn change_child<'a>(forge: &'a forge::Domain, row: &TaskLine) -> Option<&'a forge::ChildRecipe> {
    let tasks::Party::Task(parent) = row.requester else { return None };
    let parent = attention::change_in(forge, parent, row.project)?;
    forge::ChildRecipe::for_task(&parent.child_recipes, row.chip.number)
}

pub fn saved(memory: &mut Memory, record: &core::Record) {
    if let core::Record::Notes(record) = record {
        let scope = match record {
            notes::Record::Entry(row) => &row.scope,
            notes::Record::Line(row) => &row.scope,
        };
        invalidate(memory, scope);
    }
}
fn invalidate(memory: &mut Memory, scope: &notes::Scope) {
    memory.epoch = memory.epoch.checked_add(1).expect("note epoch");
    if let notes::Scope::Goal { goal, .. } = scope
        && let Some(entry) = memory.entries.get_mut(goal)
    {
        entry.notes = None;
    }
}
pub fn erased(memory: &mut Memory, key: &core::Key, projects: &Set<u32>) {
    if let core::Key::Notes(key) = key {
        match key {
            notes::Key::Line { scope, .. } => invalidate(memory, scope),
            notes::Key::Entry { .. } => {
                memory.epoch = memory.epoch.checked_add(1).expect("note epoch");
                let mut affected = List::uncapped();
                for (task, entry) in &memory.entries {
                    if projects.contains(&entry.project) {
                        affected.push(*task).expect("kept task count");
                    }
                }
                for task in affected.into_boxed() {
                    memory.entries.get_mut(&task).expect("affected entry").notes = None;
                }
            }
        }
    }
}

/// Entry erasures omit scope; their decision's index writes name the project.
#[must_use]
pub fn note_projects(requests: &Queue<core::Request>) -> Set<u32> {
    let mut projects = Set::with_capacity(requests.len());
    for output in requests {
        let core::Request::Write(write) = output else { continue };
        let scope = if let core::Write::Save(core::Record::Notes(record)) = write {
            match record {
                notes::Record::Entry(entry) => Some(&entry.scope),
                notes::Record::Line(line) => Some(&line.scope),
            }
        } else if let core::Write::Erase(core::Key::Notes(notes::Key::Line { scope, .. })) = write {
            Some(scope)
        } else {
            None
        };
        if let Some(
            notes::Scope::Goal { project, .. }
            | notes::Scope::Project { project }
            | notes::Scope::Resources { project, .. },
        ) = scope
        {
            projects.insert(*project).expect("decision projects");
        }
    }
    projects
}
