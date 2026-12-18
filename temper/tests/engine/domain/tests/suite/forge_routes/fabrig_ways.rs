//! Fabrig's home carries its own ways, charters and reaches, and adoption accepts them.
use super::{
    Duration, Key, Record, World, approval_identity, fake, forge_top, forge_world, live_task, raw, request_cancel,
    tasks, tiers, ways, work,
};
use temper_client_protocol_wire::v1 as w;
use temper_engine_domain_world::tier_runs;
use temper_protocol_reaches::{Act, Classes};

const FILES: [&str; 2] = [".temper/landing.toml", ".temper/ci.toml"];
const PROJECT: u32 = 1;
const BUDGET: u64 = 10_000;

fn start(world: &mut World, key: u8, request: w::StartWork, expected_way: &[u8]) -> u64 {
    let answer = ways::application(world, key, w::Request::StartWork(request));
    let forge_top::WorkOutcome::Started { task, way, .. } = answer else { panic!("start: {answer:?}") };
    assert_eq!(way.as_ref(), expected_way);
    task
}

type Home = Vec<(Vec<u8>, Vec<u8>)>;

/// Fabrig's real `.temper/` files, in a stable order.
fn home_files() -> Home {
    let root = skein_scratch::paths::workspace();
    let mut paths = FILES.map(String::from).to_vec();
    paths.push(".temper/ways.toml".into());
    for dir in [".temper/ways", ".temper/charters"] {
        let mut names = std::fs::read_dir(root.join(dir))
            .unwrap_or_else(|why| panic!("list {dir}: {why}"))
            .map(|entry| entry.unwrap_or_else(|why| panic!("list {dir}: {why}")).file_name())
            .collect::<Vec<_>>();
        names.sort();
        paths.extend(names.into_iter().map(|name| format!("{dir}/{}", name.to_string_lossy())));
    }
    paths
        .into_iter()
        .map(|path| {
            let bytes = std::fs::read(root.join(&path)).unwrap_or_else(|why| panic!("read {path}: {why}"));
            (path.into_bytes(), bytes)
        })
        .collect()
}

fn adopt_home(home: &Home) -> World {
    // CI judgement checks the workflow names in the fake GitHub tree.
    let workflow = b"on: workflow_dispatch\n".as_slice();
    let mut files = home.iter().map(|(path, bytes)| (path.as_slice(), bytes.as_slice())).collect::<Vec<_>>();
    files
        .extend([(b".github/workflows/gate.yml".as_slice(), workflow), (b".github/workflows/tier-main.yml", workflow)]);
    // Fabrig's home holds no chat charter, so a chat start is refused without this one.
    files.push((b".temper/charters/chat.md", b"+++\nsettings = 'chat'\n+++\nReply to the person.\n"));
    let mut world = work::unadopted();
    let workflows = [b"gate.yml".as_slice(), b"tier-main.yml"].map(|file| raw::Workflow {
        file: file.into(),
        jobs: Box::new([b"test".as_slice().into()]),
        requirements: Box::new([]),
        fails: Box::new([]),
        flaky: Box::new([]),
        report: None,
        select: None,
        latency_min: Duration::ZERO,
        latency_max: Duration::ZERO,
        silent: 0,
        passes: 1_000,
        cue: None,
    });
    // The test forge's small limits fit neither the charters nor a commit per file.
    let limits = &mut world.fake_env.limits.limits;
    limits.content_bytes = limits.content_bytes.max(32_768);
    limits.files = limits.files.max(32);
    limits.commits = limits.commits.max(64);
    world.fake_env.limits.limits.workflows = 2;
    world.fake_env.limits.limits.workflow_runs = 2;
    approval_identity::forge_with_workflows(&mut world, Box::new(workflows));
    fake::grant(&mut world.fake, b"org/repo", 2, raw::Permission::Write);
    fake::grant(&mut world.fake, b"org/repo", 7, raw::Permission::Read);
    let mut world = work::method_world(world, &files);
    let home = world.root.project_temper_revision(PROJECT).expect("fabrig's home revision");
    assert!(home.method && home.refused.is_none(), "fabrig's method was not accepted: {:?}", home.refused);
    // Adoption starts the after-landing tier's baseline. Drain it before the restart oracle.
    let key = Key::Forge(forge_top::Key::Tier { repository: forge_world::REPO, tier: b"after".as_slice().into() });
    tier_runs::until(&mut world, tier_runs::RUN_TICKS, "fabrig's after tier baseline judged", |world| {
        matches!(world.store.rows.get(&key), Some(Record::Forge { row }) if matches!(row.as_ref(),
            forge_top::Stored::Tier(tier) if tier.record.sequence == 1 && tier.posting.is_none()))
    });
    tiers::sign_in(&mut world);
    world
}

#[test]
fn fabrigs_own_ways_keep_the_stock_reaches_and_no_sets() {
    let mut world = adopt_home(&home_files());
    let classes = world.root.forge().project_classes(PROJECT);
    assert_eq!(classes.items, Classes::stock().items);
    assert_eq!(classes.items.len(), 10);
    assert_eq!(classes.acting(Act::Repair), 8);
    assert!(classes.sets.is_empty());
    world.close();
}

#[test]
fn fabrigs_own_ways_offer_land_change_goal_and_milestone() {
    let mut world = adopt_home(&home_files());
    let change = start(&mut world, 151, ways::start_request(BUDGET, b"Fix the example"), b"change");
    let row = ways::until(&mut world, "the recorded change", |world| world.store.change(change));
    let policy = row.way_policy.as_ref().expect("the recorded Change policy");
    let [review] = policy.gates.as_ref() else { panic!("one named review") };
    assert_eq!(
        (review.name.as_ref(), review.defaults, review.blocking, review.max_verdicts),
        (b"review".as_slice(), false, true, Some(1))
    );

    let mut request = ways::start_request(BUDGET, b"Plan the examples");
    request.way = Some(b"goal".as_slice().into());
    let goal = start(&mut world, 152, request, b"goal");
    let row = live_task(&world, goal);
    assert_eq!((row.work, row.recipe.as_deref()), (goal, Some(b"goal".as_slice())));
    assert!(matches!(row.executor(), tasks::Executor::Agent { .. }));

    let mut request = ways::start_request(2 * BUDGET, b"Build the examples");
    request.way = Some(b"milestone".as_slice().into());
    let milestone = start(&mut world, 153, request, b"milestone");
    assert_eq!(
        live_task(&world, milestone).executor(),
        tasks::Executor::Procedure { connector: jig_domain_core::RECURRING, code: jig_domain_core::GATHERING }
    );
    let mut request = ways::start_request(BUDGET, b"Plan the first example");
    request.into = Some(milestone);
    let child = start(&mut world, 154, request, b"milestone");
    let row = live_task(&world, child);
    assert_eq!(
        (row.work, row.requester, row.recipe.as_deref()),
        (milestone, tasks::Party::Task(milestone), Some(b"goal".as_slice()))
    );

    let mut request = ways::start_request(BUDGET, b"Land the example");
    request.way = Some(b"land".as_slice().into());
    assert_eq!(
        ways::application(&mut world, 155, w::Request::StartWork(request)),
        forge_top::WorkOutcome::Refused {
            words: b"way `land` lands code you hand in: give --from BRANCH".as_slice().into()
        }
    );

    let answer = ways::application(
        &mut world,
        156,
        w::Request::StartChat(w::StartChat {
            project: PROJECT,
            words: b"Discuss the examples".as_slice().into(),
            budget: None,
            deadline: None,
            llm: None,
            after: skein_lib::List::from_boxed(Box::new([])),
        }),
    );
    let forge_top::WorkOutcome::Started { task: chat, .. } = answer else { panic!("chat start: {answer:?}") };
    ways::until(&mut world, "the chat's copy", |world| world.root.forge().copy(chat).map(|_| ()));
    let copy = world.party_copy(PROJECT, chat).expect("the chat's copy view");
    assert_eq!(
        copy.exits.iter().map(|exit| exit.name.as_ref()).collect::<Vec<_>>(),
        [b"land".as_slice(), b"change", b"goal", b"milestone"]
    );
    // Drain the work started by this story before the restart oracle.
    for (key, task) in [(157, goal), (158, change), (159, child), (160, milestone), (161, chat)] {
        request_cancel(&mut world, task, key);
    }
    world.close();
}
