//! Volatile warm scheduling and rows (temper/docs/design/domain/forge/warm-jobs.md, sections 2–7).
use super::{Domain, Env, Limits, Name, Request, emit, from_client};
use crate::{Role, WarmTarget};
use alloc::boxed::Box;
use skein_forge::api::{Commit, Repository};
use skein_lib::{List, Map, Queue, Time, bytes};

/// A warm entry shown on the workers tab (warm-jobs.md, section 7).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct WarmRow {
    pub worker: u32,
    pub repository: Repository,
    pub base: Option<Commit>,
    pub failure: Option<WarmFailure>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct WarmFailure {
    pub head: Commit,
    pub at: Time,
    pub words: Box<[u8]>,
}

/// Feedback about one flight. Only the root correlates a report to its task.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum WarmReport {
    Retry(Box<[u8]>),
    /// Record the hold; the root cancels the held task and reports its end separately.
    Held(Box<[u8]>),
    EndedAfterHold,
    Warmed(Commit),
    NoHook,
    Refused(Box<[u8]>),
    Unreadable,
    Cancelled,
}

/// Allocated at the first worker or tip, so a forge holding no worker or landing pays one pointer.
#[derive(Hash, Debug)]
pub(crate) struct State {
    inner: Option<Box<Inner>>,
}

#[derive(Hash, Debug)]
struct Inner {
    workers: Map<u32, Worker>,
    landings: Map<Repository, Landing>,
    #[cfg(test)]
    handed_back: std::vec::Vec<(skein_lib::Token, Repository, skein_forge::api::Op)>,
}

#[derive(Hash, Debug)]
struct Worker {
    eligible: bool,
    entries: Map<Repository, Entry>,
}

#[derive(Hash, Debug)]
struct Entry {
    base: Option<Commit>,
    failure: Option<WarmFailure>,
    flight: Option<Flight>,
    restart_seen: bool,
}

#[derive(Clone, Copy, Hash, Debug)]
struct Flight {
    head: Commit,
    held: Option<Held>,
}

#[derive(Clone, Copy, Hash, Debug)]
struct Held {
    followup: bool,
}

#[derive(Hash, Debug)]
struct Landing {
    tip: Option<Tip>,
    hooked: bool,
    restoring: Option<RestoredHead>,
}

#[derive(Hash, Debug)]
struct RestoredHead {
    head: Option<Commit>,
}

#[derive(Hash, Debug)]
struct Tip {
    branch: Box<[u8]>,
    head: Commit,
    // Retain a move found at startup for covering workers that did not hear it yet.
    restart_move: bool,
}

impl State {
    pub(super) const fn new() -> Self {
        Self { inner: None }
    }

    fn get(&mut self) -> &mut Inner {
        self.inner.get_or_insert_with(|| {
            Box::new(Inner {
                workers: Map::uncapped(),
                landings: Map::uncapped(),
                #[cfg(test)]
                handed_back: std::vec::Vec::new(),
            })
        })
    }

    fn peek(&self) -> Option<&Inner> {
        self.inner.as_deref()
    }

    fn peek_mut(&mut self) -> Option<&mut Inner> {
        self.inner.as_deref_mut()
    }
}

fn keep_worker(workers: &mut Map<u32, Worker>, number: u32) -> &mut Worker {
    if !workers.contains_key(&number) {
        workers.insert(number, Worker { eligible: false, entries: Map::uncapped() }).expect("admitted worker numbers");
    }
    workers.get_mut(&number).expect("kept worker")
}

fn keep_landing(landings: &mut Map<Repository, Landing>, repository: Repository) -> &mut Landing {
    if !landings.contains_key(&repository) {
        landings
            .insert(repository, Landing { tip: None, hooked: false, restoring: None })
            .expect("adopted repositories");
    }
    landings.get_mut(&repository).expect("kept landing")
}

impl Worker {
    fn entry(&mut self, repository: Repository) -> &mut Entry {
        if !self.entries.contains_key(&repository) {
            self.entries
                .insert(repository, Entry { base: None, failure: None, flight: None, restart_seen: false })
                .expect("one entry per adopted repository");
        }
        self.entries.get_mut(&repository).expect("kept warm entry")
    }

    fn prune(&mut self, repository: Repository) {
        if let Some(entry) = self.entries.get(&repository)
            && !entry.visible()
            && entry.flight.is_none()
            && !entry.restart_seen
        {
            self.entries.remove(&repository);
        }
    }
}

impl Entry {
    fn visible(&self) -> bool {
        self.base.is_some() || self.failure.is_some()
    }
}

impl Domain {
    /// The admitted hello replaces the worker's bases; the root has matched their remotes to repository IDs.
    pub fn warm_worker_admitted(
        &mut self,
        worker: u32,
        covers_kind: bool,
        bases: &[(Repository, Commit)],
        out: &mut Queue<Request>,
    ) {
        if worker == 0 {
            return;
        }
        let mut known = Map::with_capacity(self.repositories.len());
        for (repository, head) in bases {
            if adopted(self, *repository).is_some() {
                known.insert(*repository, *head).expect("only adopted bases");
                keep_landing(&mut self.warm.get().landings, *repository).hooked = true;
            }
        }
        let inner = self.warm.get();
        let row = keep_worker(&mut inner.workers, worker);
        row.eligible = covers_kind;
        if replace_bases(row, &known) {
            emit(out, Request::MarkedBases);
        }
        if covers_kind {
            for (repository, landing) in &inner.landings {
                let adoption = self.repositories.get(repository).expect("followed landing is adopted");
                catch_up(row, worker, adoption, landing, out);
            }
        }
    }

    /// The link went away; keep the worker's bases, failures and jobs out.
    pub fn warm_worker_lost(&mut self, worker: u32) {
        if let Some(inner) = self.warm.peek_mut()
            && let Some(row) = inner.workers.get_mut(&worker)
        {
            row.eligible = false;
        }
    }

    /// The worker's setting went away. The root drops its outstanding reports.
    pub fn warm_worker_withdrawn(&mut self, worker: u32, out: &mut Queue<Request>) {
        if let Some(inner) = self.warm.peek_mut()
            && let Some(row) = inner.workers.remove(&worker)
        {
            for (_, entry) in &row.entries {
                if entry.visible() {
                    emit(out, Request::MarkedBases);
                    return;
                }
            }
        }
    }

    /// Recover one live flight from its procedure parameters, before following fresh tips.
    /// Returns false if its worker number or repository is invalid, or a flight already occupies the pair.
    #[must_use]
    pub fn warm_restored(&mut self, worker: u32, repository: Repository, head: Commit) -> bool {
        if worker == 0 || adopted(self, repository).is_none() {
            return false;
        }
        let entry = keep_worker(&mut self.warm.get().workers, worker).entry(repository);
        if entry.flight.is_some() {
            return false;
        }
        entry.flight = Some(Flight { head, held: None });
        true
    }

    /// Apply a retry, hold or terminal to the matching flight. The root checks task identity before calling.
    pub fn warm_report(
        &mut self,
        worker: u32,
        repository: Repository,
        head: Commit,
        at: Time,
        report: WarmReport,
        out: &mut Queue<Request>,
    ) {
        if adopted(self, repository).is_none() {
            return;
        }
        let adoption = self.repositories.get(&repository).expect("adoption checked");
        let Some(inner) = self.warm.peek_mut() else { return };
        let Some(row) = inner.workers.get_mut(&worker) else { return };
        let Some(entry) = row.entries.get_mut(&repository) else { return };
        let Some(flight) = entry.flight else { return };
        if flight.head != head {
            return;
        }
        if let Some(held) = flight.held {
            if report == WarmReport::EndedAfterHold {
                entry.flight = None;
                if held.followup
                    && let Some(tip) = current_tip(inner.landings.get(&repository), adoption)
                {
                    offer(row, worker, adoption, tip, out);
                }
                row.prune(repository);
            }
            return;
        }
        let terminal = match report {
            WarmReport::Retry(words) => {
                failure(entry, head, at, b"", &words, out);
                false
            }
            WarmReport::Held(words) => {
                failure(entry, head, at, b"", &words, out);
                entry.flight = Some(Flight { head, held: Some(Held { followup: false }) });
                false
            }
            WarmReport::EndedAfterHold => false,
            WarmReport::Warmed(base) => {
                set_base(entry, Some(base), out);
                keep_landing(&mut inner.landings, repository).hooked = true;
                true
            }
            WarmReport::NoHook => {
                set_base(entry, None, out);
                keep_landing(&mut inner.landings, repository).hooked = false;
                true
            }
            WarmReport::Refused(words) => {
                failure(entry, head, at, b"couldn't be made: ", &words, out);
                true
            }
            WarmReport::Unreadable => {
                failure(entry, head, at, b"", b"its answer didn't read", out);
                true
            }
            WarmReport::Cancelled => {
                failure(entry, head, at, b"", b"cancelled", out);
                true
            }
        };
        if terminal {
            row.entry(repository).flight = None;
            if let Some(tip) = current_tip(inner.landings.get(&repository), adoption)
                && tip.head != head
            {
                offer(row, worker, adoption, tip, out);
            }
            row.prune(repository);
        }
    }

    /// Each entry of a worker not withdrawn with a base or failure, by worker, then by owner/name bytes.
    #[must_use]
    pub fn warm_rows(&self) -> List<WarmRow> {
        let mut rows = List::uncapped();
        let Some(inner) = self.warm.peek() else { return rows };
        for (worker, kept) in &inner.workers {
            let mut ordered = Map::with_capacity(kept.entries.len());
            for (repository, entry) in &kept.entries {
                if entry.visible()
                    && let Some(adoption) = adopted(self, *repository)
                {
                    let path = bytes::concat(&[&adoption.owner, b"/", &adoption.name]);
                    ordered.insert((path, *repository), entry).expect("one ordered key per retained repository");
                }
            }
            for ((_, repository), entry) in &ordered {
                rows.push(WarmRow {
                    worker: *worker,
                    repository: *repository,
                    base: entry.base,
                    failure: entry.failure.clone(),
                })
                .expect("retained warm rows");
            }
        }
        rows
    }
}

fn adopted(d: &Domain, repository: Repository) -> Option<&crate::Repository> {
    if d.forge_ended(repository.forge) {
        return None;
    }
    d.repository(repository)
}

fn replace_bases(worker: &mut Worker, known: &Map<Repository, Commit>) -> bool {
    let mut absent = List::with_capacity(worker.entries.len());
    for (repository, entry) in &worker.entries {
        if entry.base.is_some() && !known.contains_key(repository) {
            absent.push(*repository).expect("retained bases");
        }
    }
    let mut changed = !absent.is_empty();
    for repository in absent.into_boxed() {
        worker.entry(repository).base = None;
        worker.prune(repository);
    }
    for (repository, head) in known {
        let entry = worker.entry(*repository);
        changed |= entry.base != Some(*head);
        entry.base = Some(*head);
    }
    changed
}

fn failure(entry: &mut Entry, head: Commit, at: Time, prefix: &[u8], words: &[u8], out: &mut Queue<Request>) {
    const WORDS: usize = 512;
    let room = WORDS.saturating_sub(prefix.len());
    let text = if bytes::is_utf8(words) {
        bytes::copy_of(bytes::utf8_prefix(words, room))
    } else {
        bytes::utf8_replaced(words.get(..words.len().min(room)).expect("bounded failure words"))
    };
    let failure = WarmFailure { head, at, words: bytes::concat(&[prefix, &text]) };
    if entry.failure.as_ref() != Some(&failure) {
        entry.failure = Some(failure);
        emit(out, Request::MarkedBases);
    }
}

fn set_base(entry: &mut Entry, base: Option<Commit>, out: &mut Queue<Request>) {
    if entry.base != base {
        entry.base = base;
        emit(out, Request::MarkedBases);
    }
}

fn current_tip<'a>(landing: Option<&'a Landing>, adoption: &crate::Repository) -> Option<&'a Tip> {
    let tip = landing?.tip.as_ref()?;
    if tip.branch != adoption.landing {
        return None;
    }
    Some(tip)
}

fn catch_up(row: &mut Worker, worker: u32, adoption: &crate::Repository, landing: &Landing, out: &mut Queue<Request>) {
    let Some(tip) = current_tip(Some(landing), adoption) else { return };
    let (base, seen) = match row.entries.get(&adoption.provider) {
        Some(entry) => (entry.base, entry.restart_seen),
        None => (None, false),
    };
    let needs_base = match base {
        Some(base) => base != tip.head,
        None => landing.hooked,
    };
    if needs_base || (tip.restart_move && !seen) {
        offer(row, worker, adoption, tip, out);
    }
}

fn offer(row: &mut Worker, worker: u32, adoption: &crate::Repository, tip: &Tip, out: &mut Queue<Request>) {
    if !row.eligible {
        return;
    }
    let entry = row.entry(adoption.provider);
    entry.restart_seen |= tip.restart_move;
    if let Some(flight) = &mut entry.flight {
        if let Some(held) = &mut flight.held {
            held.followup = true;
        }
        return;
    }
    entry.flight = Some(Flight { head: tip.head, held: None });
    let mut project = adoption.project;
    if adoption.role == Role::Context {
        for context in &adoption.contexts {
            project = project.min(*context);
        }
    }
    emit(
        out,
        Request::WarmJob(WarmTarget {
            worker,
            repository: adoption.provider,
            project,
            branch: tip.branch.clone(),
            head: tip.head,
        }),
    );
}

/// Keep the saved tips as comparison baselines, not as dispatch targets.
pub(super) fn restoring(d: &mut Domain) {
    for (repository, adoption) in &d.repositories {
        if d.forge_ended(repository.forge) {
            continue;
        }
        let name = crate::tiers::name(*repository, &adoption.landing);
        let head = d.branch_head(&name);
        let landing = keep_landing(&mut d.warm.get().landings, *repository);
        landing.tip = None;
        landing.restoring = Some(RestoredHead { head });
    }
}

/// Only a fresh accepted branch answer may establish the first tip after restoration.
pub(super) fn observed(d: &mut Domain, name: &Name, head: Commit, fresh_answer: bool, out: &mut Queue<Request>) {
    let repository = Repository { forge: name.forge, repository: name.repository };
    if d.forge_ended(repository.forge) {
        return;
    }
    let Some(adoption) = d.repositories.get(&repository) else { return };
    if !crate::items::branch_matches(name, &adoption.landing) {
        return;
    }
    let inner = d.warm.get();
    let landing = keep_landing(&mut inner.landings, repository);
    if landing.restoring.is_some() && !fresh_answer {
        return;
    }
    let restoring = landing.restoring.take();
    let (moved, restart_move) = match current_tip(Some(landing), adoption) {
        Some(tip) if tip.head == head => return,
        Some(tip) => (true, tip.restart_move),
        None => {
            let saved = match &restoring {
                Some(before) => before.head,
                None => None,
            };
            let moved = saved != Some(head);
            (moved, restoring.is_some() && moved)
        }
    };
    landing.tip = Some(Tip { branch: adoption.landing.clone(), head, restart_move });
    let tip = landing.tip.as_ref().expect("new landing tip");
    let mut workers = List::with_capacity(inner.workers.len());
    for (worker, row) in &inner.workers {
        if row.eligible {
            workers.push(*worker).expect("eligible workers are admitted");
        }
    }
    for worker in workers.into_boxed() {
        let row = inner.workers.get_mut(&worker).expect("worker selected for warming");
        if moved {
            offer(row, worker, adoption, tip, out);
        } else {
            catch_up(row, worker, adoption, landing, out);
        }
    }
}

/// Unchanged fresh branch answers save their live row but do not emit `Changed`.
/// Use only the save from an accepted commit answer, never a restored cache or a push's cache update.
pub(super) fn confirmed_read(d: &Domain, env: &Env<Limits>, head: Commit) -> Option<(Name, Commit)> {
    for request in &d.client_out {
        if let skein_forge_client::Request::Save { record: skein_forge_client::Stored::Live(row) } = request
            && row.cached.tip == Some(head)
            && let skein_forge_client::What::Branch(branch) = &row.watch.resource.what
            && let Some(adoption) = adopted(d, row.watch.resource.repository)
            && adoption.landing == *branch
            && current_tip(d.warm.peek().and_then(|inner| inner.landings.get(&adoption.provider)), adoption).is_none()
            && let Some(name) = from_client(&row.watch.resource, &env.limits)
        {
            return Some((name, head));
        }
    }
    None
}

/// Whether the restart's fresh read of this repository's landing branch is still to be answered.
#[cfg(test)]
pub(crate) fn fresh_landing_unread(d: &Domain, repository: Repository) -> bool {
    let Some(landing) = d.warm.peek().and_then(|inner| inner.landings.get(&repository)) else { return false };
    let Some(adoption) = d.repositories.get(&repository) else { return false };
    landing.restoring.is_some() && super::heads::landing_only(d, &crate::tiers::name(repository, &adoption.landing))
}

/// A fixture's call handed back to its scenario, which takes it before the client sends another.
#[cfg(test)]
pub(crate) fn hand_back(d: &mut Domain, call: skein_lib::Token, repository: Repository, op: skein_forge::api::Op) {
    d.warm.get().handed_back.push((call, repository, op));
}

/// The first call fixtures handed back, if any.
#[cfg(test)]
pub(crate) fn take_handed_back(d: &mut Domain) -> Option<(skein_lib::Token, Repository, skein_forge::api::Op)> {
    let kept = &mut d.warm.peek_mut()?.handed_back;
    if kept.is_empty() { None } else { Some(kept.remove(0)) }
}

/// A replacement landing branch is not the last observed target.
pub(crate) fn retarget(d: &mut Domain, repository: Repository) {
    if let Some(inner) = d.warm.peek_mut()
        && let Some(landing) = inner.landings.get_mut(&repository)
    {
        landing.tip = None;
        landing.restoring = None;
    }
}

/// A repository no longer followed owns no state; any flights can end without it.
pub(super) fn forget(d: &mut Domain, repository: Repository, out: &mut Queue<Request>) {
    let Some(inner) = d.warm.peek_mut() else { return };
    inner.landings.remove(&repository);
    let mut workers = List::with_capacity(inner.workers.len());
    for (worker, row) in &inner.workers {
        if row.entries.contains_key(&repository) {
            workers.push(*worker).expect("admitted workers");
        }
    }
    let mut changed = false;
    for worker in workers.into_boxed() {
        let row = inner.workers.get_mut(&worker).expect("worker with this repository");
        let entry = row.entries.remove(&repository).expect("entry selected for removal");
        changed |= entry.visible();
    }
    if changed {
        emit(out, Request::MarkedBases);
    }
}
