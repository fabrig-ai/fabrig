//! A ready deployment, built once per thread and reopened per test, with the quiet-point checks off.
//! Dedicated tests turn the checks on (skein/docs/foundation/testing-strategy.md, 1): a kit test spends
//! its time on the story it tells, not on inspecting every quiet point again.
use jig_domain_contract::ops::{Act, Actor, Op};
use jig_domain_contract::parts::{Ending, ResultValue};
use jig_domain_contract::settings::Budgets;
use jig_domain_core::documents::{Document, PhaseLine};
use jig_domain_core::reads::{Answer, Read};
use jig_domain_people as people;
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain_world::forge_routes::{StoryLimits, World, box_limits};
use temper_engine_domain_world::{protocol, starting, stock};
use temper_engine_service_vocabulary::limits::land_bound;

/// Ticks a deployment may take to go quiet before the kit gives up.
const TICKS: u32 = 2_000;

/// A deployment's world, ready for a story: the owner signed in, the budgets off, the root quiet.
pub struct D {
    world: World,
}

/// A task as its page shows it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TaskView {
    pub phase: PhaseLine,
    /// The words of its result, once it has one.
    pub result: Option<Box<[u8]>>,
    pub spent: u64,
    pub budget: u64,
    /// The document's budget line: what is left of the budget.
    pub left: u64,
    /// The words of its hold, when it is held.
    pub hold: Option<Box<[u8]>>,
}

thread_local! {
    // `Store` is not `Sync`, so the ready world is one per thread.
    static READY: World = ready();
}

fn ready() -> World {
    let timing = StoryLimits {
        land_job: true,
        forge_branches: Some(64),
        forge_commits: Some(512),
        forge_files: Some(128),
        forge_statuses: Some(64),
        ..StoryLimits::default()
    };
    let mut world =
        World::configured_stock_limits_with(&starting::stock_defaults(), &stock::box_model(), &box_limits(), timing);
    world.quiet_checks(false);
    let mut ready = D { world: starting::adopted(world) };
    ready.run_until_quiet();
    ready.world
}

/// A deployment of its own: a fork of the ready one, with its worker connected and its owner signed in.
#[must_use]
pub fn deploy() -> D {
    let mut d = D { world: READY.with(World::fork) };
    d.world.quiet_checks(false);
    // A fork starts with empty captures; the work calls a test makes record their answers.
    d.world.work_answers = Some(Vec::new());
    d.world.send(protocol::hello_with_jobs(
        Token::new(7),
        0,
        2,
        protocol::bounds(),
        Box::new([]),
        Box::new([protocol::prepare_bound(), protocol::merge_bound(), land_bound()]),
    ));
    d.world.sign_in();
    d.budgets_off();
    d.run_until_quiet();
    d
}

impl D {
    /// The world itself, until the kit has a word for what a test needs.
    pub fn world(&mut self) -> &mut World {
        &mut self.world
    }

    /// Tick until two quiet ticks in a row: the root parked, nothing queued, the store idle, no forge call out.
    pub fn run_until_quiet(&mut self) {
        let mut quiet = 0;
        for _ in 0..TICKS {
            self.world.tick();
            let world = &self.world;
            if world.root.quiescent()
                && world.events.is_empty()
                && world.immediate.is_empty()
                && world.store.idle()
                && world.pending.is_empty()
            {
                quiet += 1;
                if quiet == 2 {
                    return;
                }
            } else {
                quiet = 0;
            }
        }
        let world = &self.world;
        panic!(
            "the deployment did not go quiet in {TICKS} ticks: quiescent={} events={} immediate={:?} store_idle={} forge_calls_pending={:?}",
            world.root.quiescent(),
            world.events.len(),
            world.immediate,
            world.store.idle(),
            world.pending,
        );
    }

    /// The commit a branch of the home repository (`org/repo`) points at.
    #[must_use]
    pub fn tip(&self, branch: &[u8]) -> Option<u64> {
        self.world.fake.branch(b"org/repo", branch)
    }

    /// A task, read through the root as its page shows it.
    pub fn task(&mut self, task: u64) -> TaskView {
        let Answer::Document(document) = self.world.party_read(Read::Task { task }) else {
            panic!("no page for task {task}");
        };
        let Document::Task(page) = *document else { panic!("task {task}'s read is not a task page") };
        TaskView {
            phase: page.chip.phase.clone(),
            result: page.result.as_ref().map(ending_words),
            spent: page.budget.numbers.spent,
            budget: page.budget.numbers.budget,
            left: page.budget.left,
            hold: page
                .hold
                .as_ref()
                .map(|hold| hold.words.as_ref().map_or_else(Box::default, |words| words.bytes.clone())),
        }
    }

    fn budgets_off(&mut self) {
        let budgets = Budgets::Off;
        let key = 1;
        self.world.send(engine::Event::Party(engine::PartyInput::Act {
            act: Box::new(Act::one(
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
}

/// The words an ending carries: its report, its explanation or why it failed or was cancelled.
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
