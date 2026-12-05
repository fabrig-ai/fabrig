//! The notes child's store and caller vocabulary (jig's domain/engine/decisions.md, section 1.6, and domain/engine/briefs.md, section 2
//! ). The parent commits writes and returns bounded loads.

use crate::{LineChange, LineRange};
use alloc::boxed::Box;
pub use jig_domain_contract::ops::notes::{Author, Last, New, Pattern, Refusal, Scope};
use skein_lib::{List, Token, Wall};

/// A note kept in the store and loaded on demand.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Entry {
    pub name: u64,
    pub scope: Scope,
    pub description: Box<[u8]>,
    pub body: Box<[u8]>,
    pub references: List<u64>,
    pub author: Author,
    pub revision: u32,
    /// Wall time of the decision that last saved this entry.
    pub changed: Wall,
}

/// The durable line used to load a scope's index without its bodies.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Line {
    pub scope: Scope,
    pub name: u64,
    pub description: Box<[u8]>,
    pub revision: u32,
}

/// A child's ordered store key.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Key {
    /// The entry, globally named.
    Entry { name: u64 },
    /// One line of a scope's index.
    Line { scope: Scope, name: u64 },
}

/// A durable record, encoded by the parent's store layer.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Record {
    /// One entry.
    Entry(Entry),
    /// One scope index line.
    Line(Line),
}

impl Record {
    /// The durable address of this entry or scope line (domain/engine/decisions.md, 1.6).
    #[must_use]
    pub fn key(&self) -> Key {
        match self {
            Self::Entry(row) => Key::Entry { name: row.name },
            Self::Line(row) => Key::Line { scope: row.scope.clone(), name: row.name },
        }
    }
}

/// Which records to load, starting after a previous page's cursor.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Range {
    /// Every index line in the project, goal and resource scopes, in key order.
    Project { project: u32, after: Option<Key> },
    /// All goal scope index lines, in key order.
    Goals { after: Option<Key> },
    /// A globally named entry.
    Entry { name: u64 },
    /// The lines of one scope.
    Lines { scope: Scope, after: Option<u64> },
}

impl Range {
    /// Whether this range admits the given key (jig/docs/design/protocol/store/keys.md, 1.3).
    #[must_use]
    pub fn contains(&self, key: &Key) -> bool {
        match self {
            Self::Project { project, after } => match key {
                Key::Line { scope, .. } => {
                    let in_project = match scope {
                        Scope::Deployment | Scope::Party { .. } => false,
                        Scope::Project { project: found }
                        | Scope::Goal { project: found, .. }
                        | Scope::Resources { project: found, .. } => project == found,
                    };
                    in_project && past(key, after.as_ref())
                }
                Key::Entry { .. } => false,
            },
            Self::Goals { after } => match key {
                Key::Line { scope: Scope::Goal { .. }, .. } => past(key, after.as_ref()),
                Key::Entry { .. } | Key::Line { .. } => false,
            },
            Self::Entry { name } => match key {
                Key::Entry { name: found } => name == found,
                Key::Line { .. } => false,
            },
            Self::Lines { scope, after } => match key {
                Key::Line { scope: found, name } => {
                    let past = match after {
                        Some(cursor) => name > cursor,
                        None => true,
                    };
                    scope == found && past
                }
                Key::Entry { .. } => false,
            },
        }
    }
}

fn past(key: &Key, after: Option<&Key>) -> bool {
    match after {
        Some(cursor) => key > cursor,
        None => true,
    }
}

/// Bounded records returned for one load.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Rows {
    pub records: List<Record>,
}

/// How entries are recalled from the store.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Recall {
    /// A globally named entry.
    Name { name: u64 },
    /// Entries whose descriptions contain `query`, in scope order.
    Search { scopes: List<Scope>, query: Box<[u8]> },
}

/// A party's change to an existing note.
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum Change {
    /// Replace the contents seen at `recalled`.
    Correct { description: Box<[u8]>, body: Box<[u8]>, references: List<u64>, recalled: u32 },
    /// Remove the entry seen at `recalled`.
    Delete { recalled: u32 },
}

/// Counts for a charter walk, including any pages erased before a failure.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Erased {
    pub scopes: u64,
    pub notes: u64,
}

/// The child's reasons for ending a charter walk early.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CharterRefusal {
    Busy,
    InvalidPage,
    LoadFailed,
}

/// Events from the parent and the store.
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum Event {
    /// Drop project notes (jig/docs/design/domain/engine/briefs.md, 2).
    DropProject { owner: Token, project: u32 },
    /// Erase notes in goal scopes owned by tasks of this charter.
    EraseCharter { owner: Token, charter: u32 },
    /// The scopes on this page whose tasks have the named executor, in order.
    CharterMatched { owner: Token, scopes: List<Scope> },
    /// Lines in the requested scopes, capped to `most`, with a remainder count.
    Index { owner: Token, scopes: List<Scope>, most: u32 },
    /// One zero-based page of entries by name or description search.
    Recall { owner: Token, by: Recall, page: u32 },
    /// Write an entry, naming the revision this writer recalled, if any.
    Write { owner: Token, entry: New, recalled: Option<u32> },
    /// Replace body lines, then optionally set the resulting first line.
    WriteLines { owner: Token, entry: New, recalled: u32, range: LineRange, first_line: Option<Box<[u8]>> },
    /// Correct or delete an entry on a party's request.
    Edit { owner: Token, party: u64, name: u64, scope: Scope, change: Change },
    /// The parent could not load the requested store page.
    LoadFailed { owner: Token },
    /// A bounded store page for the load with this owner.
    Loaded { owner: Token, rows: Rows, more: bool },
}

/// Requests to the parent, including writes in the current decision.
#[derive(PartialEq, Eq, Debug)]
pub enum Request {
    /// Project notes are dropped (jig/docs/design/domain/engine/briefs.md, 2).
    ProjectDropped { owner: Token },
    /// Determine which of the page's distinct goal scopes belong to the charter.
    CheckCharter { owner: Token, charter: u32, scopes: List<Scope> },
    /// The walk ended; preceding pages are not rolled back on failure.
    CharterFinished { owner: Token, erased: Erased, result: Result<(), CharterRefusal> },
    /// The requested index and the number of lines beyond it.
    Indexed { owner: Token, lines: List<Line>, more: u32 },
    /// One page of recalled entries; `more` says another page exists.
    Recalled { owner: Token, entries: List<Entry>, more: bool },
    /// Save a record under its own key in this decision.
    Save { record: Record },
    /// Erase a record under its own key in this decision.
    Erase { key: Key },
    /// Load one bounded page, echoing the owner in its answer.
    Load { owner: Token, range: Range },
    /// The write committed by this decision will put the entry at revision.
    Written { owner: Token, name: u64, revision: u32, change: LineChange },
    /// The deletion committed by this decision will remove the entry.
    Deleted { owner: Token, name: u64 },
    /// A call changed nothing.
    Refused { owner: Token, why: Refusal },
}
