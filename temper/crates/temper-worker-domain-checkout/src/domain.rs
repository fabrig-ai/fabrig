//! The checkout child domain's state and its entry point (section 3).

use alloc::boxed::Box;
use skein_lib::{Env, Id, Queue, Slab, Token};

use crate::bases;
use crate::boundary::{Event, Request};
use crate::cache::Cache;
use crate::facts::{Fact, Facts};
use crate::hold::{self, Hold};
use crate::limits::{self, Limits};
use crate::update;

/// The checkout child domain's state.
#[derive(Debug)]
pub struct Domain {
    pub(crate) cache: Cache,
    pub(crate) holds: Slab<Hold>,
    /// Preparing and store-waiting holds, each keeping one permit.
    pub(crate) active: u32,
    /// Holds waiting for a preparation permit, oldest first.
    pub(crate) queued: Queue<Id<Hold>>,
    pub(crate) facts: Facts,
    pub(crate) copies: bases::Copies,
}

impl Domain {
    /// The HEAD of a prepared repository by hold and workspace directory index.
    #[must_use]
    pub fn prepared_head(&self, hold: Token, repository: u32) -> Option<crate::git::Commit> {
        hold::prepared_head(self.holds.get(Id::from_token(hold))?.checkout()?, repository)
    }

    /// The store a held checkout's repository borrows, by position in the prepared workspace.
    #[must_use]
    pub fn prepared_store(&self, hold: Token, repository: u32) -> Option<Token> {
        hold::prepared_store(self.holds.get(Id::from_token(hold))?.checkout()?, repository)
    }

    /// Charge a built-in job's git operation to the clone and stores it borrows.
    pub fn job_git(&mut self, hold: Token, op: &crate::git::Op) {
        let hold = self.holds.get(Id::from_token(hold)).expect("the job has a hold");
        let hold = hold.checkout().expect("the job borrows a held workspace");
        hold::job_git(hold, &mut self.cache, op);
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub const fn cached_workspaces(&self) -> &Slab<crate::Workspace> {
        self.cache.workspaces()
    }

    /// Whether a known clone in this workspace uses the named store.
    /// For the inspection adapter's store locks (temper/docs/design/testing/worker.md, 2.3).
    #[must_use]
    pub fn workspace_uses_store(&self, workspace: Token, store: Token) -> bool {
        self.cache.workspace_uses_store(workspace, store)
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub const fn stores(&self) -> &Slab<crate::Store> {
        self.cache.stores()
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub const fn held(&self) -> &Slab<Hold> {
        &self.holds
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub const fn queued(&self) -> &Queue<Id<Hold>> {
        &self.queued
    }

    /// A domain with room for `limits`.
    #[must_use]
    pub fn new(limits: &Limits) -> Domain {
        let holds = limits::holds(limits).expect("validated hold-slot limits");
        Domain {
            cache: Cache::with_capacity(limits.workspaces, limits::stores(limits).expect("validated store slots")),
            holds: Slab::with_capacity(holds),
            active: 0,
            queued: Queue::with_capacity(limits.workspaces),
            facts: Facts::with_capacity(limits.facts),
            copies: bases::Copies::Bytes,
        }
    }

    /// Restore marks validated by the worker's start layout, before any prepare.
    pub fn restore_workspaces(&mut self, marks: Box<[crate::git::Kept]>) {
        self.cache.restore(marks);
    }

    /// At the start, before any event: the bases the git component kept, and how copies go.
    pub fn restore_bases(&mut self, bases: Box<[bases::Kept]>, copies: bases::Copies) {
        assert!(self.holds.is_empty(), "base restore precedes checkout events");
        self.cache.restore_bases(bases);
        self.copies = copies;
    }

    /// The bases the cache holds, the most recently warmed first.
    #[must_use]
    pub fn bases(&self) -> Box<[bases::Kept]> {
        self.cache.bases()
    }

    /// Keep matching clones when an idle workspace is evicted.
    pub fn reuse_workspaces(&mut self) {
        self.cache.reuse_workspaces();
    }

    /// Whether eviction may keep matching clones.
    #[must_use]
    pub const fn reuses_workspaces(&self) -> bool {
        self.cache.reuses_workspaces()
    }

    /// Workspaces in the cache, held or idle.
    #[must_use]
    pub fn workspaces(&self) -> u32 {
        self.cache.len()
    }

    /// Workspaces no client holds: those the cache may evict.
    #[must_use]
    pub fn idle(&self) -> u32 {
        self.cache.idle()
    }

    /// Holds present, released ones included until they are reclaimed.
    #[must_use]
    pub fn holds(&self) -> u32 {
        self.holds.len()
    }

    /// The workstream of the cache's `nth` workspace that holds its
    /// repositories cloned, in byte order, if it has that many: what the
    /// worker tells the engine it holds checkouts for. A workspace whose disk
    /// is not known (being built, or damaged) is not counted.
    #[must_use]
    pub fn workstream(&self, nth: u32) -> Option<&[u8]> {
        self.cache.key(nth)
    }

    /// The oldest fact not yet drained. The parent drains them at its own
    /// pace; what does not fit meanwhile is dropped and counted.
    pub fn pop_fact(&mut self) -> Option<Fact> {
        self.facts.pop()
    }

    /// How many facts were dropped for want of room since the domain was made.
    #[must_use]
    pub fn facts_lost(&self) -> u64 {
        self.facts.lost()
    }

    /// The reclaim point: frees what was released in this iteration.
    pub fn reclaim(&mut self) {
        self.holds.reclaim();
    }
}

/// Handles one event, emitting git operations and client lifecycle answers.
pub fn step(domain: &mut Domain, env: &Env<Limits>, event: Event, out: &mut Queue<Request>) {
    match event {
        Event::DependencyLanded { hold, landed } => hold::dependency_landed(domain, env, hold, landed, out),
        Event::PushAdmission { hold, answer } => hold::push_admission(domain, env, hold, answer, out),
        Event::DocumentsTold { hold, answer } => hold::documents_told(domain, env, hold, answer, out),
        Event::FilesAnswered { hold, answer } => hold::files_answered(domain, env, hold, answer, out),
        Event::HandFiles { hold } => hold::hand_files(domain, env, hold, out),
        Event::Reds { hold, action } => hold::reds(domain, env, hold, action, out),
        Event::Prepare { client, spec } => hold::prepare(domain, env, client, spec, false, out),
        Event::Warm { client, spec } => update::warm(domain, env, client, spec, out),
        Event::Place { hold, hook } => update::place(domain, env, hold, hook, out),
        Event::PrepareMergeJob { client, spec } => hold::prepare(domain, env, client, spec, true, out),
        Event::PreMerge { hold, answer } => hold::pre_merge::answer(domain, env, hold, answer, out),
        Event::PushUnchecked { hold, deadline } => hold::unchecked(domain, env, hold, deadline, out),
        Event::Push { hold, message, way } => hold::push(domain, env, hold, message, way, true, out),
        Event::PushJob { hold, message } => hold::push(domain, env, hold, message, None, false, out),
        Event::Save { hold, message } => hold::save(domain, env, hold, message, out),
        Event::Abort { hold } => {
            if let Some(entry) = domain.holds.get(Id::from_token(hold))
                && is_update(entry)
            {
                update::abort(domain, env, hold, out);
            } else {
                hold::abort(domain, env, hold, out);
            }
        }
        Event::Cut { hold } => hold::cut(domain, env, hold, out),
        Event::Keep { hold } => hold::keep(domain, env, hold, out),
        Event::Release { hold } => hold::release(domain, env, hold, out),
        Event::Done { owner, done } => {
            if is_update(domain.holds.get(Id::from_token(owner)).expect("the owner lives until its operation ends")) {
                update::done(domain, env, owner, done, out);
            } else {
                hold::done(domain, env, owner, done, out);
            }
        }
    }
}

fn is_update(hold: &Hold) -> bool {
    hold.checkout().is_none()
}
