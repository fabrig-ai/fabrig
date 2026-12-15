//! Application defaults join the start's revision and project deletion (jig/docs/design/domain/engine/settings-application.md, 1, and jig/docs/design/domain/engine/settings-proposals.md, 1, and jig/docs/design/domain/engine/settings-store.md, 1).
use crate::engine::{Peer, Request};
use crate::settings::{self as s, Kind, KindScope, application as app};
use crate::start::{Action, ApplicationWhy, Failure, Phase};
use crate::tests::new_core;
use crate::tests::*;
use jig_domain_contract as contract;

fn kind(number: u32, connector: u16, scope: KindScope) -> Kind {
    Kind { number, connector, scope, value_bytes: 8, per_scope: 2, charters: 1 }
}
fn configuration() -> Config {
    Config { kinds: Box::new([kind(1, 2, KindScope::Deployment)]), ..config(41) }
}
fn environment() -> Env<Limits> {
    Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits() }
}
fn setting(kind: u32, scope: u32, number: u32) -> s::Setting {
    s::Setting::Application { kind, scope, number }
}
fn default(size: u32, differs: bool) -> connector::DefaultState {
    connector::DefaultState { kind: 1, scope: 0, number: 1, size, charters: Box::new([1]), differs }
}
fn answer(core: &mut Core, env: &Env<Limits>, connector: u16, defaults: Box<[connector::DefaultState]>) {
    assert!(
        connector_step(
            core,
            env,
            connector,
            contract::Up::Settings(contract::settings::Up::Defaults { defaults, dropped: Box::new([]) }),
        )
        .is_empty()
    );
}

/// The scripted root supplies defaults before completing that connector's restore.
fn complete(
    core: &mut Core,
    env: &Env<Limits>,
    action: Action,
    defaults: Box<[connector::DefaultState]>,
) -> Box<[Output]> {
    complete_with_dropped(core, env, action, defaults, Box::new([]))
}
fn complete_with_dropped(
    core: &mut Core,
    env: &Env<Limits>,
    mut action: Action,
    defaults: Box<[connector::DefaultState]>,
    dropped: Box<[connector::DroppedDefault]>,
) -> Box<[Output]> {
    let mut defaults = Some(defaults);
    let mut dropped = Some(dropped);
    let mut out = Queue::uncapped();
    for _ in 0_u32..64 {
        action = match action {
            Action::Step(Phase::RestoreConnector { connector: 2 }) => {
                assert!(
                    connector_step(
                        core,
                        env,
                        2,
                        contract::Up::Settings(contract::settings::Up::Defaults {
                            defaults: defaults.take().unwrap(),
                            dropped: dropped.take().unwrap()
                        }),
                    )
                    .is_empty()
                );
                core.start_done(env, Phase::RestoreConnector { connector: 2 }, &mut out)
            }
            Action::Step(Phase::Sweep) => core.start_sweep(env, crate::start::SweepInput::Finished, &mut out),
            Action::Step(phase) => core.start_done(env, phase, &mut out),
            Action::Commit(token) => core.start_resume(env, token, &mut out),
            Action::Idle => {
                assert!(core.start_opened());
                assert!(defaults.is_none());
                let mut requests = List::with_capacity(out.len());
                while let Some(request) = out.pop() {
                    requests.push(request).unwrap();
                }
                return requests.into_boxed();
            }
            Action::Refused(why) => panic!("scripted start refused: {why:?}"),
        };
    }
    panic!("bounded start");
}
fn first() -> (Core, Env<Limits>, Box<[Output]>) {
    first_with_defaults(Box::new([default(3, true)]))
}
fn first_with_defaults(defaults: Box<[connector::DefaultState]>) -> (Core, Env<Limits>, Box<[Output]>) {
    let env = environment();
    let mut core = new_core(configuration(), &env.limits).unwrap();
    let action = core.start_begin(false, env.wall);
    let out = complete(&mut core, &env, action, defaults);
    (core, env, out)
}
fn snapshot(core: &mut Core, out: &[Output]) -> Map<Key, Record> {
    let mut rows = Map::with_capacity(128);
    for request in out {
        if let Output::Port(Request::Write(Write::Save(record))) = request {
            rows.insert(record.key(), record.clone()).unwrap();
        }
    }
    let header = Record::Core(CoreRecord::Deployment(core.counters.next_commit()));
    rows.insert(header.key(), header).unwrap();
    rows
}
fn restart(configured: Config, env: &Env<Limits>, rows: &Map<Key, Record>) -> Core {
    let mut core = new_core(configured, &env.limits).unwrap();
    let _begun = core.start_begin(false, env.wall);
    for range in RestoreRange::LIVE {
        for (key, record) in rows {
            if range.admits(key) {
                assert_ne!(core.restore(env, record.clone()), Restore::Refused);
            }
        }
    }
    core
}
fn saved(out: &[Output]) -> Box<[(u16, Option<u64>)]> {
    let mut saves = List::with_capacity(4);
    for request in out {
        if let Output::Port(Request::Ask(
            contract::Connector(connector),
            contract::Ask::Settings(contract::settings::Ask::SaveDefaults { revision }),
        )) = request
        {
            saves.push((*connector, *revision)).unwrap();
        }
    }
    saves.into_boxed()
}
fn revisions(out: &[Output]) -> Box<[s::Revision]> {
    let mut revisions = List::with_capacity(4);
    for request in out {
        if let Output::Port(Request::Write(Write::Save(Record::Core(CoreRecord::Settings(s::Record::Revision {
            history: false,
            revision,
        }))))) = request
        {
            revisions.push(revision.clone()).unwrap();
        }
    }
    revisions.into_boxed()
}

#[test]
fn first_start_sizes_the_default_in_revision_one_and_saves_it_once() {
    let (core, _, out) = first();
    assert_eq!(
        core.settings.current().applications.get(&setting(1, 0, 1)),
        Some(&app::State { follows: app::Follows::Default, size: 3, charters: Box::new([1]) })
    );
    let revisions = revisions(&out);
    assert_eq!(revisions.len(), 1);
    assert_eq!(revisions[0].head.number, 1);
    assert_eq!(revisions[0].head.by, s::Decider::FirstStart);
    assert_eq!(
        revisions[0].applications.as_ref(),
        &[app::RevisionRecorded {
            kind: 1,
            scope: 0,
            number: 1,
            edit: app::SizedEdit::Set { size: 3 },
            replaced: app::Replaced::Default
        }]
    );
    assert_eq!(saved(&out).as_ref(), &[(2, Some(1))]);
    let facts = super::application::committed_facts(&out, 2, 1);
    assert_eq!(
        facts.applications.as_ref(),
        &[contract::settings::Application { kind: 1, scope: 0, number: 1, follows: app::Follows::Default }]
    );
}

#[test]
fn restart_without_a_default_difference_keeps_the_revision_and_saves_without_one() {
    let (mut core, env, out) = first();
    let rows = snapshot(&mut core, &out);
    let mut restarted = restart(configuration(), &env, &rows);
    assert_eq!(
        restarted.settings.current().applications.get(&setting(1, 0, 1)),
        core.settings.current().applications.get(&setting(1, 0, 1))
    );
    let out = complete(&mut restarted, &env, Action::Step(Phase::LoadCore), Box::new([default(3, false)]));
    assert_eq!(restarted.settings.current().newest(), 1);
    assert!(revisions(&out).is_empty());
    assert_eq!(saved(&out).as_ref(), &[(2, None)]);
}

#[test]
fn a_changed_default_makes_a_release_revision_with_its_size_and_save() {
    let (mut core, env, out) = first();
    let rows = snapshot(&mut core, &out);
    let mut restarted = restart(configuration(), &env, &rows);
    let out = complete(&mut restarted, &env, Action::Step(Phase::LoadCore), Box::new([default(6, true)]));
    assert_eq!(restarted.settings.current().newest(), 2);
    assert_eq!(restarted.settings.current().applications.get(&setting(1, 0, 1)).unwrap().size, 6);
    let revisions = revisions(&out);
    assert_eq!(revisions.len(), 1);
    assert_eq!(revisions[0].head.by, s::Decider::Release);
    assert_eq!(
        revisions[0].applications.as_ref(),
        &[app::RevisionRecorded {
            kind: 1,
            scope: 0,
            number: 1,
            edit: app::SizedEdit::Set { size: 6 },
            replaced: app::Replaced::Default
        }]
    );
    assert_eq!(saved(&out).as_ref(), &[(2, Some(2))]);
    assert_eq!(super::application::committed_facts(&out, 2, 2).applications.len(), 1);
}

#[test]
fn a_changed_or_removed_state_stays_over_a_changed_default_without_a_revision() {
    for follows in [app::Follows::Changed { revision: 1 }, app::Follows::Removed { revision: 1 }] {
        let state = app::State { follows, size: 5, charters: Box::new([1]) };
        let (mut restarted, env) = restart_with_state(state.clone());
        let out = complete(&mut restarted, &env, Action::Step(Phase::LoadCore), Box::new([default(6, true)]));
        assert_eq!(restarted.settings.current().newest(), 1);
        assert_eq!(restarted.settings.current().applications.get(&setting(1, 0, 1)), Some(&state));
        assert!(revisions(&out).is_empty());
        assert_eq!(saved(&out).as_ref(), &[(2, None)]);
    }
}

#[test]
fn a_dropped_default_is_erased_in_a_release_revision() {
    let (mut core, env, out) = first();
    let rows = snapshot(&mut core, &out);
    let mut restarted = restart(configuration(), &env, &rows);
    let out = complete_with_dropped(&mut restarted, &env, Action::Step(Phase::LoadCore), Box::default(), dropped());
    assert!(restarted.settings.current().applications.is_empty());
    let revisions = revisions(&out);
    assert_eq!(revisions.len(), 1);
    assert_eq!(revisions[0].head.number, 2);
    assert_eq!(
        revisions[0].applications.as_ref(),
        &[app::RevisionRecorded {
            kind: 1,
            scope: 0,
            number: 1,
            edit: app::SizedEdit::Remove,
            replaced: app::Replaced::Default
        }]
    );
    assert_eq!(saved(&out).as_ref(), &[(2, Some(2))]);
    let mut erased = false;
    for request in &out {
        if let Output::Port(Request::Write(Write::Erase(Key::Core(CoreKey::Settings(s::Key::Changed(found)))))) =
            request
        {
            erased |= *found == setting(1, 0, 1);
        }
    }
    assert!(erased);
}

#[test]
fn a_stored_state_of_an_undeclared_kind_refuses_the_start() {
    let env = environment();
    let mut core = new_core(configuration(), &env.limits).unwrap();
    let _begun = core.start_begin(false, env.wall);
    let row = CoreRecord::Settings(s::Record::Application {
        setting: setting(99, 0, 7),
        state: app::State { follows: app::Follows::Default, size: 1, charters: Box::default() },
    });
    assert_eq!(core.restore_core(row, &env.limits), Restored::Rejected);
    assert_eq!(
        core.start_failure(),
        Some(Failure::Application { kind: 99, scope: 0, number: 7, why: ApplicationWhy::Undeclared })
    );
}

#[test]
fn an_unoffered_charter_in_a_default_refuses_as_a_reference() {
    let env = environment();
    let mut core = new_core(configuration(), &env.limits).unwrap();
    let _begun = core.start_begin(false, env.wall);
    answer(&mut core, &env, 2, Box::new([connector::DefaultState { charters: Box::new([99]), ..default(3, true) }]));
    let mut out = Queue::uncapped();
    let mut action = Action::Step(Phase::LoadCore);
    for _ in 0_u32..8 {
        let Action::Step(phase) = action else { panic!("load precedes the first seed") };
        if phase == Phase::Link {
            break;
        }
        action = core.start_done(&env, phase, &mut out);
    }
    let Action::Refused(failure) = core.start_done(&env, Phase::Link, &mut out) else { panic!("reference refused") };
    assert_eq!(
        failure,
        Failure::Settings {
            failure: s::Failure { setting: setting(1, 0, 1), fault: s::Fault::Reference, detail: None },
            changed: false
        }
    );
    while let Some(request) = out.pop() {
        start::worker_table(&request);
    }
}

#[test]
fn defaults_wait_for_settings_restore_and_every_kind_owner_even_an_empty_reply() {
    let (mut original, env, out) = first();
    let rows = snapshot(&mut original, &out);
    let configured = Config {
        kinds: Box::new([
            kind(1, 2, KindScope::Deployment),
            kind(2, 1, KindScope::Deployment),
            kind(3, 1, KindScope::Project),
        ]),
        ..config(41)
    };
    let mut core = new_core(configured, &env.limits).unwrap();
    let action = core.start_begin(false, env.wall);
    answer(&mut core, &env, 2, Box::new([default(6, true)]));
    assert!(core.settings.current().applications.is_empty(), "early defaults do not replace the stored states");
    for range in RestoreRange::LIVE {
        for (key, record) in &rows {
            if range.admits(key) {
                assert_ne!(core.restore(&env, record.clone()), Restore::Refused);
            }
        }
    }
    assert_eq!(core.settings.current().applications.get(&setting(1, 0, 1)).unwrap().size, 3);
    let before = collect(finish_started(&mut core, &env, action));
    assert_eq!(core.start_phase(), Some(Phase::Link));
    assert_eq!(core.settings.current().newest(), 1);
    assert!(saved(&before).is_empty());
    answer(&mut core, &env, 1, Box::default());
    let mut out = Queue::uncapped();
    let action = core.start_done(&env, Phase::Link, &mut out);
    let mut following = finish_started(&mut core, &env, action);
    while let Some(request) = following.pop() {
        out.push(request);
    }
    assert!(core.start_opened());
    assert_eq!(core.settings.current().newest(), 2);
    assert_eq!(saved(&collect(out)).as_ref(), &[(1, Some(2)), (2, Some(2))]);
}

#[test]
fn defaults_outside_the_declared_kind_refuse_with_the_setting_and_reason() {
    let cases = [
        (connector::DefaultState { kind: 99, ..default(1, true) }, ApplicationWhy::Undeclared),
        (connector::DefaultState { scope: 1, ..default(1, true) }, ApplicationWhy::Scope),
        (default(9, true), ApplicationWhy::Shape),
        (connector::DefaultState { charters: Box::new([1, 2]), ..default(1, true) }, ApplicationWhy::Shape),
    ];
    for (default, why) in cases {
        let env = environment();
        let mut core = new_core(configuration(), &env.limits).unwrap();
        let _begun = core.start_begin(false, env.wall);
        let (kind, scope, number) = (default.kind, default.scope, default.number);
        answer(&mut core, &env, 2, Box::new([default]));
        assert_eq!(core.start_failure(), Some(Failure::Application { kind, scope, number, why }));
    }
}

#[test]
fn stored_states_and_defaults_share_the_kinds_per_scope_bound() {
    let env = environment();
    let mut core = new_core(configuration(), &env.limits).unwrap();
    let _begun = core.start_begin(false, env.wall);
    for number in 1..=3 {
        let row = CoreRecord::Settings(s::Record::Application {
            setting: setting(1, 0, number),
            state: app::State { follows: app::Follows::Changed { revision: 1 }, size: 1, charters: Box::default() },
        });
        let restored = core.restore_core(row, &env.limits);
        if number <= 2 {
            assert_eq!(restored, Restored::Live);
        } else {
            assert_eq!(restored, Restored::Rejected);
        }
    }
    assert_eq!(
        core.start_failure(),
        Some(Failure::Application { kind: 1, scope: 0, number: 3, why: ApplicationWhy::Count })
    );
    let mut core = new_core(configuration(), &env.limits).unwrap();
    let _begun = core.start_begin(false, env.wall);
    answer(
        &mut core,
        &env,
        2,
        Box::new([
            default(1, true),
            connector::DefaultState { number: 2, ..default(1, true) },
            connector::DefaultState { number: 3, ..default(1, true) },
        ]),
    );
    assert_eq!(
        core.start_failure(),
        Some(Failure::Application { kind: 1, scope: 0, number: 1, why: ApplicationWhy::Count })
    );
}

#[test]
fn project_deletion_erases_its_states_with_release_project_and_preserves_other_scopes() {
    let env = environment();
    let configured =
        Config { kinds: Box::new([kind(1, 2, KindScope::Deployment), kind(2, 2, KindScope::Project)]), ..config(41) };
    let mut core = new_core(configured, &env.limits).unwrap();
    let _started = finish_start_without_defaults(&mut core, &env);
    for (kind, scope, follows) in [
        (1, 0, app::Follows::Default),
        (2, 1, app::Follows::Changed { revision: 1 }),
        (2, 1, app::Follows::Removed { revision: 1 }),
        (2, 2, app::Follows::Default),
    ] {
        let number = match follows {
            app::Follows::Removed { .. } => 2,
            app::Follows::Default | app::Follows::Changed { .. } => 1,
        };
        core.settings
            .current_mut()
            .applications
            .insert(setting(kind, scope, number), app::State { follows, size: 1, charters: Box::default() })
            .unwrap();
    }
    let mut work = Queue::uncapped();
    let mut pending = Queue::uncapped();
    deletion::begin(&mut core, &env, &mut work, &mut pending, Token::new(90), 1, None).unwrap();
    deletion::tasks_erased(&mut core, &env, &mut pending, 1);
    let mut erased = List::with_capacity(4);
    let mut released = List::with_capacity(2);
    while let Some(request) = pending.pop() {
        match request {
            Output::Port(Request::AskApplication(_)) => unreachable!("this fixture does not judge party acts"),
            Output::Port(Request::Held(held)) => {
                if let Peer::Store(engine_store::Out::Load { load: owner, range: engine_store::Range::Notes(_) }) = held
                {
                    let mut follow = crate::routing::step_store(&mut core, &env, point_answer(owner, None, false));
                    while let Some(request) = follow.pop() {
                        pending.push(request);
                    }
                }
            }
            Output::Port(Request::Write(Write::Erase(Key::Core(CoreKey::Settings(s::Key::Changed(setting)))))) => {
                erased.push(setting).unwrap();
            }
            Output::Port(Request::Ask(
                contract::Connector(connector),
                contract::Ask::Lifecycle(contract::lifecycle::Ask::ReleaseProject { project: 1 }),
            )) => {
                assert!(!core.settings.current().applications.contains_key(&setting(2, 1, 1)));
                assert!(!core.settings.current().applications.contains_key(&setting(2, 1, 2)));
                released.push(connector).unwrap();
            }
            Output::Port(Request::Write(_) | Request::Ask(..) | Request::AskDecided(..) | Request::Now(_))
            | Output::Host(_) => {}
        }
    }
    assert_eq!(erased.as_slice(), &[setting(2, 1, 1), setting(2, 1, 2)]);
    assert_eq!(released.as_slice(), &[1, 2]);
    assert!(core.settings.current().applications.contains_key(&setting(1, 0, 1)));
    assert!(core.settings.current().applications.contains_key(&setting(2, 2, 1)));
}
fn finish_start_without_defaults(core: &mut Core, env: &Env<Limits>) -> Box<[Output]> {
    let action = core.start_begin(false, env.wall);
    complete(core, env, action, Box::default())
}

fn collect(mut out: Queue<Output>) -> Box<[Output]> {
    let mut requests = List::with_capacity(out.len());
    while let Some(request) = out.pop() {
        requests.push(request).unwrap();
    }
    requests.into_boxed()
}

#[test]
fn jig_and_application_defaults_make_one_release_and_save_its_revision() {
    let (mut original, env, out) = first();
    let rows = snapshot(&mut original, &out);
    let mut configured = configuration();
    configured.defaults.charters[0].policy.instructions = b"Changed instructions".as_slice().into();
    let mut core = restart(configured, &env, &rows);
    let out = complete(&mut core, &env, Action::Step(Phase::LoadCore), Box::new([default(6, true)]));
    let revisions = revisions(&out);
    assert_eq!(revisions.len(), 1);
    assert_eq!(revisions[0].head.number, 2);
    assert_eq!(revisions[0].items.len(), 1);
    assert_eq!(revisions[0].items[0].setting, s::Setting::Charter(1));
    assert_eq!(revisions[0].applications.len(), 1);
    assert_eq!(saved(&out).as_ref(), &[(2, Some(2))]);
}

#[test]
fn a_new_default_later_under_a_first_order_overlay_makes_a_release_version() {
    let mut env = environment();
    env.limits.run_bytes = 4096;
    let mut configured = configuration();
    let selected = &mut configured.defaults.charters[0].policy;
    let mut later = selected.model.clone();
    later.effort = Some(b"low".as_slice().into());
    selected.later =
        Some(Box::new(charters::CharterLater { model: later, alternatives: Box::default(), subagents: None }));
    let mut first = selected.model.clone();
    first.effort = Some(b"high".as_slice().into());
    let overlay = s::Overlay { model: Some(first.clone()), alternatives: Some(Box::default()), ..s::Overlay::empty() };
    let mut original = new_core(configured.clone(), &env.limits).unwrap();
    let action = original.start_begin(false, env.wall);
    let out = complete(&mut original, &env, action, Box::new([default(3, true)]));
    let mut rows = snapshot(&mut original, &out);
    let setting = s::Setting::Charter(1);
    let row = Record::Core(CoreRecord::Settings(s::Record::Changed {
        setting,
        changed: s::Changed { revision: 1, value: Some(s::Value::Overlay(Box::new(overlay))) },
    }));
    rows.insert(row.key(), row).unwrap();

    for changed in [false, true] {
        let mut given = configured.clone();
        let later = given.defaults.charters[0].policy.later.as_mut().unwrap();
        if changed {
            later.model.effort = first.effort.clone();
        }
        let expected = later.clone();
        let mut core = restart(given, &env, &rows);
        let out = complete(&mut core, &env, Action::Step(Phase::LoadCore), Box::new([default(3, false)]));
        let revisions = revisions(&out);
        if changed {
            assert_eq!(revisions.len(), 1);
            assert_eq!(revisions[0].head.number, 2);
            assert_eq!(revisions[0].items.len(), 1);
            assert_eq!(revisions[0].items[0].setting, setting);
        } else {
            assert!(revisions.is_empty());
        }
        let charter = core.charter(1).unwrap();
        assert_eq!(charter.policy.model, first);
        assert_eq!(charter.policy.later, Some(expected));
        let (_, origin) = core.settings.current().lookup(setting);
        assert_eq!(origin.unwrap().1, if changed { 2 } else { 1 });
    }
}

#[test]
fn a_restored_change_holds_its_charters_against_the_supplied_defaults() {
    let (mut original, env, out) = first();
    let mut rows = snapshot(&mut original, &out);
    let row = Record::Core(CoreRecord::Settings(s::Record::Application {
        setting: setting(1, 0, 1),
        state: app::State { follows: app::Follows::Changed { revision: 1 }, size: 3, charters: Box::new([99]) },
    }));
    rows.insert(row.key(), row).unwrap();
    let mut core = restart(configuration(), &env, &rows);
    answer(&mut core, &env, 2, Box::default());
    let mut out = Queue::uncapped();
    let mut action = Action::Step(Phase::LoadCore);
    for _ in 0_u32..8 {
        let Action::Step(phase) = action else { panic!("restored load precedes Link") };
        if phase == Phase::Link {
            break;
        }
        action = core.start_done(&env, phase, &mut out);
    }
    let Action::Refused(failure) = core.start_done(&env, Phase::Link, &mut out) else {
        panic!("changed reference refused")
    };
    assert_eq!(
        failure,
        Failure::Settings {
            failure: s::Failure { setting: setting(1, 0, 1), fault: s::Fault::Reference, detail: None },
            changed: true
        }
    );
    assert!(saved(&collect(out)).is_empty());
}

#[test]
fn first_start_waits_before_seeding_and_recovers_a_header_without_settings() {
    for header_only in [false, true] {
        let env = environment();
        let mut core = new_core(configuration(), &env.limits).unwrap();
        let action = core.start_begin(false, env.wall);
        if header_only {
            let mut header = core.counters.deployment();
            header.commits = 1;
            assert_eq!(
                core.restore_core(CoreRecord::Deployment(header), &env.limits),
                Restored::Deployment { commits: 1 }
            );
        }
        let before = finish_started(&mut core, &env, action);
        for request in &before {
            start::worker_table(request);
        }
        assert_eq!(core.start_phase(), Some(Phase::Link));
        answer(&mut core, &env, 2, Box::new([default(3, true)]));
        let mut out = Queue::uncapped();
        let action = core.start_done(&env, Phase::Link, &mut out);
        let mut following = finish_started(&mut core, &env, action);
        while let Some(request) = following.pop() {
            out.push(request);
        }
        let out = collect(out);
        let revisions = revisions(&out);
        assert_eq!(revisions.len(), 1);
        assert_eq!(revisions[0].head.number, 1);
        assert_eq!(revisions[0].head.by, s::Decider::FirstStart);
        assert_eq!(revisions[0].applications.len(), 1);
        assert_eq!(saved(&out).as_ref(), &[(2, Some(1))]);
        assert!(core.open_project(1));
    }
}

#[test]
fn an_undeclared_default_is_refused_even_without_declared_kind_owners() {
    let env = environment();
    let mut core = new_core(config(41), &env.limits).unwrap();
    let _begun = core.start_begin(false, env.wall);
    answer(&mut core, &env, 2, Box::new([default(1, true)]));
    assert_eq!(
        core.start_failure(),
        Some(Failure::Application { kind: 1, scope: 0, number: 1, why: ApplicationWhy::Undeclared })
    );
}

fn restart_with_state(state: app::State) -> (Core, Env<Limits>) {
    let (mut core, env, out) = first();
    let mut rows = snapshot(&mut core, &out);
    let row = Record::Core(CoreRecord::Settings(s::Record::Application { setting: setting(1, 0, 1), state }));
    rows.insert(row.key(), row).unwrap();
    (restart(configuration(), &env, &rows), env)
}

fn dropped() -> Box<[connector::DroppedDefault]> {
    Box::new([connector::DroppedDefault { kind: 1, scope: 0, number: 1 }])
}

fn assert_no_application_write(out: &[Output], target: s::Setting) {
    for request in out {
        if let Output::Port(Request::Write(Write::Save(Record::Core(CoreRecord::Settings(s::Record::Application {
            setting,
            ..
        }))))) = request
        {
            assert_ne!(*setting, target, "kept state is not written");
        }
        if let Output::Port(Request::Write(Write::Erase(Key::Core(CoreKey::Settings(s::Key::Changed(setting)))))) =
            request
        {
            assert_ne!(*setting, target, "kept state is not erased");
        }
    }
}

#[test]
fn a_dropped_name_with_a_changed_state_keeps_the_change() {
    let state = app::State { follows: app::Follows::Changed { revision: 1 }, size: 5, charters: Box::new([1]) };
    let (mut restarted, env) = restart_with_state(state.clone());
    let out = complete_with_dropped(&mut restarted, &env, Action::Step(Phase::LoadCore), Box::new([]), dropped());
    assert_eq!(restarted.settings.current().applications.get(&setting(1, 0, 1)), Some(&state));
    assert_eq!(restarted.settings.current().newest(), 1);
    assert!(revisions(&out).is_empty());
    assert_eq!(saved(&out).as_ref(), &[(2, None)]);
    assert_no_application_write(&out, setting(1, 0, 1));
}

#[test]
fn a_reset_to_a_default_no_connector_reports_keeps_its_state_at_restart() {
    const CHANGED_BYTES: u32 = 5; // The bytes of "value".
    const DEFAULT_BYTES: u32 = 3; // The scripted connector's reset judgment.
    const RETAINED_SLOTS: u32 = 1; // The one setting changed and reset.
    use super::application::{application_core, change};
    let (mut core, limits) = application_core();
    let target = setting(1, 0, 1);
    let (mut initial, _, out) = first_with_defaults(Box::new([]));
    let mut rows = snapshot(&mut initial, &out);
    for (edit, size) in [
        (s::Edit::Set(s::Value::Application(Box::from(b"value".as_slice()))), CHANGED_BYTES),
        (s::Edit::Reset, DEFAULT_BYTES),
    ] {
        let out = change(
            &mut core,
            &limits,
            Box::new([s::Item { setting: target, edit }]),
            Box::new([Box::new([connector::Judged::Accept { size, charters: Box::new([]) }])]),
        );
        for (_, row) in &snapshot(&mut core, &out) {
            if let Record::Core(CoreRecord::Settings(_) | CoreRecord::Deployment(_)) = row {
                rows.insert(row.key(), row.clone()).unwrap();
            }
        }
    }
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let state = app::State { follows: app::Follows::Default, size: DEFAULT_BYTES, charters: Box::new([]) };
    let mut restarted = restart(configuration(), &env, &rows);
    let out = complete(&mut restarted, &env, Action::Step(Phase::LoadCore), Box::new([]));
    assert_eq!(restarted.settings.current().applications.get(&target), Some(&state));
    assert_eq!(restarted.settings.current().applications.len(), RETAINED_SLOTS, "reset keeps its slot");
    assert_eq!(restarted.settings.current().newest(), 3);
    assert!(revisions(&out).is_empty());
    assert_eq!(saved(&out).as_ref(), &[(2, None)]);
    assert_no_application_write(&out, target);
}
