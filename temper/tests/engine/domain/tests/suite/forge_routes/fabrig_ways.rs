//! Fabrig's own home method (temper/docs/design/domain/ways/README.md, 2).
use super::{World, forge_top, live_task, request_cancel, tasks, ways, work};
use temper_client_protocol_wire::v1 as w;

// Read the repository's files at compile time, rather than copying the method into a fixture.
const HOME: &[(&[u8], &[u8])] = &[
    (b".temper/ways.toml", include_bytes!("../../../../../../../.temper/ways.toml")),
    (b".temper/ways/goal.toml", include_bytes!("../../../../../../../.temper/ways/goal.toml")),
    (b".temper/ways/milestone.toml", include_bytes!("../../../../../../../.temper/ways/milestone.toml")),
    (b".temper/ways/change.toml", include_bytes!("../../../../../../../.temper/ways/change.toml")),
    (b".temper/ways/land.toml", include_bytes!("../../../../../../../.temper/ways/land.toml")),
    (b".temper/charters/chat.md", include_bytes!("../../../../../../../.temper/charters/chat.md")),
    (b".temper/charters/goal.md", include_bytes!("../../../../../../../.temper/charters/goal.md")),
    (b".temper/charters/implementer.md", include_bytes!("../../../../../../../.temper/charters/implementer.md")),
    (b".temper/charters/reviewer.md", include_bytes!("../../../../../../../.temper/charters/reviewer.md")),
];
const PROJECT: u32 = 1;
const BUDGET: u64 = 10_000;

fn start(world: &mut World, key: u8, request: w::StartWork, expected_way: &[u8]) -> u64 {
    let answer = ways::application(world, key, w::Request::StartWork(request));
    let forge_top::WorkOutcome::Started { task, way, .. } = answer else { panic!("start: {answer:?}") };
    assert_eq!(way.as_ref(), expected_way);
    task
}

#[test]
fn fabrigs_home_ways_start_work_and_offer_chat_exits() {
    const HOME_FILE_BYTES: u32 = 64 * 1024;
    let mut world = work::unadopted();
    world.fake_env.limits.limits.content_bytes = HOME_FILE_BYTES;
    let mut world = work::method_world(world, HOME);
    let home = world.root.project_temper_revision(PROJECT).expect("fabrig's home revision");
    assert!(home.method && home.refused.is_none(), "fabrig's method was not accepted: {:?}", home.refused);

    let goal = start(&mut world, 151, ways::start_request(BUDGET, b"Plan the examples"), b"goal");
    let row = live_task(&world, goal);
    assert_eq!((row.work, row.recipe.as_deref()), (goal, Some(b"goal".as_slice())));
    assert!(matches!(row.executor(), tasks::Executor::Agent { .. }));

    let mut request = ways::start_request(BUDGET, b"Fix the example");
    request.way = Some(b"change".as_slice().into());
    let change = start(&mut world, 152, request, b"change");
    ways::until(&mut world, "the recorded change", |world| world.store.change(change));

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
            words: b"way `land` is a landing exit, which only an accept starts".as_slice().into()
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
        [b"goal".as_slice(), b"milestone", b"change", b"land"]
    );
    // Drain the work started by this story before the restart oracle.
    for (key, task) in [(157, goal), (158, change), (159, child), (160, milestone), (161, chat)] {
        request_cancel(&mut world, task, key);
    }
    world.close();
}
