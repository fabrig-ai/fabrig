//! Adversarial checks of the forge panel through the joined client world.
use jig_client_kit::harness::{ClientId, Settings, Until, World};
use skein_lib::{Duration, Token};
use temper_client_domain::forge::panel::State;
use temper_client_protocol_wire::v1 as wire;
use temper_client_world::{app::Temper, fixtures, front::Joint};
use temper_engine_domain as engine;

type ClientWorld = World<Temper, Joint>;

fn change_world() -> (ClientWorld, u64) {
    let mut front = Joint::with_change_landing(fixtures::SEED, &fixtures::domain_limits());
    fixtures::adopt_copy_ways(&mut front, &[b"build"]);
    front.engine.forge.as_mut().expect("stand").push_branch(7, b"temper/qa");
    let task = fixtures::goal_with_pushed_change(&mut front, b"temper/qa");
    let world =
        World::new(Settings { seed: fixtures::SEED, words: fixtures::decision_words(), ..Settings::default() }, front);
    (world, task)
}

fn tick(world: &mut ClientWorld) {
    let until = world.now().saturating_add(Duration::from_millis(100));
    let outcome = world.run(Until::Time(until));
    assert!(matches!(outcome.verdict, skein_world::domain::Verdict::Passed), "client world: {outcome:?}");
}

fn panel(world: &ClientWorld, client: ClientId) -> &wire::ChangePanel {
    let state = &world.root(client).person().forge().panel().as_ref().expect("task page's panel slot").state;
    let State::Shown(panel) = state else {
        panic!("design client/forge/served.md 2 promises the known change's panel, got {state:?}")
    };
    panel
}

// client/forge/served.md, 2: a change ended before its page opens keeps its last panel.
#[test]
fn late_open_landed_change_keeps_its_final_panel() {
    let (mut world, task) = change_world();
    let client = world.client(fixtures::PARTY, fixtures::inbox());
    let mut delegate = None;
    for _ in 0..100 {
        tick(&mut world);
        let front = world.front();
        delegate = front.engine.store.rows.keys().find_map(|key| {
            if let engine::Key::Core(jig_domain_core::Key::Tasks(jig_domain_tasks::Key::Live(number))) = key
                && front.hosted_attempt(*number).is_some()
                && front.engine.task(*number).is_some_and(|row| {
                    matches!(row.contract, jig_domain_tasks::Contract::Verdict { .. })
                        && row.requester == jig_domain_tasks::Party::Task(task)
                })
            {
                Some(*number)
            } else {
                None
            }
        });
        if delegate.is_some() {
            break;
        }
    }
    finish_review(
        &mut world,
        delegate.expect("blocking review task"),
        jig_domain_tasks::TaskResult::Verdict {
            raised: Box::new([]),
            code: 1,
            fields: Box::new([]),
            words: b"approved".as_slice().into(),
        },
    );
    for _ in 0..150 {
        tick(&mut world);
        if world.front().engine.task(task).is_none() {
            break;
        }
    }
    assert!(
        world.front().engine.task(task).is_none(),
        "setup: the change must end before its task page is ever opened: {:?}",
        world.front().engine.store.change(task).as_ref().map(|row| &row.change.state)
    );
    assert!(world.root(client).person().forge().panel().is_none());
    world.go(client, fixtures::task_page(task));
    for _ in 0..20 {
        tick(&mut world);
    }
    let value = panel(&world, client);
    let wire::Step::Landed(landed) = &value.step else {
        panic!(
            "design client/forge/served.md 2: a page first opened after landing must receive its final panel: {value:?}"
        );
    };
    let merge = landed.merge;
    let number = value.pull.as_ref().expect("retained pull").number;
    let stand = world.front().engine.forge.as_mut().expect("fake forge");
    let skein_forge::api::Answer::Pull(pull) = stand.read(
        skein_forge::api::Repository { forge: 1, repository: 7 },
        skein_forge::api::Read::Pull { number, ci: false },
    ) else {
        panic!("landed pull on fake forge")
    };
    assert_eq!(
        pull.merged,
        Some(merge),
        "design client/forge/served.md 2: a late-open panel must retain the forge's merge commit"
    );
    assert!(world.front().watching_change(client, task));
}

fn finish_review(world: &mut ClientWorld, task: u64, result: jig_domain_tasks::TaskResult) {
    let attempt = world.front().hosted_attempt(task).expect("review attempt");
    world.front().engine.answer(
        Token::new(7),
        task,
        attempt,
        0,
        jig_domain_tasks::End::Finished { result, cancel_delegates: false },
        engine::Parts::none(),
    );
}
