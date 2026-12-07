//! The cache: the workspaces on the worker's disk, keyed by workstream
//! (domain/worker/checkouts.md), bounded by count.
//!
//! A workspace is a directory on the disk and the workstream it is for. It is
//! held by one hold at a time, or idle. A prepare finds its workstream's
//! workspace, if the cache has one that no hold holds; otherwise it takes a
//! new one while there is room, and then evicts the least recently used idle
//! workspace, made again, empty, unless workspace reuse is enabled and it can
//! keep its clone. With reuse enabled and no saved start, a new workspace
//! first looks at each repository on disk, which may survive a restart.
//! A workspace is never removed from the cache once made:
//! eviction gives it to another workstream,
//! so the cache holds at most `Limits::workspaces`, and a prepare that finds
//! them all held is refused.
//!
//! Nothing local is authoritative: a workspace is reused for its own
//! workstream, or kept across eviction with reuse enabled, only when it holds
//! exactly the repositories the spec names (each by its directory and remote),
//! all cloned; a prepare then fetches
//! and checks each out afresh. Otherwise what it holds is not known (it is
//! being built, or an operation on it broke, ran out of time or was cancelled,
//! so git may have left it damaged), and the next prepare makes it again,
//! empty. A failure that leaves the disk as it was (the forge unreachable, or
//! without what was asked, or refusing) keeps what it holds.

use alloc::boxed::Box;
use core::mem;

use skein_lib::bytes::copy_of;
use skein_lib::{Id, List, Map, Queue, Slab, Token};

use crate::boundary::{Refusal, Repository};
use crate::facts::Cached;
use crate::git::Op;
use crate::hold::Hold;

/// Operations that make a place due for Pack (domain/worker/checkouts.md, *Kept packed*).
const PACK_DUE: u32 = 25;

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
}
/// One maker owns the claim until its Store ends, even when asked to abort.
#[derive(Debug)]
enum Making {
    Unmade,
    By { owner: Id<Hold> },
    Made,
}

pub(crate) enum Claim {
    Made,
    Make,
    Waiting,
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
    pub aside: Option<Token>,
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
    reuse: bool,
    pub(crate) workstream_caches: bool,
    stores: Slab<Store>,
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
            Making::Unmade | Making::By { .. } => false,
        }
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub const fn maker(&self) -> Option<Token> {
        match self.making {
            Making::By { owner } => Some(owner.token()),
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
            reuse: false,
            workstream_caches: false,
            stores: Slab::with_capacity(stores),
        }
    }

    pub(crate) fn reuse_workspaces(&mut self) {
        self.reuse = true;
    }

    pub(crate) const fn reuses_workspaces(&self) -> bool {
        self.reuse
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
            stores.push(Borrowed { store, token: entry.token, aside: entry.aside }).expect("spec room");
        }
        let entry = self.workspaces.get_mut(workspace).expect("held workspace");
        Ok(Granted { workspace, cached, token: entry.token, kept: entry.kept.take(), stores: stores.into_boxed() })
    }
    fn store(&mut self, remote: &[u8]) -> Id<Store> {
        for (id, store) in &self.stores {
            if store.remote.as_ref() == remote {
                return id;
            }
        }
        let mut aside = None;
        if self.stores.is_full() {
            let mut unborrowed = None;
            for (id, store) in &self.stores {
                if !self.borrowed(id, &store.remote) {
                    unborrowed = Some(id);
                    break;
                }
            }
            let id = unborrowed.expect("a new remote displaces a store no workspace can borrow");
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
            })
            .expect("new remote room")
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
    /// Claim only the store the prepare is about to make: no hold waits with
    /// an unfinished claim on another store.
    pub(crate) fn claim(&mut self, store: Id<Store>, hold: Id<Hold>) -> Claim {
        let entry = self.stores.get_mut(store).expect("a hold borrows its store");
        match entry.making {
            Making::Made => Claim::Made,
            Making::Unmade => {
                entry.making = Making::By { owner: hold };
                Claim::Make
            }
            Making::By { owner } => {
                assert!(owner != hold, "a maker never waits on itself");
                entry.waiters.push(hold);
                Claim::Waiting
            }
        }
    }

    pub(crate) fn unwait(&mut self, store: Id<Store>, hold: Id<Hold>) {
        let entry = self.stores.get_mut(store).expect("a waiter borrows its store");
        unqueue(&mut entry.waiters, hold);
    }

    /// Finish the claim and hand back the holds to resume, FIFO: every waiter
    /// on success, just the longest-waiting successor otherwise.
    pub(crate) fn finished(&mut self, store: Id<Store>, hold: Id<Hold>, succeeded: bool) -> Queue<Id<Hold>> {
        let entry = self.stores.get_mut(store).expect("a maker borrows its store");
        match entry.making {
            Making::By { owner } => assert!(owner == hold, "only the maker ends the claim"),
            Making::Unmade | Making::Made => unreachable!("a Store owns the claim"),
        }
        if succeeded {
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
        }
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
            let workspace = self.workspaces.get_mut(id).expect("a key names a workspace of the cache");
            let since = match workspace.used {
                Use::Held => return Err(Refusal::Busy),
                Use::Idle { since } => since,
            };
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
            return Ok((
                id,
                if self.reuse
                    && !files
                    && !repositories.is_empty()
                    && !has_copy(repositories)
                    && !starts_saved(repositories)
                {
                    Cached::Looking
                } else {
                    Cached::New
                },
            ));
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
        let kept = workspace.kept.is_none()
            && workspace.documents.is_none()
            && !workspace.files
            && !files
            && !repositories.is_empty()
            && self.reuse
            && !has_copy(repositories)
            && !starts_saved(repositories)
            && holds_exactly(&workspace.disk, repositories);
        let disk = if kept { mem::replace(&mut workspace.disk, Disk::Unknown) } else { Disk::Unknown };
        *workspace = Workspace {
            key: copy_of(&key),
            token: workspace.token,
            kept: workspace.kept.take(),
            disk,
            used: Use::Held,
            borrowing: Box::new([]),
            documents: None,
            files: false,
        };
        let made = self.keys.insert(key, id).expect("room for the key of the workspace evicted");
        assert!(made.is_none(), "a workstream has one workspace");
        Ok((id, if kept { Cached::Kept } else { Cached::Evicted }))
    }

    /// The workspace `id` holds `repositories`, each cloned.
    pub(crate) fn cloned(&mut self, id: Id<Workspace>, repositories: &[Repository], stores: &[Borrowed]) {
        let workspace = self.workspaces.get_mut(id).expect("a hold's workspace is of the cache");
        let mut cloned = List::with_capacity(count(repositories.len()));
        for (repository, borrowed) in repositories.iter().zip(stores) {
            let pack_operations = match workspace.disk.repository(&repository.name) {
                Some(clone) if clone.remote == repository.remote => clone.pack_operations,
                Some(_) | None => 0,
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
                let entry = self.stores.get_mut(store_id(stores, *store)).expect("a hold borrows its store");
                entry.fetches = entry.fetches.saturating_add(1);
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
            Op::Pack { at, store } => {
                if let Some(store) = store {
                    let entry = self.stores.get_mut(store_id(stores, *store)).expect("a hold borrows its store");
                    entry.fetches = 0;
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
            | Op::Look { .. }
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
