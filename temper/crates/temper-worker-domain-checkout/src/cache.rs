//! The cache: the workspaces on the worker's disk, keyed by workstream
//! (domain/worker/checkouts.md), bounded by count.
//!
//! A workspace is a directory on the disk and the workstream it is for. It is
//! held by one hold at a time, or idle. A prepare finds its workstream's
//! workspace, if the cache has one that no hold holds; otherwise it takes a
//! new one while there is room, and then evicts the least recently used idle
//! workspace, made again, empty. A workspace is never removed from the cache
//! once made: eviction gives its slot to another workstream,
//! so the cache holds at most `Limits::workspaces`, and a prepare that finds
//! them all held is refused.
//!
//! An ordinary cached workspace can be reused only by its own workstream,
//! and only if it holds exactly the repositories the spec names (each by
//! its directory and remote), all cloned. A prepare then fetches and
//! checks each out afresh. Kept or held marks allow a cut run to take up
//! its own workspace (domain/worker/checkouts.md, 26).
//! When what the workspace holds is not known (it is
//! being built, or an operation on it broke, ran out of time or was cancelled,
//! so git may have left it damaged), and the next prepare makes it again,
//! empty. A failure that leaves the disk as it was (the forge unreachable, or
//! without what was asked, or refusing) keeps what it holds.

use alloc::boxed::Box;
use core::mem;

use skein_lib::bytes::copy_of;
use skein_lib::{Id, List, Map, Queue, Slab, Token};

use crate::bases;
use crate::boundary::{Refusal, Repository};
use crate::facts::Cached;
use crate::git::{Commit, Op};
use crate::hold::Hold;

/// Operations that make a place due for Pack (domain/worker/checkouts.md, *Kept packed*).
pub(crate) const PACK_DUE: u32 = 25;

#[derive(Debug)]
pub struct Workspace {
    /// The workstream it is for, also its key in [`Cache::keys`].
    key: Box<[u8]>,
    token: Token,
    kept: Option<crate::git::Kept>,
    disk: Disk,
    used: Use,
    borrowing: Box<[Box<[u8]>]>,
    documents: Option<Box<[u8]>>,
    files: bool,
}

/// What a workspace's directory holds.
#[derive(Debug)]
enum Disk {
    /// These repositories, each cloned, side by side.
    Holds { repositories: Box<[Cloned]> },
    /// Not known: it is made again, empty, before it is used.
    Unknown,
}

/// A repository cloned in a workspace: its directory, and where it was cloned
/// from.
#[derive(Debug)]
pub(crate) struct Cloned {
    name: Box<[u8]>,
    remote: Box<[u8]>,
    store: Id<Store>,
    pack_operations: u32,
}
/// Shared bare objects by remote, never spoiled by a workspace fault (worker/checkouts.md).
#[derive(Debug)]
pub struct Store {
    remote: Box<[u8]>,
    token: Token,
    making: Making,
    waiters: Queue<Id<Hold>>,
    aside: Option<Token>,
    fetches: u32,
    base: Option<Base>,
    updating: bool,
    /// Copies of the base in flight (domain/worker/bases.md, 4.1).
    copies: u32,
    /// The update whose move of the base waits or runs.
    mover: Option<Id<Hold>>,
    /// Holds whose copy of the base waits for that move.
    copiers: Queue<Id<Hold>>,
}

/// The base placed beside this store (domain/worker/bases.md, section 2).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Base {
    pub head: Commit,
    pub when: u64,
    pub pack_operations: u32,
}

/// One maker owns the claim until its Store ends, even when asked to abort.
#[derive(Clone, Copy, Debug)]
enum Making {
    Unmade,
    By {
        owner: Id<Hold>,
    },
    /// A replacement's Store still owns the old path of this token.
    AfterAside {
        owner: Id<Hold>,
    },
    Made,
}

/// How a copy of a base goes when it is asked (domain/worker/bases.md, 4.1).
#[derive(Clone, Copy, Debug)]
pub(crate) enum Copying {
    /// The repository has no base.
    Without,
    /// An update's move of the base waits or runs: the copy waits for it.
    Wait,
    /// The base in place, to copy.
    Base(Base),
}

pub(crate) enum Claim {
    Made,
    Make { aside: Option<Token> },
    Waiting,
}

/// The waiters a Store settles, including a new borrower of the path it set aside.
pub(crate) struct SettledStore {
    pub waiters: Queue<Id<Hold>>,
    pub succeeded: bool,
    pub reborrower: Option<Id<Hold>>,
}

#[derive(Debug)]
pub(crate) struct Granted {
    pub workspace: Id<Workspace>,
    pub cached: Cached,
    pub token: Token,
    pub kept: Option<crate::git::Kept>,
    pub stores: Box<[Borrowed]>,
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct Borrowed {
    pub store: Id<Store>,
    pub token: Token,
}

/// Whether a workspace is held, or idle since the release that `since`
/// counts, its place in the order of eviction.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Use {
    Held,
    Idle { since: u64 },
}

#[derive(Debug)]
pub(crate) struct Cache {
    workspaces: Slab<Workspace>,
    /// Every workspace, by its workstream.
    keys: Map<Box<[u8]>, Id<Workspace>>,
    /// The idle workspaces, least recently used first.
    idle: Map<u64, Id<Workspace>>,
    /// Releases so far, which order the idle workspaces.
    releases: u64,
    next_token: u64,
    stores: Slab<Store>,
    updates: u32,
}

impl Workspace {
    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub const fn is_held(&self) -> bool {
        match self.used {
            Use::Held => true,
            Use::Idle { .. } => false,
        }
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub const fn is_trusted(&self) -> bool {
        match self.disk {
            Disk::Holds { .. } => true,
            Disk::Unknown => false,
        }
    }
}

impl Store {
    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub const fn token(&self) -> Token {
        self.token
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub const fn is_made(&self) -> bool {
        match self.making {
            Making::Made => true,
            Making::Unmade | Making::By { .. } | Making::AfterAside { .. } => false,
        }
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub const fn maker(&self) -> Option<Token> {
        match self.making {
            Making::By { owner } | Making::AfterAside { owner } => Some(owner.token()),
            Making::Unmade | Making::Made => None,
        }
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub const fn waiters(&self) -> &Queue<Id<Hold>> {
        &self.waiters
    }
}

impl Cache {
    pub(crate) fn workspace_uses_store(&self, workspace: Token, store: Token) -> bool {
        let mut found = None;
        for (_, entry) in &self.workspaces {
            if entry.token == workspace {
                found = Some(entry);
                break;
            }
        }
        let Some(workspace) = found else {
            return false;
        };
        let repositories = match &workspace.disk {
            Disk::Holds { repositories } => repositories,
            Disk::Unknown => return false,
        };
        for repository in repositories {
            if self.stores.get(repository.store).expect("a clone's store is cached").token == store {
                return true;
            }
        }
        false
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    pub(crate) const fn workspaces(&self) -> &Slab<Workspace> {
        &self.workspaces
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    pub(crate) const fn stores(&self) -> &Slab<Store> {
        &self.stores
    }

    pub(crate) fn with_capacity(workspaces: u32, stores: u32) -> Cache {
        Cache {
            workspaces: Slab::with_capacity(workspaces),
            keys: Map::with_capacity(workspaces),
            idle: Map::with_capacity(workspaces),
            releases: 0,
            next_token: 0,
            stores: Slab::with_capacity(stores),
            updates: 0,
        }
    }

    pub(crate) fn keep(&mut self, id: Id<Workspace>, mark: crate::git::Kept) {
        self.workspaces.get_mut(id).expect("held workspace").kept = Some(mark);
    }

    /// Layout has checked these marks against the disk. Restore oldest first.
    pub(crate) fn restore(&mut self, marks: Box<[crate::git::Kept]>) {
        assert!(self.workspaces.is_empty(), "restore precedes prepares");
        let mut ordered = Map::uncapped();
        for mark in marks {
            ordered.insert((mark.when, mark.workspace.raw()), mark).expect("unique marks");
        }
        for _ in 0..ordered.len() {
            let Some((key, _)) = ordered.first() else { break };
            let key = *key;
            let mark = ordered.remove(&key).expect("oldest mark");
            if self.workspaces.is_full() || self.keys.get(mark.key.as_ref()).is_some() {
                continue;
            }
            self.next_token =
                self.next_token.max(mark.workspace.raw().checked_add(1_u64 << 32).expect("workspace token lifetime"));
            let mut clones = List::with_capacity(count(mark.repositories.len()));
            for repository in &mark.repositories {
                let store = self.store(&repository.remote);
                clones
                    .push(Cloned {
                        name: repository.name.clone(),
                        remote: repository.remote.clone(),
                        store,
                        pack_operations: 0,
                    })
                    .expect("marked repositories");
            }
            self.releases = self.releases.checked_add(1).expect("workspace count");
            let key = mark.key.clone();
            let workspace = Workspace {
                key: key.clone(),
                token: mark.workspace,
                kept: Some(mark),
                disk: Disk::Holds { repositories: clones.into_boxed() },
                used: Use::Idle { since: self.releases },
                borrowing: Box::new([]),
                documents: None,
                files: false,
            };
            let id = self.workspaces.insert(workspace).expect("checked capacity");
            self.keys.insert(key, id).expect("workspace capacity");
            self.idle.insert(self.releases, id).expect("workspace capacity");
        }
    }

    /// Keep a store slot for each base the start validated, newest first.
    pub(crate) fn restore_bases(&mut self, bases: Box<[bases::Kept]>) {
        let mut ordered = Map::uncapped();
        for kept in bases {
            ordered.insert((kept.when, kept.remote.clone()), kept).expect("uncapped bases");
        }
        for _ in 0..ordered.len() {
            let (key, _) = ordered.last().expect("remaining bases");
            let key = key.clone();
            let kept = ordered.remove(&key).expect("newest base");
            let store = if let Some(id) = self.find_store(&kept.remote) {
                id
            } else if self.stores.is_full() {
                continue;
            } else {
                self.store(&kept.remote)
            };
            let entry = self.stores.get_mut(store).expect("restored store");
            assert!(entry.base.is_none(), "one kept base per remote");
            entry.making = Making::Made;
            entry.base = Some(Base { head: kept.head, when: kept.when, pack_operations: 0 });
        }
    }

    pub(crate) fn bases(&self) -> Box<[bases::Kept]> {
        let mut ordered = Map::uncapped();
        for (_, store) in &self.stores {
            if let Some(base) = store.base {
                ordered.insert((base.when, store.token.raw()), store).expect("uncapped bases");
            }
        }
        let mut bases = List::with_capacity(ordered.len());
        for _ in 0..ordered.len() {
            let (key, _) = ordered.last().expect("remaining bases");
            let key = *key;
            let store = ordered.remove(&key).expect("newest base");
            let base = store.base.expect("ordered with its time");
            bases
                .push(bases::Kept { remote: store.remote.clone(), head: base.head, when: base.when })
                .expect("one per ordered base");
        }
        bases.into_boxed()
    }

    fn places_full(&self) -> bool {
        let held = self.workspaces.len().checked_sub(self.idle.len()).expect("idle workspaces are cached");
        held.checked_add(self.updates).expect("each hold takes a place") == self.workspaces.capacity()
    }

    pub(crate) fn borrow_base(&mut self, remote: &[u8]) -> Result<Borrowed, Refusal> {
        if let Some(id) = self.find_store(remote)
            && self.stores.get(id).expect("assigned store").updating
        {
            return Err(Refusal::Busy);
        }
        if self.places_full() {
            return Err(Refusal::Full);
        }
        let store = self.store(remote);
        let entry = self.stores.get_mut(store).expect("assigned store");
        entry.updating = true;
        self.updates = self.updates.checked_add(1).expect("one update per place");
        Ok(Borrowed { store, token: entry.token })
    }

    /// The copies that waited for the update's move, if it had one waiting or running.
    pub(crate) fn end_update(&mut self, store: Id<Store>) -> Queue<Id<Hold>> {
        let entry = self.stores.get_mut(store).expect("the update borrows its store");
        assert!(entry.updating, "only one update can end");
        entry.updating = false;
        entry.mover = None;
        let copiers = mem::replace(&mut entry.copiers, Queue::uncapped());
        self.updates = self.updates.checked_sub(1).expect("an update returns its place once");
        copiers
    }

    /// The update `id` moves the base of `store`: true if copies in flight make its move wait.
    pub(crate) fn want_move(&mut self, store: Id<Store>, id: Id<Hold>) -> bool {
        let entry = self.stores.get_mut(store).expect("the update borrows its store");
        entry.mover = Some(id);
        entry.copies > 0
    }

    /// The update's moves have ended: the copies that waited for them.
    pub(crate) fn end_move(&mut self, store: Id<Store>) -> Queue<Id<Hold>> {
        let entry = self.stores.get_mut(store).expect("the update borrows its store");
        entry.mover = None;
        mem::replace(&mut entry.copiers, Queue::uncapped())
    }

    /// How a copy of the base of `store` goes, asked now.
    pub(crate) fn copying(&self, store: Id<Store>) -> Copying {
        let entry = self.stores.get(store).expect("a hold borrows its store");
        match entry.base {
            None => Copying::Without,
            Some(_) if entry.mover.is_some() => Copying::Wait,
            Some(base) => Copying::Base(base),
        }
    }

    pub(crate) fn wait_copy(&mut self, store: Id<Store>, hold: Id<Hold>) {
        self.stores.get_mut(store).expect("a hold borrows its store").copiers.push(hold);
    }

    pub(crate) fn unwait_copy(&mut self, store: Id<Store>, hold: Id<Hold>) {
        unqueue(&mut self.stores.get_mut(store).expect("a hold borrows its store").copiers, hold);
    }

    /// A copy ended: the update to resume if its move waited for the last one.
    pub(crate) fn end_copy(&mut self, store: Id<Store>) -> Option<Id<Hold>> {
        let entry = self.stores.get_mut(store).expect("a hold borrows its store");
        entry.copies = entry.copies.checked_sub(1).expect("a copy ends once");
        if entry.copies == 0 { entry.mover } else { None }
    }

    pub(crate) fn base(&self, store: Id<Store>) -> Option<Base> {
        self.stores.get(store).expect("the update borrows its store").base
    }

    pub(crate) fn set_base(&mut self, store: Id<Store>, base: Option<Base>) {
        self.stores.get_mut(store).expect("the update borrows its store").base = base;
    }

    /// Workspaces made so far.
    pub(crate) fn len(&self) -> u32 {
        self.workspaces.len()
    }

    /// Workspaces no hold holds.
    pub(crate) fn idle(&self) -> u32 {
        self.idle.len()
    }

    /// The workstream of the `nth` workspace whose disk is known, in the order
    /// of the keys.
    pub(crate) fn key(&self, nth: u32) -> Option<&[u8]> {
        let mut known = 0_u32;
        for (key, id) in &self.keys {
            let workspace = self.workspaces.get(*id).expect("a key names a workspace of the cache");
            match workspace.disk {
                Disk::Holds { .. } => {}
                Disk::Unknown => continue,
            }
            if known == nth {
                return Some(key);
            }
            known = known.checked_add(1).expect("fewer workspaces than a u32 counts");
        }
        None
    }

    #[expect(clippy::manual_map, reason = "the step subset takes the optional directory without a closure")]
    pub(crate) fn hold(
        &mut self,
        key: Box<[u8]>,
        repositories: &[Repository],
        documents: Option<&crate::documents::Item>,
        files: bool,
    ) -> Result<Granted, Refusal> {
        let name = if let Some(item) = documents { Some(item.name.as_ref()) } else { None };
        let (workspace, cached) = self.workspace(key, repositories, name, files)?;
        let capacity = count(repositories.len())
            .checked_add(u32::from(documents.is_some()))
            .expect("one extra store for documents");
        let mut remotes = List::with_capacity(capacity);
        for repository in repositories {
            remotes.push(copy_of(&repository.remote)).expect("spec room");
        }
        if let Some(item) = documents {
            remotes.push(item.remote.clone()).expect("spec room");
        }
        let entry = self.workspaces.get_mut(workspace).expect("held workspace");
        entry.borrowing = remotes.into_boxed();
        entry.files = files;
        entry.documents = if let Some(name) = name { Some(copy_of(name)) } else { None };
        let mut stores = List::with_capacity(capacity);
        for index in 0..capacity {
            let remote = self
                .workspaces
                .get(workspace)
                .expect("held workspace")
                .borrowing
                .get(skein_lib::usize_of(index))
                .expect("one per item")
                .clone();
            let store = self.store(&remote);
            let entry = self.stores.get(store).expect("assigned store");
            stores.push(Borrowed { store, token: entry.token }).expect("spec room");
        }
        let entry = self.workspaces.get_mut(workspace).expect("held workspace");
        Ok(Granted { workspace, cached, token: entry.token, kept: entry.kept.take(), stores: stores.into_boxed() })
    }
    fn find_store(&self, remote: &[u8]) -> Option<Id<Store>> {
        for (id, store) in &self.stores {
            if store.remote.as_ref() == remote {
                return Some(id);
            }
        }
        None
    }

    fn store(&mut self, remote: &[u8]) -> Id<Store> {
        if let Some(id) = self.find_store(remote) {
            return id;
        }
        let mut aside = None;
        if self.stores.is_full() {
            let id = self.evictable_store().expect("a new remote displaces a store nothing borrows");
            aside = Some(self.stores.get(id).expect("evicted store").token);
            self.stores.retire(id);
            self.stores.reclaim();
        }
        let digest = skein_lib::sha256::digest(remote);
        let first = digest.first_chunk::<8>().expect("SHA-256 has eight bytes");
        let token = Token::new(u64::from_be_bytes(*first));
        self.stores
            .insert(Store {
                remote: copy_of(remote),
                token,
                making: Making::Unmade,
                waiters: Queue::uncapped(),
                aside,
                fetches: 0,
                base: None,
                updating: false,
                copies: 0,
                mover: None,
                copiers: Queue::uncapped(),
            })
            .expect("new remote room")
    }
    fn evictable_store(&self) -> Option<Id<Store>> {
        let mut oldest = None;
        for (id, store) in &self.stores {
            if store.updating || self.borrowed(id, &store.remote) {
                continue;
            }
            let Some(base) = store.base else {
                return Some(id);
            };
            let key = (base.when, store.token.raw());
            if let Some((previous, _)) = oldest
                && previous <= key
            {
                continue;
            }
            oldest = Some((key, id));
        }
        if let Some((_, id)) = oldest { Some(id) } else { None }
    }

    fn borrowed(&self, store: Id<Store>, remote: &[u8]) -> bool {
        for (_, workspace) in &self.workspaces {
            match workspace.used {
                Use::Held => {
                    for name in &workspace.borrowing {
                        if name.as_ref() == remote {
                            return true;
                        }
                    }
                }
                Use::Idle { .. } => match &workspace.disk {
                    Disk::Holds { repositories } => {
                        for repository in repositories {
                            if repository.store == store {
                                return true;
                            }
                        }
                    }
                    Disk::Unknown => {}
                },
            }
        }
        false
    }
    /// Claim only the store about to be made: no hold waits with an unfinished
    /// claim on another store. A returning remote waits if the operation
    /// setting aside its old path already started.
    pub(crate) fn claim(&mut self, store: Id<Store>, hold: Id<Hold>) -> Claim {
        let entry = self.stores.get(store).expect("a hold borrows its store");
        let token = entry.token;
        let making = entry.making;
        let aside = entry.aside;
        match making {
            Making::Made => Claim::Made,
            Making::By { owner } | Making::AfterAside { owner } => {
                assert!(owner != hold, "a maker never waits on itself");
                self.stores.get_mut(store).expect("borrowed store").waiters.push(hold);
                Claim::Waiting
            }
            Making::Unmade => {
                let retiring = self.aside_maker(token);
                let aside = match aside {
                    Some(victim) if self.knows_store(victim) || self.aside_maker(victim).is_some() => None,
                    Some(_) | None => aside,
                };
                let entry = self.stores.get_mut(store).expect("borrowed store");
                if let Some(owner) = retiring {
                    entry.making = Making::AfterAside { owner };
                    entry.waiters.push(hold);
                    return Claim::Waiting;
                }
                entry.making = Making::By { owner: hold };
                entry.aside = aside;
                Claim::Make { aside }
            }
        }
    }

    fn knows_store(&self, token: Token) -> bool {
        for (_, store) in &self.stores {
            if store.token == token {
                return true;
            }
        }
        false
    }

    fn aside_maker(&self, token: Token) -> Option<Id<Hold>> {
        for (_, store) in &self.stores {
            if store.aside != Some(token) {
                continue;
            }
            match store.making {
                Making::By { owner } => return Some(owner),
                Making::Unmade | Making::Made | Making::AfterAside { .. } => {}
            }
        }
        None
    }

    pub(crate) fn unwait(&mut self, store: Id<Store>, hold: Id<Hold>) {
        let entry = self.stores.get_mut(store).expect("a waiter borrows its store");
        unqueue(&mut entry.waiters, hold);
    }

    /// Finish the claim and hand back the holds to resume, FIFO: every waiter
    /// on success, just the longest-waiting successor otherwise. An eviction
    /// becoming settled also lets its path be made again.
    pub(crate) fn finished(&mut self, store: Id<Store>, hold: Id<Hold>, succeeded: bool) -> SettledStore {
        let entry = self.stores.get_mut(store).expect("a maker borrows its store");
        match entry.making {
            Making::By { owner } => assert!(owner == hold, "only the maker ends the claim"),
            Making::Unmade | Making::Made | Making::AfterAside { .. } => unreachable!("a Store owns the claim"),
        }
        let aside = entry.aside;
        let waiters = if succeeded {
            entry.making = Making::Made;
            entry.aside = None;
            mem::replace(&mut entry.waiters, Queue::uncapped())
        } else {
            entry.making = Making::Unmade;
            let mut successor = Queue::uncapped();
            if let Some(waiter) = entry.waiters.pop() {
                successor.push(waiter);
            }
            successor
        };
        let mut reborrower = None;
        if let Some(victim) = aside {
            for (_, entry) in &mut self.stores {
                if entry.token == victim {
                    match entry.making {
                        Making::AfterAside { owner } => {
                            assert!(owner == hold, "the old path has one owner");
                            entry.making = Making::Unmade;
                            reborrower = entry.waiters.pop();
                        }
                        Making::Unmade | Making::Made | Making::By { .. } => {}
                    }
                    self.stores.get_mut(store).expect("the maker's store").aside = None;
                    break;
                }
            }
        }
        SettledStore { waiters, succeeded, reborrower }
    }

    /// Holds a workspace for the workstream `key`, whose spec names
    /// `repositories`: its own if it has one, a new one, or the least
    /// recently used idle one, evicted. Refused if its own is held, or if
    /// every workspace is.
    fn workspace(
        &mut self,
        key: Box<[u8]>,
        repositories: &[Repository],
        documents: Option<&[u8]>,
        files: bool,
    ) -> Result<(Id<Workspace>, Cached), Refusal> {
        if let Some(found) = self.keys.get(&*key) {
            let id = *found;
            let workspace = self.workspaces.get(id).expect("a key names a workspace of the cache");
            let since = match workspace.used {
                Use::Held => return Err(Refusal::Busy),
                Use::Idle { since } => since,
            };
            if self.places_full() {
                return Err(Refusal::Full);
            }
            let workspace = self.workspaces.get_mut(id).expect("a key names a workspace of the cache");
            self.idle.remove(&since);
            workspace.used = Use::Held;
            if workspace.kept.is_some() {
                return Ok((id, Cached::Reused));
            }
            // Restoring a saved commit starts with an empty directory. Local untracked
            // leftovers never accompany the retained transcript into its saved tree.
            if (!workspace.files || files)
                && workspace.documents.as_deref() == documents
                && !starts_saved(repositories)
                && holds_exactly(&workspace.disk, repositories)
            {
                return Ok((id, Cached::Reused));
            }
            workspace.disk = Disk::Unknown;
            return Ok((id, Cached::Rebuilt));
        }
        if self.places_full() {
            return Err(Refusal::Full);
        }
        if !self.workspaces.is_full() {
            let workspace = Workspace {
                key: copy_of(&key),
                token: Token::new(self.next_token),
                kept: None,
                disk: Disk::Unknown,
                used: Use::Held,
                borrowing: Box::new([]),
                documents: None,
                files: false,
            };
            self.next_token = self.next_token.checked_add(1_u64 << 32).expect("workspace token lifetime");
            let id = self.workspaces.insert(workspace).expect("checked for room above");
            let made = self.keys.insert(key, id).expect("a key for each workspace");
            assert!(made.is_none(), "a workstream has one workspace");
            return Ok((id, Cached::New));
        }
        let Some((since, evicted)) = self.idle.first() else {
            return Err(Refusal::Full);
        };
        let since = *since;
        let id = *evicted;
        self.idle.remove(&since);
        let workspace = self.workspaces.get_mut(id).expect("an idle workspace is of the cache");
        let gone = self.keys.remove(&*workspace.key);
        assert!(gone == Some(id), "a workspace is keyed by its workstream");
        *workspace = Workspace {
            key: copy_of(&key),
            token: workspace.token,
            // Consume an evicted workspace's mark before making it again.
            kept: workspace.kept.take(),
            disk: Disk::Unknown,
            used: Use::Held,
            borrowing: Box::new([]),
            documents: None,
            files: false,
        };
        let made = self.keys.insert(key, id).expect("room for the key of the workspace evicted");
        assert!(made.is_none(), "a workstream has one workspace");
        Ok((id, Cached::Evicted))
    }

    /// The workspace `id` holds `repositories`, each cloned.
    pub(crate) fn cloned(
        &mut self,
        id: Id<Workspace>,
        repositories: &[Repository],
        stores: &[Borrowed],
        copied: &Map<u32, u32>,
    ) {
        let workspace = self.workspaces.get_mut(id).expect("a hold's workspace is of the cache");
        let mut cloned = List::with_capacity(count(repositories.len()));
        for (place, (repository, borrowed)) in repositories.iter().zip(stores).enumerate() {
            // A copy starts at its base's count (domain/worker/checkouts.md, section 4).
            let pack_operations = if let Some(base) = copied.get(&count(place)) {
                *base
            } else {
                match workspace.disk.repository(&repository.name) {
                    Some(clone) if clone.remote == repository.remote => clone.pack_operations,
                    Some(_) | None => 0,
                }
            };
            cloned
                .push(Cloned {
                    name: copy_of(&repository.name),
                    remote: copy_of(&repository.remote),
                    store: borrowed.store,
                    pack_operations,
                })
                .expect("room for every repository");
        }
        workspace.disk = Disk::Holds { repositories: cloned.into_boxed() };
    }

    pub(crate) fn count_fetch(&mut self, store: Id<Store>) {
        let entry = self.stores.get_mut(store).expect("the hold borrows its store");
        entry.fetches = entry.fetches.saturating_add(1);
    }

    pub(crate) fn reset_fetches(&mut self, store: Id<Store>) {
        self.stores.get_mut(store).expect("the hold borrows its store").fetches = 0;
    }

    pub(crate) fn store_due(&self, store: Id<Store>) -> bool {
        self.stores.get(store).expect("a hold borrows its store").fetches >= PACK_DUE
    }

    pub(crate) fn repository_due(&self, workspace: Id<Workspace>, name: &[u8]) -> bool {
        let disk = &self.workspaces.get(workspace).expect("a hold's workspace is of the cache").disk;
        match disk.repository(name) {
            Some(clone) => clone.pack_operations >= PACK_DUE,
            None => false,
        }
    }

    /// Count pack-producing operations when asked, and reset each place a Pack names.
    pub(crate) fn asked(&mut self, workspace: Id<Workspace>, stores: &[Borrowed], op: &Op) {
        match op {
            Op::Fetch { store, .. } | Op::Counts { store, .. } => {
                self.count_fetch(store_id(stores, *store));
            }
            Op::CheckOut { at, .. }
            | Op::Replay { at, .. }
            | Op::Merge { at, .. }
            | Op::Contents { at, .. }
            | Op::ProjectHead { at, .. }
            | Op::WriteFiles { at, .. }
            | Op::Commit { at, snapshot: Some(_), .. } => {
                if let Some(clone) = self.repository_mut(workspace, &at.repository) {
                    clone.pack_operations = clone.pack_operations.saturating_add(1);
                }
            }
            Op::CopyBase { store, .. } => {
                let entry = self.stores.get_mut(store_id(stores, *store)).expect("the hold borrows its store");
                entry.copies = entry.copies.checked_add(1).expect("a copy is asked once for each hold");
            }
            Op::Pack { at, store } => {
                if let Some(store) = store {
                    self.reset_fetches(store_id(stores, *store));
                }
                if let Some(clone) = self.repository_mut(workspace, &at.repository) {
                    clone.pack_operations = 0;
                }
            }
            Op::Keep { .. }
            | Op::Reset { .. }
            | Op::Reds { .. }
            | Op::Make { .. }
            | Op::Store { .. }
            | Op::Clone { .. }
            | Op::Point { .. }
            | Op::Create { .. }
            | Op::IsAncestor { .. }
            | Op::FinishHook { .. }
            | Op::Message { .. }
            | Op::CommitMessages { .. }
            | Op::Brings { .. }
            | Op::DiffPaths { .. }
            | Op::Tracked { .. }
            | Op::Commit { snapshot: None, .. }
            | Op::Push { .. }
            | Op::PushLeased { .. }
            | Op::Base { .. }
            | Op::Documents { .. }
            | Op::ChatFiles { .. } => {}
        }
    }

    fn repository_mut(&mut self, workspace: Id<Workspace>, name: &[u8]) -> Option<&mut Cloned> {
        let disk = &mut self.workspaces.get_mut(workspace).expect("a hold's workspace is of the cache").disk;
        match disk {
            Disk::Holds { repositories } => {
                for clone in repositories {
                    if clone.name.as_ref() == name {
                        return Some(clone);
                    }
                }
            }
            Disk::Unknown => {}
        }
        None
    }

    /// What the workspace `id` holds is no longer known: an operation on it
    /// broke, ran out of time or was cancelled.
    pub(crate) fn spoil(&mut self, id: Id<Workspace>) {
        let workspace = self.workspaces.get_mut(id).expect("a hold's workspace is of the cache");
        workspace.disk = Disk::Unknown;
    }

    /// The workspace `id` is idle again, the most recently used.
    pub(crate) fn release(&mut self, id: Id<Workspace>) {
        let workspace = self.workspaces.get_mut(id).expect("a hold's workspace is of the cache");
        assert!(workspace.used == Use::Held, "a workspace is released once for each hold");
        self.releases = self.releases.checked_add(1).expect("fewer releases than a u64 counts");
        workspace.used = Use::Idle { since: self.releases };
        workspace.borrowing = Box::new([]);
        self.idle.insert(self.releases, id).expect("room for every workspace to be idle");
    }
}

impl Disk {
    fn repository(&self, name: &[u8]) -> Option<&Cloned> {
        match self {
            Disk::Holds { repositories } => {
                for clone in repositories {
                    if clone.name.as_ref() == name {
                        return Some(clone);
                    }
                }
            }
            Disk::Unknown => {}
        }
        None
    }
}

fn store_id(stores: &[Borrowed], token: Token) -> Id<Store> {
    for borrowed in stores {
        if borrowed.token == token {
            return borrowed.store;
        }
    }
    unreachable!("an operation names a store the hold borrows")
}

/// Remove a waiting hold without changing the other holds' order.
/// Used for store waiters and prepares waiting for a permit.
pub(crate) fn unqueue(queue: &mut Queue<Id<Hold>>, hold: Id<Hold>) {
    for _ in 0..queue.len() {
        let waiter = queue.pop().expect("the waiting holds");
        if waiter != hold {
            queue.push(waiter);
        }
    }
}

/// Whether any repository restores saved work into an empty directory.
pub(crate) fn has_copy(repositories: &[Repository]) -> bool {
    for repository in repositories {
        if repository.copy {
            return true;
        }
    }
    false
}

fn starts_saved(repositories: &[Repository]) -> bool {
    if has_copy(repositories) {
        return false;
    }
    for repository in repositories {
        if repository.start.is_saved() {
            return true;
        }
    }
    false
}

/// Whether the known clones match every directory and remote in the spec.
fn holds_exactly(disk: &Disk, repositories: &[Repository]) -> bool {
    match disk {
        Disk::Holds { repositories: cloned } if cloned.len() == repositories.len() => {}
        Disk::Holds { .. } | Disk::Unknown => return false,
    }
    for repository in repositories {
        match disk.repository(&repository.name) {
            Some(clone) if clone.remote == repository.remote => {}
            Some(_) | None => return false,
        }
    }
    true
}

pub(crate) fn count(items: usize) -> u32 {
    u32::try_from(items).expect("validated against a u32 limit")
}
