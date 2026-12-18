//! A project that follows another's landings: a second project owns a target repository and takes the home
//! repository as context; its owner offers the follow, and each landing in the source makes a change in the target.
//! The follow's page shows its queue; its owner (or an owner of the project) starts, holds, skips and merges.
use crate::{D, OnceLock, Person, Ready, Record, TICKS, open, timing};
use jig_domain_contract::ops::{Act, Actor, Op};
use jig_domain_core::documents::Document;
use jig_domain_core::reads::{Answer, EndedValue, Read};
use jig_domain_core::settings as core_settings;
use jig_domain_people as people;
use skein_fake_forge_domain::{self as fake, api as raw};
use skein_lib::{Duration, ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain_forge::{self as forge_top, settings};
use temper_engine_domain_world::forge_routes::{Until, World, box_limits};
use temper_engine_domain_world::kinds;
use temper_engine_domain_world::{starting, stock};
use temper_engine_forge_world as forge_world;

pub use forge_top::FollowState;
pub use settings::FollowStart;

/// The project that follows: it owns the target and takes the home repository as context.
pub const FOLLOWING: u32 = 2;
/// The target repository.
pub const TARGET: &str = "org/vsr-rs";
/// The forge's id for the target.
const TARGET_REPOSITORY: skein_forge::api::Repository = skein_forge::api::Repository { forge: 1, repository: 3 };
/// The settings kind of a follow.
const KIND: u32 = 12;
/// The stock charter a standing role acts by, and what it may spend over its life.
const STANDING: u32 = 14;
const ROLE_BUDGET: u64 = 95_000;
/// The source's paths a follow hears.
const PATHS: &[&[u8]] = &[b"src"];

static FOLLOWED: OnceLock<Ready> = OnceLock::new();

/// A source landing a follow queued, as the follow's page shows it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Followed {
    /// The landing's commit, as the owner's acts name it.
    pub after: [u8; 32],
    /// The change made for it in the target, once it is made.
    pub change: Option<u64>,
    pub state: FollowState,
}

/// A follow's page.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FollowPage {
    /// The follow's own task.
    pub task: Option<u64>,
    /// Why the follow stopped, once it has.
    pub stopped: Option<Box<[u8]>>,
    /// The landings neither followed nor skipped, oldest first.
    pub queue: Vec<Followed>,
    /// The commits the owner skipped, in the order they were skipped.
    pub skipped: Vec<[u8; 32]>,
}

/// What the owner of a follow does to its queue.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum OwnerAct {
    /// Let the landing's change start.
    Start([u8; 32]),
    /// Keep the landing's change from starting, for this reason.
    Hold([u8; 32], &'static str),
    /// Leave the landing out, for this reason.
    Skip([u8; 32], &'static str),
    /// Make one change of these consecutive landings.
    Merge(Vec<[u8; 32]>),
}

/// A deployment of its own, from a ready one built once per process, with a second project that follows: it owns
/// `org/vsr-rs` and takes the home repository as context. No follow is offered yet.
#[must_use]
pub fn deploy_following() -> D {
    let mut d = open(FOLLOWED.get_or_init(ready));
    // The world's names for the forge's ids are not in the snapshot: the adoptions are made in each deployment.
    d.make_following();
    d.repositories.push((TARGET.to_string(), TARGET_REPOSITORY));
    d.adopted.insert(TARGET.to_string(), FOLLOWING);
    d
}

fn ready() -> Ready {
    let mut limits = timing();
    limits.second_project = true;
    let defaults = starting::stock_defaults();
    let spend = defaults.rules.maximum_run_spend;
    let mut world = World::configured_stock_limits_with(&defaults, &stock::box_model(), &box_limits(), limits)
        .with_forge_pages(b"https://forge.test/");
    world.quiet_checks(false);
    let mut ready = D::over(starting::adopted(world));
    ready.run_until_quiet();
    ready.world.sign_in();
    ready.budgets_off();
    ready.run_until_quiet();
    let signed_in = ready.world.signed_in.expect("deployment owner signed in");
    Ready { snapshot: ready.world.snapshot(), signed_in, spend, closing: false }
}

impl D {
    fn make_following(&mut self) {
        let world = &mut self.world;
        // The target's one workflow, and the runs the follow's checks dispatch.
        world.fake_env.limits.limits.workflows = world.fake_env.limits.limits.workflows.max(1);
        world.fake_env.limits.limits.workflow_runs = world.fake_env.limits.limits.workflow_runs.max(64);
        // A follow change's pull carries the landing's words.
        world.fake_env.limits.limits.body_bytes = world.fake_env.limits.limits.body_bytes.max(2048);
        fake::repository(
            &mut world.fake,
            &world.fake_env.limits,
            raw::Setup {
                id: TARGET_REPOSITORY.repository,
                name: TARGET.as_bytes().into(),
                default: b"main".as_slice().into(),
                tree: Box::new([]),
                labels: Box::new([]),
                workflows: Box::new([raw::Workflow {
                    requirements: Box::new([]),
                    file: b"test.yml".as_slice().into(),
                    jobs: Box::new([b"test".as_slice().into()]),
                    latency_min: Duration::ZERO,
                    latency_max: Duration::ZERO,
                    silent: 0,
                    passes: 1000,
                    fails: Box::new([]),
                    flaky: Box::new([]),
                    select: None,
                    cue: None,
                    report: Some(raw::Report {
                        artifact: b"results".as_slice().into(),
                        format: raw::ReportFormat::Lines,
                        deflate: false,
                    }),
                }]),
                protection: None,
                hooked: true,
                checks: raw::Checks {
                    sequence: None,
                    head_pace: Box::new([]),
                    cues: Box::new([]),
                    contexts: Box::new([b"ci".as_slice().into()]),
                    latency_min: Duration::ZERO,
                    latency_max: Duration::ZERO,
                    silent: 0,
                    passes: 1000,
                    reruns: 0,
                    cue: None,
                },
            },
        );
        for (user, permission) in [(1, raw::Permission::Admin), (2, raw::Permission::Write)] {
            fake::grant(&mut world.fake, TARGET.as_bytes(), user, permission);
        }
        self.adopt_for_following(TARGET, forge_top::Role::Owned);
        self.adopt_for_following("org/repo", forge_top::Role::Context);
    }

    fn adopt_for_following(&mut self, full: &str, role: forge_top::Role) {
        let (owner, name) = full.split_once('/').expect("an owner/name");
        let mut adoption = temper_engine_domain_world::fixtures::adoption(1);
        adoption.project = FOLLOWING;
        adoption.owner = owner.as_bytes().into();
        adoption.name = name.as_bytes().into();
        adoption.role = role;
        adoption.home = role != forge_top::Role::Context;
        let key = self.next_key();
        self.world.adopted.clear();
        self.world.send(engine::Event::Party(engine::PartyInput::Application {
            scope: people::ApplicationScope::Project(FOLLOWING),
            reply_to: ReplyTo::new(Token::new(u64::from(key))),
            sign_in: self.world.signed_in.expect("deployment owner signed in"),
            key: [key; 16],
            digest: [key; 32],
            carried: None,
            request: engine::Application::Forge(forge_top::Ask::Adopt(adoption)),
        }));
        self.run_until_quiet();
        assert!(
            matches!(self.world.adopted.last(), Some(forge_top::ApplicationOutcome::Adopted(_))),
            "{full} was not adopted: {:?}",
            self.world.adopted
        );
    }

    /// The person sets the following project's roster, as they do on its roles page: these people hold these roles,
    /// the others of the roster as they were. The refusal comes back where they may not.
    pub fn set_following_roles(&mut self, by: Person, holdings: &[(Person, people::Role)]) -> Result<(), String> {
        let key = jig_domain_core::Key::People(people::Key::Roles(FOLLOWING));
        let mut kept = match self.world.store.rows.get(&engine::Key::Core(key)) {
            Some(Record::Core(jig_domain_core::Record::People(people::Stored::Roles { holdings, .. }))) => {
                holdings.to_vec()
            }
            _ => Vec::new(),
        };
        for (person, role) in holdings {
            kept.retain(|holding| holding.person != person.party);
            kept.push(people::Holding { person: person.party, role: *role });
        }
        self.following_act(by, Op::SetRoles { holdings: kept.into() })
    }

    /// The person acts in the following project, and the wait for its outcome.
    fn following_act(&mut self, by: Person, op: Op) -> Result<(), String> {
        let key = self.next_key();
        let before = self.world.web_replies.len();
        self.world.send(engine::Event::Party(engine::PartyInput::Act {
            act: Box::new(Act::one(
                Actor::Party { reply: ReplyTo::new(Token::new(u64::from(key))), sign_in: by.sign_in, key: [key; 16] },
                people::ApplicationScope::Project(FOLLOWING),
                op,
            )),
            carrying: None,
            models: Box::new([]),
            kinds: Box::new([]),
        }));
        for _ in 0..TICKS {
            match self.world.web_replies.get(before) {
                Some(people::Reply::Outcome(people::Outcome::Refused(why))) => return Err(format!("{why:?}")),
                Some(people::Reply::Refused(why)) => return Err(format!("{why:?}")),
                Some(people::Reply::Outcome(_)) => {
                    self.run_until_quiet();
                    return Ok(());
                }
                Some(reply) => panic!("the act got {reply:?}"),
                None => self.world.tick(),
            }
        }
        panic!("the act got no outcome");
    }

    /// The owner of the deployment offers follow 1 of the following project, and it is accepted: `owner` makes its
    /// changes start by `start`. The source is the home repository's main, the paths under `src`; the target is
    /// `org/vsr-rs`'s main, checked by its `test.yml`. Returns the follow's number.
    pub fn offer_follow(&mut self, owner: Person, start: FollowStart) -> u32 {
        self.offer_follow_owned(settings::FollowOwner::Person(owner.party), start)
    }

    /// Like `offer_follow`, but the follow's owner is the standing role `role` (`seat_follow_role`): its changes are
    /// funded from the role's budget, and the role is asked what their producers ask.
    pub fn offer_role_follow(&mut self, role: u64, start: FollowStart) -> u32 {
        self.offer_follow_owned(settings::FollowOwner::Task(role), start)
    }

    /// Like `offer_follow`, but its changes start in the target's way `way`, as the follow's settings name it.
    pub fn offer_follow_in(&mut self, owner: Person, start: FollowStart, way: &str) -> u32 {
        self.follow_way = Some(way.as_bytes().into());
        self.offer_follow_owned(settings::FollowOwner::Person(owner.party), start)
    }

    fn offer_follow_owned(&mut self, owner: settings::FollowOwner, start: FollowStart) -> u32 {
        let follow = settings::Follow {
            source: settings::FollowSource {
                repository: forge_world::REPO,
                branch: b"main".as_slice().into(),
                paths: PATHS.iter().map(|path| Box::from(*path)).collect(),
            },
            target: settings::FollowTarget { repository: TARGET_REPOSITORY, branch: b"main".as_slice().into() },
            owner,
            start,
            way: self.follow_way.take(),
            check: settings::FollowCheck {
                workflow: b"test.yml".as_slice().into(),
                artifact: b"results".as_slice().into(),
                format: temper_engine_domain_forge_tiers::Format::Lines,
            },
        };
        self.change_follow(Some(follow));
        1
    }

    /// The owner makes a standing role in the following project, as its roles page does, and it parks: it may
    /// own a follow. Returns its task.
    pub fn seat_follow_role(&mut self) -> u64 {
        let ask = self.world.standing(FOLLOWING, STANDING, ROLE_BUDGET, b"Watch the source and answer its ports");
        let Some(Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) }) =
            ask.ops.into_boxed().into_iter().next()
        else {
            panic!("the standing role's creation")
        };
        let owner = self.owner();
        let op = Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) };
        self.following_act(owner, op).expect("the standing role was made");
        let role = self
            .world
            .store
            .rows
            .values()
            .filter_map(|record| match record {
                Record::Core(jig_domain_core::Record::Tasks(jig_domain_tasks::Stored::Live(row)))
                    if row.executor() == jig_domain_tasks::Executor::Agent { charter: STANDING } =>
                {
                    Some(row.number)
                }
                _ => None,
            })
            .max()
            .expect("the standing role was made");
        self.projects.insert(role, FOLLOWING);
        role
    }

    /// Commit files under `.temper/` on the target's main, as its owner does, and wait for the following project's
    /// read of them: the target's ways, its charters, its offers. The deployment restarts, as `add_way`'s does, and
    /// the owner signs in again: ask `owner()` afresh.
    pub fn add_target_way(&mut self, files: &[(&str, &[u8])]) {
        let world = &mut self.world;
        let name = TARGET.as_bytes();
        let parent = world.fake.branch(name, b"main").expect("the target's main");
        for (_, body) in files {
            let room = u32::try_from(body.len()).expect("a bounded file");
            let limits = &mut world.fake_env.limits.limits;
            limits.content_bytes = limits.content_bytes.max(room);
        }
        let files = files
            .iter()
            .map(|(path, content)| raw::File { path: path.as_bytes().into(), content: (*content).into() })
            .collect();
        let commit =
            fake::commit_tree(&mut world.fake, &world.fake_env.limits, Some(parent), None, files, b"Offer ways")
                .expect("the ways fit the target");
        world.external_at(
            name,
            1,
            raw::Op::Git(raw::Git::Push { branch: b"main".as_slice().into(), commit, expected: Some(parent) }),
        );
        world.crash_restart(commit);
        world.sign_in();
        let read = forge_world::translate::commit(commit);
        self.run_until("the target's ways were read", |d| {
            d.world.root.project_temper_revision(FOLLOWING).is_some_and(|row| row.commit == Some(read))
        });
        crate::hello(&mut self.world, self.spend, self.closing);
        self.run_until_quiet();
    }

    /// The owner of the deployment takes follow 1 away, as the settings page does.
    pub fn remove_follow(&mut self) {
        self.change_follow(None);
    }

    fn change_follow(&mut self, follow: Option<settings::Follow>) {
        let owner = self.world.signed_in.expect("deployment owner signed in");
        let key = self.next_key();
        let against = kinds::revision(&self.world.store.rows);
        let item = match follow {
            Some(follow) => kinds::item(KIND, FOLLOWING, 1, &settings::Value::Follow(follow)),
            None => core_settings::Item {
                setting: core_settings::Setting::Application { kind: KIND, scope: FOLLOWING, number: 1 },
                edit: core_settings::Edit::Removed,
            },
        };
        self.world.send(kinds::change(owner, against, key, Box::new([item])));
        self.run_until_quiet();
        assert_eq!(
            kinds::revision(&self.world.store.rows),
            against + 1,
            "the follow was not accepted: {:?}",
            self.world.web_replies.last()
        );
    }

    /// Follow 1's page: its task, its queue and what the owner skipped. Where it has none, the page is empty.
    pub fn follow(&mut self) -> FollowPage {
        let sign_in = self.world.signed_in.expect("deployment owner signed in");
        let subject = forge_top::follows_subject(FOLLOWING);
        let document = self.world.oracle_document(sign_in, FOLLOWING, subject).expect("the follows page");
        let forge_top::Document::Follows(view) = document else { panic!("the follows page is no follows document") };
        let Some(follow) = view.follows.iter().find(|follow| follow.number == 1) else {
            return FollowPage { task: None, stopped: None, queue: Vec::new(), skipped: Vec::new() };
        };
        let page = FollowPage {
            task: follow.task,
            stopped: follow.stopped.clone(),
            queue: follow
                .entries
                .iter()
                .map(|entry| Followed { after: entry.after, change: entry.change, state: entry.state.clone() })
                .collect(),
            skipped: follow.skips.iter().map(|skip| skip.after).collect(),
        };
        for task in page.task.into_iter().chain(page.queue.iter().filter_map(|entry| entry.change)) {
            self.projects.insert(task, FOLLOWING);
        }
        page
    }

    /// What Needs you shows for the following project: the questions and cards waiting for the person. The tasks
    /// they name are the following project's, so a test may answer them.
    pub fn follow_needs(&mut self) -> Vec<crate::Need> {
        let needs = self.needs_in(FOLLOWING);
        for need in &needs {
            self.projects.insert(need.task, FOLLOWING);
        }
        needs
    }

    /// The person acts on follow 1's queue, as the owner's `follow` commands do; where the follow refuses, its
    /// words come back. The wait for the deployment to go on is the caller's.
    pub fn follow_act(&mut self, by: Person, act: &OwnerAct) -> Result<(), String> {
        let act = match act {
            OwnerAct::Start(after) => forge_top::follows::FollowAct::Start { after: *after },
            OwnerAct::Hold(after, reason) => {
                forge_top::follows::FollowAct::Hold { after: *after, reason: reason.as_bytes().into() }
            }
            OwnerAct::Skip(after, reason) => {
                forge_top::follows::FollowAct::Skip { after: *after, reason: reason.as_bytes().into() }
            }
            OwnerAct::Merge(afters) => forge_top::follows::FollowAct::Merge { afters: afters.clone().into() },
        };
        let key = self.next_key();
        let before = self.world.follow_answers.len();
        self.world.send(engine::Event::Party(engine::PartyInput::Application {
            reply_to: ReplyTo::new(Token::new(u64::from(key))),
            sign_in: by.sign_in,
            key: [key; 16],
            digest: [key; 32],
            scope: people::ApplicationScope::Project(FOLLOWING),
            carried: None,
            request: engine::Application::Follow { project: FOLLOWING, follow: 1, act },
        }));
        self.world.until(Until::Ready);
        assert_eq!(self.world.follow_answers.len(), before + 1, "the follow answered the act");
        let refusal = self.world.follow_answers.last().expect("the follow's answer").clone();
        self.run_until_quiet();
        refusal.map_or(Ok(()), |words| Err(String::from_utf8_lossy(&words).into_owned()))
    }

    /// The words of a task, as its page shows them.
    pub fn task_words(&mut self, task: u64) -> Box<[u8]> {
        match self.world.party_read(Read::Task { task }) {
            Answer::Document(document) => {
                let Document::Task(page) = *document else { panic!("task {task}'s read is not a task page") };
                page.words.bytes
            }
            Answer::Ended(ended) => {
                let EndedValue::Task { document, .. } = ended.value else { panic!("task {task}'s ending is no task") };
                document.words.bytes
            }
            other => panic!("no page for task {task}: {other:?}"),
        }
    }

    /// The commit the home repository's main points at, as a follow's acts name it.
    #[must_use]
    pub fn source_head(&self) -> [u8; 32] {
        let tip = self.world.fake.branch(b"org/repo", b"main").expect("the source's main");
        temper_engine_forge_world::translate::commit(tip)
    }
}
