//! The installations temper knows of a GitHub forge, the accepted ones GitHub deleted, and the one Reconcile after
//! Connected (temper/docs/design/protocol/forge/engine.md, 6).
//!
//! The routing feeds it what the connection heard and the forge's accepted set, and does what it answers: root
//! events, token removal, the rewrite of the accepted set and the Reconcile run itself.
use alloc::boxed::Box;
use skein_lib::{List, Map, Queue};
use temper_engine_domain_forge_vocabulary::Installation;

/// The most told one `heard` or `account` puts out; `handed` puts out at most one per accepted installation.
pub const MOST: u32 = 2;

/// An installation lifecycle change, as the routing maps the connection's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Change {
    Created,
    Deleted,
    Suspended,
    Unsuspended,
    Renamed,
    Repositories,
}

/// What the routing does, in the order given.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Told {
    /// The root hears the installation's state, or that it is gone.
    Event { forge: u16, installation: u64, state: Option<Installation> },
    /// The installation's minted token goes (`tokens::removed`).
    TokenRemoved { forge: u16, installation: u64 },
}

/// What a forge is due next.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Next {
    /// Keep this accepted set, then call `rewritten`.
    Rewrite { accepted: Box<[u64]> },
    /// Start the Reconcile run.
    Reconcile,
}

/// The installations, the deletions waiting to be written and the Reconcile marks, by forge.
#[derive(Debug)]
pub struct Installations {
    known: Map<(u16, u64), Installation>,
    deleted: Map<(u16, u64), ()>,
    deleting: Map<u16, ()>,
    marks: Map<u16, ()>,
    bound: u32,
}

impl Installations {
    /// # Panics
    /// When the tables' size overflows.
    #[must_use]
    pub fn new(forges: u32, installations: u32) -> Self {
        let count = forges.checked_mul(installations).expect("installation tables");
        Self {
            known: Map::with_capacity(count),
            deleted: Map::with_capacity(count),
            deleting: Map::with_capacity(forges),
            marks: Map::with_capacity(forges),
            bound: installations,
        }
    }

    /// The connection heard a change of one installation; `accepted` is the forge's accepted set.
    ///
    /// # Panics
    /// When the tables' bounds are exceeded or `out` has no room for `MOST`.
    pub fn heard(
        &mut self,
        forge: u16,
        id: u64,
        account: Option<(u64, Box<[u8]>)>,
        change: Change,
        accepted: &[u64],
        out: &mut Queue<Told>,
    ) {
        if change == Change::Deleted || change == Change::Suspended {
            out.push(Told::TokenRemoved { forge, installation: id });
        }
        let key = (forge, id);
        if change == Change::Deleted {
            let known = self.known.remove(&key).is_some();
            let accepted = accepted.contains(&id);
            if known || accepted && !self.deleted.contains_key(&key) {
                out.push(Told::Event { forge, installation: id, state: None });
            }
            if accepted {
                self.deleted.insert(key, ()).expect("bounded accepted deletions");
            }
            return;
        }
        let previous = self.known.get(&key);
        let suspended = match change {
            Change::Suspended => true,
            Change::Unsuspended => false,
            // A changed repository selection leaves the suspension as it was.
            Change::Created | Change::Renamed | Change::Repositories => match previous {
                Some(info) => info.suspended,
                None => false,
            },
            Change::Deleted => unreachable!("deleted above"),
        };
        let info = Installation { account, stray: !accepted.contains(&id), suspended };
        // Repository grants can change with identical account and eligibility fields.
        if previous != Some(&info) || change == Change::Repositories {
            self.known.insert(key, info.clone()).expect("component's installation bound");
            out.push(Told::Event { forge, installation: id, state: Some(info) });
        }
    }

    /// A minted token fills the public account without changing suspension or acceptance.
    pub fn account(&mut self, forge: u16, id: u64, account: (u64, Box<[u8]>), out: &mut Queue<Told>) {
        let Some(info) = self.known.get_mut(&(forge, id)) else { return };
        if info.account.as_ref() != Some(&account) {
            info.account = Some(account);
            out.push(Told::Event { forge, installation: id, state: Some(info.clone()) });
        }
    }

    /// The accepted installations stop being strays.
    pub fn handed(&mut self, forge: u16, accepted: &[u64], out: &mut Queue<Told>) {
        for id in accepted {
            if let Some(info) = self.known.get_mut(&(forge, *id))
                && info.stray
            {
                info.stray = false;
                out.push(Told::Event { forge, installation: *id, state: Some(info.clone()) });
            }
        }
    }

    /// The forge connected: one Reconcile is due.
    ///
    /// # Panics
    /// When more forges are marked than the bound.
    pub fn connected(&mut self, forge: u16) {
        self.marks.insert(forge, ()).expect("one reconcile per forge");
    }

    /// What temper knows of the installation.
    #[must_use]
    pub fn known(&self, forge: u16, id: u64) -> Option<&Installation> {
        self.known.get(&(forge, id))
    }

    /// The forge's connection stopped: no Reconcile is due.
    pub fn stopped(&mut self, forge: u16) {
        self.marks.remove(&forge);
    }

    /// What the forge is due, when it is free to start it: `slot` says a run has room.
    ///
    /// Marked deletions go first; an unchanged accepted set needs no rewrite and ends the step.
    ///
    /// # Panics
    /// When the tables' bounds are exceeded.
    pub fn next(&mut self, forge: u16, accepted: &[u64], connected: bool, slot: bool) -> Option<Next> {
        let mut deleted = List::with_capacity(self.bound);
        for ((number, id), ()) in &self.deleted {
            if *number == forge {
                deleted.push(*id).expect("accepted deletion bound");
            }
        }
        if !deleted.is_empty() {
            let mut remaining = List::with_capacity(self.bound);
            for id in accepted {
                if !deleted.as_slice().contains(id) {
                    remaining.push(*id).expect("accepted bound");
                }
            }
            for id in &deleted {
                self.deleted.remove(&(forge, *id));
            }
            if remaining.as_slice() == accepted {
                return None;
            }
            self.deleting.insert(forge, ()).expect("one rewrite per forge");
            return Some(Next::Rewrite { accepted: remaining.into_boxed() });
        }
        if self.marks.contains_key(&forge) && connected && slot {
            self.marks.remove(&forge);
            return Some(Next::Reconcile);
        }
        None
    }

    /// The rewrite of the accepted set was kept.
    pub fn rewritten(&mut self, forge: u16) {
        self.deleting.remove(&forge);
    }

    /// The accepted set is being rewritten.
    #[must_use]
    pub fn deleting(&self, forge: u16) -> bool {
        self.deleting.contains_key(&forge)
    }

    /// A Reconcile is due once the forge connects.
    #[must_use]
    pub fn marked(&self, forge: u16) -> bool {
        self.marks.contains_key(&forge)
    }

    /// Whether `next` has work the forge can start: not while its set is rewritten or a run is in flight.
    #[must_use]
    pub fn wants(&self, forge: u16, connected: bool, slot: bool, running: bool) -> bool {
        if self.deleting(forge) || running {
            return false;
        }
        self.marks.contains_key(&forge) && connected && slot
            || self.deleted.range((forge, 0)..=(forge, u64::MAX)).next().is_some()
    }

    /// The forges with a mark or a deletion waiting: the ones `wants` may hold for.
    ///
    /// # Panics
    /// Never: the list has room for every mark and deletion.
    #[must_use]
    pub fn pending(&self) -> Box<[u16]> {
        let mut forges = List::with_capacity(self.marks.len().saturating_add(self.deleted.len()));
        for (forge, ()) in &self.marks {
            forges.push(*forge).expect("one forge per mark");
        }
        for ((forge, _), ()) in &self.deleted {
            forges.push(*forge).expect("one forge per deletion");
        }
        forges.into_boxed()
    }

    /// The forges whose accepted set is being rewritten.
    ///
    /// # Panics
    /// Never: the list has room for every forge.
    #[must_use]
    pub fn rewriting(&self) -> Box<[u16]> {
        let mut forges = List::with_capacity(self.deleting.len());
        for (forge, ()) in &self.deleting {
            forges.push(*forge).expect("one forge per rewrite");
        }
        forges.into_boxed()
    }

    /// Drop everything of a removed forge.
    ///
    /// # Panics
    /// When the tables' bounds are exceeded.
    pub fn forget(&mut self, forge: u16) {
        self.marks.remove(&forge);
        self.deleting.remove(&forge);
        let mut deleted = List::with_capacity(self.deleted.len());
        for (key, ()) in &self.deleted {
            if key.0 == forge {
                deleted.push(*key).expect("deleted installations");
            }
        }
        for key in deleted.into_boxed() {
            self.deleted.remove(&key);
        }
        let mut known = List::with_capacity(self.known.len());
        for (key, _) in &self.known {
            if key.0 == forge {
                known.push(*key).expect("known installations");
            }
        }
        for key in known.into_boxed() {
            self.known.remove(&key);
        }
    }
}
