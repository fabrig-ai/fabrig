//! A ready deployment, built once per process and reopened per test, with the world's quiet-point checks on:
//! every story's quiet points are inspected as it runs, and a failed check names the wait or the table entry
//! that broke.
use jig_domain_contract::ops::{Act as Acting, Actor};
use jig_domain_contract::parts::{Ending, ResultValue};
use jig_domain_core::documents::{Document, PhaseLine, QueryOrder, TaskQuery};
use jig_domain_core::reads::{Answer, EndedGroup, EndedValue, Read};
use jig_domain_people as people;
use skein_fake_forge_domain::api as raw;
pub use skein_lib::{Duration, Wall};
use skein_lib::{List, ReplyTo, Token};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::sync::OnceLock;
use temper_engine_domain as engine;
use temper_engine_domain::{Key, Limits, Record};
use temper_engine_domain_world::forge_routes::{Snapshot, StoryLimits, World, box_limits};
use temper_engine_domain_world::{protocol, starting, stock};
use temper_engine_service_vocabulary::limits::land_bound;

mod accepts;
mod accounts;
mod activity;
mod agents;
mod agreed;
mod approval;
mod ask_proposals;
mod ask_reaches;
mod asking_chats_of;
mod authority;
mod calls;
mod cancel;
mod catch_up;
mod change_attention;
mod chat_files;
mod chat_list;
mod chat_pages;
mod choices;
mod ci;
mod close;
mod conflict;
mod delegation;
mod deps;
mod direct;
mod directors;
mod dismissals;
mod documents;
mod early;
mod family_goals;
mod findings;
mod follows;
mod forgejo;
mod gallery;
mod github;
mod goal_closing;
mod goal_tiers;
mod goals;
mod granted;
mod identity;
mod kept_keys;
mod landing_news;
mod libraries;
mod limits;
mod link;
mod local;
mod making;
mod milestone_pages;
mod milestones;
mod models;
mod need_cards;
mod notes;
mod offers;
mod open_chats;
mod owners;
mod palette;
mod persons;
mod plans;
mod project_page;
mod project_repositories;
mod questions;
mod remembering;
mod repairing;
mod roles;
mod rules;
mod script;
mod settings;
mod settings_acts;
mod settings_kinds;
mod silent_ci;
mod standing_offers;
mod starts;
mod status;
mod steering;
mod tiers;
mod train;
mod trying;
mod ways;
mod welcome;
mod withdrawals;
mod words;
mod workers;
mod written;

pub use accounts::{AccountsShown, Kept, KeptSource, Provider};
pub use agreed::COORDINATE;
pub use ask_proposals::{Decision, chat_instructions, project_areas};
pub use asking_chats_of::remember_change;
pub use authority::Allow;
pub use calls::Called;
pub use catch_up::{HELD, PLAIN, deploy_catching_up};
pub use change_attention::ChangeAttention;
pub use chat_files::{ChatFile, FILE_PIECE, FileState, Receipt, Sending};
pub use chat_list::{ChatLine, ChatsWatch};
pub use chat_pages::Made;
pub use choices::{Heard as ResultHeard, Wanted, Whom};
pub use close::deploy_closing;
pub use delegation::RoleMember;
pub use directors::{CHECKED, DIRECTED, Heard};
pub use dismissals::{DismissAnswer, DismissalWatch, Dismissed, PersonFact};
pub use family_goals::{FAMILY, child_goal, deploy_family, own_change};
pub use findings::{Finding, FindingState, Holder, deploy_triaged};
pub use follows::{
    FOLLOWING, FollowOwner, FollowPage, FollowStart, FollowState, Followed, OwnerAct, TARGET, deploy_following,
};
pub use gallery::{BuiltEntry, built_gallery};
pub use github::{App, Browser, CreateStep, FirstRow, FirstState, ForgeView, InstallationChange};
pub use goal_closing::Closing;
pub use goal_tiers::deploy_goal_tiered;
pub use granted::Granted;
pub use identity::Awaiting;
pub use jig_domain_contract::ops::{Cadence, Op};
pub use jig_domain_contract::settings::Budgets;
pub use jig_domain_people::{AccountChange, Proposer, Role};
pub use landing_news::deploy_batching;
pub use link::{LinkAccountAnswer, LinkRefusal, Person};
pub use local::LOCAL;
pub use making::{MakeAsk, Making};
pub use milestone_pages::{ChangesPage, LandedChange, LastLanding};
pub use need_cards::NeedCard;
pub use notes::{Note, Told, Whose, recall_note, write_note};
pub use offers::{ChatPage, Offer};
pub use palette::{Ask, CHANGE, CHAT, GOAL, LAND, MILESTONE, Starts, Way};
pub use persons::Decided;
pub use project_page::Listed;
pub use raw::{Permission, Pull};
pub use remembering::remember;
pub use repairing::deploy_repairing;
pub use script::{Act, Asked, Need, NeedKind, QuestionView, Who};
pub use settings::SettingShown;
pub use settings_kinds::{charter_item, landing_rule_item};
pub use skein_forge::api::Error as ForgeError;
pub use standing_offers::{OffersWatch, StandingLine};
pub use starts::deploy_staged;
pub use status::Status;
pub use steering::{Started, Steer, Steered};
pub use temper_engine_domain::{CallAnswer, FindingCall, RedCall, Tool};
pub use temper_engine_domain_forge::{
    AdminStop, AdoptionRefusal, ApplicationOutcome, Connection, ForgeRefusal, MakeAnswer, MakeRefusal, MakingState,
    SetUpAnswer,
};
pub use tiers::{FAILING, PASSING, TierRun, deploy_ending_at_landing, deploy_tiered};
pub use train::{TRAIN, catch_up_call, deploy_train};
pub use ways::{Viewed, WayLine, Ways, WaysPreview, WaysWatch, Writing, deploy_unread};
pub use welcome::welcome_item;
pub use workers::{DeploymentShown, HostLine, WorkerLine};
pub use written::{deploy_writing, deploy_writing_with};

/// The home repository of the seed project.
const HOME_REPOSITORY: &str = "org/repo";
/// Ticks a deployment may take to go quiet before the kit gives up.
const TICKS: u32 = 2_000;
/// Times a quiet deployment may skip to its next timer before the kit gives up.
const SKIPS: u32 = 100;
/// How far ahead, in fake time, a quiet deployment's next timer is still waited for.
const WAIT: Duration = Duration::from_secs(15 * 60);
/// The scripted worker's channel.
pub(crate) const CHANNEL: Token = Token::new(7);

/// A deployment's world, ready for a story: the owner signed in, the budgets off, the root quiet.
pub struct D {
    world: World,
    agents: agents::Agents,
    /// The files asked of each task's producers.
    files: BTreeMap<u64, Vec<palette::File>>,
    /// The project each task was started in, where it is not the home project.
    projects: BTreeMap<u64, u32>,
    /// The projects the adoptions made, by the repository adopted ("owner/name").
    adopted: BTreeMap<String, u32>,
    /// The adopted repositories CI judges beside the home one, by name ("owner/name").
    repositories: Vec<(String, skein_forge::api::Repository)>,
    /// The branch heads CI has looked at.
    judged: BTreeSet<u64>,
    key: u8,
    /// The most a run may spend, as the worker's bounds say.
    spend: u64,
    /// What the next matching runs are told to do, in the order they were told.
    script: Vec<(Who, Act)>,
    /// The questions the scripted runs asked.
    asked: Vec<Asked>,
    /// The tasks whose next heads CI fails, and how many.
    failing: Vec<(u64, u32)>,
    /// The heads CI failed.
    failed: Vec<u64>,
    /// The tasks whose next heads wait for a runner.
    queued: Vec<u64>,
    /// The stock role a project charter acts by, as (charter, role).
    roles: Vec<(&'static str, &'static str)>,
    /// Whether the worker takes close jobs.
    closing: bool,
    /// The goals whose next close command fails, with the failures it names.
    refusals: Vec<(u64, Vec<String>)>,
    /// The goals whose next close command settles nothing: it pushes no commit.
    quiet_closes: Vec<u64>,
    /// The file a goal's repair commits when a held task escalates to it.
    repairs: BTreeMap<u64, (String, String, bool)>,
    /// A report a goal will keep in its notes when it next runs.
    reports: BTreeMap<u64, String>,
    /// What the triager's tries at a repair were answered, in order: the goal made, or the refusal's words.
    named: Vec<Result<u64, String>>,
    /// The person tasks the triager's questions made, in order.
    escalated: Vec<u64>,
    /// The plan documents goals save before they start their changes, as (name, text).
    plans: BTreeMap<u64, (String, String)>,
    /// The plan each goal last saved: the fake forge's commit of it and its text.
    saved_plans: BTreeMap<u64, (u64, String)>,
    /// The calls the chats' runs made as they steered.
    steered: Vec<Steered>,
    /// What the standing roles' tool calls were answered.
    granted: Vec<Granted>,
    /// The host calls the runs made by `Act::Call`.
    called: Vec<Called>,
    /// What each chat's runs found of the files they received, as (chat, receipt).
    received: Vec<(u64, chat_files::Receipt)>,
}

/// A task as its page shows it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TaskView {
    pub phase: PhaseLine,
    /// The words the task was given, as the page shows them.
    pub words: Box<[u8]>,
    /// The words of its result, once it has one.
    pub result: Option<Box<[u8]>>,
    /// Whether the page cut the words of its result.
    pub result_cut: bool,
    /// Whether it ended done, as against failed or cancelled.
    pub done: bool,
    pub spent: u64,
    pub budget: u64,
    /// The document's budget line: what is left of the budget.
    pub left: u64,
    /// The words of its hold, when it is held.
    pub hold: Option<Box<[u8]>>,
    /// The name of the recipe it was made from, as the page shows it: a landing's is not a change's.
    pub recipe: Option<Box<[u8]>>,
    /// The project charter an agent task is bound to, as its page shows it.
    pub agent: Option<Box<[u8]>>,
}

/// What a process builds once: the ready world's snapshot and its owner's sign-in.
struct Ready {
    snapshot: Snapshot,
    signed_in: u64,
    /// The most a run may spend, as a worker's bounds say.
    spend: u64,
    /// Whether the worker takes close jobs.
    closing: bool,
}

static READY: OnceLock<Ready> = OnceLock::new();

/// The limits a ready deployment is built with.
fn timing() -> StoryLimits {
    StoryLimits {
        land_job: true,
        merge_kind: true,
        omit_landing_fixture: true,
        landing_deployment: Some(Box::new([])),
        forge_branches: Some(64),
        forge_commits: Some(512),
        forge_files: Some(128),
        forge_statuses: Some(64),
        forge_peer_repositories: Some(8),
        machine: Some(temper_engine_domain_forge::Machine {
            github: temper_engine_domain_forge::Place {
                api: temper_engine_domain_forge::Address {
                    host: Box::from(b"api.github.test".as_slice()),
                    port: 443,
                    tls: None,
                },
                git: Box::from(b"github.test".as_slice()),
                web: Some(Box::from(b"https://github.test".as_slice())),
            },
            github_git_program: None,
        }),
        ..StoryLimits::default()
    }
}

fn ready() -> Ready {
    ready_with(timing())
}

fn ready_with(timing: StoryLimits) -> Ready {
    let defaults = starting::stock_defaults();
    let spend = defaults.rules.maximum_run_spend;
    let closing = timing.close_kind.is_some();
    let world = World::configured_stock_limits_with(&defaults, &stock::box_model(), &box_limits(), timing)
        .with_forge_pages(b"https://forge.test/");
    let mut ready = D::over(starting::adopted(world));
    ready.run_until_quiet();
    ready.world.sign_in();
    ready.budgets_off();
    ready.run_until_quiet();
    let signed_in = ready.world.signed_in.expect("deployment owner signed in");
    Ready { snapshot: ready.world.snapshot(), signed_in, spend, closing }
}

/// A deployment of its own, from the process's ready one: its worker connected and its owner signed in.
#[must_use]
pub fn deploy() -> D {
    open(READY.get_or_init(ready))
}

/// A deployment of its own from a ready world built here with the limits `limits` changes, not cached: only
/// a test about a bound needs one.
#[must_use]
pub fn deploy_with(limits: impl FnOnce(&mut StoryLimits)) -> D {
    let mut timing = timing();
    limits(&mut timing);
    open(&ready_with(timing))
}

fn open(ready: &Ready) -> D {
    let mut world = World::from_snapshot(&ready.snapshot);
    // A snapshot starts with empty captures; the work calls a test makes record their answers.
    world.work_answers = Some(Vec::new());
    // The cold root still knows the owner's session, which the store kept.
    world.signed_in = Some(ready.signed_in);
    hello(&mut world, ready.spend, ready.closing);
    let mut d = D::over(world);
    d.spend = ready.spend;
    d.closing = ready.closing;
    d.run_until_quiet();
    d
}

/// A worker with room for eight runs, bounds as a goal's and the jobs the stock sends it.
fn hello(world: &mut World, spend: u64, closing: bool) {
    let model = stock::box_model();
    let mut jobs = vec![protocol::prepare_bound(), protocol::merge_bound(), land_bound()];
    if closing {
        jobs.push(close::close_bound());
    }
    jobs.sort_by_key(|job| job.kind.0);
    let jobs = jobs.into_boxed_slice();
    let mut event = protocol::hello_at(CHANNEL, 0, 8, Box::new([]));
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello, .. }, .. }) = &mut event
    else {
        panic!("hello")
    };
    hello.bounds.turns = 800;
    hello.bounds.time = Duration::from_secs(28_800);
    hello.bounds.spend = spend;
    hello.bounds.message_bytes = world.env.limits.tasks.message_bytes;
    hello.bounds.inbox = world.env.limits.tasks.run_inbox;
    hello.bounds.endpoints = Box::new([jig_domain_link::EndpointBound {
        endpoint: model.endpoint,
        window: model.window,
        output: model.output,
    }]);
    hello.jobs = jobs;
    world.send(event);
}

impl D {
    /// The deployment's limits, as its engine runs them.
    #[must_use]
    pub fn limits(&self) -> &Limits {
        &self.world.env.limits
    }

    fn over(world: World) -> D {
        let mut d = D {
            world,
            agents: agents::Agents::default(),
            files: BTreeMap::new(),
            projects: BTreeMap::new(),
            adopted: BTreeMap::new(),
            repositories: Vec::new(),
            judged: BTreeSet::new(),
            key: 100,
            spend: 0,
            script: Vec::new(),
            asked: Vec::new(),
            failing: Vec::new(),
            failed: Vec::new(),
            queued: Vec::new(),
            roles: Vec::new(),
            closing: false,
            refusals: Vec::new(),
            quiet_closes: Vec::new(),
            repairs: BTreeMap::new(),
            reports: BTreeMap::new(),
            named: Vec::new(),
            escalated: Vec::new(),
            plans: BTreeMap::new(),
            saved_plans: BTreeMap::new(),
            steered: Vec::new(),
            granted: Vec::new(),
            called: Vec::new(),
            received: Vec::new(),
        };
        d.judged.extend(d.world.fake.branches(b"org/repo").iter().map(|(_, head)| *head));
        d
    }

    /// A key for the next application, unused by the others.
    pub(crate) fn next_key(&mut self) -> u8 {
        self.key = self.key.checked_add(1).expect("a deployment starts at most 150 works");
        self.key
    }

    /// Tick, and act on the runs and jobs the world hands out and the heads CI has not seen, until nothing is left:
    /// the root parked, nothing queued, the store idle, no forge call out. Once the work has moved, a quiet
    /// deployment whose next timer is within fifteen fake minutes of the last move skips to it and goes on; the
    /// deployment's own recurring timers move nothing and so end the wait.
    pub fn run_until_quiet(&mut self) {
        self.drive(&mut |_| false);
    }

    /// Like `run_until_quiet`, but checks `done` before each tick and once more when the deployment goes quiet,
    /// and stops as soon as it holds. Panics naming `what` if the deployment goes quiet first.
    pub fn run_until(&mut self, what: &str, mut done: impl FnMut(&mut D) -> bool) {
        let reached = self.drive(&mut done);
        assert!(reached, "{}", self.waiting(&format!("went quiet before {what}")));
    }

    /// Let fake time pass, acting on the runs, jobs and heads as it goes. A stretch with nothing due is skipped
    /// to the next timer; the deployment then gets a few ticks more to settle what the time brought.
    pub fn pass(&mut self, time: Duration) {
        let end = self.world.env.now.saturating_add(time);
        let interval = self.world.tick_interval.as_nanos().max(1);
        for _ in 0..TICKS * 10 {
            let now = self.world.env.now;
            if now >= end {
                break;
            }
            let idle = self.idle();
            let ticks = if idle {
                let due = self.world.next_due().map_or(end, |due| due.min(end));
                (due.as_nanos().saturating_sub(now.as_nanos()) / interval).clamp(1, u64::from(u32::MAX))
            } else {
                1
            };
            self.world.advance_ticks(u32::try_from(ticks).expect("bounded"));
            self.act();
            self.pass_ci();
        }
        assert!(self.world.env.now >= end, "{}", self.waiting("did not pass the time asked"));
        for _ in 0..TICKS {
            self.world.tick();
            let acted = self.act();
            let judged = self.pass_ci();
            if !acted && !judged && self.idle() {
                return;
            }
        }
        panic!("{}", self.waiting("did not settle after the time passed"));
    }

    /// Hold or release the landings, as the operator's setting does.
    pub fn hold_landings(&mut self, held: bool) {
        if held {
            self.world.root.hold_landings(true);
        } else {
            self.world.release_landings();
            let change = skein_forge::api::Change::Branch(b"main".as_slice().into());
            let hint = skein_forge::api::Hint { repository: temper_engine_forge_world::REPO, change, key: None };
            self.world.send(engine::Event::Forge(Box::new(temper_engine_domain_forge::Event::Hint { hint })));
        }
    }

    /// Nothing is waiting to be done: the root parked, nothing queued, the store idle, no forge call out.
    fn idle(&self) -> bool {
        let world = &self.world;
        world.root.quiescent()
            && world.events.is_empty()
            && world.immediate.is_empty()
            && world.store.idle()
            && world.pending.is_empty()
    }

    /// The loop of `run_until_quiet` and `run_until`: true when `done` held, false when the deployment went quiet.
    fn drive(&mut self, done: &mut dyn FnMut(&mut D) -> bool) -> bool {
        let mut quiet = 0;
        let mut skips = 0;
        let mut skipped = false;
        let mut moved = None;
        let mut seen = self.progress();
        for _ in 0..TICKS {
            if done(self) {
                return true;
            }
            self.world.tick();
            let acted = self.act();
            let judged = self.pass_ci();
            if acted || judged {
                moved = Some(self.world.env.now);
            }
            if !acted && !judged && self.idle() {
                quiet += 1;
                if quiet < 2 {
                    continue;
                }
                let now = self.world.env.now;
                let progress = self.progress();
                if progress != seen {
                    seen = progress;
                    moved = Some(now);
                } else if skipped {
                    // The skip moved nothing: a recurring timer, not work.
                    return done(self);
                }
                let Some(moved) = moved else { return done(self) };
                let Some(due) = self.world.next_due() else { return done(self) };
                if due.as_nanos().saturating_sub(moved.as_nanos()) > WAIT.as_nanos() {
                    return done(self);
                }
                skips += 1;
                skipped = true;
                assert!(skips <= SKIPS, "{}", self.waiting("skipped to the next timer too often"));
                let interval = self.world.tick_interval.as_nanos().max(1);
                let ticks = (due.as_nanos().saturating_sub(now.as_nanos()) / interval + 2).min(u64::from(u32::MAX));
                self.world.advance_ticks(u32::try_from(ticks).expect("bounded"));
                quiet = 0;
            } else {
                quiet = 0;
            }
        }
        panic!("{}", self.waiting(&format!("did not go quiet in {TICKS} ticks")));
    }

    /// What the work has done so far: runs handed out, forge writes made, heads judged, tasks ended.
    fn progress(&self) -> (usize, usize, usize, usize) {
        let ended = self
            .world
            .store
            .rows
            .keys()
            .filter(|key| matches!(key, Key::Core(jig_domain_core::Key::Tasks(jig_domain_tasks::Key::Ended(_)))))
            .count();
        (self.world.assigned.len(), self.world.writes.len(), self.judged.len(), ended)
    }

    /// What the deployment waits for, in words: its timers and its live tasks.
    fn waiting(&mut self, why: &str) -> String {
        let due = self.world.next_due();
        let world = &self.world;
        let mut live = String::new();
        for record in world.store.rows.values() {
            if let Record::Core(jig_domain_core::Record::Tasks(jig_domain_tasks::Stored::Live(row))) = record {
                let change = world.store.change(row.number).map(|change| format!(" {:?}", change.change.state));
                let _ = write!(live, "\n  task {} {:?}{}", row.number, row.phase, change.unwrap_or_default());
            }
        }
        format!(
            "the deployment {why}: quiescent={} events={} immediate={:?} store_idle={} forge_calls_pending={:?} jobs={} next_due={due:?} now={:?}; live tasks:{live}",
            world.root.quiescent(),
            world.events.len(),
            world.immediate,
            world.store.idle(),
            world.pending,
            world.jobs.len(),
            world.env.now,
        )
    }

    /// Close the deployment as the restart oracle does: a cold root over its store and forge must find what this
    /// one has. Panics naming what differs.
    pub fn close(mut self) {
        self.world.close();
    }

    /// Commit files under `.temper/` on main, as the owner does, and wait for the project's home read of them:
    /// a way, its charters, the offers. They are committed one after the other and read together.
    pub fn add_way(&mut self, files: &[(&[u8], &[u8])]) {
        // A home with no method has no watch on its main, so nothing reads the files by itself; a restart does,
        // as it reads every home. The restarted root has lost the worker's link and the owner's session.
        let world = &mut self.world;
        for (_, body) in files {
            let room = u32::try_from(body.len()).expect("a bounded file");
            let limits = &mut world.fake_env.limits.limits;
            limits.content_bytes = limits.content_bytes.max(room);
        }
        starting::publish(world, files, false);
        hello(world, self.spend, self.closing);
        self.run_until_quiet();
    }

    /// A file of a branch of the home repository, as the tip has it.
    #[must_use]
    pub fn file(&self, branch: &[u8], path: &[u8]) -> Option<Box<[u8]>> {
        self.file_in(HOME_REPOSITORY, branch, path)
    }

    /// A file of a branch of the repository `repository` ("owner/name"), as the tip has it.
    #[must_use]
    pub fn file_in(&self, repository: &str, branch: &[u8], path: &[u8]) -> Option<Box<[u8]>> {
        let tip = self.tip_in(repository, branch)?;
        self.world.fake.object(tip)?.tree.get(path).cloned()
    }

    /// The home repository's pulls, in the order they were opened.
    #[must_use]
    pub fn pulls(&self) -> Vec<Pull> {
        self.pulls_in(HOME_REPOSITORY)
    }

    /// The pulls of the repository `repository` ("owner/name"), in the order they were opened. Issues share their
    /// numbers, so the scan goes on past a number that is no pull, and stops after a run of eight.
    #[must_use]
    pub fn pulls_in(&self, repository: &str) -> Vec<Pull> {
        let mut pulls = Vec::new();
        let mut missing = 0;
        for number in 1.. {
            match self.world.fake.inspect(
                &self.world.fake_env.limits,
                repository.as_bytes(),
                &raw::Read::Pull { number },
            ) {
                Ok(raw::Answer::Pull(pull)) => {
                    pulls.push(pull);
                    missing = 0;
                }
                Err(raw::Error::Missing(_)) => {
                    missing += 1;
                    if missing == 8 {
                        break;
                    }
                }
                other => panic!("pull {number}: {other:?}"),
            }
        }
        pulls
    }

    /// The commit a branch of the home repository (`org/repo`) points at.
    #[must_use]
    pub fn tip(&self, branch: &[u8]) -> Option<u64> {
        self.tip_in(HOME_REPOSITORY, branch)
    }

    /// The commit a branch of the repository `repository` ("owner/name") points at.
    #[must_use]
    fn tip_in(&self, repository: &str, branch: &[u8]) -> Option<u64> {
        self.world.fake.branch(repository.as_bytes(), branch)
    }

    /// A task, read through the root as its page shows it.
    pub fn task(&mut self, task: u64) -> TaskView {
        let page = match self.world.party_read(Read::Task { task }) {
            Answer::Document(document) => {
                let Document::Task(page) = *document else { panic!("task {task}'s read is not a task page") };
                page
            }
            Answer::Ended(ended) => {
                let EndedValue::Task { document, .. } = ended.value else {
                    panic!("task {task}'s ending is not a task")
                };
                document
            }
            other => panic!("no page for task {task}: {other:?}"),
        };
        TaskView {
            phase: page.chip.phase.clone(),
            words: page.words.bytes.clone(),
            result: page.result.as_ref().map(ending_words),
            result_cut: page.result.as_ref().is_some_and(ending_cut),
            done: matches!(page.result, Some(Ending::Done(_))),
            spent: page.budget.numbers.spent,
            budget: page.budget.numbers.budget,
            left: page.budget.left,
            hold: page
                .hold
                .as_ref()
                .map(|hold| hold.words.as_ref().map_or_else(Box::default, |words| words.bytes.clone())),
            recipe: page.recipe.clone(),
            agent: page.chip.details.scope.clone(),
        }
    }

    fn budgets_off(&mut self) {
        self.budgets(Budgets::Off);
    }

    /// Set the deployment's budgets, as its owner does, and wait for the outcome.
    pub fn budgets(&mut self, budgets: Budgets) {
        let key = self.next_key();
        self.world.send(engine::Event::Party(engine::PartyInput::Act {
            act: Box::new(Acting::one(
                Actor::Party {
                    reply: ReplyTo::new(Token::new(u64::from(key))),
                    sign_in: self.world.signed_in.expect("deployment owner signed in"),
                    key: [key; 16],
                },
                people::ApplicationScope::Deployment,
                Op::SetBudgets { budgets },
            )),
            carrying: None,
            models: Box::new([]),
            kinds: Box::new([]),
        }));
        self.world.until(temper_engine_domain_world::forge_routes::Until::Ready);
        assert_eq!(
            self.world.web_replies.last(),
            Some(&people::Reply::Outcome(people::Outcome::BudgetsSet { budgets }))
        );
    }

    /// The task's delegates, live and ended, as the task tree shows them: a read of the project's tasks whose
    /// parent is the task, in task order.
    pub fn children(&mut self, task: u64) -> Vec<u64> {
        let query = TaskQuery {
            project: Some(self.projects.get(&task).copied().unwrap_or(palette::HOME)),
            requester: None,
            root: None,
            parent: Some(task),
            label: None,
            phase: None,
            executor: None,
            tracked: None,
            work_roots: false,
            order: QueryOrder::Number,
            parts: List::from_boxed(Box::new([])),
        };
        let Answer::Tasks(page) = self.world.party_read(Read::Tasks { query, live: None, ended: None }) else {
            panic!("task {task}'s tree is no task page")
        };
        assert!(page.live_next.is_none(), "task {task}'s live delegates fit a page");
        let mut children: Vec<u64> = page.live.iter().map(|line| line.chip.number).collect();
        if let EndedGroup::Rows { rows, next, cut } = &page.ended {
            assert!(next.is_none() && !cut, "task {task}'s ended delegates fit a page");
            children.extend(rows.iter().map(|line| line.chip.number));
        }
        children.sort_unstable();
        children
    }
}

/// The words an ending carries: its report, its explanation or why it failed or was cancelled.
fn ending_cut(ending: &Ending) -> bool {
    match ending {
        Ending::Done(value) => match value {
            ResultValue::Approved { words, .. } => words.as_ref().is_some_and(|words| words.cut),
            ResultValue::Report(words)
            | ResultValue::Verdict { words, .. }
            | ResultValue::Change { words, .. }
            | ResultValue::Failure(words) => words.cut,
        },
        Ending::Failed(text) | Ending::Cancelled { reason: text, .. } => text.cut,
    }
}

fn ending_words(ending: &Ending) -> Box<[u8]> {
    let words = |value: &ResultValue| match value {
        ResultValue::Approved { state, words } => {
            words.as_ref().map_or_else(|| state.clone(), |words| words.bytes.clone())
        }
        ResultValue::Report(words)
        | ResultValue::Verdict { words, .. }
        | ResultValue::Change { words, .. }
        | ResultValue::Failure(words) => words.bytes.clone(),
    };
    match ending {
        Ending::Done(value) => words(value),
        Ending::Failed(text) | Ending::Cancelled { reason: text, .. } => text.bytes.clone(),
    }
}
