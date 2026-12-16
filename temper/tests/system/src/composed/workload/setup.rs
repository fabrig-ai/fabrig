//! Settings and authentic party entrances for workloads (workloads.md, 5).
use super::{Goal, Party, REMOTE, World, engine, parties, scripts, tasks};
use skein_lib::{Duration, Map};
use temper_engine_domain_forge as forge;
use temper_fake_checkout::git::Remote;

pub(super) const SECOND_REPLY: u64 = 2000;

pub(super) fn party(number: u64) -> parties::Party {
    parties::Party::new(
        1,
        parties::Role::Owner,
        if number == 1 { 400 } else { SECOND_REPLY },
        Box::new([parties::Act::SignIn {
            provider: 0,
            subject: forge::user_key(1, if number == 1 { 7 } else { 8 }).subject,
        }]),
    )
}

pub(super) fn marker(change: &temper_workload::draw::Change) -> String {
    format!(".workload/{}.tests", change.name)
}

pub(super) fn config(seed: u64, park_cell: bool) -> engine::Config {
    let mut config = super::super::agreement::config(seed);
    config.landing_held = true;
    for project in &mut config.core.seed_projects {
        for role in &mut project.policy.policy.roles {
            role.period_spend = config.core.defaults.rules.period_spend / 2;
        }
    }
    for charter in &mut config.core.defaults.charters {
        if charter.number == 2 {
            charter.policy.tools.0 |= jig_domain_core::ToolFamilies::JIG.delegate.0;
            charter.policy.shell |= park_cell;
        } else if charter.number == 5 {
            charter.policy.resume = true;
        }
    }
    config.core.jobs = Box::new([temper_service_core::limits::prepare_bound()]);
    let rule = engine::LandingRule {
        sets: Box::default(),
        connector: 1,
        kind: 4,
        enforce: true,
        ci: false,
        up_to_date: false,
        pull_request: true,
        pattern: jig_domain_authority::Pattern {
            segments: Box::new([b"forge".as_slice().into()]),
            last: jig_domain_authority::Last::Open(Box::default()),
        },
        gates: Box::default(),
        approvals: Box::default(),
    };
    config.kinds_stock = engine::landing_stock(&[rule], &Map::with_capacity(0), 2, 4);
    config
}

fn checks(workload: &temper_workload::draw::Workload) -> forge::RepositoryGates {
    forge::RepositoryGates {
        repository: temper_engine_forge_world::REPO,
        gates: workload
            .goals
            .iter()
            .flat_map(|goal| &goal.changes)
            .map(|change| temper_landing_fixtures::GateCheck {
                name: change.name.replace('.', "_").into_bytes().into(),
                workflow: format!("{}.yml", change.name).into_bytes().into(),
                ignored: Box::default(),
                blocking: true,
                base: false,
                report: Some(temper_engine_domain_forge_landing::GateReport {
                    artifact: b"report".as_slice().into(),
                    format: temper_engine_domain_forge_tiers::Format::Lines,
                    fuzzy: None,
                    matched: None,
                    rest: Some(b"workload".as_slice().into()),
                }),
            })
            .collect(),
        tiers: Box::new([forge::Tier {
            name: b"after".as_slice().into(),
            workflow: b"after.yml".as_slice().into(),
            ignored: Box::default(),
            artifact: b"report".as_slice().into(),
            format: temper_engine_domain_forge_tiers::Format::Junit,
            results: None,
            follows: forge::Follows::Landing,
            span: None,
            description: Box::default(),
        }]),
    }
}

pub(super) fn limits(
    limits: &mut engine::Limits,
    planned: &[skein_world::faults::Kind],
    workload: &temper_workload::draw::Workload,
) {
    use temper_faults::bounds;

    if planned.contains(&bounds::FORGE_READ_ADMISSIONS) {
        // Two admitted reads make COMPOSED reach this table while the
        // other readers queue; the stock write table does not fill.
        limits.forge.client.pending = 2;
    }
    if planned.contains(&bounds::BRANCH_HOLDS) {
        // Six holds for a three-member train, two for a concurrent milestone
        // change, and five for the goal branch and saved-work branches.
        limits.forge.holds = 13;
    }
    if planned.contains(&bounds::LANDING_ROWS) {
        // Keep one row per milestone change and closer, one for the train,
        // and one for a held member landing after its release.
        let changes: usize = workload.goals.iter().filter(|goal| !goal.train).map(|goal| goal.changes.len()).sum();
        limits.forge.landings = u32::try_from(changes + workload.goals.len() + 1).expect("bounded landing rows");
    }
    // Activations take turns on the composed world's single Smith process.
    limits.fleet.slots = 1;
    // COMPOSED has at most 2 + 2 + 3 named changes, each with a tree-cued gate.
    limits.forge.gates = limits.forge.gates.max(7);
}

pub(super) fn producer_seeds(streams: skein_world::streams::Streams) -> skein_fake_llm_domain::api::Seeds {
    use skein_world::streams::Stream;

    skein_fake_llm_domain::api::Seeds::Parts {
        agent: streams.seed_of(Stream::Parties, "agent/model"),
        faults: streams.seed_of(Stream::Faults, "llm"),
        scheduling: streams.seed_of(Stream::Scheduling, "llm"),
    }
}

pub(super) fn forge(world: &mut World) {
    use skein_fake_forge_domain::api as f;
    let mut checks = super::super::agreement::checks();
    // Turn landings dispatch the tree-cued gates; pushes run no CI.
    checks.contexts = Box::default();
    let tree = world.forge.tree(world.forge.branch(REMOTE, b"main").expect("main"));
    let mut limits = temper_worker_checkout_world::forge::LIMITS;
    limits.workflows = 8;
    limits.contexts = 16;
    limits.workflow_runs = limits.workflow_runs.max(256);
    limits.items = limits.items.max(32);
    limits.statuses = limits.statuses.max(256);
    limits.observations = limits.observations.max(1024);
    world.forge = super::super::Forge::with_limits(world.seed, limits);
    let mut workflows: Vec<_> = world
        .workload()
        .goals
        .iter()
        .flat_map(|goal| &goal.changes)
        .map(|change| f::Workflow {
            file: format!("{}.yml", change.name).into_bytes().into(),
            jobs: Box::new([b"test".as_slice().into()]),
            requirements: Box::default(),
            fails: Box::default(),
            flaky: Box::default(),
            select: None,
            report: Some(f::Report {
                artifact: b"report".as_slice().into(),
                format: f::ReportFormat::Lines,
                deflate: false,
            }),
            latency_min: Duration::from_secs(1),
            latency_max: Duration::from_secs(1),
            silent: 0,
            passes: 1000,
            cue: Some(f::Cue::Tests { path: marker(change).into_bytes().into() }),
        })
        .collect();
    workflows.push(f::Workflow {
        file: b"after.yml".as_slice().into(),
        jobs: Box::new([b"test".as_slice().into()]),
        requirements: Box::default(),
        fails: Box::default(),
        flaky: Box::default(),
        select: None,
        report: Some(f::Report {
            artifact: b"report".as_slice().into(),
            format: f::ReportFormat::Junit,
            deflate: false,
        }),
        latency_min: Duration::from_secs(1),
        latency_max: Duration::from_secs(1),
        silent: 0,
        passes: 1000,
        cue: None,
    });
    world.forge.repository_with_workflows(REMOTE, b"main", tree, checks, workflows.into());
    world.forge.grant(REMOTE, 1, f::Permission::Admin);
    world.forge.grant(REMOTE, 7, f::Permission::Read);
    world.forge.grant(REMOTE, 8, f::Permission::Read);
}

pub(super) fn ci_file(workload: &temper_workload::draw::Workload) -> Box<[u8]> {
    temper_engine_domain_world::oracle::config::ci_file(&checks(workload))
}

pub(super) fn landing_files(world: &mut World, silent: bool) {
    let mut body = b"[[rules]]\npattern = { segments = ['branch'], last = 'exact', value = 'fixture-uncovered' }\nenforce = false\nci = false\nup_to_date = false\n[landing]\nby = 'turn'\nbatch = 3\nwait = 'landed'\n".to_vec();
    if silent {
        body.extend_from_slice(b"gate_timeout_ms = 60000\n");
    }
    let checks = checks(world.workload());
    let file = ci_file(world.workload());
    for workflow in checks.gates.iter().map(|gate| &gate.workflow).chain(checks.tiers.iter().map(|tier| &tier.workflow))
    {
        let path = skein_lib::bytes::concat(&[b".forgejo/workflows/", workflow]);
        world.forge.advance(REMOTE, b"main", &path, b"on: workflow_dispatch\n");
    }
    world.forge.advance(REMOTE, b"main", b".temper/landing.toml", &body);
    world.forge.advance(REMOTE, b"main", b".temper/ci.toml", &file);
}

pub(super) fn ways(world: &mut World) {
    use super::super::work_start as ways;
    use temper_engine_domain_world::starting::words_documents_way;
    let milestone = words_documents_way(b"milestone");
    let train = words_documents_way(b"goal")
        .replace("into = \"parent\"", "into = \"base\"")
        .replace("producer = \"build\"", "producer = \"build\"\ngates = []");
    ways::project_ways(
        world,
        b"offer = ['train', 'milestone']\n[defaults]\ncombine = { other = 'merge' }\n",
        &[("train", &train), ("milestone", &milestone)],
    );
}

pub(super) fn goal(world: &World, goal: &Goal, milestone: Option<u64>) -> engine::Application {
    let words = format!("{} Implement this workload goal.", scripts::goal_cue(goal));
    let budget = 300 + 32 * 2 * u64::from(super::super::stretches::ROUNDS);
    let engine::Application::StartWork(mut call) = super::super::work_start::work(b"train", words.as_bytes(), budget)
    else {
        unreachable!()
    };
    if !goal.train {
        call.way = None;
        call.into = Some(milestone.expect("gathered goal's milestone"));
        call.after =
            goal.after.iter().map(|name| world.workload_names().task(name).expect("earlier milestone goal")).collect();
    }
    call.values.llm = Some(tasks::LlmChoice {
        account: Some(account(goal.party)),
        main: Some(tasks::ModelEffort { model: 0, effort: None, speed: None }),
        subagents: Some(Box::default()),
        later: None,
    });
    engine::Application::StartWork(call)
}

pub(super) fn account(party: Party) -> u32 {
    match party {
        Party::First => super::super::accounts::FIRST_ACCOUNT,
        Party::Second => super::super::accounts::OTHER_ACCOUNT,
    }
}

pub(super) fn tier_green(world: &World) -> bool {
    let key =
        Key::Forge(forge::Key::Tier { repository: temper_engine_forge_world::REPO, tier: b"after".as_slice().into() });
    let Some(engine::Record::Forge { row }) = world.store.rows.get(&key) else { return false };
    let forge::Stored::Tier(row) = row.as_ref() else { unreachable!() };
    row.record.run.is_none()
        && row.record.sequence > 0
        && matches!(&row.record.failing, temper_engine_domain_forge_tiers::Failures::Tests(tests) if tests.is_empty())
        && row.record.judged.as_ref().map(|judged| judged.tip)
            == world.forge.branch(REMOTE, b"main").map(temper_engine_forge_world::translate::commit)
}
use super::Key;
