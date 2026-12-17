//! The worker's frozen waits and tables (temper/docs/design/testing/worker.md, 2).

use std::collections::{BTreeMap, BTreeSet};

use skein_fake_checkout::Checkout;
use skein_lib::Token;
use skein_world::inspect::{Entry, Inspection, Refused, Release, Table, Wait, Wake};
use temper_fake_checkout::layout;
use temper_worker_domain_checkout::{Domain, Limits};

pub mod faults;
mod trash;
pub use trash::inspect_trash;

pub const COMPONENT: &str = "worker";
pub const KINDS: &[&str] =
    &["a prepare queued for a permit", "a prepare waiting for another's store", "an operation in flight"];

#[must_use]
pub fn inspection() -> Inspection {
    Inspection::new(COMPONENT, KINDS)
}

/// The whole worker and its disk, inspected between steps.
pub fn inspect(
    domain: &temper_worker_domain::Domain,
    limits: &temper_worker_domain::Limits,
    disk: &Checkout,
    into: &mut Inspection,
) {
    inspect_kept(domain, limits, disk, &mut Disk::default(), into);
}

/// [`inspect`] over a [`Disk`] that keeps what the paths say from one inspection to the next.
pub fn inspect_kept(
    domain: &temper_worker_domain::Domain,
    limits: &temper_worker_domain::Limits,
    disk: &Checkout,
    kept: &mut Disk,
    into: &mut Inspection,
) {
    inspect_root(domain, limits, into);
    inspect_checkout(domain.checkout(), &limits.checkout, into);
    inspect_disk_kept(kept, domain.checkout(), &limits.checkout, disk, into);
}

/// Hosted slots include answers retained until acknowledgement.
pub fn inspect_root(
    domain: &temper_worker_domain::Domain,
    limits: &temper_worker_domain::Limits,
    into: &mut Inspection,
) {
    let mut slots = table("run slots", u64::from(limits.host.slots));
    for index in 0..domain.host().hosted() {
        if let Some((run, attempt)) = domain.host().hosted_at(index) {
            slots.entries.push(entry(
                format!("run {} attempt {}", run.raw(), attempt.raw()),
                "the run's end, its answer acknowledged",
                Release::Pending,
            ));
        }
    }
    into.table(slots);
}

/// Holds, workspace ownership and preparation admission.
pub fn inspect_checkout(checkout: &Domain, limits: &Limits, into: &mut Inspection) {
    let mut workspaces = table("workspaces", u64::from(limits.workspaces));
    for (id, workspace) in checkout.cached_workspaces() {
        let owner = checkout.held().iter().find(|(_, hold)| hold.workspace() == Some(id.token()) && !hold.is_ended());
        // A just-ended hold is released at this iteration's reclaim point.
        let release = if workspace.is_held() && owner.is_some() { Release::Pending } else { Release::Kept };
        workspaces.entries.push(entry(workspace_name(id.token()), "its hold's release", release));
    }
    into.table(workspaces);

    let mut permits = table("prepare permits", u64::from(limits.preparations));
    let active: Vec<_> = checkout.held().iter().filter(|(_, hold)| hold.is_preparing()).map(|(id, _)| id).collect();
    for id in &active {
        permits.entries.push(entry(hold_name(id.token()), "the prepare's settling", Release::Pending));
    }
    for id in checkout.queued() {
        if let Some(hold) = checkout.held().get(*id)
            && let Some(since) = hold.queued_since()
        {
            let waiter = hold_name(id.token());
            permits.refused.push(Refused { key: waiter.clone(), since, bound: None });
            into.wait(Wait {
                waiter,
                kind: "a prepare queued for a permit".into(),
                wakes: active.iter().map(|id| Wake::Waiter(hold_name(id.token()))).collect(),
                bound: None,
            });
        }
    }
    into.table(permits);
    for (id, hold) in checkout.held() {
        if let Some(deadline) = hold.operation_deadline() {
            into.wait(Wait {
                waiter: hold_name(id.token()),
                kind: "an operation in flight".into(),
                wakes: vec![Wake::Timer(deadline), Wake::Party("git".into())],
                bound: None,
            });
        }
    }
    for (_, store) in checkout.stores() {
        for id in store.waiters() {
            let wake = match store.maker() {
                Some(maker) if checkout.held().iter().any(|(id, hold)| id.token() == maker && !hold.is_ended()) => {
                    Wake::Waiter(hold_name(maker))
                }
                Some(maker) => Wake::Ended(hold_name(maker)),
                None => Wake::Ended(format!("store {}'s maker", store.token().raw())),
            };
            into.wait(Wait {
                waiter: hold_name(id.token()),
                kind: "a prepare waiting for another's store".into(),
                wakes: vec![wake],
                bound: None,
            });
        }
    }
}

/// Per-run git metadata, pack counts and locks on the domain-face fake disk.
pub fn inspect_disk(checkout: &Domain, limits: &Limits, disk: &Checkout, into: &mut Inspection) {
    inspect_disk_kept(&mut Disk::default(), checkout, limits, disk, into);
}

/// What a fake disk's paths say, kept for the next inspection while its paths stay as they are:
/// the inspection reads paths and no contents, and a world inspects at each of its quiet points.
#[derive(Default)]
pub struct Disk {
    paths: Vec<Vec<u8>>,
    summary: Summary,
}

#[derive(Default)]
struct Summary {
    /// Every `.lock` file, in the disk's order.
    locks: Vec<Lock>,
    /// Each workspace's repositories with git files, by run name.
    runs: BTreeSet<(Token, String)>,
    /// Each git store's and run's pack files, by name.
    counts: BTreeMap<String, u64>,
}

enum Lock {
    Workspace { path: Vec<u8>, workspace: Token },
    Store { path: Vec<u8>, store: Token, workspace: Token },
}

impl Disk {
    fn read(&mut self, disk: &Checkout) -> &Summary {
        let mut files = disk.regular_files().map(|(path, _)| path);
        let same = self.paths.iter().all(|kept| files.next() == Some(kept.as_slice())) && files.next().is_none();
        if !same {
            self.paths = disk.regular_files().map(|(path, _)| path.to_vec()).collect();
            self.summary = Summary::of(&self.paths);
        }
        &self.summary
    }
}

impl Summary {
    fn of(paths: &[Vec<u8>]) -> Self {
        let mut summary = Self::default();
        let mut names = Names::default();
        // The repository of the last git file, with its run's name: a repository's files are adjacent.
        let mut current: Option<(Token, &[u8], String)> = None;
        for path in paths {
            if let Some((workspace, relative)) = names.workspace_file(path) {
                if relative.ends_with(b".lock") {
                    summary.locks.push(Lock::Workspace { path: path.clone(), workspace });
                }
                if let Some((repository, git_path)) = names.repository_git(relative) {
                    if current.as_ref().is_none_or(|(held, last, _)| *held != workspace || *last != repository) {
                        let name = format!("{} {}", workspace_name(workspace), String::from_utf8_lossy(repository));
                        summary.runs.insert((workspace, name.clone()));
                        current = Some((workspace, repository, name));
                    }
                    if let (true, Some((_, _, name))) = (is_pack(git_path), &current) {
                        *summary.counts.entry(name.clone()).or_default() += 1;
                    }
                }
            } else if let Some((store, relative)) = names.store_file(path) {
                if is_pack(relative) {
                    *summary.counts.entry(format!("store {}", store.raw())).or_default() += 1;
                }
                if relative.ends_with(b".lock")
                    && let Some(workspace) = layout::reference_workspace(relative)
                {
                    summary.locks.push(Lock::Store { path: path.clone(), store, workspace });
                }
            }
        }
        summary
    }
}

/// `inspect_disk` over a [`Disk`] that keeps what the paths say from one inspection to the next.
pub fn inspect_disk_kept(kept: &mut Disk, checkout: &Domain, limits: &Limits, disk: &Checkout, into: &mut Inspection) {
    let repositories = u64::from(limits.workspaces) * u64::from(limits.repositories);
    let mut scratch = table("per-run scratch", repositories);
    let mut packs = table("Git stores' packs", repositories.saturating_mul(2));
    let mut locks = table("git's locks", u64::MAX);
    let busy: BTreeSet<_> = checkout
        .held()
        .iter()
        .filter(|(_, hold)| hold.is_preparing() || hold.queued_since().is_some() || hold.operation_deadline().is_some())
        .filter_map(|(_, hold)| hold.workspace())
        .collect();
    let cached: BTreeMap<_, _> = checkout
        .cached_workspaces()
        .iter()
        .map(|(id, ws)| (id.token(), ws.is_trusted() && !busy.contains(&id.token())))
        .collect();
    let occupied_slots: BTreeSet<_> = cached.keys().map(|token| token.raw() >> 32).collect();
    let summary = kept.read(disk);
    for held in &summary.locks {
        locks.entries.push(match held {
            Lock::Workspace { path, workspace } => lock(path, cached.get(workspace).copied().unwrap_or(false)),
            Lock::Store { path, store, workspace } => {
                let trusted = cached.get(workspace).copied().unwrap_or(false)
                    && checkout.workspace_uses_store(*workspace, *store);
                lock(path, trusted)
            }
        });
    }
    for (workspace, name) in &summary.runs {
        let slot = workspace.raw() >> 32;
        let release = if cached.contains_key(workspace) {
            Release::Pending
        } else if slot < u64::from(limits.workspaces) && !occupied_slots.contains(&slot) {
            Release::Kept
        } else {
            Release::Due
        };
        scratch.entries.push(entry(name.clone(), "the workspace's release, or its slot's next taking", release));
    }
    for (name, count) in &summary.counts {
        let release = if *count <= 75 { Release::Pending } else { Release::Due };
        packs.entries.push(entry(name.clone(), "the packing its own count triggers", release));
    }
    into.table(scratch);
    into.table(packs);
    into.table(locks);
}

fn hold_name(token: Token) -> String {
    format!("hold {}", token.raw())
}

fn workspace_name(token: Token) -> String {
    format!("workspace {}", token.raw())
}

fn table(name: &'static str, capacity: u64) -> Table {
    Table { name, capacity, entries: Vec::new(), refused: Vec::new() }
}

fn entry(key: String, rule: &'static str, release: Release) -> Entry {
    Entry { key, rule, release }
}

fn lock(path: &[u8], trusted: bool) -> Entry {
    entry(
        String::from_utf8_lossy(path).into_owned(),
        "the workspace's making again",
        if trusted { Release::Due } else { Release::Pending },
    )
}

/// The disk's path names read in order: a directory's files are adjacent in it, so each
/// workspace, store and repository name is parsed once while its files run on. What each
/// returns is what `layout::workspace_file`, `layout::store_file` and the first `/.git/` split give.
#[derive(Default)]
struct Names {
    workspace: Known,
    store: Known,
    /// The last repository's directory, its name, `/.git/` and no more.
    git: Vec<u8>,
}

const GIT: &[u8] = b"/.git/";

/// A directory's path with its token, and a file's token with its path beneath that directory.
type Known = Option<(Vec<u8>, Token)>;
type Within<'a> = Option<(Token, &'a [u8])>;

impl Names {
    fn workspace_file<'a>(&mut self, path: &'a [u8]) -> Within<'a> {
        directory(&mut self.workspace, path, layout::workspace_file)
    }

    fn store_file<'a>(&mut self, path: &'a [u8]) -> Within<'a> {
        directory(&mut self.store, path, layout::store_file)
    }

    fn repository_git<'a>(&mut self, path: &'a [u8]) -> Option<(&'a [u8], &'a [u8])> {
        if let Some(within) = path.strip_prefix(self.git.as_slice())
            && !self.git.is_empty()
        {
            return Some((path.get(..self.git.len() - GIT.len())?, within));
        }
        let at = git_directory(path)?;
        self.git = path.get(..at + GIT.len())?.to_vec();
        Some((path.get(..at)?, path.get(at + GIT.len()..)?))
    }
}

/// Where the first `/.git/` of a path begins: a scan that costs a slash at a time, not a
/// searcher built for each of the disk's thousands of paths.
fn git_directory(path: &[u8]) -> Option<usize> {
    let mut from = 0;
    while let Some(slash) = path.get(from..)?.iter().position(|byte| *byte == b'/') {
        let at = from + slash;
        if path.get(at..)?.starts_with(GIT) {
            return Some(at);
        }
        from = at + 1;
    }
    None
}

/// `parse` of a path, from the last directory's name where the path is beneath it.
fn directory<'a>(known: &mut Known, path: &'a [u8], parse: for<'p> fn(&'p [u8]) -> Within<'p>) -> Within<'a> {
    if let Some((name, token)) = known
        && let Some(within) = path.strip_prefix(name.as_slice())
    {
        return Some((*token, within));
    }
    let (token, within) = parse(path)?;
    *known = Some((path.get(..path.len() - within.len())?.to_vec(), token));
    Some((token, within))
}

fn is_pack(path: &[u8]) -> bool {
    path.strip_prefix(b"objects/pack/pack-")
        .and_then(|name| name.strip_suffix(b".pack"))
        .is_some_and(|number| !number.is_empty() && number.iter().all(u8::is_ascii_digit))
}
