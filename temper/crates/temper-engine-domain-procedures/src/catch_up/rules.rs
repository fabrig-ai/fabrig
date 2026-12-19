//! Which held branches are caught up, and what a catch-up asks of its holder, judged on the forge's own rows.
#![expect(clippy::disallowed_macros, reason = "the test composes its recipe text")]
use super::*;
use jig_domain_contract::ops::Delegation;
use skein_lib::{Time, Wall};
use temper_engine_step_kit::{change_row::change_row, goal_hold, project_charters::owned_repository, start::limits};

const CONNECTOR: u16 = 0;
const BRANCH: &[u8] = b"temper/10/g10";
const TIP: Commit = [3; 32];
const CATCH_UP: u64 = 20;

fn recipe(policy: &str) -> Box<[u8]> {
    format!(
        "into = \"base\"\nquestions = \"up\"\n{policy}\ngates = []\nrules = []\nlanding = {{ ci = false, up_to_date = false, approvals = [] }}\n"
    )
    .into_bytes()
    .into()
}

struct Held {
    forge: forge::Domain,
    env: Env<Limits>,
    name: forge::Name,
}

impl Held {
    /// A goal hold on its made branch, taken by `holder`.
    fn new(holder: tasks::RunContext) -> Self {
        let mut limits = limits();
        limits.tasks.parameters = 32;
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
        let repository = owned_repository(1);
        let name = forge::Name {
            forge: repository.provider.forge,
            repository: repository.provider.repository,
            what: branch_what(BRANCH, env.limits.forge.name_bytes).expect("goal branch name"),
        };
        let config = forge::Config { push: None, namespace: b"root".as_slice().into(), writers: Box::new([]) };
        let mut forge = forge::Domain::new(&env.limits.forge, 7, config, &[], &[], false).expect("forge fixture");
        forge.restore_begin(env.wall);
        let hold = forge::Hold {
            name: name.clone(),
            task: goal_hold::HOLDER,
            writer: None,
            beside: None,
            caught_up: None,
            start_head: None,
            dot_goal: forge::DotGoal::Unrecorded,
            design_writers: Box::new([]),
            drift: None,
        };
        let mut made = Self { forge, env, name: name.clone() };
        for record in [
            forge::Stored::Repository(repository),
            forge::Stored::Hold(hold),
            forge::Stored::BranchHead(forge::BranchHead { name, commit: TIP, owned: true }),
        ] {
            made.restore(record);
        }
        made.retake(holder);
        made
    }

    /// A holder whose branch recipe has `policy` among its lines.
    fn holding(policy: &str) -> Self {
        Self::new(goal_hold::holder(Box::new([tasks::Parameter::Bytes {
            name: temper_engine_domain_ways::RECIPE_CHANGE,
            value: recipe(policy),
        }])))
    }

    fn restore(&mut self, record: forge::Stored) {
        let env = self.env.with(self.env.limits.forge);
        forge::step(&mut self.forge, &env, forge::Event::Restore { record }, &mut Queue::uncapped());
    }

    fn resource(&self) -> tasks::Name {
        hub_name(CONNECTOR, &self.name, &self.env.limits.tasks).expect("goal branch resource")
    }

    fn holder(&self) -> tasks::RunContext {
        self.forge.resource_holder_context(&self.resource()).expect("the goal holds its branch").clone()
    }

    fn retake(&mut self, context: tasks::RunContext) {
        let resource = self.resource();
        self.forge.resource_taken(resource, Box::new(context));
    }

    /// The branch has been asked for a catch-up at `TIP`; its change is `live` or has gone with its task.
    fn asked(&mut self, live: bool) {
        let mut hold = self.forge.hold(&self.name).expect("the branch's hold").clone();
        hold.caught_up = Some(TIP);
        self.restore(forge::Stored::Hold(hold));
        if live {
            let mut row = change_row(None);
            row.task = CATCH_UP;
            row.repository = Repository { forge: 1, repository: 1 };
            row.base = BRANCH.into();
            row.catch_up = Some(TIP);
            self.restore(forge::Stored::Change(Box::new(row)));
            let mut context = goal_hold::holder(Box::new([]));
            context.task = CATCH_UP;
            context.requester = tasks::Party::Task(goal_hold::HOLDER);
            self.forge.keep_procedure_context(Box::new(context));
        }
    }

    fn target(&self, stopping: bool) -> Option<Target> {
        target_in(&Flights::default(), self, stopping)
    }

    fn mine(&self) -> Target {
        Target {
            name: self.name.clone(),
            holder: goal_hold::HOLDER,
            repository: Repository { forge: 1, repository: 1 },
            branch: BRANCH.into(),
            base: b"main".as_slice().into(),
        }
    }
}

fn target_in(flights: &Flights, held: &Held, stopping: bool) -> Option<Target> {
    target(flights, &held.forge, CONNECTOR, stopping, &held.env, held.name.clone())
}

/// How a row's holder differs from an open goal's.
#[derive(Clone, Copy)]
enum Holder {
    Open,
    LiveCloser,
    Ended,
}

#[test]
fn only_a_branch_whose_recipe_asks_after_each_landing_and_whose_holder_is_open_is_caught_up() {
    let after_each = "catch_up = 'after-each-landing'";
    for (why, policy, holder, stopping, caught_up) in [
        ("after each landing", after_each, Holder::Open, false, true),
        ("when needed", "catch_up = 'when-needed'", Holder::Open, false, false),
        ("no catch_up key", "", Holder::Open, false, false),
        ("a live closer", after_each, Holder::LiveCloser, false, false),
        ("an ended holder", after_each, Holder::Ended, false, false),
        ("the engine stopping", after_each, Holder::Open, true, false),
    ] {
        let mut held = Held::holding(policy);
        let mut context = held.holder();
        match holder {
            Holder::Open => {}
            Holder::LiveCloser => context.closer = Some(11),
            Holder::Ended => {
                context.phase = tasks::Phase::Ended(tasks::Ending::Failed { reason: b"Stop".as_slice().into() });
            }
        }
        held.retake(context);
        let target = held.target(stopping);
        assert_eq!(target.is_some(), caught_up, "{why}");
        if let Some(target) = target {
            assert_eq!(
                (target.holder, target.base.as_ref(), target.branch.as_ref()),
                (goal_hold::HOLDER, b"main".as_slice(), BRANCH)
            );
        }
    }
}

#[test]
fn a_tip_with_a_live_catch_up_waits_for_it_and_a_gone_catch_up_leaves_the_branch_due() {
    for (live, due) in [(true, false), (false, true)] {
        let mut held = Held::holding("catch_up = 'after-each-landing'");
        held.asked(live);
        assert_eq!(held.target(false).is_some(), due, "a catch-up for the asked tip is live: {live}");
    }
}

#[test]
fn a_branch_with_a_catch_up_in_flight_is_not_asked_again() {
    let held = Held::holding("catch_up = 'after-each-landing'");
    let mut flights = Flights::default();
    flights.making(9, held.mine());
    assert!(target_in(&flights, &held, false).is_none());
    assert!(flights.made(9).is_some());
    assert!(target_in(&flights, &held, false).is_some());
}

fn delegating(kinds: &[tasks::AuthorityExecutor], tasks_left: u32, depth: u32) -> tasks::RunContext {
    let mut holder = goal_hold::holder(Box::new([]));
    let mut context = procedures::DelegationContext {
        project: holder.project,
        requester: holder.requester,
        deciding: false,
        authority: holder.authority.clone(),
        numbers: holder.numbers,
        tasks_left,
    };
    context.authority.delegation = Delegation { kinds: kinds.into(), tasks: tasks_left, depth };
    holder.handed_down = Some(context);
    holder
}

#[test]
fn a_catch_up_is_refused_in_words_unless_its_holder_may_make_a_change_and_its_merge_job() {
    let merge = tasks::AuthorityExecutor::Job(forge::MERGE_KIND);
    let other = tasks::AuthorityExecutor::Job(forge::MERGE_KIND + 1);
    for (why, merge_job, holder, words) in [
        (
            "no merge kind declared",
            false,
            delegating(&[merge], 5, 5),
            Some(b"the engine declares no merge job kind".as_slice()),
        ),
        (
            "no authority over the merge job",
            true,
            delegating(&[other], 5, 5),
            Some(b"its authority does not delegate to the merge job".as_slice()),
        ),
        ("room for the change alone", true, delegating(&[merge], 1, 5), Some(b"lifetime task capacity".as_slice())),
        ("depth for the change alone", true, delegating(&[merge], 5, 1), Some(b"delegation depth".as_slice())),
        ("no context told", true, goal_hold::holder(Box::new([])), Some(b"holder unavailable".as_slice())),
        ("room and authority", true, delegating(&[merge], 2, 2), None),
    ] {
        let held = Held::new(holder);
        let judged = prepare(&held.forge, CONNECTOR, merge_job, &held.env, &held.mine());
        assert_eq!(judged.err(), words, "{why}");
    }
}

fn draft_of(held: &Held, seed: u64, budgets: Budgets) -> Result<jig_domain_contract::ops::New, &'static [u8]> {
    let holder = held.holder();
    let context = holder.handed_down.clone().expect("the holder tells its delegation");
    let seed = procedures::RepairSeed {
        number: 77,
        project: holder.project,
        funder: tasks::Funder::Task(goal_hold::HOLDER),
        opens: (None, None),
        authority: holder.authority.clone(),
        budget: seed,
    };
    let (event, number, root) = draft(&held.forge, CONNECTOR, &held.env, &held.mine(), TIP, &context, seed, budgets)?;
    assert_eq!((number, root), (77, goal_hold::HOLDER));
    let procedures::Up::MakeApplicationDelegate { task, batch, .. } = event else { panic!("an application delegate") };
    assert_eq!(task, goal_hold::HOLDER);
    let [made] = &*batch else { panic!("one catch-up: {batch:?}") };
    Ok(made.clone())
}

fn funded(budget: u64, spent: u64, below: u64, reserved: u64) -> Held {
    let mut holder = delegating(&[tasks::AuthorityExecutor::Job(forge::MERGE_KIND)], 5, 5);
    let with_recipe = goal_hold::holder(Box::new([tasks::Parameter::Bytes {
        name: temper_engine_domain_ways::RECIPE_CHANGE,
        value: recipe("catch_up = 'after-each-landing'"),
    }]));
    holder.recipe = with_recipe.recipe;
    holder.recipes = with_recipe.recipes;
    holder.work_root = Some(goal_hold::HOLDER);
    let mut context = holder.handed_down.take().expect("delegation");
    context.numbers = tasks::Numbers { budget, spent, spent_below: below, reserved };
    holder.handed_down = Some(context);
    Held::new(holder)
}

#[test]
fn a_catch_up_reserves_the_smaller_of_the_seed_and_the_holders_available_budget() {
    for (seed, budget, spent, below, reserved, expected) in [
        (50, 200, 0, 0, 0, 50),
        (50, 200, 100, 30, 20, 50),
        (50, 200, 100, 30, 40, 30),
        (50, 200, 200, 0, 0, 0),
        (50, 100, 150, 0, 0, 0),
    ] {
        let held = funded(budget, spent, below, reserved);
        let made = draft_of(&held, seed, Budgets::Off).expect("a catch-up is drafted with budgets off");
        assert_eq!(made.numbers.budget, expected, "seed {seed} of {budget} less {spent}, {below} and {reserved}");
        assert_eq!(made.authority.budget.spend, expected);
        assert_eq!(made.funder, tasks::Funder::Task(goal_hold::HOLDER));
    }
}

#[test]
fn a_catch_up_with_no_budget_left_is_refused_funding_only_with_budgets_on() {
    let held = funded(100, 100, 0, 0);
    assert_eq!(draft_of(&held, 50, Budgets::On).err(), Some(b"Funding".as_slice()));
    draft_of(&held, 50, Budgets::Off).expect("drafted with budgets off");
}

#[test]
fn a_catch_up_names_its_holder_base_and_tip_in_its_words() {
    let goal = funded(200, 0, 0, 0);
    let made = draft_of(&goal, 50, Budgets::Off).expect("goal catch-up");
    assert_eq!(made.spec.words.as_ref(), b"Catch goal 10 up from main at 030303030303.");
    let mut milestone = funded(200, 0, 0, 0);
    let mut context = milestone.holder();
    context.executor = tasks::Executor::Procedure { connector: core::RECURRING, code: core::GATHERING };
    milestone.retake(context);
    let made = draft_of(&milestone, 50, Budgets::Off).expect("milestone catch-up");
    assert_eq!(made.spec.words.as_ref(), b"Catch milestone 10 up from main at 030303030303.");
}
