//! Entity storage (runtime/lib.md, 3): slots and lists grow as
//! they fill, never past the admission limit for their entity kind, and
//! the entities are walked in slot order.

#![expect(
    clippy::disallowed_types,
    reason = "a slab's slots and lists are Vecs grown exactly as they fill, never past its cap"
)]

use alloc::vec::Vec;
use core::hash::{Hash, Hasher};
use core::iter::Enumerate;
use core::mem::size_of;
use core::slice;

use crate::Id;
use crate::growth::grown;
use crate::length::usize_of;

/// Entities of one kind, named by `Id<T>`.
///
/// Inserting into a full slab hands the value back: that is the refusal.
/// Retiring an entity marks it; it stays reachable through its handle until
/// `reclaim`, which the loop calls once per iteration, so every entity present
/// when an iteration begins can be looked up until the iteration ends.
#[derive(Debug)]
pub struct Slab<T> {
    slots: Vec<Slot<T>>,
    /// Reclaimed vacant slots, the next one to fill last.
    free: Vec<u32>,
    /// Slots retired since the last reclaim.
    retired: Vec<u32>,
    capacity: u32,
    len: u32,
}

#[derive(Debug)]
enum Slot<T> {
    /// The next entity here gets `generation`.
    Vacant {
        generation: u32,
    },
    Occupied {
        generation: u32,
        retired: bool,
        value: T,
    },
    /// Its generation would wrap: never used again, so no handle is reused.
    Spent,
}

impl<T> Slab<T> {
    /// Starts without allocating; slots and lists grow as they fill, up to
    /// `capacity`, and keep their storage when reclaimed.
    #[must_use]
    pub fn with_capacity(capacity: u32) -> Slab<T> {
        Slab { slots: Vec::new(), free: Vec::new(), retired: Vec::new(), capacity, len: 0 }
    }

    /// The heap a slab of `capacity` takes itself, its slots and its lists of
    /// free and retired slots, or `None` past a `u64`. What its entities own
    /// is theirs to count.
    #[must_use]
    pub fn price(capacity: u32) -> Option<u64> {
        let slot = u64::try_from(size_of::<Slot<T>>()).ok()?;
        let lists = u64::try_from(size_of::<u32>()).ok()?.checked_mul(2)?;
        u64::from(capacity).checked_mul(slot.checked_add(lists)?)
    }

    #[must_use]
    pub const fn capacity(&self) -> u32 {
        self.capacity
    }

    /// Raises the capacity in place, allocating nothing (runtime/lib-containers.md, 1).
    pub fn raise(&mut self, capacity: u32) {
        assert!(capacity >= self.capacity(), "a capacity never falls");
        self.capacity = capacity;
    }

    /// Entities present, retired ones included until they are reclaimed.
    #[must_use]
    pub const fn len(&self) -> u32 {
        self.len
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Whether an insert would be refused.
    #[must_use]
    pub fn is_full(&self) -> bool {
        self.free.is_empty() && self.slots.len() == usize_of(self.capacity)
    }

    /// Stores `value` and names it, or hands it back when the slab is full.
    pub fn insert(&mut self, value: T) -> Result<Id<T>, T> {
        let slot = match self.free.pop() {
            Some(slot) => slot,
            None => {
                if self.slots.len() == usize_of(self.capacity) {
                    return Err(value);
                }
                if self.slots.len() == self.slots.capacity() {
                    self.slots.reserve_exact(growth(self.slots.len(), self.capacity));
                }
                let slot = u32::try_from(self.slots.len()).expect("fewer slots than the capacity");
                self.slots.push(Slot::Vacant { generation: 0 });
                slot
            }
        };
        let entry = self.slots.get_mut(usize_of(slot)).expect("free slots are in range");
        let generation = match entry {
            Slot::Vacant { generation } => *generation,
            Slot::Occupied { .. } | Slot::Spent => unreachable!("the free list holds vacant slots only"),
        };
        *entry = Slot::Occupied { generation, retired: false, value };
        self.len = self.len.checked_add(1).expect("no more entities than slots");
        Ok(Id::new(slot, generation))
    }

    /// The entity `id` names, or `None` if it has been reclaimed.
    #[must_use]
    pub fn get(&self, id: Id<T>) -> Option<&T> {
        match self.slots.get(usize_of(id.slot()))? {
            Slot::Occupied { generation, retired: _, value } => (*generation == id.generation()).then_some(value),
            Slot::Vacant { .. } | Slot::Spent => None,
        }
    }

    /// The entity `id` names, or `None` if it has been reclaimed.
    #[must_use]
    pub fn get_mut(&mut self, id: Id<T>) -> Option<&mut T> {
        match self.slots.get_mut(usize_of(id.slot()))? {
            Slot::Occupied { generation, retired: _, value } => (*generation == id.generation()).then_some(value),
            Slot::Vacant { .. } | Slot::Spent => None,
        }
    }

    /// Marks a live entity for reclaiming. It stays reachable until
    /// `reclaim`. Retiring anything else is a bug.
    pub fn retire(&mut self, id: Id<T>) {
        let entry = self.slots.get_mut(usize_of(id.slot())).expect("a handle names a slot of its slab");
        match entry {
            Slot::Occupied { generation, retired, value: _ } => {
                assert!(*generation == id.generation(), "only a live entity is retired");
                assert!(!*retired, "an entity is retired once");
                *retired = true;
            }
            Slot::Vacant { .. } | Slot::Spent => unreachable!("only a live entity is retired"),
        }
        if self.retired.len() == self.retired.capacity() {
            self.retired.reserve_exact(growth(self.retired.len(), self.capacity));
        }
        self.retired.push(id.slot());
    }

    /// Borrow the first non-retired entry at or after `slot`, by slot number.
    /// Returns the next slot to read, the entry's handle, and the entry.
    #[must_use]
    pub fn live_from(&self, slot: u32) -> Option<(u32, Id<T>, &T)> {
        if self.is_empty() {
            return None;
        }
        for (slot, entry) in self.slots.iter().enumerate().skip(usize_of(slot)) {
            match entry {
                Slot::Occupied { generation, retired: false, value } => {
                    let slot = u32::try_from(slot).ok()?;
                    return Some((slot.checked_add(1)?, Id::new(slot, *generation), value));
                }
                Slot::Occupied { retired: true, .. } | Slot::Vacant { .. } | Slot::Spent => {}
            }
        }
        None
    }

    /// Its entities with their handles, in slot order, those retired since
    /// the last `reclaim` included: their handles still reach them.
    pub fn iter(&self) -> Iter<'_, T> {
        Iter { slots: self.slots.iter().enumerate(), left: self.len }
    }

    /// Mutably borrow the same entries as `iter`, in slot order.
    pub fn iter_mut(&mut self) -> IterMut<'_, T> {
        IterMut { slots: self.slots.iter_mut().enumerate(), left: self.len }
    }

    /// Frees the slots of every retired entity: the reclaim point, once per
    /// iteration, after every step.
    pub fn reclaim(&mut self) {
        // Bounded: each slot is retired at most once between reclaims.
        while let Some(slot) = self.retired.pop() {
            let entry = self.slots.get_mut(usize_of(slot)).expect("retired slots are in range");
            let next = match entry {
                Slot::Occupied { generation, retired: true, value: _ } => generation.checked_add(1),
                Slot::Occupied { retired: false, .. } | Slot::Vacant { .. } | Slot::Spent => {
                    unreachable!("the retired list holds retired entities only")
                }
            };
            *entry = match next {
                Some(generation) => {
                    if self.free.len() == self.free.capacity() {
                        self.free.reserve_exact(growth(self.free.len(), self.capacity));
                    }
                    self.free.push(slot);
                    Slot::Vacant { generation }
                }
                None => Slot::Spent,
            };
            self.len = self.len.checked_sub(1).expect("a retired entity was counted");
        }
    }
}

impl<'a, T> IntoIterator for &'a Slab<T> {
    type Item = (Id<T>, &'a T);
    type IntoIter = Iter<'a, T>;

    fn into_iter(self) -> Iter<'a, T> {
        self.iter()
    }
}

/// A slab's entities with their handles, in slot order: what
/// [`Slab::iter`] walks. An entity retired but not yet reclaimed is
/// visited, as its handle still reaches it.
#[derive(Debug)]
#[must_use = "an iterator visits nothing until it is walked"]
pub struct Iter<'a, T> {
    slots: Enumerate<slice::Iter<'a, Slot<T>>>,
    /// The entities not yet visited.
    left: u32,
}

impl<'a, T> Iterator for Iter<'a, T> {
    type Item = (Id<T>, &'a T);

    fn next(&mut self) -> Option<(Id<T>, &'a T)> {
        if self.left == 0 {
            return None;
        }
        // Bounded by the slots: each is visited once.
        for (slot, entry) in &mut self.slots {
            match entry {
                Slot::Occupied { generation, retired: _, value } => {
                    self.left = self.left.checked_sub(1).expect("each occupied slot holds a counted entity");
                    let slot = u32::try_from(slot).expect("fewer slots than the capacity");
                    return Some((Id::new(slot, *generation), value));
                }
                Slot::Vacant { .. } | Slot::Spent => {}
            }
        }
        unreachable!("the slots hold every entity counted")
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let left = usize_of(self.left);
        (left, Some(left))
    }
}

impl<'a, T> IntoIterator for &'a mut Slab<T> {
    type Item = (Id<T>, &'a mut T);
    type IntoIter = IterMut<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}

/// A mutable walk of a slab's occupied slots.
#[derive(Debug)]
#[must_use = "an iterator visits nothing until it is walked"]
pub struct IterMut<'a, T> {
    slots: Enumerate<slice::IterMut<'a, Slot<T>>>,
    left: u32,
}

impl<'a, T> Iterator for IterMut<'a, T> {
    type Item = (Id<T>, &'a mut T);

    fn next(&mut self) -> Option<Self::Item> {
        if self.left == 0 {
            return None;
        }
        for (slot, entry) in &mut self.slots {
            match entry {
                Slot::Occupied { generation, value, .. } => {
                    self.left = self.left.checked_sub(1).expect("each occupied slot holds a counted entity");
                    let slot = u32::try_from(slot).expect("fewer slots than the capacity");
                    return Some((Id::new(slot, *generation), value));
                }
                Slot::Vacant { .. } | Slot::Spent => {}
            }
        }
        unreachable!("the slots hold every entity counted")
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let left = usize_of(self.left);
        (left, Some(left))
    }
}

/// A spent slot cannot be reached by cycling generations in a focused test.
#[cfg(test)]
pub(crate) fn with_spent_slot<T>(capacity: u32) -> Slab<T> {
    let mut slab = Slab::with_capacity(capacity);
    slab.slots.push(Slot::Spent);
    slab
}

/// Additional storage for a full buffer that has room below its cap.
fn growth(len: usize, capacity: u32) -> usize {
    let needed = len.checked_add(1).expect("room for another item");
    grown(len, needed, usize_of(capacity)).checked_sub(len).expect("room for another item")
}

// runtime/lib-containers.md, 1.1: slot identity and reuse order are state; capacity and len are not.
impl<T: Hash> Hash for Slab<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        for slot in &self.slots {
            match slot {
                Slot::Vacant { generation } => {
                    state.write_u8(0);
                    generation.hash(state);
                }
                Slot::Occupied { generation, retired, value } => {
                    state.write_u8(1);
                    generation.hash(state);
                    retired.hash(state);
                    value.hash(state);
                }
                Slot::Spent => state.write_u8(2),
            }
        }
        self.free.len().hash(state);
        for slot in &self.free {
            slot.hash(state);
        }
        self.retired.len().hash(state);
        for slot in &self.retired {
            slot.hash(state);
        }
    }
}
