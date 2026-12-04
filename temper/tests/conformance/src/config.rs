//! Tiny forge policies and limits, copied from immutable per-process inputs.
use jig_conformance::scenarios::Scenario;
use jig_domain_authority as authority;
use skein_lib::{Duration, Queue};
use temper_engine_domain as engine;
use temper_engine_domain_world::walking;

struct Root {
    seed: u64,
    scenario: Option<Scenario>,
    story: Option<super::stories::Story>,
    config: engine::Config,
    limits: engine::Limits,
}
thread_local! {
    static ROOTS: std::cell::RefCell<Vec<Root>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub fn root(
    seed: u64,
    scenario: Option<Scenario>,
    story: Option<super::stories::Story>,
) -> (engine::Config, engine::Limits) {
    ROOTS.with_borrow_mut(|roots| {
        let index = roots.iter().position(|root| root.seed == seed && root.scenario == scenario && root.story == story);
        let root = if let Some(index) = index {
            &roots[index]
        } else {
            let (config, limits) = build(seed, scenario, story);
            // The domain world's copy excludes resumed in-process activations;
            // these remote-worker fixtures configure none.
            assert!(config.core.kept_starts.is_empty());
            roots.push(Root { seed, scenario, story, config, limits });
            roots.last().expect("inserted root inputs")
        };
        (temper_engine_domain_world::oracle::config::copy(&root.config), root.limits)
    })
}

// Writes for the compact native stories and merge scenarios.
const STORY_WRITES: u32 = 4_505;
// Writes for the full conformance scenarios, including three-slot compound runs.
const SCENARIO_WRITES: u32 = 13_122;
// Deliveries for the compact native stories and merge scenarios.
const STORY_DELIVERIES: u32 = 32;
// Deliveries for the full conformance scenarios, including three-slot compound runs.
const SCENARIO_DELIVERIES: u32 = 76;

#[expect(clippy::too_many_lines, reason = "the fixture specifies its policy and child bounds together")]
fn build(
    seed: u64,
    scenario: Option<jig_conformance::scenarios::Scenario>,
    story: Option<super::stories::Story>,
) -> (engine::Config, engine::Limits) {
    let mut limits = walking::limits();
    limits.people.people = 4;
    if scenario == Some(Scenario::Compound) {
        limits.people.operations = 3;
    }
    limits.people.amendment_bytes = 2048;
    limits.people.holdings = 4;
    limits.authority.requirements = 8;
    limits.authority.facts = 8;
    if matches!(story, Some(super::stories::Story::ReviewedChange | super::stories::Story::RepairCi)) {
        limits.authority.roles = 3;
    }
    limits.brief.gather = Duration::from_secs(5);
    limits.brief.read_bytes = 512;
    limits.brief.budgets.pull = 384;
    limits.brief.budgets.ci = 384;
    limits.brief.budgets.task = 2048;
    limits.brief.brief_bytes = 4096;
    limits.tasks.tasks = 16;
    limits.tasks.project_tasks = 16;
    limits.tasks.delegates = 4;
    limits.tasks.tree_tasks = 16;
    limits.tasks.depth = 3;
    limits.tasks.parameters = 8;
    limits.tasks.spec_bytes = 4096;
    limits.tasks.executor_kinds = 2;
    limits.documents.executors = limits.tasks.executor_kinds;
    limits.tasks.authority_grants = 10;
    limits.documents.grants = limits.tasks.authority_grants;
    limits.journal.run_bytes = 8192;
    limits.tasks.authority_segments = 9;
    limits.tasks.authority_bytes = 512;
    limits.tasks.contract_choices = 2;
    limits.tasks.inbox_messages = 8;
    limits.tasks.inbox_bytes = 1024;
    limits.authority.executors = 2;
    limits.authority.batch = 2;
    limits.authority.grants = 10;
    limits.authority.segments = 8;
    limits.authority.segment_bytes = 64;
    limits.authority.writes = 2;

    limits.journal.result_bytes = 4096;
    limits.journal.transcript_bytes = 32_768;
    let slots = if matches!(
        scenario,
        Some(Scenario::Compound | Scenario::ConversationEndsWhileRead | Scenario::QueryWatchedWhileTasksEnd)
    ) {
        3
    } else {
        2
    };
    limits.fleet.slots = slots;
    limits.fleet.workstreams = slots;
    limits.notes.scopes = 3 + limits.authority.grants;
    limits.tasks.funders = 16;
    limits.tasks.batch = 4;
    limits.call_records = 16;
    limits.forge.named_calls = 16;
    limits.fleet.calls = 8;
    limits.fleet.attempts = 16;
    limits.fleet.turns = 16;
    limits.people.requests = 32;
    limits.loads.rows = 32;
    limits.loads.reply_bytes = 65_536;
    limits.loads.bytes = 65_536;
    limits.forge.client.lifetime = Duration::from_secs(1);
    limits.forge.queue_window = Duration::from_secs(1);
    limits.journal.writes = 8192;
    limits.journal.deliveries = 512;
    limits.journal.held = 4096;

    // Native stories and merge scenarios use at most four tasks and two runs. Keep
    // the bound small without shortening their every-commit sweeps.
    let compact = story.is_some() || matches!(scenario, Some(Scenario::ChangedJudge | Scenario::OtherHand));
    if compact {
        limits.tasks.tasks = 5;
        limits.tasks.project_tasks = 5;
        limits.tasks.tree_tasks = 16;
        limits.tasks.delegates = 4;
        limits.tasks.funders = 8;
        limits.tasks.batch = 2;
        limits.call_records = 8;
        limits.fleet.attempts = 4;
        limits.fleet.turns = 4;
        limits.people.requests = 16;
        limits.journal.writes = 4096;
        limits.journal.deliveries = 256;
        limits.journal.held = 1024;
    }

    // The demo's end may select every live task; engine::valid checks coverage.
    limits.forge.tasks = limits.tasks.tasks;

    // Core valid checks the inbox census and waiting-entry capacities.
    limits.people.inbox_tasks = limits.tasks.tasks * 2;
    limits.people.inbox_recipients = limits.tasks.inbox_messages * 2 + limits.authority.roles + 4;

    limits.journal.deliveries = if compact { STORY_DELIVERIES } else { SCENARIO_DELIVERIES };
    // Admission reserves three cohorts before routing; retain three more
    // for already committed callbacks while the next cohort runs.
    limits.journal.held = limits.journal.deliveries * 6;

    // Each scenario keeps room for one complete decision's writes.
    limits.journal.writes = if compact { STORY_WRITES } else { SCENARIO_WRITES };

    let mut config = walking::config(seed);
    config.core.defaults.charters[0].name = Some(b"story-agent".as_slice().into());
    if super::work_caller(scenario, story) {
        if story == Some(super::stories::Story::GoalIssue) {
            limits.tasks.charters = 2;
            let agent = config.core.defaults.charters[0].clone();
            let mut reviewer = agent.clone();
            reviewer.number = 4;
            reviewer.name = Some(b"reviewer".as_slice().into());
            config.core.defaults.charters = Box::new([agent, reviewer]);
        }
        let mut templates = config.core.defaults.templates.into_vec();
        let mut milestone = templates[1].clone();
        milestone.number = 8;
        milestone.shown = b"milestone".as_slice().into();
        milestone.label = 4;
        templates.push(milestone);
        config.core.defaults.templates = templates.into_boxed_slice();
    }
    let pattern = authority::Pattern {
        segments: Box::new([b"forge".as_slice().into(), b"forge.example".as_slice().into(), b"org".as_slice().into()]),
        last: authority::Last::Open(b"repo".as_slice().into()),
    };
    // Every chat uses its real owned push workspace. Only the producer stories
    // need pull/merge grants; shared stories do not project issues.
    let kinds: &[u16] = if let Some(story) = story {
        match story {
            super::stories::Story::ReviewedChange
            | super::stories::Story::RepairCi
            | super::stories::Story::OtherHand
            | super::stories::Story::LostMerge => &[1, 2, 3, 4, 15],
            super::stories::Story::GoalIssue => &[1, 2, 7, 8, 9, 13, 15],
            super::stories::Story::PersonWords => &[1, 2, 15],
            super::stories::Story::IssueCreation => &[1, 2, 8, 15],
        }
    } else {
        match scenario {
            Some(Scenario::LateCopy | Scenario::UncertainRestarts | Scenario::NarrowingPolicy) => &[1, 2, 6, 15],
            Some(Scenario::OtherHand | Scenario::ChangedJudge) => &[1, 2, 3, 4, 15],
            Some(
                Scenario::StandingTask
                | Scenario::RunBudget
                | Scenario::RacingDecisions
                | Scenario::Compound
                | Scenario::Grace
                | Scenario::ConversationEndsWhileRead
                | Scenario::QueryWatchedWhileTasksEnd,
            ) => &[1, 2, 15],
            Some(Scenario::ShrinkingPool) => panic!("forge has no pooled holds"),
            None => &[1, 8, 13, 2, 3, 4, 6, 15],
        }
    };
    let grants: Box<[authority::Grant]> =
        kinds.iter().map(|&kind| authority::Grant { connector: 0, kind, pattern: pattern.clone() }).collect();
    let mut rules = config.core.defaults.rules.clone();
    // Reserve room in the chat's 100-unit allotment for its 20-unit delegate.
    rules.maximum_run_spend = 60;
    rules.ceiling.tools = authority::Tools(1023);
    let mut ceiling = grants.to_vec();
    if scenario.is_none() && story.is_none() {
        ceiling.push(authority::Grant { connector: 0, kind: 7, pattern });
    }
    rules.ceiling.grants = ceiling.into_boxed_slice();
    rules.ceiling.delegation.kinds = Box::new([authority::Executor::Charter(1), authority::Executor::Procedure(2)]);
    rules.ceiling.delegation.tasks = 12;
    rules.ceiling.delegation.depth = 3;
    if story == Some(super::stories::Story::GoalIssue) {
        limits.authority.executors = 3;
        limits.tasks.executor_kinds = 3;
        limits.documents.executors = 3;
        rules.ceiling.delegation.kinds = Box::new([
            authority::Executor::Charter(1),
            authority::Executor::Procedure(2),
            authority::Executor::Procedure(6),
        ]);
    }
    let mut policy = config.core.seed_projects[0].policy.policy.clone();
    policy.ceiling.tools = rules.ceiling.tools;
    policy.ceiling.grants.clone_from(&rules.ceiling.grants);
    policy.ceiling.delegation = rules.ceiling.delegation.clone();
    policy.projections = if (scenario.is_none() && story.is_none()) || story == Some(super::stories::Story::GoalIssue) {
        rules.ceiling.grants.clone()
    } else {
        Box::new([])
    };
    policy.roles[0].authority.tools = rules.ceiling.tools;
    policy.roles[0].authority.grants.clone_from(&grants);
    policy.roles[0].authority.delegation = rules.ceiling.delegation.clone();
    // A chat takes its role's spend from the person's pool:
    // keep its 100-unit allotment, leaving the pool room for goals and chats.
    policy.roles[0].authority.budget.spend = 100;
    if matches!(story, Some(super::stories::Story::ReviewedChange | super::stories::Story::RepairCi)) {
        let mut maintainer = policy.roles[0].clone();
        maintainer.number = 1;
        let mut member = policy.roles[0].clone();
        member.number = 2;
        policy.roles = Box::new([policy.roles[0].clone(), maintainer, member]);
    }
    let mut domain = authority::Domain::new(rules, limits.authority).expect("policy limits");
    let mut facts = Queue::uncapped();
    authority::step(&mut domain, authority::Event::Policy { project: 1, policy }, &mut facts);
    assert_eq!(facts.pop(), Some(authority::PolicyFact::Added { project: 1 }));
    // A chat's authority is its role's, one level shallower.
    config.core.seed_projects[0].policy.policy = domain.policy(1).expect("configured seed policy").clone();
    config.core.defaults.rules = domain.rules().clone();
    let landing: Box<[engine::LandingRule]> = Box::new([engine::LandingRule {
        sets: Box::new([]),
        connector: 0,
        kind: 4,
        enforce: true,
        pattern: authority::Pattern {
            segments: Box::new([
                b"forge".as_slice().into(),
                b"forge.example".as_slice().into(),
                b"org".as_slice().into(),
                b"repo".as_slice().into(),
                b"branch".as_slice().into(),
            ]),
            last: authority::Last::Exact(b"main".as_slice().into()),
        },
        ci: true,
        up_to_date: true,
        gates: Box::new([]),
        approvals: if matches!(story, Some(super::stories::Story::ReviewedChange | super::stories::Story::RepairCi)) {
            Box::new([engine::Approval { role: 2, people: 1, freshness: engine::Freshness::Exact }])
        } else {
            Box::new([])
        },
    }]);
    let mut projects = skein_lib::Map::with_capacity(1);
    projects.insert(1, landing.clone()).expect("one project landing rule");
    config.kinds_stock = engine::landing_stock(&landing, &projects, 1, 4);
    for worker in &mut config.core.defaults.workers {
        worker.places = limits.fleet.slots;
    }
    (config, limits)
}
