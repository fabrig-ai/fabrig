//! The fake forge (`skein_fake_forge_domain`) as io's git meets it, across the
//! network (testing/fakes.md, 2 and 3): the transport a working tree's
//! git reaches its remotes through ([`Remote`]), routed to the forge's domain
//! as the worker's calls, and the forge's one store, where git names its
//! commits and finds their trees. And what a world does to the forge from
//! outside: its repositories, the faults it scripts on them, and another
//! party moving a branch.
//!
//! A call is routed directly: made, and answered in the same instant. io's
//! latency for an operation that reaches the forge already stands for all of
//! it, the network and the forge included, racing its deadline and any
//! cancel; a latency of the forge's own would count it twice. So the forge
//! answers with no latency, faults or rate limit of its own, and the world's
//! faults are the ones it scripts: a repository unreachable, or refusing what
//! is pushed to it.
//!
//! What moved on the forge is what it observed: every move of a branch,
//! drained by the world as [`Move`]s.

pub mod chat;

use skein_fake_forge_domain::api::{self, Answer, Checks, Error, File, Git, Op, Permission, Read, Setup, What};
use skein_fake_forge_domain::{Config, Domain, Event, Limits, Observation, Request, Skew};
use skein_lib::{Duration, Env, Queue, ReplyTo, Time, Token, Wall};
use temper_fake_checkout::git::{self, Created, Fault, Pushed, Remote, Tree, Want};

/// The forge's users: the worker, whose identity every operation of io acts
/// as; another party, who moves branches under it; and CI, which reports
/// nothing here.
const WORKER: u64 = 1;
const OTHER: u64 = 2;
const CI: u64 = 3;

/// Room for what the worlds put on the forge: a few repositories, the
/// branches of their workstreams, and every commit their runs make. Nothing
/// fills: a forge that refused for want of room would fail the world.
pub const LIMITS: Limits = Limits {
    workflows: 0,
    workflow_runs: 0,
    repositories: 16,
    users: 4,
    labels: 1,
    items: 8,
    comments: 16,
    dependencies: 1,
    reviews: 8,
    branches: 64,
    commits: 4096,
    files: 256,
    statuses: 8,
    contexts: 4,
    bypassing_users: 0,
    pages: 1,
    name_bytes: 256,
    title_bytes: 256,
    body_bytes: 16384,
    content_bytes: 65_536,
    page_size: 1,
    calls: 1,
    hooks: 1,
    observations: 128,
};

/// A forge that answers at once and fails only as a world scripts it.
#[must_use]
pub fn config() -> Config {
    Config {
        runner_labels: None,
        setup_faults: 0,
        lost: 0,
        made_checks: Config::test().made_checks,
        made_workflows: Config::test().made_workflows,
        made_manual_merges: Config::test().made_manual_merges,
        limits: LIMITS,
        latency_min: Duration::ZERO,
        latency_max: Duration::ZERO,
        held_reads: None,
        settle_min: Duration::from_secs(2),
        settle_max: Duration::from_secs(2),
        late: 0,
        late_min: Duration::ZERO,
        late_max: Duration::ZERO,
        unavailable: 0,
        timeouts: 0,
        landing: 0,
        land_min: Duration::ZERO,
        land_max: Duration::ZERO,
        rate_limit: 0,
        rate_window: Duration::ZERO,
        ci: CI,
        hook_min: Duration::ZERO,
        hook_max: Duration::ZERO,
        hooks_late: 0,
        hooks_lost: 0,
        resolution: Duration::ZERO,
        skew: Skew::None,
        status_updates: false,
        edit_updates: false,
        pull_base_at_push: false,
    }
}

/// A branch moved on the forge: created if it was nowhere.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Move {
    pub remote: Vec<u8>,
    pub branch: Vec<u8>,
    pub from: Option<u64>,
    pub to: u64,
}

#[derive(Debug)]
pub struct Forge {
    observations: Vec<Observation>,
    domain: Domain,
    limits: Limits,
    counts: temper_fake_git::counts::Published,
    repositories: u32,
    worker: u64,
    /// The world's clock, as of its last say.
    now: Time,
    /// The calls made, the last naming the latest.
    calls: u64,
}

impl Forge {
    /// An empty forge, drawing from `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Forge {
        Self::with_limits(seed, LIMITS)
    }

    /// The same calm forge with room for a composed workload's workflows and history.
    #[must_use]
    pub fn with_limits(seed: u64, limits: Limits) -> Forge {
        Forge {
            limits,
            observations: Vec::new(),
            domain: Domain::new(&Config { limits, ..config() }, seed),
            counts: temper_fake_git::counts::Published::default(),
            repositories: 1,
            worker: WORKER,
            now: Time::ZERO,
            calls: 0,
        }
    }

    fn configuration(&self) -> Config {
        Config { limits: self.limits, ..config() }
    }

    /// Tells the forge the world's time, for the calls that follow.
    pub fn at(&mut self, now: Time) {
        assert!(now >= self.now, "the world's clock moves forward");
        self.now = now;
    }

    /// Use the same system for engine API calls and workspace git operations.
    /// Every call has an immediate terminal in this fake's configuration.
    ///
    /// # Errors
    /// Returns the fake forge's native authentication or operation error.
    pub fn api(&mut self, remote: &[u8], user: u64, op: Op) -> Result<Answer, Error> {
        self.api_configured(remote, user, op, self.configuration())
    }

    /// One synchronous call with a world's finite fault settings. Latency must stay zero.
    pub fn api_configured(&mut self, remote: &[u8], user: u64, op: Op, config: Config) -> Result<Answer, Error> {
        self.calls += 1;
        let env = Env { now: self.now, wall: Wall::EPOCH, limits: config };
        let mut out = Queue::uncapped();
        let reply_to = ReplyTo::new(Token::new(self.calls));
        skein_fake_forge_domain::step(
            &mut self.domain,
            &env,
            Event::Call { reply_to, user, repository: remote.into(), op },
            &mut out,
        );
        for _ in 0..32 {
            if !self.domain.is_due(env.now) {
                break;
            }
            skein_fake_forge_domain::fire(&mut self.domain, &env, &mut out);
            self.domain.reclaim();
        }
        self.domain.reclaim();
        let mut answer = None;
        while let Some(request) = out.pop() {
            match request {
                Request::Reply { to, result } => {
                    assert_eq!(to.into_token(), Token::new(self.calls));
                    assert!(answer.replace(result).is_none(), "one call terminal");
                }
                Request::Hook { .. } => {}
            }
        }
        assert_eq!(self.domain.calls(), 0);
        answer.expect("the forge answers a call at once")
    }

    /// The synchronous face's settings, including its admitted room.
    #[must_use]
    pub fn config(&self) -> Config {
        self.configuration()
    }

    /// Scenario entrances on the same domain that serves API and git.
    pub fn domain_mut(&mut self) -> &mut Domain {
        &mut self.domain
    }

    /// Read scenario evidence without making another API call.
    pub fn inspect(&self, remote: &[u8], read: &Read) -> Result<Answer, Error> {
        self.domain.inspect(&self.configuration(), remote, read)
    }

    /// Configure the authenticated identity used by an engine's adoption.
    pub fn grant(&mut self, remote: &[u8], user: u64, permission: Permission) {
        skein_fake_forge_domain::grant(&mut self.domain, remote, user, permission);
    }

    // What a world does to the forge from outside.

    /// Adds the repository at `remote`, whose `default` branch is at a first
    /// commit of `tree`, where the worker and another party may push, and
    /// returns that commit.
    pub fn repository(&mut self, remote: &[u8], default: &[u8], tree: Tree) -> u64 {
        self.repository_with_checks(
            remote,
            default,
            tree,
            Checks {
                sequence: None,
                head_pace: Box::new([]),
                cues: Box::new([]),
                contexts: Box::new([]),
                latency_min: Duration::ZERO,
                latency_max: Duration::ZERO,
                silent: 0,
                passes: 0,
                reruns: 0,
                cue: None,
            },
        )
    }

    /// Add a repository whose CI follows the supplied deterministic checks.
    pub fn repository_with_checks(&mut self, remote: &[u8], default: &[u8], tree: Tree, checks: Checks) -> u64 {
        self.repository_with_workflows(remote, default, tree, checks, Box::new([]))
    }

    /// Add a repository with deterministic CI and dispatchable workflows on the same forge.
    pub fn repository_with_workflows(
        &mut self,
        remote: &[u8],
        default: &[u8],
        tree: Tree,
        checks: Checks,
        workflows: Box<[skein_fake_forge_domain::api::Workflow]>,
    ) -> u64 {
        self.repositories = self.repositories.checked_add(1).expect("scenario repository bound");
        let setup = Setup {
            workflows,
            id: self.repositories,
            name: remote.into(),
            default: default.into(),
            tree: files(tree),
            labels: Box::new([]),
            checks,
            protection: None,
            hooked: false,
        };
        self.seed_repository(setup)
    }

    /// Use the selected forge user for subsequent worker git calls and grants.
    pub fn worker_user(&mut self, user: u64) {
        self.worker = user;
    }

    /// Add a repository with an explicit identity, seed tree, CI and protection.
    pub fn seed_repository(&mut self, setup: Setup) -> u64 {
        self.repositories = self.repositories.max(setup.id);
        let remote = setup.name.clone();
        let config = self.configuration();
        let first = skein_fake_forge_domain::repository(&mut self.domain, &config, setup);
        self.grant(&remote, self.worker, Permission::Write);
        self.grant(&remote, OTHER, Permission::Write);
        first
    }

    /// Read the whole current tree at a branch, without producing a git operation.
    #[must_use]
    pub fn branch_tree(&self, remote: &[u8], branch: &[u8]) -> Option<Tree> {
        Some(self.tree(self.branch(remote, branch)?))
    }

    /// Publish a new root commit holding `counts.json`, without moving a branch.
    pub fn publish_counts(&mut self, remote: &[u8], bytes: &[u8]) -> u64 {
        let config = self.configuration();
        self.counts.publish(&mut self.domain, &config, remote, bytes)
    }

    /// Remove the counts reference if it exists.
    pub fn remove_counts(&mut self, remote: &[u8]) {
        self.counts.remove(remote);
    }

    /// Makes the repository at `remote` reachable, or not.
    pub fn set_reachable(&mut self, remote: &[u8], reachable: bool) {
        skein_fake_forge_domain::set_reachable(&mut self.domain, remote, reachable);
    }

    /// Makes the repository at `remote` refuse what is pushed to it, branches
    /// created included, or not.
    pub fn set_refusing(&mut self, remote: &[u8], refusing: bool) {
        skein_fake_forge_domain::set_refusing(&mut self.domain, remote, refusing);
    }

    /// Another party commits on `branch` of the repository at `remote`,
    /// writing `path` with `content`, and moves the branch to it, as a push of
    /// its own would. Returns the commit.
    pub fn advance(&mut self, remote: &[u8], branch: &[u8], path: &[u8], content: &[u8]) -> u64 {
        let env = Env { now: self.now, wall: Wall::EPOCH, limits: self.configuration() };
        let advanced = skein_fake_forge_domain::advance(&mut self.domain, &env, remote, branch, path, content, OTHER);
        advanced.expect("the forge has room for another party's commit")
    }

    /// Another party creates `branch` of the repository at `remote` at
    /// `commit`, only if it is nowhere, as git's push of a new branch would.
    ///
    /// # Errors
    ///
    /// As the worker's would: the repository is missing, cannot be reached,
    /// or refuses it.
    pub fn create_branch(&mut self, remote: &[u8], branch: &[u8], commit: u64) -> Result<Created, Fault> {
        let op = Git::Create { branch: branch.into(), commit };
        let Answer::Branch(created) = self.call(remote, OTHER, op)? else {
            panic!("a branch's creation is answered with how it went");
        };
        Ok(created_of(created))
    }

    // What a world reads of the forge.

    /// Where `branch` of the repository at `remote` is, if the forge has both.
    #[must_use]
    pub fn branch(&self, remote: &[u8], branch: &[u8]) -> Option<u64> {
        let read = Read::Branch { branch: branch.into() };
        match self.domain.inspect(&self.configuration(), remote, &read) {
            Ok(Answer::Commit(commit)) => Some(commit),
            Ok(answer) => panic!("a branch is read as where it is: {answer:?}"),
            Err(_) => None,
        }
    }

    /// The branches of the repository at `remote`, in their order.
    #[must_use]
    pub fn branches(&self, remote: &[u8]) -> Vec<Vec<u8>> {
        self.domain.branches(remote).iter().map(|(branch, _)| branch.to_vec()).collect()
    }

    /// Whether `ancestor` is `commit` or one of its ancestors.
    #[must_use]
    pub fn is_ancestor(&self, ancestor: u64, commit: u64) -> bool {
        self.domain.is_ancestor(ancestor, commit)
    }

    /// The branches moved since the world last asked, in order, from the
    /// forge's observations: the worker's pushes and creations, and another
    /// party's. Refused calls and rejected pushes moved nothing.
    pub fn moves(&mut self) -> Vec<Move> {
        let mut moves = Vec::new();
        while let Some(observation) = self.domain.pop_observation() {
            self.observations.push(observation.clone());
            match observation {
                Observation::Moved { repository, branch, from, to, by: _ } => {
                    moves.push(Move { remote: repository.into(), branch: branch.into(), from, to });
                }
                Observation::Refused { .. }
                | Observation::Rejected { .. }
                | Observation::Enqueued { .. }
                | Observation::Group { .. }
                | Observation::Dequeued { .. }
                | Observation::Deleted { .. }
                | Observation::Opened { .. }
                | Observation::Closed { .. }
                | Observation::Reopened { .. }
                | Observation::Labelled { .. }
                | Observation::Retargeted { .. }
                | Observation::Revised { .. }
                | Observation::Depends { .. }
                | Observation::Requested { .. }
                | Observation::Defined { .. }
                | Observation::Commented { .. }
                | Observation::Edited { .. }
                | Observation::Removed { .. }
                | Observation::Reviewed { .. }
                | Observation::Reported { .. }
                | Observation::Merged { .. }
                | Observation::Rebased { .. }
                | Observation::Wiki { .. } => {}
            }
        }
        assert_eq!(self.domain.observations_lost(), 0, "the world drains the forge's observations as they come");
        moves
    }

    /// Every drained forge observation, including API writes and CI reports.
    #[must_use]
    pub fn observations(&self) -> &[Observation] {
        &self.observations
    }

    /// Simulate another writer of a full reference without teaching the checkout its new head.
    pub fn move_documents(
        &mut self,
        remote: &[u8],
        reference: &[u8],
        commit: u64,
        expected: Option<u64>,
    ) -> Result<Pushed, Fault> {
        self.push_documents_as(remote, reference, commit, expected, OTHER)
    }

    fn push_documents_as(
        &mut self,
        remote: &[u8],
        reference: &[u8],
        commit: u64,
        expected: Option<u64>,
        user: u64,
    ) -> Result<Pushed, Fault> {
        let result =
            match self.api(remote, user, Op::Git(Git::PushRef { reference: reference.into(), commit, expected })) {
                Err(Error::Stale) => return Ok(Pushed::Rejected),
                result => result.map_err(fault)?,
            };
        let Answer::Pushed(pushed) = result else {
            panic!("documents push answer");
        };
        Ok(match pushed {
            api::Pushed::Pushed => Pushed::Pushed,
            api::Pushed::Rejected => Pushed::Rejected,
        })
    }

    /// Makes `op` on the repository at `remote` as `user`, routed directly:
    /// the forge answers at once.
    fn call(&mut self, remote: &[u8], user: u64, op: Git) -> Result<Answer, Fault> {
        self.api(remote, user, Op::Git(op)).map_err(fault)
    }
}

impl temper_fake_git::counts::Remote for Forge {
    fn fetch_documents(&mut self, remote: &[u8], reference: &[u8]) -> Result<u64, Fault> {
        let Answer::Commit(commit) =
            self.call(remote, self.worker, Git::Fetch { want: api::Want::Ref(reference.into()) })?
        else {
            panic!("documents fetch answer");
        };
        Ok(commit)
    }

    fn push_documents(
        &mut self,
        remote: &[u8],
        reference: &[u8],
        commit: u64,
        expected: Option<u64>,
    ) -> Result<Pushed, Fault> {
        self.push_documents_as(remote, reference, commit, expected, self.worker)
    }

    fn commit_documents(&mut self, parent: Option<u64>, tree: Tree, title: &[u8]) -> Option<u64> {
        let files =
            tree.into_iter().map(|(path, content)| api::File { path: path.into(), content: content.into() }).collect();
        let config = self.config();
        if let Some(parent) = parent {
            skein_fake_forge_domain::commit_tree(&mut self.domain, &config, Some(parent), None, files, title).ok()
        } else {
            skein_fake_forge_domain::root_commit(&mut self.domain, &config, files).ok()
        }
    }

    fn fetch_counts(&mut self, remote: &[u8]) -> Result<Option<u64>, Fault> {
        self.clone_default(remote)?;
        Ok(self.counts.tip(remote))
    }
}

impl Remote for Forge {
    fn clone_default(&mut self, remote: &[u8]) -> Result<git::CloneInfo, Fault> {
        let Answer::Cloned { default, branches } = self.call(remote, self.worker, Git::Clone)? else {
            panic!("clone metadata")
        };
        let tip = branches.iter().find(|head| head.branch == default).map(|head| head.commit);
        Ok(git::CloneInfo { format: git::ObjectFormat::Sha1, default: default.into_vec(), tip })
    }

    fn heads(&mut self, remote: &[u8]) -> Result<Vec<u64>, Fault> {
        let Answer::Cloned { default: _, branches } = self.call(remote, self.worker, Git::Clone)? else {
            panic!("a clone is answered with the branches");
        };
        Ok(branches.iter().map(|head| head.commit).collect())
    }

    fn fetch(&mut self, remote: &[u8], want: Want<'_>) -> Result<u64, Fault> {
        let want = match want {
            Want::Branch(branch) => skein_fake_forge_domain::api::Want::Branch(branch.into()),
            Want::Commit(commit) => skein_fake_forge_domain::api::Want::Commit(commit),
            Want::Default => skein_fake_forge_domain::api::Want::Default,
        };
        let Answer::Commit(commit) = self.call(remote, self.worker, Git::Fetch { want })? else {
            panic!("a fetch is answered with the commit fetched");
        };
        Ok(commit)
    }

    fn create(&mut self, remote: &[u8], branch: &[u8], commit: u64) -> Result<Created, Fault> {
        let op = Git::Create { branch: branch.into(), commit };
        let Answer::Branch(created) = self.call(remote, self.worker, op)? else {
            panic!("a branch's creation is answered with how it went");
        };
        Ok(created_of(created))
    }

    fn push_new(&mut self, remote: &[u8], branch: &[u8], commit: u64) -> Result<Option<u64>, Fault> {
        let Answer::PushNew { existing } =
            self.call(remote, self.worker, Git::PushNew { branch: branch.into(), commit })?
        else {
            panic!("push-new answer");
        };
        Ok(existing)
    }

    fn push(&mut self, remote: &[u8], branch: &[u8], commit: u64, expected: Option<u64>) -> Result<Pushed, Fault> {
        let op = Git::Push { branch: branch.into(), commit, expected };
        let Answer::Pushed(pushed) = self.call(remote, self.worker, op)? else {
            panic!("a push is answered with how it went");
        };
        Ok(match pushed {
            skein_fake_forge_domain::api::Pushed::Pushed => Pushed::Pushed,
            skein_fake_forge_domain::api::Pushed::Rejected => Pushed::Rejected,
        })
    }

    fn parent(&self, commit: u64) -> Option<u64> {
        self.domain.object(commit).expect("a commit of the store").parent
    }

    fn merge_parent(&self, commit: u64) -> Option<u64> {
        self.domain.object(commit).expect("a commit of the store").merge_parent
    }

    fn tree(&self, commit: u64) -> Tree {
        let object = self.domain.object(commit).expect("a commit of the store");
        object.tree.iter().map(|(path, content)| (path.to_vec(), content.to_vec())).collect()
    }

    fn message(&self, commit: u64) -> Vec<u8> {
        self.domain.object(commit).expect("a commit of the store").message.to_vec()
    }

    fn store(&mut self, parent: u64, merging: Option<u64>, always: bool, tree: Tree, message: &[u8]) -> Option<u64> {
        let config = self.configuration();
        if always {
            return Some(
                skein_fake_forge_domain::commit_tree(
                    &mut self.domain,
                    &config,
                    Some(parent),
                    merging,
                    files(tree),
                    message,
                )
                .expect("the forge has room"),
            );
        }
        match merging {
            Some(second) => Some(
                skein_fake_forge_domain::merge_commit(&mut self.domain, &config, parent, second, files(tree), message)
                    .expect("the forge's store has room for every merge"),
            ),
            None => skein_fake_forge_domain::commit(&mut self.domain, &config, parent, files(tree), message)
                .expect("the forge's store has room for every commit"),
        }
    }
}

fn files(tree: Tree) -> Box<[File]> {
    tree.into_iter().map(|(path, content)| File { path: path.into(), content: content.into() }).collect()
}

fn created_of(created: skein_fake_forge_domain::api::Created) -> Created {
    match created {
        skein_fake_forge_domain::api::Created::Created => Created::Created,
        skein_fake_forge_domain::api::Created::Exists => Created::Exists,
    }
}

/// git's fault for what the forge refused: only what the world scripts, or
/// what a spec names that the forge does not have.
fn fault(error: Error) -> Fault {
    match error {
        Error::Missing(What::Repository) => Fault::Missing(git::What::Repository),
        Error::Missing(What::Branch) => Fault::Missing(git::What::Branch),
        Error::Missing(What::Commit) => Fault::Missing(git::What::Commit),
        Error::Unreachable => Fault::Unreachable,
        Error::Refused => Fault::Refused,
        Error::Workflows { path } => {
            drop(path);
            unreachable!("in-process git permits workflow edits")
        }
        Error::Missing(
            What::Item
            | What::Pull
            | What::Comment
            | What::Label
            | What::File
            | What::Page
            | What::Review
            | What::Job
            | What::App
            | What::Installation
            | What::Account,
        )
        | Error::AlreadyQueued(_)
        | Error::Unavailable
        | Error::Timeout
        | Error::RateLimited { .. }
        | Error::Forbidden
        | Error::TooLarge
        | Error::Full
        | Error::Exists
        | Error::Circular
        | Error::NothingToMerge
        | Error::Empty
        | Error::Closed
        | Error::Stale
        | Error::Conflict
        | Error::Protected => panic!("the forge fails git only as the world scripts it: {error:?}"),
    }
}
