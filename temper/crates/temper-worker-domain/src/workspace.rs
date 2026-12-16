//! Workspaces: what the top level keeps of each workspace the host asks for,
//! from its `Prepare` to the checkout's `Released`, so that the host's names
//! and the checkout's meet. The host names a workspace by the token the top
//! level gives it (its record's), and a push or a save by its own owner; the
//! checkout names its hold, echoing the record's token as its client; and io
//! names the directory the workspace is in, where an agent is spawned.
//!
//! A run cancelled as its workspace is prepared abandons the prepare by
//! releasing the hold: the checkout cancels its operation in flight, and ends
//! the prepare aborted once that has ended, releasing the hold with it, and the
//! host is told the workspace was not prepared, with nothing of it held. A
//! prepare that failed keeps its hold, which the top level releases at once,
//! as the host is told nothing is held then too.
//!
//! The transition table. Every other cell is unreachable by the contracts: the
//! checkout's (a `Held` at once for an admitted prepare, then one `Prepared`;
//! one `Pushed` or `Saved` for each push or save; one `Released` for each
//! release, once nothing touches the workspace) and the host's (a start, a
//! push, a save or a release only of a workspace prepared, one push or save in
//! flight, and a release once nothing is).
//!
//! ```text
//! state      event                          next        emits
//! -          prepare (host)                 Preparing   prepare (checkout)
//! Preparing  held                           Preparing
//!            abort (host)                   Preparing   release (checkout): abandoned
//!            prepared: ready                Ready       prepared (host)
//!            prepared: refused              Closed      unprepared (host)
//!            prepared: failed               Releasing   release (checkout), unprepared (host)
//!            prepared: aborted, abandoned   Releasing   unprepared (host)
//! Ready      start (host)                   Ready       spawn (agent), in its directory
//!            push, save (host)              Ready       push, save (checkout)
//!            pushed, saved                  Ready       pushed, saved (host)
//!            release (host)                 Releasing   release (checkout)
//! Releasing  released                       Closed
//! ```
//!
//! What a transition asks of the child domains is routed once the record has
//! moved, and a record is retired as it closes, in one place ([`follow`]). It
//! closes in the step its run's answer is made in, or before: the host
//! releases a workspace with nothing under way, which the checkout releases at
//! once, and so is one whose prepare has ended.

use alloc::boxed::Box;
use core::mem;

use crate::wire;
use jig_domain_host as host;
use skein_lib::bytes::copy_of;
use skein_lib::{Env, Id, List, Map, Queue, Time, Token};
use smith_host_domain as agent;
use temper_worker_domain_checkout as checkout;

use crate::domain::Domain;
use crate::limits::Limits;
use crate::route;
use crate::translate;

/// A run's workspace items and what became of them (jig's
/// `protocol/channel/owners.md`, 1.2): the hub names them by the record's token, as
/// its workspace's items, what the run left and saved, and the resource a
/// prepare failed on. Kept from the assignment until the engine has the
/// run's answer, as the hub keeps the answer, so the parts go up beside
/// every copy of it.
#[derive(Debug)]
pub(crate) struct Items {
    workstream: u64,
    task: Token,
    attempt: Token,
    documents: Option<Document>,
    saved_documents: Option<Box<wire::Landing>>,
    hand: Option<checkout::files::Report>,
    hook_timeout_max_seconds: u32,
    spec: Option<wire::Workspace>,
    tags: Box<[u64]>,
    branches: Box<[Option<Box<[u8]>>]>,
    from_saved: Box<[bool]>,
    landed: Map<u64, ([u8; 32], bool)>,
    saved: Option<Box<[wire::SavedRepository]>>,
    replayed: Box<[wire::Replayed]>,
    recovered: bool,
    delivery: Option<agent::Delivery>,
    preparation: Option<wire::Preparation>,
}

#[derive(Debug)]
struct Document {
    tag: u64,
    reference: Box<[u8]>,
}

/// Stages an engine assignment's workspace items at the root, and gives the
/// hub its assignment, naming them: no workspace when it has no repository,
/// and a save only where there is a writable destination. The checkout commits
/// merges before saving them (`domain/worker/hosted-runs.md`, 1.2, step 7). Items come with
/// a workstream, which the caller checked. Refused as busy, keeping nothing,
/// when every record is taken: one for each of the hub's slots, a run hosted
/// or its answer kept, and one for an assignment the hub has yet to take or
/// refuse. Items go as soon as their answer is acknowledged or refused, so
/// none waits for the reclaim point.
pub(crate) fn stage(
    domain: &mut Domain,
    mut assignment: host::Assignment,
    mut items: wire::Workspace,
) -> Option<host::Assignment> {
    let run = &mut assignment.assignment;
    let identity = (run.run, run.attempt);
    // Mode belongs to the attempt, not to the checkout which may be elided.
    let confined = items.confined;
    if confined && domain.confined.len() == domain.confined.capacity() {
        return None;
    }
    if items.repositories.is_empty() && items.documents.is_none() && items.files.is_none() {
        run.workspace = None;
        run.save = false;
    } else {
        let workstream = run.workspace.expect("the root checked the items come with a workstream").workstream;
        let mut saving = if let Some(item) = &items.documents { item.writable } else { false };
        for repository in &mut items.repositories {
            let writable = match repository.access {
                wire::Access::Writable { .. } | wire::Access::Prefixes { .. } => true,
                wire::Access::ReadOnly | wire::Access::CreateOnly { .. } => false,
            };
            if !run.save || !writable {
                repository.save = None;
            }
            saving |= repository.save.is_some();
        }
        let token = stage_items(domain, run.run, run.attempt, workstream, items)?;
        run.workspace = Some(host::Workspace { workstream, items: token });
        run.save = saving;
    }
    if confined {
        domain.confined.insert(identity).expect("room for the entering attempt");
    }
    Some(assignment)
}

/// Jobs stage the same checkout items, with no saved-work destination
/// (temper/docs/design/domain/worker/jobs.md).
pub(crate) fn stage_job(domain: &mut Domain, job: &mut host::JobAssignment, mut items: wire::Workspace) -> Option<()> {
    if items.repositories.is_empty() {
        job.workspace = None;
        return Some(());
    }
    for repository in &mut items.repositories {
        repository.save = None;
    }
    let workstream = job.workspace.expect("the root checked the workstream").workstream;
    let token = stage_items(domain, job.run, job.attempt, workstream, items)?;
    job.workspace = Some(host::Workspace { workstream, items: token });
    Some(())
}

fn stage_items(
    domain: &mut Domain,
    run: Token,
    attempt: Token,
    workstream: u64,
    items: wire::Workspace,
) -> Option<Token> {
    let count = u32::try_from(items.repositories.len()).expect("checked item count");
    let mut tags = List::with_capacity(count);
    let mut branches = List::with_capacity(count);
    let mut from_saved = List::with_capacity(count);
    for repository in &items.repositories {
        tags.push(repository.tag).expect("room for each item tag");
        let branch = match &repository.access {
            wire::Access::Writable { push, .. } => Some(push.clone()),
            wire::Access::ReadOnly | wire::Access::Prefixes { .. } | wire::Access::CreateOnly { .. } => None,
        };
        branches.push(branch).expect("room for each item branch");
        let saved = match &repository.start {
            wire::Start::Saved { .. } => true,
            wire::Start::Merge { branch, .. } => repository.save.as_deref() == Some(&**branch),
            wire::Start::Base { .. }
            | wire::Start::Branch { .. }
            | wire::Start::Commit { .. }
            | wire::Start::Merged { .. }
            | wire::Start::Replay { .. } => false,
        };
        from_saved.push(saved).expect("room for each item start");
    }
    let entry = Items {
        workstream,
        task: run,
        attempt,
        documents: if let Some(item) = &items.documents {
            Some(Document { tag: item.tag, reference: item.reference.clone() })
        } else {
            None
        },
        saved_documents: None,
        hand: None,
        hook_timeout_max_seconds: items.hook_timeout_max_seconds,
        spec: Some(items),
        tags: tags.into_boxed(),
        branches: branches.into_boxed(),
        from_saved: from_saved.into_boxed(),
        landed: Map::with_capacity(count),
        saved: None,
        replayed: Box::new([]),
        recovered: false,
        delivery: None,
        preparation: None,
    };
    if domain.items.len() == domain.items.capacity() {
        return None;
    }
    let token = Token::new(domain.next_items);
    domain.next_items = domain.next_items.checked_add(1).expect("a u64 of items outlasts the worker");
    let old = domain.items.insert(token, Box::new(entry)).expect("checked for room above");
    assert!(old.is_none(), "each items' token is new");
    let old = domain.items_by_run.insert((run, attempt), token).expect("room for each staged run");
    assert!(old.is_none(), "the root dropped an attempt it hosts");
    Some(token)
}

/// Without a delivery jig has no Left token of its own. A replay report
/// still uses the assignment's token every time the answer goes up.
pub(crate) fn name_replays(domain: &Domain, run: Token, attempt: Token, ending: &mut host::Ending) {
    let work = match ending {
        host::Ending::Ended { work, .. } | host::Ending::Parked { work } | host::Ending::Failed { work, .. } => work,
        host::Ending::Refused(_) => return,
    };
    if work.left.is_none()
        && let Some(token) = domain.items_by_run.get(&(run, attempt))
        && let Some(items) = domain.items.get(token)
        && !items.replayed.is_empty()
    {
        work.left = Some(*token);
    }
}

/// temper's parts of `answer`, matched by its tokens: what the run left on
/// the forge, what it saved, and for a workspace that could not be prepared,
/// which repository and why.
pub(crate) fn parts(domain: &Domain, answer: &host::RunAnswer) -> (wire::Work, Option<wire::Preparation>) {
    let (work, preparation) = match &answer.ending {
        host::Ending::Refused(_) => (None, None),
        host::Ending::Ended { work, .. } | host::Ending::Parked { work } => (Some(work), None),
        host::Ending::Failed { failure, work, .. } => (
            Some(work),
            match failure {
                host::Failure::Unprepared(preparation) => Some(*preparation),
                host::Failure::Run(_) | host::Failure::Agent(_) | host::Failure::Cancelled(_) => None,
            },
        ),
    };
    work_parts(domain, work, preparation)
}

/// Jobs name the same workspace resources as runs, including preparation failures.
pub(crate) fn job_parts(domain: &Domain, answer: &host::JobEnding) -> (wire::Work, Option<wire::Preparation>) {
    let (work, preparation) = match answer {
        host::JobEnding::Refused(_) => (None, None),
        host::JobEnding::Finished { work, .. } => (Some(work), None),
        host::JobEnding::Failed { failure, work, .. } => (
            Some(work),
            match failure {
                host::JobFailure::Unprepared(preparation) => Some(*preparation),
                host::JobFailure::Failed
                | host::JobFailure::Deadline
                | host::JobFailure::Result
                | host::JobFailure::Unstarted
                | host::JobFailure::Undelivered(_)
                | host::JobFailure::Cancelled(_) => None,
            },
        ),
    };
    work_parts(domain, work, preparation)
}

fn work_parts(
    domain: &Domain,
    work: Option<&host::Work>,
    preparation: Option<host::Preparation>,
) -> (wire::Work, Option<wire::Preparation>) {
    let mut landed = List::with_capacity(0);
    let mut replayed: Box<[wire::Replayed]> = Box::new([]);
    let mut saved = None;
    let mut documents = None;
    let mut unhanded: Box<[wire::Unhanded]> = Box::new([]);
    let mut unhanded_more = 0;
    if let Some(work) = work {
        if let Some(left) = work.left {
            let items = domain.items.get(&left).expect("a run's items live to its answer");
            saved.clone_from(&items.saved);
            replayed.clone_from(&items.replayed);
            landed = List::with_capacity(items.landed.len());
            for (tag, (commit, checked)) in &items.landed {
                landed
                    .push(wire::Landed { tag: *tag, commit: *commit, checked: *checked })
                    .expect("room for each landed item");
            }
        }
        if let Some(at) = work.saved {
            let items = domain.items.get(&at).expect("a run's items live to its answer");
            saved.clone_from(&items.saved);
            documents.clone_from(&items.saved_documents);
            if let Some(report) = &items.hand {
                unhanded.clone_from(&report.unhanded);
                unhanded_more = report.more;
            }
        }
    }
    let preparation = match preparation {
        Some(host::Preparation::Permanent { resource: Some(resource) }) => {
            let items = domain.items.get(&resource).expect("a run's items live to its answer");
            items.preparation
        }
        Some(host::Preparation::Transient | host::Preparation::Permanent { resource: None }) => {
            Some(wire::Preparation::Transient)
        }
        None => None,
    };
    (wire::Work { unhanded, unhanded_more, documents, landed: landed.into_boxed(), saved, replayed }, preparation)
}

/// The engine is done with the answer of the run `run`'s attempt `attempt`,
/// or the answer was a refusal, which nothing acknowledges: its items go.
pub(crate) fn forget(domain: &mut Domain, run: Token, attempt: Token) {
    domain.confined.remove(&(run, attempt));
    if let Some(token) = domain.items_by_run.remove(&(run, attempt)) {
        domain.items.remove(&token);
    }
}

pub(crate) fn smith_delivery(domain: &Domain, left: Token) -> agent::Delivery {
    domain.items.get(&left).expect("live delivery items").delivery.clone().expect("settled delivery")
}

#[derive(Debug)]
pub(crate) struct Workspace {
    /// The hosted run it is for: the host's token for the run.
    pub(crate) run: Token,
    items: Token,
    repositories: u32,
    /// Each repository's directory, what the agent calls it, and whether it
    /// may be written, in the assignment's order.
    roots: Box<[Root]>,
    documents: Option<Box<Root>>,
    files: Option<Box<[Box<[u8]>; 2]>>,
    conflicts: Box<[checkout::Conflicts]>,
    state: State,
    report_write: Option<(Token, Write)>,
}

#[derive(PartialEq, Eq, Hash, Debug)]
pub(crate) struct Root {
    pub(crate) name: Box<[u8]>,
    pub(crate) writable: bool,
    head: Option<checkout::git::Commit>,
    qualified: Option<Box<str>>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum State {
    /// Its prepare is in flight: `hold` names it once the checkout has
    /// admitted it, and it is `abandoned` once its run is cancelled and the
    /// hold released.
    Preparing { hold: Option<Token>, abandoned: bool },
    /// Prepared in the directory io names `directory`. `asked` is the host's
    /// owner of the push or the save in flight, if there is one.
    Ready { hold: Token, directory: Token, asked: Option<Writing> },
    /// Names a warm update's client but holds no cache workspace.
    Warm,
    /// Released, until the checkout says nothing touches it.
    Releasing,
    /// Terminal: holds nothing.
    Closed,
}

/// A write in flight, kept until the checkout answers it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Writing {
    owner: Token,
    unchecked: bool,
    wake: bool,
}

/// What a transition asks of the child domains: a record of the checkout's and
/// one of the host's, routed in that order once the record has moved.
#[derive(Debug)]
struct Then {
    checkout: Option<checkout::Event>,
    host: Option<host::Event>,
}

impl Then {
    const NOTHING: Then = Then { checkout: None, host: None };
}

/// Reserve a client token in the same namespace as the cache prepares.
pub(crate) fn reserve_warm(domain: &mut Domain, owner: Token) -> Token {
    let record = Workspace {
        run: owner,
        state: State::Warm,
        items: Token::new(0),
        repositories: 0,
        roots: Box::new([]),
        documents: None,
        files: None,
        conflicts: Box::new([]),
        report_write: None,
    };
    let id = domain.workspaces.insert(record).expect("one preparation per hosted slot");
    domain.preparing.insert(owner, id).expect("one preparation per hosted slot");
    id.token()
}

pub(crate) fn warm_owner(domain: &Domain, client: Token) -> Option<Token> {
    let record = domain.workspaces.get(Id::from_token(client))?;
    if let State::Warm = record.state { Some(record.run) } else { None }
}

pub(crate) fn retire_warm(domain: &mut Domain, client: Token) {
    let owner = warm_owner(domain, client).expect("a live warm client");
    let id = domain.preparing.remove(&owner).expect("a warm job has one client");
    assert_eq!(id.token(), client, "the client belongs to this warm job");
    domain.workspaces.retire(id);
}

// Entry points, one per record: look the workspace up, take its state out,
// run the cell's handler, follow from the new state.

/// The host asks for `workspace` to be prepared for its run `owner`.
pub(crate) fn prepare(domain: &mut Domain, env: &Env<Limits>, owner: Token, workspace: host::Workspace) {
    let items = workspace.items;
    let staged = domain.items.get_mut(&items).expect("the root staged the workspace items");
    let (workstream, task, attempt) = (staged.workstream, staged.task.raw(), staged.attempt.raw());
    let spec = staged.spec.take().expect("prepared once");
    let repositories = u32::try_from(spec.repositories.len()).expect("the root checked the repositories");
    let mut roots = List::with_capacity(repositories);
    for repository in &spec.repositories {
        let writable = match repository.access {
            wire::Access::ReadOnly => false,
            wire::Access::Writable { .. } | wire::Access::Prefixes { .. } | wire::Access::CreateOnly { .. } => true,
        };
        roots
            .push(Root {
                name: copy_of(&repository.name),
                writable,
                head: None,
                qualified: repository.qualified.clone(),
            })
            .expect("room for every repository");
    }
    let preparing = State::Preparing { hold: None, abandoned: false };
    let record = Workspace {
        run: owner,
        items,
        repositories,
        roots: roots.into_boxed(),
        documents: if let Some(item) = &spec.documents {
            Some(Box::new(Root { name: item.name.clone(), writable: item.writable, head: None, qualified: None }))
        } else {
            None
        },
        files: if let Some(item) = &spec.files {
            Some(Box::new([item.received.clone(), item.to_hand.clone()]))
        } else {
            None
        },
        conflicts: Box::new([]),
        state: preparing,
        report_write: None,
    };
    let id = domain.workspaces.insert(record).expect("a workspace for every slot");
    let fresh = domain.preparing.insert(owner, id).expect("a prepare for every slot");
    assert!(fresh.is_none(), "a run's workspace is prepared once");
    let mut spec = translate::spec(workstream, task, attempt, spec);
    let client = id.token();
    let prepare = if crate::jobs::checkout_spec(domain, owner, &mut spec) {
        checkout::Event::PrepareMergeJob { client, spec }
    } else {
        checkout::Event::Prepare { client, spec }
    };
    let then = Then { checkout: Some(prepare), host: None };
    follow(domain, env, id, then);
}

/// The host abandons the prepare of its run `owner`.
pub(crate) fn abort(domain: &mut Domain, env: &Env<Limits>, owner: Token) {
    if crate::jobs::output::prepare_waiting(domain, owner) {
        // The checkout already settled. The hub's cancellation takes precedence
        // when it gets that terminal, after the last output record is told.
        return;
    }
    let id = *domain.preparing.get(&owner).expect("an abort is of a prepare in flight");
    let record = domain.workspaces.get_mut(id).expect("a workspace lives until it is released");
    let mut then = Then::NOTHING;
    let state = mem::replace(&mut record.state, State::Closed);
    record.state = match state {
        State::Preparing { hold: Some(hold), abandoned: false } => abandon(hold, &mut then),
        State::Preparing { hold: None, .. } => unreachable!("an admitted prepare is held at once"),
        State::Preparing { hold: Some(_), abandoned: true } => unreachable!("a run is cancelled once"),
        State::Ready { .. } | State::Warm | State::Releasing | State::Closed => {
            unreachable!("the host abandons only a prepare in flight")
        }
    };
    follow(domain, env, id, then);
}

/// Cut the operations of an attempt whose contact stop bound passed. The hold
/// remembers the cut, so an agent's later end cannot start a save after it.
pub(crate) fn cut(domain: &mut Domain, env: &Env<Limits>, owner: Token) {
    let mut holds = List::with_capacity(domain.workspaces.len());
    for (_, workspace) in &domain.workspaces {
        if workspace.run == owner {
            match workspace.state {
                State::Preparing { hold: Some(hold), .. } | State::Ready { hold, .. } => {
                    holds.push(hold).expect("one hold per workspace");
                }
                State::Preparing { hold: None, .. } | State::Warm | State::Releasing | State::Closed => {}
            }
        }
    }
    for hold in &holds {
        route::checkout_step(domain, env, checkout::Event::Cut { hold: *hold });
    }
}

/// The host's push or save, the host's `owner`, of `workspace`.
pub(crate) fn write(domain: &mut Domain, env: &Env<Limits>, owner: Token, workspace: Token, write: Write) {
    let id = Id::<Workspace>::from_token(workspace);
    let run = domain.workspaces.get(id).expect("prepared workspace").run;
    if crate::reds::busy(domain, run) {
        let record = domain.workspaces.get_mut(id).expect("prepared workspace");
        assert!(record.report_write.is_none(), "one write at a time");
        record.report_write = Some((owner, write));
        return;
    }
    let record = domain.workspaces.get_mut(id).expect("a workspace lives until it is released");
    let mut then = Then::NOTHING;
    let state = mem::replace(&mut record.state, State::Closed);
    record.state = match state {
        State::Ready { hold, directory, asked: None } => asked(hold, directory, owner, write, &mut then),
        State::Ready { asked: Some(_), .. } => unreachable!("one push or save at a time"),
        State::Preparing { .. } | State::Warm | State::Releasing | State::Closed => {
            unreachable!("only a prepared workspace pushes or saves")
        }
    };
    follow(domain, env, id, then);
}

/// Save each writable repository through its checkout's saved-work destination.
pub(crate) fn save(domain: &mut Domain, env: &Env<Limits>, owner: Token, workspace: Token) {
    write(domain, env, owner, workspace, Write::Save);
}

/// Step 7 for a workspace that needs no repository or documents save.
pub(crate) fn finish(domain: &mut Domain, env: &Env<Limits>, owner: Token, workspace: Token) {
    write(domain, env, owner, workspace, Write::HandFiles);
}

/// A push, save, or finish, as the host asks it.
#[derive(PartialEq, Eq, Hash, Debug)]
pub(crate) enum Write {
    Unchecked { deadline: Time },
    Push { title: Box<[u8]>, body: Box<[u8]>, way: Option<Box<[u8]>>, wake: bool },
    Job { title: Box<[u8]> },
    Save,
    HandFiles,
}

/// The host is done with `workspace`.
pub(crate) fn release(domain: &mut Domain, env: &Env<Limits>, workspace: Token) {
    if warm_owner(domain, workspace).is_some() {
        return retire_warm(domain, workspace);
    }
    let id = Id::<Workspace>::from_token(workspace);
    let record = domain.workspaces.get_mut(id).expect("a workspace lives until it is released");
    let keep = cut_saved(&domain.host, record.items);
    let mut then = Then::NOTHING;
    let state = mem::replace(&mut record.state, State::Closed);
    record.state = match state {
        State::Ready { hold, directory: _, asked: None } => {
            if keep {
                then.checkout = Some(checkout::Event::Keep { hold });
                State::Releasing
            } else {
                releasing(hold, &mut then)
            }
        }
        State::Ready { asked: Some(_), .. } => unreachable!("the host releases a workspace with nothing in flight"),
        State::Preparing { .. } | State::Warm | State::Releasing | State::Closed => {
            unreachable!("the host releases a workspace it was given, once")
        }
    };
    follow(domain, env, id, then);
}

/// The checkout admitted the prepare for `client`, and names its hold `hold`.
pub(crate) fn held(domain: &mut Domain, env: &Env<Limits>, client: Token, hold: Token) {
    let id = Id::<Workspace>::from_token(client);
    let record = domain.workspaces.get_mut(id).expect("a workspace lives until it is released");
    let state = mem::replace(&mut record.state, State::Closed);
    record.state = match state {
        State::Preparing { hold: None, abandoned } => State::Preparing { hold: Some(hold), abandoned },
        State::Preparing { hold: Some(_), .. }
        | State::Ready { .. }
        | State::Warm
        | State::Releasing
        | State::Closed => {
            unreachable!("a prepare is held once, as it is admitted")
        }
    };
    follow(domain, env, id, Then::NOTHING);
}

/// The prepare for `client` ended.
pub(crate) fn prepared(domain: &mut Domain, env: &Env<Limits>, client: Token, prepared: checkout::Prepared) {
    let id = Id::<Workspace>::from_token(client);
    let prepared = match prepared {
        checkout::Prepared::Recovered { workspace, conflicts, saved, replayed } => {
            let record = domain.workspaces.get(id).expect("preparing workspace");
            let items = domain.items.get_mut(&record.items).expect("assignment items");
            let mut repositories = List::with_capacity(record.repositories);
            for (index, repository) in saved.into_iter().enumerate() {
                let tag = *items.tags.get(index).expect("each repository has a tag");
                let from_saved = *items.from_saved.get(index).expect("each repository has a start");
                let writable = items.branches.get(index).expect("each repository has an access").is_some();
                let landing = if writable {
                    wire::Landing::Landed { commit: repository.commit.raw() }
                } else {
                    wire::Landing::Unchanged
                };
                repositories.push(wire::SavedRepository { tag, from_saved, landing }).expect("each saved repository");
                if writable {
                    *items.from_saved.get_mut(index).expect("each repository has a start") = true;
                }
            }
            items.saved = Some(repositories.into_boxed());
            items.recovered = true;
            checkout::Prepared::Ready { workspace, conflicts, replayed }
        }
        checkout::Prepared::Candidate { workspace, outcome } => {
            let owner = domain.workspaces.get(id).expect("preparing workspace").run;
            crate::jobs::candidate(domain, owner, &outcome);
            checkout::Prepared::Ready { workspace, conflicts: Box::new([]), replayed: Box::new([]) }
        }
        ready @ (checkout::Prepared::Ready { .. }
        | checkout::Prepared::Refused { .. }
        | checkout::Prepared::Failed { .. }
        | checkout::Prepared::Aborted) => ready,
    };
    let record = domain.workspaces.get_mut(id).expect("a workspace lives until it is released");
    let items = record.items;
    let failure = match &prepared {
        checkout::Prepared::Refused { refusal } => Some(translate::checkout_refusal(*refusal)),
        checkout::Prepared::Failed { failure, .. } => {
            let items = domain.items.get(&items).expect("the assignment lives through prepare");
            Some(translate::failure(
                *failure,
                &items.tags,
                if let Some(item) = &items.documents { Some(item.tag) } else { None },
            ))
        }
        checkout::Prepared::Candidate { .. } | checkout::Prepared::Recovered { .. } => {
            unreachable!("special preparation moved to workspace metadata")
        }
        checkout::Prepared::Ready { .. } | checkout::Prepared::Aborted => None,
    };
    if let Some(failure) = failure {
        domain.items.get_mut(&items).expect("the assignment lives through prepare").preparation = Some(failure);
    }
    let owner = record.run;
    let mut then = Then::NOTHING;
    let state = mem::replace(&mut record.state, State::Closed);
    record.state = match state {
        State::Preparing { hold, abandoned } => match prepared {
            checkout::Prepared::Candidate { .. } | checkout::Prepared::Recovered { .. } => {
                unreachable!("special preparation moved to workspace metadata")
            }
            checkout::Prepared::Ready { workspace, conflicts, replayed } => {
                record.conflicts = conflicts;
                let item = domain.items.get_mut(&items).expect("the assignment lives through prepare");
                let mut rows = List::with_capacity(u32::try_from(replayed.len()).expect("bounded repositories"));
                for row in replayed {
                    let tag =
                        *item.tags.get(skein_lib::usize_of(row.repository)).expect("replayed repository has a tag");
                    rows.push(wire::Replayed { tag, conflicts: row.files }).expect("one row per replay");
                }
                item.replayed = rows.into_boxed();
                if !abandoned && let Some(hold) = hold {
                    for (index, root) in record.roots.iter_mut().enumerate() {
                        let index = u32::try_from(index).expect("bounded repositories");
                        root.head = domain.checkout.prepared_head(hold, index);
                    }
                }
                ended(
                    owner,
                    client,
                    items,
                    hold,
                    abandoned,
                    checkout::Prepared::Ready { workspace, conflicts: Box::new([]), replayed: Box::new([]) },
                    &mut then,
                )
            }
            checkout::Prepared::Refused { .. } | checkout::Prepared::Failed { .. } | checkout::Prepared::Aborted => {
                ended(owner, client, items, hold, abandoned, prepared, &mut then)
            }
        },
        State::Ready { .. } | State::Warm | State::Releasing | State::Closed => unreachable!("a prepare ends once"),
    };
    domain.preparing.remove(&owner);
    follow(domain, env, id, then);
}

/// The push or the save for `client` ended, with `outcome`.
pub(crate) fn wrote(domain: &mut Domain, env: &Env<Limits>, client: Token, mut outcome: checkout::Outcome, push: bool) {
    let id = Id::<Workspace>::from_token(client);
    let owner = domain.workspaces.get(id).expect("a delivering workspace lives").run;
    if push {
        crate::jobs::delivered(domain, owner, &outcome);
        if let Some(delivery) = crate::jobs::published(domain, owner, &outcome) {
            return publication_written(domain, env, id, delivery);
        }
    }
    let record = domain.workspaces.get_mut(id).expect("a workspace lives until it is released");
    let repositories = record.repositories;
    let items = record.items;
    if push && let checkout::Outcome::Pushed { landings, .. } = &outcome {
        let unchecked = record_unchecked(&record.state);
        let next = domain.items.get_mut(&items).expect("workspace items live until the answer");
        record_landings(next, landings, unchecked);
    }
    let next = domain.items.get(&items).expect("workspace items live until the answer");
    let feedback = match &outcome {
        checkout::Outcome::Pushed { landings, documents } => {
            let docs = if let Some(saved) = documents {
                Some((saved.as_ref(), next.documents.as_ref().expect("assigned documents").reference.as_ref()))
            } else {
                None
            };
            crate::smith_delivery::landings_with_documents(
                landings,
                &next.branches,
                record_unchecked(&record.state),
                docs,
            )
        }
        checkout::Outcome::Refused { .. } => agent::Delivery::Failed(agent::DeliveryFailure {
            directory: 0,
            reason: agent::DeliveryReason::Unknown,
            diagnostic: agent::Diagnostic::empty(),
        }),
    };
    let documents =
        if let checkout::Outcome::Pushed { documents, .. } = &mut outcome { documents.take() } else { None };
    let landings = translate::landings(outcome, repositories);
    let next = domain.items.get_mut(&items).expect("workspace items live until the answer");
    let changed = if let Some(saved) = &documents {
        if let checkout::documents::Saved::Landing(landing) = saved.as_ref() { matches_landed(landing) } else { false }
    } else {
        false
    };
    if !push
        && let Some(root) = &record.documents
        && root.writable
    {
        next.saved_documents = Some(Box::new(if let Some(saved) = documents {
            translate::saved_documents(*saved)
        } else {
            wire::Landing::Failed
        }));
    }

    let mut then = Then::NOTHING;
    let state = mem::replace(&mut record.state, State::Closed);
    record.state = match state {
        State::Ready { hold, directory, asked: Some(writing) } => {
            let done = record_written(next, items, landings, push, feedback, changed);
            if !push && record.files.is_some() {
                // The checkout's save, including its documents settlement, has ended.
                asked(hold, directory, writing.owner, Write::HandFiles, &mut then)
            } else {
                written(hold, directory, writing.owner, done, &mut then)
            }
        }
        State::Ready { asked: None, .. } | State::Preparing { .. } | State::Warm | State::Releasing | State::Closed => {
            unreachable!("a push or a save ends once, as the workspace stays held")
        }
    };
    follow(domain, env, id, then);
}

pub(crate) fn handed(domain: &mut Domain, env: &Env<Limits>, client: Token, report: checkout::files::Report) {
    let id = Id::<Workspace>::from_token(client);
    let record = domain.workspaces.get_mut(id).expect("the handing workspace is held");
    let State::Ready { hold, directory, asked: Some(writing) } = record.state else {
        unreachable!("step 7 is in flight");
    };
    let items = record.items;
    domain.items.get_mut(&items).expect("items live until the answer").hand = Some(report);
    let mut then = Then::NOTHING;
    record.state = written(hold, directory, writing.owner, Written::Saved(items), &mut then);
    follow(domain, env, id, then);
}

fn publication_written(domain: &mut Domain, env: &Env<Limits>, id: Id<Workspace>, outcome: host::DeliveryOutcome) {
    let record = domain.workspaces.get_mut(id).expect("the publishing workspace lives");
    let State::Ready { hold, directory, asked: Some(writing) } = mem::replace(&mut record.state, State::Closed) else {
        unreachable!("publication answers once while the workspace stays held");
    };
    let mut then = Then::NOTHING;
    let result = host::Delivery { outcome, left: record.items, changed: false };
    record.state = written(hold, directory, writing.owner, Written::Delivered(result), &mut then);
    follow(domain, env, id, then);
}

fn matches_landed(landing: &checkout::Landing) -> bool {
    match landing {
        checkout::Landing::Landed { .. } => true,
        checkout::Landing::Moved
        | checkout::Landing::Failed
        | checkout::Landing::Refused
        | checkout::Landing::Aborted
        | checkout::Landing::Unadmitted { .. }
        | checkout::Landing::Explained { .. }
        | checkout::Landing::Unchanged
        | checkout::Landing::CaughtUp { .. }
        | checkout::Landing::CaughtUpSaved { .. }
        | checkout::Landing::CaughtUpConflict { .. }
        | checkout::Landing::DesignMerged { .. }
        | checkout::Landing::DesignConflict { .. }
        | checkout::Landing::DesignCode { .. }
        | checkout::Landing::DesignMoving
        | checkout::Landing::DesignUnchecked
        | checkout::Landing::Conflicted { .. }
        | checkout::Landing::Prefixes { .. }
        | checkout::Landing::Offered { .. }
        | checkout::Landing::OfferStanding { .. } => false,
    }
}

/// Keep the last landing's provenance with its commit (protocol/channel.md, 5).
fn record_landings(next: &mut Items, landings: &[checkout::Landing], unchecked: bool) {
    for (index, landing) in landings.iter().enumerate() {
        let (commit, checked) = match landing {
            checkout::Landing::Landed { commit }
            | checkout::Landing::DesignMerged { commit, .. }
            | checkout::Landing::Offered { commit, .. } => (commit, !unchecked),
            checkout::Landing::CaughtUpSaved { commit, .. } => (commit, false),
            checkout::Landing::Prefixes { commit, .. } => (commit, true),
            checkout::Landing::CaughtUp { .. }
            | checkout::Landing::CaughtUpConflict { .. }
            | checkout::Landing::Moved
            | checkout::Landing::Unchanged
            | checkout::Landing::OfferStanding { .. }
            | checkout::Landing::Conflicted { .. }
            | checkout::Landing::DesignConflict { .. }
            | checkout::Landing::DesignCode { .. }
            | checkout::Landing::Explained { .. }
            | checkout::Landing::Unadmitted { .. }
            | checkout::Landing::Failed
            | checkout::Landing::Refused
            | checkout::Landing::DesignMoving
            | checkout::Landing::DesignUnchecked
            | checkout::Landing::Aborted => continue,
        };
        let tag = *next.tags.get(index).expect("every item has a tag");
        next.landed.insert(tag, (commit.raw(), checked)).expect("room for every item");
    }
}

fn record_unchecked(state: &State) -> bool {
    match state {
        State::Ready { asked: Some(writing), .. } => writing.unchecked,
        State::Ready { asked: None, .. } | State::Preparing { .. } | State::Warm | State::Releasing | State::Closed => {
            false
        }
    }
}

/// Keep feedback by deployment tag before the host is told the write ended.
fn record_written(
    next: &mut Items,
    items: Token,
    landings: Box<[wire::Landing]>,
    push: bool,
    feedback: agent::Delivery,
    mut changed: bool,
) -> Written {
    if push {
        for landing in &landings {
            match landing {
                wire::Landing::Landed { .. } => {
                    changed = true;
                }
                wire::Landing::Conflicted { .. }
                | wire::Landing::Explained { .. }
                | wire::Landing::Moved
                | wire::Landing::Failed
                | wire::Landing::Refused
                | wire::Landing::Unchanged => {}
            }
        }
        let outcome = translate::delivery_outcome(&feedback);
        next.delivery = Some(feedback);
        Written::Delivered(host::Delivery { outcome, left: items, changed })
    } else {
        let mut saved = List::with_capacity(u32::try_from(next.tags.len()).expect("checked item count"));
        for (index, landing) in landings.into_iter().enumerate() {
            if next.recovered
                && landing == wire::Landing::Unchanged
                && let Some(previous) = &next.saved
            {
                saved
                    .push(previous.get(index).expect("every recovered repository").clone())
                    .expect("room for every saved item");
                continue;
            }
            let tag = *next.tags.get(index).expect("every item has a tag");
            let from_saved = *next.from_saved.get(index).expect("every item has a start");
            saved.push(wire::SavedRepository { tag, from_saved, landing }).expect("room for every saved item");
        }
        next.saved = Some(saved.into_boxed());
        Written::Saved(items)
    }
}

/// A repository of the workspace of `client` was copied from its base and the copy failed: the
/// worker's log has a line for it, as a failed prepare has (domain/worker/checkouts-prepare.md, 1.1).
pub(crate) fn copy_failed(domain: &Domain, client: Token, detail: Box<[u8]>, out: &mut Queue<crate::Request>) {
    let id = Id::<Workspace>::from_token(client);
    let Some(record) = domain.workspaces.get(id) else { return };
    let Some(hosting) = domain.host.hosting(record.run) else { return };
    out.push(crate::Request::CopyFailed { run: hosting.run, attempt: hosting.attempt, detail });
}

/// The checkout released the workspace of `client`: nothing touches it.
pub(crate) fn released(domain: &mut Domain, env: &Env<Limits>, client: Token) {
    let id = Id::<Workspace>::from_token(client);
    let record = domain.workspaces.get_mut(id).expect("a workspace lives until it is released");
    let state = mem::replace(&mut record.state, State::Closed);
    record.state = match state {
        State::Releasing => State::Closed,
        State::Preparing { .. } | State::Ready { .. } | State::Warm | State::Closed => {
            unreachable!("a workspace is released once, after its release")
        }
    };
    follow(domain, env, id, Then::NOTHING);
}

/// What a record's new state implies, applied after every transition: a
/// Closed record is retired; then what the transition asks of the child domains
/// is routed, the checkout's first.
fn follow(domain: &mut Domain, env: &Env<Limits>, id: Id<Workspace>, then: Then) {
    let record = domain.workspaces.get(id).expect("a workspace lives until it is retired");
    let closed = match record.state {
        State::Closed => true,
        State::Preparing { .. } | State::Ready { .. } | State::Warm | State::Releasing => false,
    };
    if closed {
        domain.workspaces.retire(id);
    }
    let Then { checkout, host } = then;
    if let Some(event) = checkout {
        route::checkout_step(domain, env, event);
    }
    if let Some(event) = host {
        if let event @ (host::Event::Prepared { owner, .. } | host::Event::Unprepared { owner, .. }) = event {
            crate::jobs::output::prepared(domain, env, owner, event);
        } else {
            route::host_step(domain, env, event);
        }
    }
}

// Cell handlers.

/// Preparing, abort: the hold is released, which ends the prepare aborted.
fn abandon(hold: Token, then: &mut Then) -> State {
    then.checkout = Some(checkout::Event::Release { hold });
    State::Preparing { hold: Some(hold), abandoned: true }
}

/// Ready, push or save: asked of the checkout, for the host's `owner`.
fn asked(hold: Token, directory: Token, owner: Token, write: Write, then: &mut Then) -> State {
    let (unchecked, wake) = match &write {
        Write::Unchecked { .. } => (true, false),
        Write::Push { wake, .. } => (false, *wake),
        Write::Job { .. } | Write::Save | Write::HandFiles => (false, false),
    };
    then.checkout = Some(match write {
        Write::Unchecked { deadline } => checkout::Event::PushUnchecked { hold, deadline },
        Write::Push { title, body, way, .. } => {
            checkout::Event::Push { hold, message: checkout::Message { title, body }, way }
        }
        Write::Job { title } => {
            checkout::Event::PushJob { hold, message: checkout::Message { title, body: Box::new([]) } }
        }
        Write::Save => checkout::Event::Save { hold, message: translate::saved() },
        Write::HandFiles => checkout::Event::HandFiles { hold },
    });
    State::Ready { hold, directory, asked: Some(Writing { owner, unchecked, wake }) }
}

/// What a push or a save left, for the host.
enum Written {
    Delivered(host::Delivery),
    /// Saved: the token of the items that keep what the save did.
    Saved(Token),
}

/// Ready, pushed or saved: the host's `owner` is told what became of each
/// repository.
fn written(hold: Token, directory: Token, owner: Token, written: Written, then: &mut Then) -> State {
    then.host = Some(match written {
        Written::Delivered(delivery) => host::Event::Delivered { owner, delivery },
        Written::Saved(at) => host::Event::Saved { owner, at: Some(at) },
    });
    State::Ready { hold, directory, asked: None }
}

/// Ready, release.
fn releasing(hold: Token, then: &mut Then) -> State {
    then.checkout = Some(checkout::Event::Release { hold });
    State::Releasing
}

/// Preparing, prepared: ready, or the host told it was not prepared. A
/// prepare refused at the entrance holds nothing; one that failed holds its
/// workspace, released now; one abandoned released it already.
fn ended(
    owner: Token,
    client: Token,
    items: Token,
    hold: Option<Token>,
    abandoned: bool,
    prepared: checkout::Prepared,
    then: &mut Then,
) -> State {
    match prepared {
        checkout::Prepared::Candidate { .. } | checkout::Prepared::Recovered { .. } => {
            unreachable!("special preparation moved to workspace metadata")
        }
        checkout::Prepared::Ready { workspace: directory, conflicts, replayed: _ } => {
            assert!(conflicts.is_empty(), "conflicts moved to the workspace record before the transition");
            assert!(!abandoned, "a released hold's prepare ends aborted");
            then.host = Some(host::Event::Prepared { owner, workspace: client });
            State::Ready { hold: hold.expect("a prepare that ran was held"), directory, asked: None }
        }
        checkout::Prepared::Refused { refusal } => {
            then.host = Some(unprepared(
                owner,
                translate::preparation(translate::checkout_refusal(refusal), items),
                match refusal {
                    checkout::Refusal::Busy => Box::from(b"prepare refused: Busy".as_slice()),
                    checkout::Refusal::Full => Box::from(b"prepare refused: Full".as_slice()),
                    checkout::Refusal::Invalid => Box::from(b"prepare refused: Invalid".as_slice()),
                },
            ));
            State::Closed
        }
        checkout::Prepared::Failed { failure, detail } => {
            assert!(!abandoned, "a released hold's prepare ends aborted");
            let hold = hold.expect("a prepare that ran was held");
            then.checkout = Some(checkout::Event::Release { hold });
            let failure = match failure {
                checkout::Failure::Transient => host::Preparation::Transient,
                checkout::Failure::Missing { .. }
                | checkout::Failure::Refused { .. }
                | checkout::Failure::Conflicted { .. } => host::Preparation::Permanent { resource: Some(items) },
            };
            then.host = Some(unprepared(owner, failure, detail));
            State::Releasing
        }
        checkout::Prepared::Aborted => {
            assert!(abandoned, "only an abandoned prepare is aborted");
            then.host = Some(unprepared(owner, host::Preparation::Transient, Box::from(b"prepare aborted".as_slice())));
            State::Releasing
        }
    }
}

fn unprepared(owner: Token, failure: host::Preparation, detail: Box<[u8]>) -> host::Event {
    host::Event::Unprepared { owner, failure, detail }
}

/// Joins Smith's directory indices to the checkout as it stood at preparation.
pub(crate) fn guides(domain: &Domain, owner: Token, guides: Box<[agent::Guide]>) -> Option<Box<[wire::Guide]>> {
    let mut rows = List::with_capacity(u32::try_from(guides.len()).expect("bounded directories"));
    if !guides.is_empty() {
        let mut roots = None;
        for (_, workspace) in &domain.workspaces {
            if workspace.run == owner {
                roots = Some(workspace.roots.as_ref());
                break;
            }
        }
        let roots = roots?;
        for guide in guides {
            let root = roots.get(skein_lib::usize_of(guide.directory))?;
            let commit = root.head?;
            let repository = root.qualified.as_ref()?;
            let path = guide_text(&guide.path)?;
            rows.push(wire::Guide {
                repository: repository.clone(),
                commit: commit.raw(),
                path,
                digest: guide.digest,
                bytes: guide.bytes,
                whole: guide.whole,
            })
            .expect("one row per guide read");
        }
    }
    Some(rows.into_boxed())
}

// An unrepresentable source leaves the report absent, never a made-up path
// or a claim that no guide was read.
#[expect(clippy::disallowed_methods, reason = "validates exact UTF-8 at the guide report boundary")]
fn guide_text(bytes: &[u8]) -> Option<Box<str>> {
    if bytes.len() > 256 {
        return None;
    }
    Some(Box::from(core::str::from_utf8(bytes).ok()?))
}

/// Where the run's repositories sit, for smith's start: the directory io
/// prepared the workspace in, the root of each repository's, with the files
/// a merge in progress left in conflict. A directory's host path is for an
/// inline agent's workspace aliases (smith's `Directory`): smith's spawned
/// adapter attaches its own, so it is left empty.
pub(crate) fn directories(domain: &mut Domain, workspace: Token) -> (Token, Box<[agent::Directory]>) {
    let record = domain.workspaces.get_mut(Id::from_token(workspace)).expect("a workspace lives until released");
    let directory = match record.state {
        State::Ready { directory, .. } => directory,
        State::Preparing { .. } | State::Warm | State::Releasing | State::Closed => {
            unreachable!("only a prepared workspace starts")
        }
    };
    let mut roots = List::with_capacity(
        record
            .repositories
            .saturating_add(u32::from(record.documents.is_some()))
            .saturating_add(if record.files.is_some() { 2 } else { 0 }),
    );
    for root in &record.roots {
        roots
            .push(agent::Directory {
                results: None,
                hooks: None,
                root: directory,
                name: copy_of(&root.name),
                host: Box::new([]),
                writable: root.writable,
                git: true,
                conflicts: Box::new([]),
            })
            .expect("one mount per repository");
    }
    for conflicts in mem::replace(&mut record.conflicts, Box::new([])) {
        roots.get_mut(conflicts.repository).expect("known repository").conflicts = conflicts.files;
    }
    if let Some(root) = &record.documents {
        roots
            .push(agent::Directory {
                results: None,
                hooks: None,
                root: directory,
                name: root.name.clone(),
                host: Box::new([]),
                writable: root.writable,
                git: false,
                conflicts: Box::new([]),
            })
            .expect("room for documents mount");
    }
    if let Some(names) = &record.files {
        for name in names.as_ref() {
            roots
                .push(agent::Directory {
                    results: None,
                    hooks: None,
                    root: directory,
                    name: name.clone(),
                    host: Box::new([]),
                    writable: true,
                    git: false,
                    conflicts: Box::new([]),
                })
                .expect("room for chat file directories");
        }
    }
    (directory, roots.into_boxed())
}

/// The store borrowed by a repository of a prepared workspace, for the agent's reach.
pub(crate) fn prepared_store(domain: &Domain, directory: Token, repository: u32) -> Option<Token> {
    for (_, workspace) in &domain.workspaces {
        match workspace.state {
            State::Ready { directory: held, hold, .. } if held == directory => {
                return domain.checkout.prepared_store(hold, repository);
            }
            State::Ready { .. } | State::Preparing { .. } | State::Warm | State::Releasing | State::Closed => {}
        }
    }
    None
}

/// The ceiling of the named run's held checkout, for the worker's start read.
pub(crate) fn hook_timeout_ceiling(domain: &Domain, run: Token, directory: Token) -> Option<u32> {
    for (_, workspace) in &domain.workspaces {
        let held = match workspace.state {
            State::Ready { directory, .. } => directory,
            State::Preparing { .. } | State::Warm | State::Releasing | State::Closed => continue,
        };
        if held == directory
            && let Some(hosting) = domain.host.hosting(workspace.run)
            && hosting.run == run
        {
            return Some(domain.items.get(&workspace.items).expect("held workspace items").hook_timeout_max_seconds);
        }
    }
    None
}

/// The prepared checkout's directory and writable repository name, for a job.
pub(crate) fn job_directory(domain: &Domain, workspace: Token) -> (Token, Option<Box<[u8]>>) {
    let record = domain.workspaces.get(Id::from_token(workspace)).expect("a prepared job workspace");
    let directory = match record.state {
        State::Ready { directory, .. } => directory,
        State::Preparing { .. } | State::Warm | State::Releasing | State::Closed => {
            unreachable!("a job starts after prepare")
        }
    };
    let mut writable = None;
    for root in &record.roots {
        if root.writable {
            if writable.is_some() {
                return (directory, None);
            }
            writable = Some(root.name.clone());
        }
    }
    (directory, writable)
}

/// A finish job can borrow its idle checkout's operation owner until its own git step drains.
pub(crate) fn job_hold(domain: &Domain, workspace: Token) -> Token {
    let record = domain.workspaces.get(Id::from_token(workspace)).expect("a prepared job workspace");
    match record.state {
        State::Ready { hold, asked: None, .. } => hold,
        State::Ready { asked: Some(_), .. }
        | State::Preparing { .. }
        | State::Warm
        | State::Releasing
        | State::Closed => {
            unreachable!("a finish job owns an idle checkout")
        }
    }
}

/// The prepared checkout's repositories, in the assignment's order.
pub(crate) fn job_roots(domain: &Domain, workspace: Token) -> &[Root] {
    &domain.workspaces.get(Id::from_token(workspace)).expect("a prepared job workspace").roots
}

/// The checkout reports a row for each conflicted repository, even when its paths were cut.
pub(crate) fn job_has_conflicts(domain: &Domain, workspace: Token) -> bool {
    !domain.workspaces.get(Id::from_token(workspace)).expect("a prepared job workspace").conflicts.is_empty()
}

/// A merge can leave an executable hook in the tree while the index still calls it unmerged.
pub(crate) fn job_command_conflict(
    domain: &Domain,
    workspace: Token,
    repository: &[u8],
    path: &[u8],
) -> Option<crate::tooling::Conflict> {
    use crate::tooling::Conflict;
    let record = domain.workspaces.get(Id::from_token(workspace)).expect("a prepared job workspace");
    for conflict in &record.conflicts {
        let root = record.roots.get(skein_lib::usize_of(conflict.repository)).expect("known repository");
        if root.name.as_ref() != repository {
            continue;
        }
        for file in &conflict.files {
            if file.as_ref() == path {
                return Some(Conflict::Path);
            }
            if let Some(rest) = path.strip_prefix(file.as_ref())
                && rest.starts_with(b"/")
            {
                return Some(Conflict::Path);
            }
        }
        if conflict.cut {
            return Some(Conflict::Cut);
        }
    }
    None
}

/// The engine identity of the job whose workspace is being delivered.
pub(crate) fn job_run(domain: &Domain, workspace: Token) -> (Token, Token) {
    let record = domain.workspaces.get(Id::from_token(workspace)).expect("a prepared job workspace");
    let hosting = domain.host.hosting(record.run).expect("a job holds its workspace through delivery");
    (hosting.run, hosting.attempt)
}

/// Keep the receipt of a job's own push, on the same items as other deliveries.
pub(crate) fn job_pushed(domain: &mut Domain, workspace: Token, commit: checkout::git::Commit) -> Token {
    let items = domain.workspaces.get(Id::from_token(workspace)).expect("the job holds its checkout").items;
    let record = domain.items.get_mut(&items).expect("workspace items live until the answer");
    record_landings(record, &[checkout::Landing::Landed { commit }], false);
    items
}

/// Resume a delivery once the check's reports have been sent.
pub(crate) fn reports_sent(domain: &mut Domain, env: &Env<Limits>, owner: Token) {
    let mut workspace = None;
    for (id, record) in &domain.workspaces {
        if record.run == owner {
            workspace = Some(id);
            break;
        }
    }
    if let Some(id) = workspace
        && let Some((writer, request)) = domain.workspaces.get_mut(id).expect("live workspace").report_write.take()
    {
        write(domain, env, writer, id.token(), request);
    }
}

/// A checkout's offer admission is part of the workspace's delivery in flight.
pub(crate) fn offer_wake(domain: &Domain, client: Token) -> bool {
    let Some(workspace) = domain.workspaces.get(Id::from_token(client)) else { return false };
    if let State::Ready { asked: Some(writing), .. } = workspace.state { writing.wake } else { false }
}

pub(crate) fn report_repository(domain: &Domain, client: Token, repository: u32) -> Option<(Token, u64)> {
    let workspace = domain.workspaces.get(Id::from_token(client))?;
    let items = domain.items.get(&workspace.items)?;
    let index = usize::try_from(repository).ok()?;
    let tag = if let Some(tag) = items.tags.get(index) {
        *tag
    } else if index == items.tags.len() {
        items.documents.as_ref()?.tag
    } else {
        return None;
    };
    Some((workspace.run, tag))
}

/// Ask the engine whether this hold's unreachable starting head has landed.
pub(crate) fn dependency_landed(
    domain: &mut Domain,
    env: &Env<Limits>,
    client: Token,
    head: checkout::git::Commit,
    out: &mut Queue<crate::Request>,
) {
    let Some(record) = domain.workspaces.get(Id::from_token(client)) else { return };
    let hold = match record.state {
        State::Ready { hold, .. } => hold,
        State::Preparing { .. } | State::Warm | State::Releasing | State::Closed => return,
    };
    crate::reds::landed(domain, env, record.run, hold, head, out);
}

pub(crate) fn report_owner(domain: &Domain, client: Token) -> Option<Token> {
    Some(domain.workspaces.get(Id::from_token(client))?.run)
}

/// The hosted owner of a checkout hold, during prepare and throughout its
/// prepared life (domain/worker/hosted-runs.md, 1.3).
pub(crate) fn hold_owner(domain: &Domain, hold: Token) -> Option<Token> {
    for (_, workspace) in &domain.workspaces {
        let checkout_hold = match workspace.state {
            State::Preparing { hold, .. } => hold,
            State::Ready { hold, .. } => Some(hold),
            State::Warm | State::Releasing | State::Closed => None,
        };
        if checkout_hold == Some(hold) {
            return Some(workspace.run);
        }
    }
    None
}

/// A check covers every writable repository of its prepared hold.
pub(crate) fn reds(domain: &mut Domain, env: &Env<Limits>, owner: Token, action: checkout::git::Reds) -> bool {
    let mut hold = None;
    for (_, workspace) in &domain.workspaces {
        if workspace.run == owner {
            if let State::Ready { hold: ready, .. } = workspace.state {
                hold = Some(ready);
            }
            break;
        }
    }
    if let Some(hold) = hold {
        route::checkout_step(domain, env, checkout::Event::Reds { hold, action });
        true
    } else {
        false
    }
}

/// The hub has made its answer before emitting Release. Only a shutdown cut
/// with a completed save may keep the workspace.
fn cut_saved(hub: &host::Hub, items: Token) -> bool {
    for index in 0..hub.kept_answers() {
        let Some(answer) = hub.answer_at(index) else { continue };
        let answer = match answer {
            host::LinkUp::Answer { answer, .. } => answer,
            host::LinkUp::Paused { .. }
            | host::LinkUp::Ask { .. }
            | host::LinkUp::Draining
            | host::LinkUp::Usage { .. }
            | host::LinkUp::UsageRead { .. }
            | host::LinkUp::ListRead { .. }
            | host::LinkUp::JobAnswer { .. }
            | host::LinkUp::Piece { .. }
            | host::LinkUp::Background { .. }
            | host::LinkUp::Logins { .. }
            | host::LinkUp::SignedOut { .. }
            | host::LinkUp::Activity { .. }
            | host::LinkUp::Unauthorized { .. }
            | host::LinkUp::Limited { .. }
            | host::LinkUp::AccountRefused { .. }
            | host::LinkUp::Part { .. }
            | host::LinkUp::Output { .. }
            | host::LinkUp::Turn { .. }
            | host::LinkUp::Guides { .. }
            | host::LinkUp::Call { .. }
            | host::LinkUp::Model { .. } => continue,
        };
        match answer.ending {
            host::Ending::Failed { failure: host::Failure::Cancelled(host::Reason::Shutdown), work, .. }
                if work.saved == Some(items) =>
            {
                return true;
            }
            host::Ending::Refused(_)
            | host::Ending::Ended { .. }
            | host::Ending::Parked { .. }
            | host::Ending::Failed { .. } => {}
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::fixtures;

    #[test]
    fn the_last_landing_keeps_its_check_status_per_repository() {
        let limits = fixtures::limits();
        let mut domain = Domain::new(&limits, Box::new([]));
        let mut items = fixtures::items(&[b"playground", b"work"]);
        for repository in &mut items.repositories {
            repository.access = wire::Access::Writable {
                offer: None,
                push: Box::from(b"topic".as_slice()),
                expected: None,
                landing: None,
                delivered: None,
                pin: None,
            };
        }
        let assignment = stage(&mut domain, fixtures::assignment(true, Box::new([])), items).expect("room");
        let workspace = assignment.assignment.workspace.expect("workspace");
        let commit = checkout::git::Commit::new([7; 32]);
        for (write, landing, expected) in [
            (
                Write::Push { title: Box::new([]), body: Box::new([]), way: None, wake: false },
                checkout::Landing::Landed { commit },
                true,
            ),
            (Write::Unchecked { deadline: Time::from_nanos(u64::MAX) }, checkout::Landing::Landed { commit }, false),
            (
                Write::Unchecked { deadline: Time::from_nanos(u64::MAX) },
                checkout::Landing::CaughtUpSaved { commit, tip: commit },
                false,
            ),
            (
                Write::Push { title: Box::new([]), body: Box::new([]), way: None, wake: false },
                checkout::Landing::Landed { commit },
                true,
            ),
            (
                Write::Unchecked { deadline: Time::from_nanos(u64::MAX) },
                checkout::Landing::Prefixes { commit, branch: Box::from(b"prefix".as_slice()) },
                true,
            ),
            (
                Write::Push { title: Box::new([]), body: Box::new([]), way: None, wake: false },
                checkout::Landing::DesignMerged { commit, tip: commit },
                true,
            ),
        ] {
            let mut then = Then::NOTHING;
            let state = asked(Token::new(1), Token::new(2), Token::new(3), write, &mut then);
            let next = domain.items.get_mut(&workspace.items).expect("items");
            record_landings(next, &[landing, checkout::Landing::Landed { commit }], record_unchecked(&state));
            // An unchanged repository retains the previous commit's provenance.
            record_landings(next, &[checkout::Landing::Unchanged], false);
            let (work, _) = work_parts(&domain, Some(&host::Work { left: Some(workspace.items), saved: None }), None);
            assert_eq!(work.landed.first().expect("first repository").checked, expected);
            assert_eq!(work.landed.first().expect("first repository").commit, commit.raw());
        }
    }

    #[test]
    fn a_workspace_keeps_two_forges_repositories_with_one_id() {
        let limits = fixtures::limits();
        let mut domain = Domain::new(&limits, Box::new([]));
        let tags = [temper_engine_domain_forge_vocabulary::tag(1, 1), temper_engine_domain_forge_vocabulary::tag(3, 1)];
        let mut items = fixtures::items(&[b"playground", b"work"]);
        for (repository, tag) in items.repositories.iter_mut().zip(tags) {
            repository.tag = tag;
            repository.access = wire::Access::Writable {
                offer: None,
                push: Box::from(b"topic".as_slice()),
                expected: None,
                landing: None,
                delivered: None,
                pin: None,
            };
        }
        let assignment = stage(&mut domain, fixtures::assignment(true, Box::new([])), items).expect("room");
        let workspace = assignment.assignment.workspace.expect("a workspace");
        let commits = [[2; 32], [4; 32]];
        for push in [true, false] {
            let next = domain.items.get_mut(&workspace.items).expect("retained workspace");
            if push {
                record_landings(
                    next,
                    &[
                        checkout::Landing::Landed { commit: checkout::git::Commit::new(commits[0]) },
                        checkout::Landing::Landed { commit: checkout::git::Commit::new(commits[1]) },
                    ],
                    false,
                );
            }
            let written = record_written(
                next,
                workspace.items,
                Box::new([wire::Landing::Landed { commit: commits[0] }, wire::Landing::Landed { commit: commits[1] }]),
                push,
                crate::smith_delivery::landings(
                    &[
                        checkout::Landing::Landed { commit: checkout::git::Commit::new(commits[0]) },
                        checkout::Landing::Landed { commit: checkout::git::Commit::new(commits[1]) },
                    ],
                    &next.branches,
                    false,
                ),
                false,
            );
            match written {
                Written::Delivered(delivery) => {
                    assert!(push);
                    assert_eq!(delivery.left, workspace.items);
                    assert!(delivery.changed);
                }
                Written::Saved(at) => {
                    assert!(!push);
                    assert_eq!(at, workspace.items);
                }
            }
        }
        let answer = host::RunAnswer {
            bound: None,
            cut: Box::new([]),
            read: None,
            refused: Box::new([]),
            turns: 0,
            spent: 0,
            ending: host::Ending::Parked {
                work: host::Work { left: Some(workspace.items), saved: Some(workspace.items) },
            },
        };
        let (work, preparation) = parts(&domain, &answer);
        assert_eq!(preparation, None);
        assert_eq!(
            work.landed.as_ref(),
            &[
                wire::Landed { tag: tags[0], commit: commits[0], checked: true },
                wire::Landed { tag: tags[1], commit: commits[1], checked: true }
            ]
        );
        let saved = work.saved.expect("both repositories saved");
        assert_eq!(saved.len(), 2);
        for (index, repository) in saved.iter().enumerate() {
            assert_eq!(repository.tag, tags[index]);
            assert_eq!(repository.landing, wire::Landing::Landed { commit: commits[index] });
        }
    }
}
