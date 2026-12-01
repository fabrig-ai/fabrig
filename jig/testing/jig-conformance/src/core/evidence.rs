//! Evidence supplied by an adapter without linking its root or connectors.
use crate::referee as r;
use jig_domain_core_vocabulary as core;
use std::collections::{BTreeMap, BTreeSet, VecDeque, btree_map};

/// Borrowed core records, submitted mutations, and connector evidence.
#[derive(Debug, Default)]
pub struct Store<'a> {
    pub applied: u64,
    pub rows: Rows<'a>,
    pub pending: VecDeque<Commit<'a>>,
    pub effects: Effects,
}

/// Core rows in key order, borrowed for the lifetime of one observation.
#[derive(Debug)]
pub struct Rows<'a>(RowIndex<'a>);

#[derive(Debug)]
enum RowIndex<'a> {
    Map(BTreeMap<core::Key, &'a core::Record>),
    Ordered(Vec<(&'a core::Key, &'a core::Record)>),
}

impl Default for Rows<'_> {
    fn default() -> Self {
        Self(RowIndex::Map(BTreeMap::new()))
    }
}

impl<'a> From<BTreeMap<core::Key, &'a core::Record>> for Rows<'a> {
    fn from(rows: BTreeMap<core::Key, &'a core::Record>) -> Self {
        Self(RowIndex::Map(rows))
    }
}

impl<'a> Rows<'a> {
    /// The adapter already has unique keys in ascending core key order.
    /// Retain those keys by reference instead of sorting and rebuilding a tree.
    pub fn ordered(rows: impl IntoIterator<Item = (&'a core::Key, &'a core::Record)>) -> Self {
        Self(RowIndex::Ordered(rows.into_iter().collect()))
    }

    pub fn iter(&self) -> impl Iterator<Item = (&core::Key, &'a core::Record)> {
        match &self.0 {
            RowIndex::Map(rows) => RowIter::Map(rows.iter()),
            RowIndex::Ordered(rows) => RowIter::Ordered(rows.iter()),
        }
    }

    pub fn keys(&self) -> impl Iterator<Item = &core::Key> {
        self.iter().map(|(key, _)| key)
    }

    pub fn values(&self) -> impl Iterator<Item = &'a core::Record> {
        self.iter().map(|(_, row)| row)
    }

    #[must_use]
    pub fn get(&self, key: &core::Key) -> Option<&'a core::Record> {
        match &self.0 {
            RowIndex::Map(rows) => rows.get(key).copied(),
            RowIndex::Ordered(rows) => rows.binary_search_by(|(found, _)| (*found).cmp(key)).ok().map(|i| rows[i].1),
        }
    }

    #[must_use]
    pub fn contains_key(&self, key: &core::Key) -> bool {
        self.get(key).is_some()
    }
}

enum RowIter<'s, 'a> {
    Map(btree_map::Iter<'s, core::Key, &'a core::Record>),
    Ordered(std::slice::Iter<'s, (&'a core::Key, &'a core::Record)>),
}

impl<'s, 'a: 's> Iterator for RowIter<'s, 'a> {
    type Item = (&'s core::Key, &'a core::Record);

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Map(rows) => rows.next().map(|(key, row)| (key, *row)),
            Self::Ordered(rows) => rows.next().copied(),
        }
    }
}

/// One atomic decision in the application's store.
#[derive(Debug)]
pub struct Commit<'a> {
    pub number: u64,
    pub writes: Vec<Write<'a>>,
}

/// The core part of a submitted mutation.
#[derive(Debug, PartialEq, Eq)]
pub enum Write<'a> {
    Save(&'a core::Record),
    Erase(core::Key),
    DropHistory {
        task: u64,
    },
    DropTranscript {
        task: u64,
    },
    Other,
    /// A bulk mutation whose individual core keys are not listed.
    Refresh,
}

/// One submitted commit's core part (an adapter's `submitted` reads no other).
#[must_use]
pub fn commit<'a, W: 'a>(number: u64, writes: &'a [W], write: impl FnMut(&'a W) -> Write<'a>) -> Commit<'a> {
    Commit { number, writes: writes.iter().map(write).collect() }
}

/// Borrow core rows and translate submitted writes; the adapter adds connector evidence.
#[must_use]
pub fn view<'a, R: 'a, W: 'a>(
    applied: u64,
    rows: impl IntoIterator<Item = &'a R>,
    pending: impl IntoIterator<Item = (u64, &'a [W])>,
    row: impl FnMut(&'a R) -> Option<&'a core::Record>,
    mut write: impl FnMut(&'a W) -> Write<'a>,
) -> Store<'a> {
    Store {
        applied,
        rows: Rows(RowIndex::Map(rows.into_iter().filter_map(row).map(|row| (row.key(), row)).collect())),
        pending: pending.into_iter().map(|(number, writes)| commit(number, writes, &mut write)).collect(),
        ..Store::default()
    }
}

/// Connector facts translated by the owning adapter.
#[derive(Clone, Debug, Default)]
pub struct Effects {
    /// Application rows whose ownership is checked alongside the core rows.
    pub naming: Vec<r::Naming>,
    pub receipts: BTreeSet<r::Receipt>,
    pub attempts: BTreeMap<(u16, r::EffectKey), (u32, u64)>,
    pub held_effects: BTreeSet<(u16, r::EffectKey)>,
    pub settled_effects: BTreeSet<(u16, r::EffectKey)>,
    pub decisions: Vec<r::Decision>,
    pub proposals: BTreeMap<u64, (u16, Effect)>,
}

/// The effect fields needed to associate an accepted proposal with its decision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Effect {
    pub kind: u16,
    pub target: u64,
    pub purpose: u64,
}

/// Connector-owned parts of the independently configured referee policy.
#[derive(Clone, Debug, Default)]
pub struct ConnectorPolicy {
    pub kinds: BTreeMap<(u16, u16), r::Kind>,
    pub owned: Vec<(u16, r::Pattern)>,
}

/// A revision named explicitly in a connector's durable procedure step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedRevision {
    pub connector: u16,
    pub owner: u64,
    pub step: u16,
    pub task: u64,
    pub revision: u64,
    pub priority: bool,
}

/// The host fields an application's prepared assignment exposes to the referee.
#[derive(Clone, Copy, Debug)]
pub struct Assignment {
    pub task: u64,
    pub attempt: u64,
    pub conversation: u64,
    pub resumed: bool,
    pub budget: u64,
    pub settings: u32,
}
