//! Drivers for activation-specific runs (`jig/docs/design/domain/tasks/messages.md`, 6 and `jig/docs/design/domain/tasks/proposals.md`).
use crate::{
    fixtures,
    world::{Setup, World},
};
use jig_domain_contract::ops;
use jig_domain_core as core;
use jig_domain_tasks as tasks;
use jig_test_domain as root;
use skein_lib::{ReplyTo, Token};

pub const M1: tasks::ModelEffort = tasks::ModelEffort { model: 0, effort: Some(0), speed: None };
pub const M2: tasks::ModelEffort = tasks::ModelEffort { model: 1, effort: Some(1), speed: None };

#[must_use]
pub fn world(seed: u64, parts: bool) -> World {
    World::new(setup(seed, parts))
}

/// The same configuration on both sides of an interrupted start.
#[must_use]
pub fn setup(seed: u64, parts: bool) -> Setup {
    let (mut configuration, mut limits) = jig_test_profile::two_charters(seed);
    let (_, plan_limits) = crate::faults::plan_fixture(seed);
    limits.engine.tasks = tasks::Limits { charters: 2, executor_kinds: 3, ..plan_limits.engine.tasks };
    limits.engine.fleet = plan_limits.engine.fleet;
    limits.engine.views = plan_limits.engine.views;
    limits.engine.call_records = plan_limits.engine.call_records;
    limits.engine.run_bytes = 1024;
    configuration.core.defaults.rules.maximum_run_spend = 10;
    configuration.core.defaults.rules.ceiling.delegation.tasks = 4;
    configuration.core.defaults.rules.ceiling.delegation.depth = 3;
    let policy = &mut configuration.core.seed_projects[0].policy.policy;
    policy.ceiling.delegation.tasks = 4;
    policy.ceiling.delegation.depth = 3;
    policy.roles[0].authority.delegation.tasks = 4;
    policy.roles[0].authority.delegation.depth = 3;
    let mut charter = jig_test_profile::per_wake_charter();
    if !parts {
        charter.parts = Box::new([]);
    }
    configuration.core.defaults.charters[1] = charter;
    Setup { seed, configuration: Some(configuration), limits, ..Setup::default() }
}

#[must_use]
pub fn delegate(world: &mut World, later: bool) -> u64 {
    let caller = fixtures::run(world);
    let mut member = fixtures::member(world, tasks::Executor::Agent { charter: 2 }, b"run for its inbox");
    member.authority.budget.spend = 60;
    member.llm = Some(tasks::LlmChoice {
        account: None,
        main: Some(M1),
        subagents: Some(Box::new([])),
        later: later.then(|| tasks::LlmLater { main: Some(M2), subagents: Some(Box::new([])) }),
    });
    fixtures::delegate(world, caller, 1, member)
}

/// A delegate whose two activations take the charter's choices, not a stored LLM choice.
#[must_use]
pub fn phased_delegate(seed: u64, claude: bool, switch_provider: bool) -> (World, (u64, u64)) {
    let mut setup = setup(seed, true);
    setup.limits.engine.run_bytes = 4096;
    setup.limits.engine.tasks.retries.transient.retries = 2;
    let config = &mut setup.configuration.as_mut().expect("per-wake configuration").core;
    let opus = phase_model(b"opus", 2, b"xhigh");
    let astra = phase_model(b"astra", 1, b"xhigh");
    let sol = phase_model(b"sol", 1, b"high");
    config.settings.models = Box::new([config.settings.models[0].clone(), opus.clone(), astra.clone(), sol.clone()]);
    let policy = &mut config.defaults.charters[1].policy;
    policy.model = opus;
    policy.alternatives = Box::new([astra, sol.clone()]);
    policy.later = Some(Box::new(if switch_provider {
        core::settings::charters::CharterLater { model: sol, alternatives: Box::default(), subagents: None }
    } else {
        core::settings::charters::CharterLater {
            model: phase_model(b"opus", 2, b"high"),
            alternatives: Box::new([phase_model(b"astra", 1, b"high")]),
            subagents: None,
        }
    }));
    if !claude {
        let mut providers = config.settings.llm_providers.clone();
        providers.providers = providers.providers[..1].into();
        setup.rows = Some(jig_test_profile::fixtures::account_rows(&providers));
    }
    let mut world = World::new(setup);
    if claude {
        world.grant_account(2);
    }
    let caller = fixtures::run(&world);
    let mut member = fixtures::member(&world, tasks::Executor::Agent { charter: 2 }, b"run in two phases");
    member.authority.budget.spend = 60;
    let task = fixtures::delegate(&mut world, caller, 1, member);
    let attempt = fixtures::live_row(&world, task).attempt;
    (world, (task, attempt))
}

fn phase_model(name: &[u8], provider: u32, effort: &[u8]) -> core::Model {
    core::Model {
        provider,
        name: name.into(),
        efforts: Box::new([b"high".as_slice().into(), b"xhigh".as_slice().into()]),
        effort: Some(effort.into()),
        ..jig_test_profile::scripted_model()
    }
}

/// A delegate asks its requester through the same named action as a scripted worker.
#[must_use]
pub fn question(world: &mut World, requester: (u64, u64)) -> tasks::Word {
    let child = child(world, requester);
    question_from(world, child, requester.0)
}

#[must_use]
pub fn child(world: &mut World, requester: (u64, u64)) -> (u64, u64) {
    let mut member = fixtures::member(world, tasks::Executor::Agent { charter: 1 }, b"ask its requester");
    member.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    let child = fixtures::delegate(world, requester, 1, member);
    (child, fixtures::live_row(world, child).attempt)
}

#[must_use]
pub fn question_from(world: &mut World, child: (u64, u64), requester: u64) -> tasks::Word {
    world.send(world.run_act(
        core::CallKey { task: child.0, attempt: child.1, completion: 1, position: 0 },
        ReplyTo::new(Token::new(9200)),
        ops::Op::Message {
            task: requester,
            kind: tasks::MessageKind::Question,
            words: b"Which next?".as_slice().into(),
        },
        None,
    ));
    fixtures::live_row(world, requester)
        .inbox
        .iter()
        .find(|word| word.kind == tasks::MessageKind::Question)
        .expect("requester's question")
        .clone()
}

/// A delegate finishes with a report for its requester.
#[must_use]
pub fn result_from(world: &mut World, child: (u64, u64)) -> tasks::Word {
    let requester = fixtures::live_row(world, child.0).requester;
    let tasks::Party::Task(requester) = requester else { panic!("delegate's requester") };
    world.send(root::Event::Answer {
        channel: Token::new(7),
        task: child.0,
        attempt: child.1,
        cumulative: 0,
        end: tasks::End::Finished {
            result: tasks::TaskResult::Report { raised: Box::new([]), words: b"Delegate finished".as_slice().into() },
            cancel_delegates: false,
        },
        read: None,
        refused: Box::new([]),
    });
    fixtures::live_row(world, requester)
        .inbox
        .iter()
        .find(|word| {
            word.from == tasks::Party::Task(child.0)
                && word.kind == tasks::MessageKind::Result(tasks::ResultKind::Report { raised: Box::new([]) })
        })
        .expect("requester's result")
        .clone()
}

/// A held delegate raises a decision entry at its nearest covering requester.
#[must_use]
pub fn escalation(world: &mut World, requester: (u64, u64)) -> u64 {
    let child = child(world, requester);
    world.send(root::Event::Answer {
        channel: Token::new(7),
        task: child.0,
        attempt: child.1,
        cumulative: 0,
        end: tasks::End::Exceeded(tasks::Exceeded { bound: tasks::Bound::Reasoning, value: 2048 }),
        read: None,
        refused: Box::new([]),
    });
    child.0
}

/// Release the same held child and let its next attempt exceed its bound again.
pub fn rehold(world: &mut World, child: u64) {
    let revision = fixtures::live_row(world, child).revisions.hold;
    fixtures::ask(
        world,
        86,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Release { task: child, revision, again: None },
        ),
    );
    let attempt = fixtures::live_row(world, child).attempt;
    world.send(root::Event::Answer {
        channel: Token::new(7),
        task: child,
        attempt,
        cumulative: 0,
        end: tasks::End::Exceeded(tasks::Exceeded { bound: tasks::Bound::Reasoning, value: 2048 }),
        read: None,
        refused: Box::new([]),
    });
}

/// Park the named attempt, independently of the last child assigned to the worker.
pub fn park(world: &mut World, run: (u64, u64), read: Option<u64>) {
    world.await_timer(run.0);
    park_on_wakes(world, run, read);
}

/// Park with the task's existing wakes, without adding a timer.
pub fn park_on_wakes(world: &mut World, run: (u64, u64), read: Option<u64>) {
    world.send(root::Event::Answer {
        channel: Token::new(7),
        task: run.0,
        attempt: run.1,
        cumulative: 0,
        end: tasks::End::Parked,
        read,
        refused: Box::new([]),
    });
}

pub fn turn(world: &mut World, run: (u64, u64), read: Option<u64>) {
    world.send(root::Event::Turn {
        channel: Token::new(7),
        task: run.0,
        attempt: run.1,
        turn: 1,
        cumulative: 0,
        read,
        transcript: b"committed turn".as_slice().into(),
        opens_window: true,
        refused: Box::new([]),
    });
}
