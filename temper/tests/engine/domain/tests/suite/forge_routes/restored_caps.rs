//! Restored kind 4 rows stay empty; an owner sets the live caps in kind 22.
use super::{Key, Record, StoryLimits, Until, World, engine, forge_top, stock, work};
use forge_top::settings::Value;
use jig_domain_core::{settings::Override, test_access};
use temper_engine_domain_world::{forge_routes::box_limits, kinds, starting};
use work::copies::{chat_request, first_turn, host_stock, reply};

fn assert_kept(world: &World, values: &[(u32, u32, Value)]) {
    for (kind, scope, value) in values {
        use forge_top::settings::{Edit, SettingKey, SettingRow, SettingSlot, SizedValue};
        let key = SettingKey { kind: *kind, scope: *scope, number: 1, slot: SettingSlot::Change };
        let expected = SizedValue { size: temper_engine_smith::kinds::size(value), value: value.clone() };
        let stored = forge_top::Stored::Setting(SettingRow { key, edit: Edit::Set(expected.clone()) });
        assert_eq!(
            world.store.rows.get(&Key::Forge(forge_top::Key::Setting(key))),
            Some(&Record::Forge { row: Box::new(stored) }),
            "kept kind {kind}, scope {scope}"
        );
        assert_eq!(world.root.forge().setting(*kind, *scope, 1), (*kind == 22).then_some(&expected));
    }
}

#[test]
fn a_store_with_project_caps_opens_unchanged_and_takes_the_deployment_limits_live() {
    let identity = forge_top::user_key(1, 7_u64);
    let configured = World::configured_stock_limits_with(
        &starting::stock_defaults(),
        &stock::box_model(),
        &box_limits(),
        StoryLimits { forge_branches: Some(8), ..StoryLimits::default() },
    )
    .with_second_project()
    .with_forge_entries(7)
    .with_settings_owner(&identity);
    let mut world = starting::adopted(configured);
    let party =
        test_access::core(world.root.test_engine()).people.role_for_identity(identity, 0).expect("settings owner").0;
    let existing = Override {
        name: b"forge.entries".as_slice().into(),
        value: 7,
        reason: b"bound queued writes".as_slice().into(),
    };
    let stored = [(4, 1, Value::Landing), (4, 2, Value::Landing), (22, 0, Value::Limits(Box::new([existing.clone()])))];
    let before = kinds::seed_application_changes(&mut world, party, &stored);
    world.restart_same();
    world.until(Until::Ready);
    // A settings::Up::Unfit would stop this start before it could open.
    assert!(world.root.ready());
    assert!(world.root.start_stop().is_none());
    assert_eq!(kinds::revision(&world.store.rows), before, "no release revision");
    assert_kept(&world, &stored);
    assert!(world.limit_settings.is_empty(), "the start keeps the existing override without a change");
    world.renew_sign_in();
    host_stock(&mut world);

    let (first, _, _) = starting::started(starting::begin_chat(&mut world, 100, chat_request()), b"chat");
    let run = first_turn(&mut world, first);
    assert!(!run.workspace.repositories.is_empty());
    assert_eq!(run.workspace.hook_timeout_max_seconds, 3_600);
    reply(&mut world, &run, engine::Parts::none());
    for key in 101..=115 {
        let mut waiting = chat_request();
        waiting.after = Box::new([first]);
        starting::started(starting::begin_chat(&mut world, key, waiting), b"chat");
    }
    starting::refused(
        starting::begin_chat(&mut world, 116, chat_request()),
        "you have 16 live copies in project 1, at most 16 (forge.live_copies_per_person): tasks ",
    );
    assert_eq!(world.root.forge().copy_holders(1, world.env.limits.forge.name_bytes).len(), 16);

    let values = [
        existing,
        Override {
            name: b"forge.hook_timeout_max_ms".as_slice().into(),
            value: 7_200_000,
            reason: b"carry the hook ceiling".as_slice().into(),
        },
        Override {
            name: b"forge.live_copies_per_person".as_slice().into(),
            value: 32,
            reason: b"carry the copy cap".as_slice().into(),
        },
    ];
    kinds::commit_limits(&mut world, 117, &values);
    world.env.limits.forge.hook_timeout_max_ms = 7_200_000;
    world.env.limits.forge.live_copies_per_person = 32;
    world.send(engine::Event::LimitsRaised);
    let (next, _, _) = starting::started(starting::begin_chat(&mut world, 118, chat_request()), b"chat");
    let run = first_turn(&mut world, next);
    assert!(!run.workspace.repositories.is_empty());
    assert_eq!(run.workspace.hook_timeout_max_seconds, 7_200);
    reply(&mut world, &run, engine::Parts::none());
    assert_eq!(world.root.forge().copy_holders(1, world.env.limits.forge.name_bytes).len(), 17);
    assert_kept(&world, &stored[..2]);
    world.close();
}
