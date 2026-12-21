//! The fake forge's state and its entry points.
//!
//! A call is decided when it arrives: refused for its user's rate, failed by
//! chance, or made, its answer held until its latency is past, and then
//! answered by [`fire`]; or, by chance, answered as timed out and made only
//! after, landing late, as a request a client gave up on may still be acted
//! on. CI's verdicts and webhook deliveries go out the same way, as their
//! timers fire.
//!
//! The forge keeps its own clock, which may be ahead of or behind the
//! world's ([`Skew`]): every time it keeps and shows is its own, at its
//! resolution ([`time`]).

use alloc::boxed::Box;
use core::mem;

use skein_lib::bytes::copy_of;
use skein_lib::{Deadlines, Duration, Env, Id, List, Map, Queue, ReplyTo, Rng, Set, Slab, Time, Wall};

use crate::boundary::{Event, Request};

use crate::api::{Answer, Error, Op, Permission, Read, What, Write};
use crate::faults::{self, Window};
use crate::fell::{Fault, Fell};
use crate::git::{self, Object};
use crate::hooks::{self, Delivery, Hook};
use crate::limits::{self, Limits};
use crate::neutral;
use crate::observe::{self, Observation, Observations, Operation};
use crate::store::Repository;
use crate::{ci, issues, pulls, reads, wiki};

/// Provider-neutral repository metadata, read without referee observations.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Metadata {
    pub name: Box<[u8]>,
    pub default_branch: Box<[u8]>,
}

/// How the forge behaves, handed to every step read-only. Chances are per
/// mille.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Config {
    pub limits: Limits,
    /// The time to answer a call is drawn from `latency_min..=latency_max`,
    /// or, for the `late` chance of calls, from `late_min..=late_max`.
    pub latency_min: Duration,
    pub latency_max: Duration,
    /// A cue path in the requested commit's tree that sets file read latency.
    pub held_reads: Option<Box<[u8]>>,
    /// Mergeability checks after a head or base move, drawn inclusively.
    pub settle_min: Duration,
    pub settle_max: Duration,
    pub late: u32,
    pub late_min: Duration,
    pub late_max: Duration,
    /// The chance that a call fails as unavailable, having done nothing.
    pub unavailable: u32,
    /// The chance that a call is made and then fails as timed out.
    pub timeouts: u32,
    /// The chance that a write or a git call fails as timed out before it
    /// is made, and is made, landing, a time drawn from
    /// `land_min..=land_max` after its answer went out.
    pub landing: u32,
    pub land_min: Duration,
    pub land_max: Duration,
    /// The calls a user may make in a window of `rate_window`, which starts
    /// with their first call after the last one ended. Zero: no limit.
    pub rate_limit: u32,
    pub rate_window: Duration,
    /// The user CI reports as.
    pub ci: u64,
    /// CI inherited by every repository made through the forge.
    pub made_checks: crate::api::Checks,
    /// Dispatch-only workflows inherited by every repository made through the forge.
    pub made_workflows: Box<[crate::api::Workflow]>,
    /// Manual merge settings inherited by every repository made through the forge.
    pub made_manual_merges: crate::api::ManualMerges,
    /// Per mille: a dispatched job fails during set-up.
    pub setup_faults: u32,
    /// Per mille per job: its run loses the job, with no failed step.
    pub lost: u32,
    /// Labels served by runners; None serves every label.
    pub runner_labels: Option<Box<[Box<[u8]>]>>,
    /// The time to deliver a webhook is drawn from `hook_min..=hook_max`, or,
    /// for the `hooks_late` chance of them, from `late_min..=late_max`; and
    /// the `hooks_lost` chance of them is never delivered.
    pub hook_min: Duration,
    pub hook_max: Duration,
    pub hooks_late: u32,
    pub hooks_lost: u32,
    /// The resolution of the times the forge keeps and shows: an item's
    /// created and updated times, a comment's, a review's, a status's.
    /// Forgejo keeps seconds. Zero: the clock's own.
    pub resolution: Duration,
    /// How far the forge's clock is from the world's.
    pub skew: Skew,
    /// Whether a status reported on an open pull request's head moves its
    /// updated time, and whether editing or deleting a comment moves its
    /// item's. Neither does on Forgejo.
    pub status_updates: bool,
    pub edit_updates: bool,
    /// Show the base commit captured at the last head movement or retarget, as on GitHub.
    pub pull_base_at_push: bool,
}

impl Config {
    /// A forge with small latencies and no faults, for test worlds, each of
    /// which names what it wants otherwise (skein/docs/foundation/testing-strategy.md, 10).
    #[must_use]
    pub fn test() -> Self {
        Self {
            limits: Limits::TEST,
            latency_min: Duration::from_millis(10),
            latency_max: Duration::from_millis(50),
            held_reads: None,
            settle_min: Duration::from_secs(2),
            settle_max: Duration::from_secs(2),
            late: 0,
            late_min: Duration::from_secs(1),
            late_max: Duration::from_secs(3),
            unavailable: 0,
            timeouts: 0,
            landing: 0,
            land_min: Duration::from_secs(1),
            land_max: Duration::from_secs(3),
            rate_limit: 0,
            rate_window: Duration::from_secs(10),
            ci: 3,
            made_checks: crate::api::Checks {
                sequence: None,
                head_pace: Box::new([]),
                cues: Box::new([]),
                contexts: Box::new([]),
                latency_min: Duration::ZERO,
                latency_max: Duration::ZERO,
                silent: 0,
                passes: 1000,
                reruns: 0,
                cue: None,
            },
            made_workflows: Box::new([]),
            made_manual_merges: crate::api::ManualMerges::OFF,
            setup_faults: 0,
            lost: 0,
            runner_labels: None,
            hook_min: Duration::ZERO,
            hook_max: Duration::ZERO,
            hooks_late: 0,
            hooks_lost: 0,
            resolution: Duration::from_secs(1),
            skew: Skew::Ahead(Duration::from_secs(20)),
            status_updates: false,
            edit_updates: false,
            pull_base_at_push: false,
        }
    }
}

/// How far the forge's clock is from the world's: the forge's time is the
/// world's moved ahead or back, and never before zero.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Skew {
    None,
    Ahead(Duration),
    Behind(Duration),
}

/// What the forge has done, for a world to check at settle.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Tally {
    /// Calls answered, and those answered at once as unavailable for want of
    /// room.
    pub answered: u32,
    pub busy: u32,
    /// Calls failed by chance: unavailable, having done nothing; and timed
    /// out, having been made.
    pub unavailable: u32,
    pub timeouts: u32,
    /// Calls refused for their user's rate, and those refused because every
    /// rate window the limits keep was running.
    pub limited: u32,
    pub crowded: u32,
    /// Writes refused because the store or a repository was full: a world
    /// whose forge fills tests a forge that refuses everything.
    pub full: u32,
    /// Calls answered late, and calls made after their answer went out.
    pub late: u32,
    pub landed: u32,
    /// Webhooks delivered, those of them late, those lost by chance, and those
    /// dropped for want of room.
    pub hooks: u32,
    pub hooks_late: u32,
    pub hooks_lost: u32,
    pub hooks_dropped: u32,
    /// CI verdicts reported, contexts left pending by chance, commits CI did
    /// not report on for want of room, and commits whose statuses were
    /// forgotten to make room, being no longer any head.
    pub verdicts: u32,
    pub silent: u32,
    pub unreported: u32,
    pub forgotten: u32,
}

impl Tally {
    const ZERO: Tally = Tally {
        answered: 0,
        busy: 0,
        unavailable: 0,
        timeouts: 0,
        limited: 0,
        crowded: 0,
        full: 0,
        late: 0,
        landed: 0,
        hooks: 0,
        hooks_late: 0,
        hooks_lost: 0,
        hooks_dropped: 0,
        verdicts: 0,
        silent: 0,
        unreported: 0,
        forgotten: 0,
    };
}

/// What more the forge has room for (see [`Domain::room`]).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Room {
    pub commits: u32,
    pub statuses: u32,
}

/// The fake forge's state.
#[derive(Debug)]
pub struct Domain {
    pub(crate) repositories: Slab<Repository>,
    /// GitHub's Apps and installations, once a world enables them.
    pub(crate) apps: Option<crate::apps::Apps>,
    /// A Forgejo's users and tokens, once a world enables them.
    pub(crate) users: Option<crate::users::Users>,
    /// The repositories by their names.
    pub(crate) names: Map<Box<[u8]>, Id<Repository>>,
    /// Every commit there is, by its name, and the last name given.
    pub(crate) commits: Map<u64, Object>,
    /// Scenario-supplied link kinds for contents listings, by commit and path.
    pub(crate) directory_links: Map<u64, Set<Box<[u8]>>>,
    pub(crate) made: u64,
    /// The last id given to a comment, and to a review.
    pub(crate) comments: u64,
    pub(crate) reviews: u64,
    pub(crate) runs: u64,
    pub(crate) jobs: u64,
    /// The forge's time at the last step or timer: what [`Domain::inspect`]
    /// shows a listing was made at.
    pub(crate) clock: Time,
    pub(crate) wall: Wall,
    /// The last world time, used only to measure remaining work in an image.
    pub(crate) now: Time,
    /// A restored clock never reads below this retained reading.
    pub(crate) floor: Time,
    pub(crate) calls: Slab<Call>,
    pub(crate) deliveries: Slab<Delivery>,
    /// Each calling user's rate window.
    pub(crate) windows: Map<faults::RateKey, Window>,
    pub(crate) timers: Deadlines<Alarm>,
    /// Whether the timers still hold durations from an image, not host deadlines.
    pub(crate) timers_unanchored: bool,
    pub(crate) observations: Observations,
    pub(crate) fell: Queue<Fell>,
    pub(crate) fell_lost: u64,
    pub(crate) refused_closes: Map<Id<Repository>, Set<u64>>,
    pub(crate) runners: crate::runners::Pool,
    pub(crate) rng: Rng,
    pub(crate) lag: Option<crate::scenario::Lag>,
    pub(crate) omit_report: Option<u64>,
    pub(crate) tally: Tally,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum Alarm {
    /// The call's answer goes out.
    Call(Id<Call>),
    /// CI reports the context `context` of the repository's checks on
    /// `commit`; or runs it again.
    Check {
        repository: Id<Repository>,
        commit: u64,
        context: u32,
    },
    Rerun {
        repository: Id<Repository>,
        commit: u64,
        context: u32,
    },
    /// The webhook is delivered.
    Hook(Id<Delivery>),
    Workflow {
        repository: Id<Repository>,
        run: u64,
        job: u64,
    },
    /// A queue admission is processed on the forge clock.
    Queue(Id<Repository>),
}

/// A call being answered.
#[derive(Debug)]
pub(crate) struct Call {
    pub(crate) state: State,
}

#[derive(Debug)]
pub(crate) enum State {
    /// The answer is decided, and goes out when the call's timer fires; then
    /// the call lands, if it is to land late.
    Waiting { reply: Reply, result: Result<Answer, Error>, landing: Option<Landing> },
    /// Already answered: it is made when the call's timer fires again.
    Landing(Landing),
    /// The destination exists empty until this call's alarm.
    Copying { reply: Reply, source: Id<Repository>, destination: Id<Repository>, result: Result<Answer, Error> },
    /// Terminal: holds nothing.
    Closed,
}

/// Where the terminal goes, and how its result is projected.
#[derive(Debug)]
pub(crate) struct Reply {
    to: ReplyTo,
    projection: Option<neutral::Projection>,
}

/// A call to be made late: who made it, on which repository, and what.
#[derive(Debug)]
pub(crate) struct Landing {
    /// A live call's correlation; an image keeps no reply token.
    pub(crate) token: Option<skein_lib::Token>,
    pub(crate) user: u64,
    pub(crate) repository: Box<[u8]>,
    pub(crate) op: Op,
    /// A configured GitHub update delay; None for a fault's late landing.
    pub(crate) update_delay: Option<Duration>,
}

impl Domain {
    /// An empty forge, drawing from `seed`.
    #[must_use]
    pub fn new(config: &Config, seed: u64) -> Domain {
        let limits = &config.limits;
        assert!(limits::valid(limits), "the limits fit");
        assert!(
            limits.repositories > 0 && limits.users > 0 && limits.items > 0 && limits.commits > 0,
            "a forge holds something"
        );
        assert!(limits.files > 0 && limits.branches > 0, "a repository holds a first commit on its default branch");
        assert!(limits.page_size > 0 && limits.calls > 0, "a listing answers something, and a call is taken");
        assert!(
            config.latency_min <= config.latency_max
                && config.settle_min <= config.settle_max
                && config.late_min <= config.late_max
                && config.hook_min <= config.hook_max,
            "latencies are ranges"
        );
        assert!(config.rate_limit == 0 || config.rate_window > Duration::ZERO, "a rate is over a window");
        Domain {
            repositories: Slab::with_capacity(limits.repositories),
            apps: None,
            users: None,
            names: Map::with_capacity(limits.repositories),
            commits: Map::with_capacity(limits.commits),
            directory_links: Map::with_capacity(limits.commits),
            made: 0,
            comments: 0,
            reviews: 0,
            runs: 0,
            jobs: 0,
            clock: Time::ZERO,
            wall: Wall::EPOCH,
            now: Time::ZERO,
            floor: Time::ZERO,
            calls: Slab::with_capacity(limits.calls),
            deliveries: Slab::with_capacity(limits.hooks),
            windows: Map::with_capacity(limits.users),
            timers: Deadlines::with_capacity(limits::timers(limits).unwrap_or(u32::MAX)),
            timers_unanchored: false,
            observations: Observations::with_capacity(limits.observations),
            fell: Queue::with_capacity(limits.observations),
            fell_lost: 0,
            refused_closes: Map::with_capacity(limits.repositories),
            runners: crate::runners::Pool::new(limits),
            rng: Rng::new(seed),
            lag: None,
            omit_report: None,
            tally: Tally::ZERO,
        }
    }

    /// Where `branch` of `repository` is.
    #[must_use]
    pub fn branch(&self, repository: &[u8], branch: &[u8]) -> Option<u64> {
        let repository = self.repositories.get(self.id(repository)).expect("a repository of the forge");
        repository.branches.get(branch).copied()
    }

    /// The branches of `repository`, and where each is.
    #[must_use]
    pub fn branches(&self, repository: &[u8]) -> &Map<Box<[u8]>, u64> {
        &self.repositories.get(self.id(repository)).expect("a repository of the forge").branches
    }

    /// The commits `repository` has: what its branches reach, and what was
    /// pushed or merged. A working tree's git cloning it has them all. (A
    /// world that wants the moves of branches git's way keeps them from the
    /// observations.)
    #[must_use]
    pub fn has(&self, repository: &[u8]) -> &Set<u64> {
        &self.repositories.get(self.id(repository)).expect("a repository of the forge").has
    }

    /// The commit `commit`: its parents and its tree. A working tree's git
    /// fetching it walks its parents here.
    #[must_use]
    pub fn object(&self, commit: u64) -> Option<&Object> {
        self.commits.get(&commit)
    }

    /// Whether `ancestor` is `commit` or one of its ancestors.
    #[must_use]
    pub fn is_ancestor(&self, ancestor: u64, commit: u64) -> bool {
        git::is_ancestor(self, ancestor, commit)
    }

    /// What `read` answers on `repository`, for whoever may read it, with no
    /// faults: for a world inspecting the store.
    pub fn inspect(&self, config: &Config, repository: &[u8], read: &Read) -> Result<Answer, Error> {
        let Some(&id) = self.names.get(repository) else {
            return Err(Error::Missing(What::Repository));
        };
        reads::read(self, config, id, read)
    }

    /// Retained admissions in repository order, without faults or observation effects.
    pub fn queue_entries(&self, repository: &[u8]) -> Result<&[crate::api::QueueEntry], Error> {
        let id = *self.names.get(repository).ok_or(Error::Missing(What::Repository))?;
        Ok(self.repositories.get(id).expect("live repository name").queue.as_slice())
    }

    /// A retained CI context's run and job identity, without effects.
    #[must_use]
    pub fn check_run(&self, repository: &[u8], commit: u64, context: &[u8]) -> Option<crate::api::JobRef> {
        let id = self.names.get(repository)?;
        crate::actions::reference(self.repositories.get(*id)?, commit, context)
    }

    /// The commit of a retained job, without effects.
    #[must_use]
    pub fn job_commit(&self, repository: &[u8], job: u64) -> Option<u64> {
        let id = self.names.get(repository)?;
        let (commit, _) = crate::actions::latest(self.repositories.get(*id)?, job).ok()?;
        Some(commit)
    }

    /// A branch's protection, without authorization, rate, fault or observation
    /// effects, for a server describing its own refusal or a world inspecting it.
    #[must_use]
    pub fn inspect_protection(&self, repository: &[u8], branch: &[u8]) -> Option<&crate::api::Protection> {
        let id = self.names.get(repository)?;
        let stored = self.repositories.get(*id).expect("live repository name");
        let protection = stored.protection.as_ref()?;
        if protection.branch.as_ref() == branch { Some(protection) } else { None }
    }

    /// The repository's one protection rule, for a layer describing a ruleset
    /// after authorizing the repository read through the domain.
    #[must_use]
    pub fn inspect_repository_protection(&self, repository: &[u8]) -> Option<&crate::api::Protection> {
        let id = self.names.get(repository)?;
        self.repositories.get(*id).expect("live repository name").protection.as_ref()
    }

    /// A repository's configured CI contexts, in their order, without effects.
    #[must_use]
    pub fn check_contexts(&self, repository: &[u8]) -> Option<&[Box<[u8]>]> {
        let id = self.names.get(repository)?;
        let stored = self.repositories.get(*id).expect("live repository name");
        Some(&stored.checks.contexts)
    }

    /// Metadata for the protocol's provider-specific repository document.
    pub fn metadata(&self, repository: &[u8]) -> Result<Metadata, Error> {
        let Some(&id) = self.names.get(repository) else {
            return Err(Error::Missing(What::Repository));
        };
        let stored = self.repositories.get(id).expect("live repository name");
        Ok(Metadata { name: copy_of(&stored.name), default_branch: copy_of(&stored.default) })
    }

    /// The name of the repository with this forge id.
    #[must_use]
    pub fn repository_name(&self, id: u32) -> Option<&[u8]> {
        for (name, slot) in &self.names {
            if self.repositories.get(*slot).expect("live repository name").id == id {
                return Some(name);
            }
        }
        None
    }

    /// The forge id of the repository with this name.
    #[must_use]
    pub fn repository_id(&self, repository: &[u8]) -> Option<u32> {
        let slot = self.names.get(repository)?;
        Some(self.repositories.get(*slot).expect("live repository name").id)
    }

    /// A stored user's permission, with no rate, fault or observation effect.
    pub fn permission(&self, repository: &[u8], user: u64) -> Result<Permission, Error> {
        let Some(&id) = self.names.get(repository) else {
            return Err(Error::Missing(What::Repository));
        };
        Ok(self.repositories.get(id).expect("live repository name").permission(user))
    }

    /// Whether a grant fits, including replacement of an existing user's permission.
    /// Returns `Missing(Repository)` for a repository outside this domain.
    pub fn can_grant(&self, repository: &[u8], user: u64) -> Result<bool, Error> {
        let Some(&id) = self.names.get(repository) else {
            return Err(Error::Missing(What::Repository));
        };
        let permissions = &self.repositories.get(id).expect("live repository name").permissions;
        Ok(permissions.contains_key(&user) || permissions.len() < permissions.capacity())
    }

    /// The next observation, oldest first.
    pub fn pop_observation(&mut self) -> Option<Observation> {
        self.observations.pop()
    }

    /// How many observations were dropped for want of room, since the forge
    /// was made.
    #[must_use]
    pub fn observations_lost(&self) -> u64 {
        self.observations.lost()
    }

    #[must_use]
    pub fn tally(&self) -> Tally {
        self.tally
    }

    /// What more the forge has room for: commits in its store, and statuses
    /// in the repository with the least room for them.
    #[must_use]
    pub fn room(&self) -> Room {
        let commits = self.commits.capacity().saturating_sub(self.commits.len());
        let mut statuses = u32::MAX;
        for (_, &id) in &self.names {
            let repository = self.repositories.get(id).expect("a named repository");
            statuses = statuses.min(repository.statuses.capacity().saturating_sub(repository.statuses.len()));
        }
        Room { commits, statuses }
    }

    /// Calls held, answered ones included until they are reclaimed.
    #[must_use]
    pub fn calls(&self) -> u32 {
        self.calls.len()
    }

    /// Webhooks in flight, delivered ones included until they are reclaimed.
    #[must_use]
    pub fn deliveries(&self) -> u32 {
        self.deliveries.len()
    }

    /// The earliest timer, relative to zero until the first reading after restore.
    #[must_use]
    pub fn next_deadline(&self) -> Option<Time> {
        self.timers.next()
    }

    /// Whether a pass is needed: to anchor restored timers or fire a due timer.
    #[must_use]
    pub fn is_due(&self, now: Time) -> bool {
        match self.timers.next() {
            Some(_) if self.timers_unanchored => true,
            Some(at) => at <= now,
            None => false,
        }
    }

    /// The reclaim point: frees the calls answered and the webhooks delivered.
    pub fn reclaim(&mut self) {
        self.calls.reclaim();
        self.deliveries.reclaim();
    }

    pub(crate) fn id(&self, repository: &[u8]) -> Id<Repository> {
        *self.names.get(repository).expect("a repository of the forge")
    }

    pub(crate) fn read_clock(&mut self, env: &Env<Config>) {
        if self.timers_unanchored {
            self.timers_unanchored = false;
            if env.now != Time::ZERO {
                let mut saved = List::with_capacity(self.timers.len());
                for timer in self.timers.iter() {
                    saved.push(timer).expect("room for every saved timer");
                }
                for &(alarm, left) in &saved {
                    let at = env.now.saturating_add(left.saturating_since(Time::ZERO));
                    self.timers.arm(alarm, at).expect("the timer is already armed");
                }
            }
        }
        self.clock = clock(env).max(self.floor);
        self.wall = env.wall;
        self.now = env.now;
    }
}

/// Handles one event; a call refused at admission is answered at once.
pub fn step(domain: &mut Domain, env: &Env<Config>, event: Event, out: &mut Queue<Request>) {
    receive(domain, env, event, false, out);
}

/// Executes a continuation whose protocol request already paid its rate.
/// Fault draws, latency, permissions and observations match `step`.
pub fn step_admitted(domain: &mut Domain, env: &Env<Config>, event: Event, out: &mut Queue<Request>) {
    receive(domain, env, event, true, out);
}

fn receive(domain: &mut Domain, env: &Env<Config>, event: Event, admitted: bool, out: &mut Queue<Request>) {
    domain.read_clock(env);
    let busy = match event {
        Event::Call { reply_to, user, repository, op } => {
            let mode = Mode::Raw { admitted, update_delay: None };
            call(domain, env, reply_to, user, &repository, op, mode)
        }
        Event::UpdateAfter { reply_to, user, repository, number, after } => {
            let op = Op::Write(Write::Update { number, style: crate::api::UpdateStyle::Merge });
            let mode = Mode::Raw { admitted, update_delay: Some(after) };
            call(domain, env, reply_to, user, &repository, op, mode)
        }
    };
    if let Some(to) = busy {
        out.push(Request::Reply { to, result: Err(Error::Unavailable) });
    }
}

/// Fires the earliest timer due at `env.now`, emitting its raw call answer or webhook.
/// Use [`neutral::fire`] while neutral calls are pending.
pub fn fire(domain: &mut Domain, env: &Env<Config>, out: &mut Queue<Request>) {
    let neutral = fire_alarm(domain, env, out);
    assert!(neutral.is_none(), "neutral calls use neutral::fire");
}

pub(crate) fn fire_alarm(domain: &mut Domain, env: &Env<Config>, out: &mut Queue<Request>) -> Option<neutral::Request> {
    domain.read_clock(env);
    match domain.timers.expire(env.now)? {
        Alarm::Call(id) => return answer(domain, env, id, out),
        Alarm::Check { repository, commit, context } => {
            if !domain.repositories.get(repository).expect("retained alarm slot").gone {
                ci::report(domain, env, repository, commit, context);
            }
        }
        Alarm::Rerun { repository, commit, context } => {
            if !domain.repositories.get(repository).expect("retained alarm slot").gone {
                ci::rerun(domain, env, repository, commit, context);
            }
        }
        Alarm::Workflow { repository, run, job } => {
            if !domain.repositories.get(repository).expect("retained alarm slot").gone {
                crate::dispatch::report(domain, env, repository, run, job);
            }
        }
        Alarm::Hook(id) => hooks::deliver(domain, id, out),
        Alarm::Queue(id) => {
            if !domain.repositories.get(id).expect("retained alarm slot").gone {
                crate::queue::process(domain, env, id);
            }
        }
    }
    None
}

pub(crate) enum Mode {
    Raw { admitted: bool, update_delay: Option<Duration> },
    Neutral(neutral::Projection),
}

/// Begins a call; returns its reply right only when the call slab refused it.
#[expect(
    clippy::too_many_lines,
    reason = "admission lists every write, including run cancellation, before retaining a late write"
)]
pub(crate) fn call(
    domain: &mut Domain,
    env: &Env<Config>,
    reply_to: ReplyTo,
    user: u64,
    repository: &[u8],
    op: Op,
    mode: Mode,
) -> Option<ReplyTo> {
    let token = reply_to.into_token();
    let reply_to = ReplyTo::new(token);
    let subject = Fell::call(env.now, user, &op, token);
    if domain.calls.is_full() {
        domain.call_fell(&subject, Some(repository), Fault::Busy, None);
        domain.tally.busy = domain.tally.busy.saturating_add(1);
        domain.tally.answered = domain.tally.answered.saturating_add(1);
        return Some(reply_to);
    }
    let (admitted, update_delay, projection) = match mode {
        Mode::Raw { admitted, update_delay } => (admitted, update_delay, None),
        Mode::Neutral(projection) => (false, None, Some(projection)),
    };
    let reply = Reply { to: reply_to, projection };
    // A delayed write retains only admitted names and payloads.
    // Oversized input takes the ordinary refusal path instead.
    let can_land = match &op {
        Op::Write(write) => match write {
            Write::CreateBranch { branch, .. } => {
                crate::store::fits(branch, env.limits.limits.name_bytes).is_ok()
                    && crate::store::fits(repository, env.limits.limits.name_bytes).is_ok()
            }
            Write::Dispatch { workflow, branch, inputs } => {
                crate::dispatch::fits(&env.limits.limits, workflow, branch, inputs).is_ok()
                    && crate::store::fits(repository, env.limits.limits.name_bytes).is_ok()
            }
            Write::Status { context, description, link, .. } => {
                let limits = &env.limits.limits;
                crate::store::fits(repository, limits.name_bytes).is_ok()
                    && crate::store::fits(context, limits.name_bytes).is_ok()
                    && crate::store::fits(description, limits.body_bytes).is_ok()
                    && crate::store::fits(link, limits.body_bytes.max(limits.name_bytes.saturating_add(51))).is_ok()
            }
            Write::Update { .. } => crate::store::fits(repository, env.limits.limits.name_bytes).is_ok(),
            Write::Copy { .. } => false,
            Write::DeleteRepository
            | Write::Cancel { .. }
            | Write::Rerun { .. }
            | Write::SetProtection { .. }
            | Write::CreateIssue { .. }
            | Write::Comment { .. }
            | Write::EditItem { .. }
            | Write::SetDependencies { .. }
            | Write::EditComment { .. }
            | Write::DeleteComment { .. }
            | Write::SetLabels { .. }
            | Write::AddLabels { .. }
            | Write::RemoveLabels { .. }
            | Write::DefineLabel { .. }
            | Write::OpenPull { .. }
            | Write::SetReviewers { .. }
            | Write::RequestReviewers { .. }
            | Write::RemoveReviewers { .. }
            | Write::Review { .. }
            | Write::Submit { .. }
            | Write::Enqueue { .. }
            | Write::Merge { .. }
            | Write::Close { .. }
            | Write::Reopen { .. }
            | Write::DeleteBranch { .. }
            | Write::PutPage { .. }
            | Write::DeletePage { .. } => true,
        },
        Op::Read(_) => false,
        Op::Git(_) | Op::GitWithoutWorkflows(_) => true,
    };
    let admission = if admitted {
        faults::available(domain, env, &subject, repository)
    } else {
        faults::admit(domain, env, user, &subject, repository)
    };
    let held = if let Op::Read(Read::File { commit, path }) = &op {
        reads::held(domain, &env.limits, repository, user, *commit, path)
    } else {
        None
    };
    let mut extra = Duration::ZERO;
    let state = match admission {
        Err(error) => State::Waiting { reply, result: Err(error), landing: None },
        Ok(()) => match op {
            Op::Write(Write::Copy { owner, name, fill }) => {
                match crate::creation::copy::start(domain, env, repository, user, &owner, &name) {
                    Ok((source, destination, answer)) => {
                        let mut result = faults::finish(domain, env, Ok(answer), &subject, repository);
                        match fill {
                            crate::api::Fill::Whole => {}
                            crate::api::Fill::Slow(span) => extra = span,
                            crate::api::Fill::Cut => {
                                if result.is_ok() {
                                    domain.tally.timeouts = domain.tally.timeouts.saturating_add(1);
                                }
                                result = Err(Error::Timeout);
                            }
                        }
                        State::Copying { reply, source, destination, result }
                    }
                    Err(error) => {
                        if error == Error::Full {
                            domain.tally.full = domain.tally.full.saturating_add(1);
                        }
                        let result = faults::finish(domain, env, Err(error), &subject, repository);
                        State::Waiting { reply, result, landing: None }
                    }
                }
            }
            op @ (Op::Read(_) | Op::Write(_) | Op::Git(_) | Op::GitWithoutWorkflows(_)) => {
                let (result, landing) = if let Some(after) = update_delay {
                    let Op::Write(Write::Update { number, .. }) = &op else {
                        unreachable!("only pull updates have a configured delay")
                    };
                    let (result, landing) =
                        match crate::next::check_merge_update(domain, &env.limits.limits, repository, user, *number) {
                            Ok(true) => (
                                Ok(Answer::Done),
                                Some(Landing {
                                    token: Some(token),
                                    user,
                                    repository: copy_of(repository),
                                    op,
                                    update_delay: Some(after),
                                }),
                            ),
                            Ok(false) => (Ok(Answer::Done), None),
                            Err(error) => {
                                if error == Error::Full {
                                    domain.tally.full = domain.tally.full.saturating_add(1);
                                }
                                refused(
                                    domain,
                                    repository,
                                    Operation::Update,
                                    Some(*number),
                                    None,
                                    error.clone(),
                                    user,
                                );
                                (Err(error), None)
                            }
                        };
                    (faults::finish(domain, env, result, &subject, repository), landing)
                } else if can_land && faults::lands_late(domain, env) {
                    (
                        Err(Error::Timeout),
                        Some(Landing {
                            token: Some(token),
                            user,
                            repository: copy_of(repository),
                            op,
                            update_delay: None,
                        }),
                    )
                } else {
                    let run_rows = match &reply.projection {
                        Some(projection) => projection.run_rows(),
                        None => None,
                    };
                    let result = make(domain, env, user, repository, op, Some(token), run_rows);
                    (faults::finish(domain, env, result, &subject, repository), None)
                };
                State::Waiting { reply, result, landing }
            }
        },
    };
    let at = faults::latency(domain, env, &subject, repository, extra, held);
    let call = Call { state };
    let id = domain.calls.insert(call).expect("checked for room above");
    domain.timers.arm(Alarm::Call(id), at).expect("a timer per call fits");
    None
}

/// Makes the call as `user` and handles any refusal.
fn make(
    domain: &mut Domain,
    env: &Env<Config>,
    user: u64,
    repository: &[u8],
    op: Op,
    token: Option<skein_lib::Token>,
    run_rows: Option<u32>,
) -> Result<Answer, Error> {
    let close = match &op {
        Op::Write(Write::Close { number }) => Some(*number),
        Op::Write(_) | Op::Read(_) | Op::Git(_) | Op::GitWithoutWorkflows(_) => None,
    };
    let subject = observe::subject(&op);
    let result = execute(domain, env, user, repository, op, run_rows);
    if result == Err(Error::Protected)
        && let Some(number) = close
    {
        let mut fell = Fell::new(env.now, Fault::CloseRefused);
        fell.repository = Some(copy_of(repository));
        fell.user = Some(user);
        fell.call = Some(crate::Called::Write);
        fell.reply_to = token;
        fell.pull = Some(number);
        domain.record_fell(fell);
    }
    if let Err(error) = &result
        && let Some((what, number, commit)) = subject
    {
        if *error == Error::Full {
            domain.tally.full = domain.tally.full.saturating_add(1);
        }
        refused(domain, repository, what, number, commit, error.clone(), user);
    }
    result
}

/// Makes the call, as `user`.
fn execute(
    domain: &mut Domain,
    env: &Env<Config>,
    user: u64,
    repository: &[u8],
    op: Op,
    run_rows: Option<u32>,
) -> Result<Answer, Error> {
    let Some(&id) = domain.names.get(repository) else {
        return Err(Error::Missing(What::Repository));
    };
    match op {
        Op::Read(read) => authorized_read(domain, &env.limits, id, user, &read, run_rows),
        Op::Write(write) => match write {
            Write::Copy { .. } => unreachable!("copies have their own call state"),
            Write::DeleteRepository => crate::creation::copy::delete(domain, id, user),
            Write::SetProtection { protection } => {
                let limits = &env.limits.limits;
                let repository = domain.repositories.get_mut(id).expect("a named repository");
                repository.require(user, Permission::Admin)?;
                if let Some(rule) = &protection {
                    crate::store::fits(&rule.branch, limits.name_bytes)?;
                    crate::store::fit_names(&rule.contexts, limits.contexts, limits)?;
                    crate::store::fit_numbers(&rule.bypassing_users, limits.bypassing_users)?;
                }
                repository.protection = protection;
                Ok(Answer::Done)
            }
            Write::CreateIssue { title, body, labels } => issues::create(domain, env, id, user, title, body, labels),
            Write::EditItem { number, title, body } => issues::revise(domain, env, id, user, number, title, body),
            Write::SetDependencies { number, dependencies } => {
                issues::depend(domain, env, id, user, number, dependencies)
            }
            Write::Comment { number, body } => issues::comment(domain, env, id, user, number, body),
            Write::EditComment { id: comment, body } => issues::edit(domain, env, id, user, comment, body),
            Write::DeleteComment { id: comment } => issues::remove(domain, env, id, user, comment),
            Write::SetLabels { number, labels } => issues::label(domain, env, id, user, number, labels),
            Write::AddLabels { number, labels } => issues::add_labels(domain, env, id, user, number, labels),
            Write::RemoveLabels { number, labels } => issues::remove_labels(domain, env, id, user, number, labels),
            Write::DefineLabel { name } => issues::define(domain, env, id, user, name),
            Write::Close { number } => issues::close(domain, env, id, user, number),
            Write::Reopen { number } => issues::reopen(domain, env, id, user, number),
            Write::OpenPull { title, body, head, base, opens_empty } => {
                pulls::open(domain, env, id, user, title, body, head, base, opens_empty)
            }
            Write::RequestReviewers { number, reviewers } => {
                pulls::reviewers(domain, env, id, user, number, reviewers, true)
            }
            Write::RemoveReviewers { number, reviewers } => {
                pulls::reviewers(domain, env, id, user, number, reviewers, false)
            }
            Write::SetReviewers { number, reviewers } => pulls::request(domain, env, id, user, number, reviewers),
            Write::Review { number, verdict, body } => pulls::review(domain, env, id, user, number, verdict, body),
            Write::Submit { number, review, verdict } => pulls::submit(domain, env, id, user, number, review, verdict),
            Write::Enqueue { number, head } => pulls::enqueue(domain, env, id, user, number, head),
            Write::Merge { number, head, how } => pulls::merge(domain, env, id, user, number, head, how),
            Write::Update { number, style } => crate::next::update(domain, env, id, user, number, style),
            Write::CreateBranch { branch, commit } => git::create(domain, env, id, user, &branch, commit),
            Write::DeleteBranch { branch } => git::delete(domain, env, id, user, &branch),
            Write::Status { commit, context, state, description, link } => {
                ci::status(domain, env, id, user, commit, context, state, description, link)
            }
            Write::Dispatch { workflow, branch, inputs } => {
                crate::dispatch::dispatch(domain, env, id, user, workflow, branch, inputs)
            }
            Write::Cancel { run } => crate::dispatch::cancel(domain, env, id, user, run),
            Write::Rerun { job } => crate::dispatch::rerun(domain, env, id, user, job),
            Write::PutPage { name, content } => wiki::put(domain, env, id, user, name, content),
            Write::DeletePage { name } => wiki::delete(domain, env, id, user, &name),
        },
        Op::Git(git) => git::serve(domain, env, id, user, git, git::Workflows::Allowed),
        Op::GitWithoutWorkflows(git) => git::serve(domain, env, id, user, git, git::Workflows::Restricted),
    }
}

fn authorized_read(
    domain: &Domain,
    config: &Config,
    id: Id<Repository>,
    user: u64,
    read: &Read,
    run_rows: Option<u32>,
) -> Result<Answer, Error> {
    let repository = domain.repositories.get(id).expect("a named repository");
    if *read == Read::ListingPermission {
        return Ok(Answer::Permission(crate::api::UserPermission {
            user,
            login: Box::new([]),
            permission: repository.permission(user),
        }));
    }
    repository.require(user, Permission::Read)?;
    match read {
        Read::Protection { .. } => repository.require(user, Permission::Admin)?,
        Read::ListingPermission
        | Read::Locate
        | Read::Items { .. }
        | Read::Item { .. }
        | Read::Comment { .. }
        | Read::Dependencies { .. }
        | Read::Pull { .. }
        | Read::PullFiles { .. }
        | Read::Compare { .. }
        | Read::Checks { .. }
        | Read::Runs { .. }
        | Read::Run { .. }
        | Read::Jobs { .. }
        | Read::Comments { .. }
        | Read::FirstPull { .. }
        | Read::OpenPulls { .. }
        | Read::Job { .. }
        | Read::Log { .. }
        | Read::PullFor { .. }
        | Read::Statuses { .. }
        | Read::Permission { .. }
        | Read::Ref { .. }
        | Read::Branch { .. }
        | Read::GitTree { .. }
        | Read::Tree { .. }
        | Read::Artifact { .. }
        | Read::Artifacts { .. }
        | Read::ArtifactById { .. }
        | Read::Commits { .. }
        | Read::History { .. }
        | Read::File { .. }
        | Read::Pages { .. }
        | Read::Page { .. }
        | Read::Labels
        | Read::Settings
        | Read::Collaborators => {}
    }
    reads::read_with_run_rows(domain, config, id, read, run_rows)
}

/// Observes a refused write or git call on a known repository, except
/// creation refused because no item number remains.
fn refused(
    domain: &mut Domain,
    repository: &[u8],
    what: Operation,
    number: Option<u64>,
    commit: Option<u64>,
    error: Error,
    by: u64,
) {
    let Some(&id) = domain.names.get(repository) else {
        return;
    };
    let repository = domain.repositories.get(id).expect("a named repository");
    if error == Error::Full
        && (what == Operation::CreateIssue || what == Operation::OpenPull)
        && repository.item_numbers_spent()
    {
        return;
    }
    let observation = Observation::Refused { repository: copy_of(&repository.name), what, number, commit, error, by };
    domain.observations.push(observation);
}

/// A call's timer: its answer goes out, and it is retired, or waits to land;
/// or it lands.
fn answer(domain: &mut Domain, env: &Env<Config>, id: Id<Call>, out: &mut Queue<Request>) -> Option<neutral::Request> {
    let call = domain.calls.get_mut(id).expect("a call lives until its timer fires");
    let state = mem::replace(&mut call.state, State::Closed);
    match state {
        State::Waiting { reply, result, landing } => {
            let Reply { to, projection } = reply;
            let token = to.into_token();
            let reply = Reply { to: ReplyTo::new(token), projection };
            let neutral = emit(reply, domain, &env.limits, result, out);
            domain.tally.answered = domain.tally.answered.saturating_add(1);
            match landing {
                Some(landing) => {
                    let at = match landing.update_delay {
                        Some(after) => env.now.saturating_add(after),
                        None => {
                            let subject = Fell::call(env.now, landing.user, &landing.op, token);
                            let config = &env.limits;
                            let at = env.now.saturating_add(faults::draw(domain, config.land_min, config.land_max));
                            domain.call_fell(&subject, Some(&landing.repository), Fault::Landing, Some(at));
                            at
                        }
                    };
                    domain.calls.get_mut(id).expect("a call waiting to land").state = State::Landing(landing);
                    domain.timers.arm(Alarm::Call(id), at).expect("a timer per call fits");
                }
                None => domain.calls.retire(id),
            }
            neutral
        }
        State::Landing(Landing { token, user, repository, op, .. }) => {
            domain.calls.retire(id);
            domain.tally.landed = domain.tally.landed.saturating_add(1);
            // What it answered went out long ago.
            let _made = make(domain, env, user, &repository, op, token, None);
            None
        }
        State::Copying { reply, source, destination, mut result } => {
            domain.calls.retire(id);
            if domain.repositories.get(destination).expect("retained copy slot").gone {
                result = Err(Error::Missing(What::Repository));
            } else if result.is_ok() {
                result = crate::creation::copy::fill(domain, source, destination);
            }
            let neutral = emit(reply, domain, &env.limits, result, out);
            domain.tally.answered = domain.tally.answered.saturating_add(1);
            neutral
        }
        State::Closed => unreachable!("a closed call has no timer"),
    }
}

fn emit(
    reply: Reply,
    domain: &Domain,
    config: &Config,
    result: Result<Answer, Error>,
    out: &mut Queue<Request>,
) -> Option<neutral::Request> {
    let Reply { to, projection } = reply;
    match projection {
        Some(projection) => {
            let result = projection.answer(domain, config, result);
            Some(neutral::Request::Reply { to, result })
        }
        None => {
            out.push(Request::Reply { to, result });
            None
        }
    }
}

/// The forge's time at the world's `now`, at its resolution: what it keeps
/// and shows.
#[must_use]
pub fn time(config: &Config, now: Time) -> Time {
    let skewed = match config.skew {
        Skew::None => now,
        Skew::Ahead(by) => now.saturating_add(by),
        Skew::Behind(by) => Time::from_nanos(now.as_nanos().saturating_sub(by.as_nanos())),
    };
    stamp(config, skewed)
}

/// The forge's time now.
pub(crate) fn clock(env: &Env<Config>) -> Time {
    time(&env.limits, env.now)
}

/// `time` at the forge's resolution.
pub(crate) fn stamp(config: &Config, time: Time) -> Time {
    let nanos = time.as_nanos();
    match nanos.checked_rem(config.resolution.as_nanos()) {
        Some(part) => Time::from_nanos(nanos.saturating_sub(part)),
        None => time,
    }
}

/// Something changed on `repository`: what a world sees, and what its
/// subscriber hears.
pub(crate) fn changed(
    domain: &mut Domain,
    env: &Env<Config>,
    repository: Id<Repository>,
    observation: Observation,
    hook: Hook,
) {
    domain.observations.push(observation);
    hooks::notify(domain, env, repository, hook);
}
