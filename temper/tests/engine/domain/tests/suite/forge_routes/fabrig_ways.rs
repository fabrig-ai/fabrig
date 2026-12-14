//! Fabrig's own home method (temper/docs/design/domain/ways/README.md, 2).
use super::{World, forge_top, live_task, request_cancel, tasks, ways, work};
use temper_client_protocol_wire::v1 as w;
use temper_protocol_reaches::{Act, Class, Classes, Item, PathSet, Subject};

const HOME_PATHS: [&str; 9] = [
    ".temper/ways.toml",
    ".temper/ways/goal.toml",
    ".temper/ways/milestone.toml",
    ".temper/ways/change.toml",
    ".temper/ways/land.toml",
    ".temper/charters/chat.md",
    ".temper/charters/goal.md",
    ".temper/charters/implementer.md",
    ".temper/charters/reviewer.md",
];
const PROJECT: u32 = 1;
const BUDGET: u64 = 10_000;

fn start(world: &mut World, key: u8, request: w::StartWork, expected_way: &[u8]) -> u64 {
    let answer = ways::application(world, key, w::Request::StartWork(request));
    let forge_top::WorkOutcome::Started { task, way, .. } = answer else { panic!("start: {answer:?}") };
    assert_eq!(way.as_ref(), expected_way);
    task
}

fn home_files() -> [(&'static [u8], Vec<u8>); HOME_PATHS.len()] {
    let root = skein_scratch::paths::workspace();
    HOME_PATHS.map(|path| {
        let bytes = std::fs::read(root.join(path)).unwrap_or_else(|why| panic!("read {path}: {why}"));
        if path.starts_with(".temper/charters/") {
            // temper/docs/design/draft/waits-and-proofs.md, 11.
            let words = String::from_utf8_lossy(&bytes).to_ascii_lowercase();
            for retired in ["subscri", "timer"] {
                assert!(!words.contains(retired), "{path} still names {retired}");
            }
        }
        (path.as_bytes(), bytes)
    })
}

fn adopt_home(home: &[(&[u8], Vec<u8>); HOME_PATHS.len()]) -> World {
    const HOME_FILE_BYTES: u32 = 64 * 1024;
    let files = home.each_ref().map(|(path, bytes)| (*path, bytes.as_slice()));
    let mut world = work::unadopted();
    world.fake_env.limits.limits.content_bytes = HOME_FILE_BYTES;
    let world = work::method_world(world, &files);
    let home = world.root.project_temper_revision(PROJECT).expect("fabrig's home revision");
    assert!(home.method && home.refused.is_none(), "fabrig's method was not accepted: {:?}", home.refused);
    world
}

#[test]
fn fabrigs_home_without_written_reaches_keeps_the_stock_items_and_budgets_set() {
    let mut home = home_files();
    let (_, ways) = home.iter_mut().find(|(path, _)| *path == b".temper/ways.toml").expect("fabrig's ways.toml");
    let mut in_reaches = false;
    *ways = std::str::from_utf8(ways)
        .expect("fabrig's ways.toml is UTF-8")
        .split_inclusive('\n')
        .filter(|line| {
            let heading = line.trim_start();
            if heading.starts_with('[') {
                in_reaches = matches!(heading.trim_end(), "[defaults.reaches]" | "[[defaults.reaches.narrow]]");
            }
            !in_reaches
        })
        .collect::<String>()
        .into_bytes();
    let mut world = adopt_home(&home);
    let classes = world.root.forge().project_classes(PROJECT);
    let [kinds @ .., budgets] = classes.items.as_ref() else { panic!("the table includes a budgets set") };
    assert_eq!(kinds, Classes::stock().items.as_ref(), "items 1 to 10 come from stock");
    assert_eq!(kinds.len(), 10);
    assert_eq!(classes.acting(Act::Repair), 8);
    assert_eq!(*budgets, Item { subject: Subject::Set(1), words: Box::default(), class: Class::Ask, act: None });
    assert_eq!(
        classes.sets.as_ref(),
        &[PathSet {
            number: 1,
            name: b"budgets".as_slice().into(),
            patterns: Box::new([b"tools/tiers/budgets.toml".as_slice().into()]),
        }]
    );
    world.close();
}

#[test]
fn fabrigs_home_ways_start_work_and_offer_chat_exits() {
    let mut world = adopt_home(&home_files());
    let goal = start(&mut world, 151, ways::start_request(BUDGET, b"Plan the examples"), b"goal");
    let row = live_task(&world, goal);
    assert_eq!((row.work, row.recipe.as_deref()), (goal, Some(b"goal".as_slice())));
    assert!(matches!(row.executor(), tasks::Executor::Agent { .. }));

    let mut request = ways::start_request(BUDGET, b"Fix the example");
    request.way = Some(b"change".as_slice().into());
    let change = start(&mut world, 152, request, b"change");
    let row = ways::until(&mut world, "the recorded change", |world| world.store.change(change));
    let policy = row.way_policy.as_ref().expect("fabrig's recorded Change policy");
    let [review] = policy.gates.as_ref() else { panic!("one named review") };
    assert_eq!(
        (review.name.as_ref(), review.defaults, review.blocking, review.max_verdicts),
        (b"review".as_slice(), false, true, None)
    );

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
