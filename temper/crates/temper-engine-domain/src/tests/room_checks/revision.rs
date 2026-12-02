//! Settings entrances preserve the project's retained `.temper/` (temper/docs/design/protocol/temper-dir.md, 8.1).
use super::*;
use jig_domain_core_vocabulary::{engine::application::SettingsEntrance, settings::preview::PreviewValues};
use temper_engine_domain_forge as forge;
use temper_engine_step_kit::project_charters;

const GOAL: &[u8] = b".temper/charters/goal.md";
// The first-wake part and its join leave the overlay 101 bytes. A
// 99-byte part fits with its join; a 100-byte part uses one byte too many.
const FILE_WORDS: u32 = 897;
const OVERLAY_WORDS: &[u8] = b"project Project 1's .temper/ at 1a2b3c4d5e6f would fail: .temper/charters/goal.md: on a first wake its words take 897 bytes rendered; charter `goal` leaves them 896";

fn goal_config() -> crate::Config {
    let mut config = resume_fixture::config(7);
    config.core.defaults.charters[0].name = Some(b"goal".as_slice().into());
    config.host_part = HOST;
    config
}

fn revision(project: u32, words: u32) -> crate::Record {
    let body = project_file(1, 1, b"first", words.checked_sub(3).unwrap());
    let body = skein_lib::bytes::concat(&[b"+++\nsettings = 'goal'\n+++\n", &body]);
    let crate::Record::Forge { mut row } = project_charters::revision(&[(GOAL, &body)]) else {
        panic!("forge revision fixture")
    };
    let forge::Stored::DotTemperRevision(revision) = row.as_mut() else { panic!("durable project revision") };
    revision.project = project;
    revision.home.repository = project;
    crate::Record::Forge { row }
}

fn project_faults(root: &Domain) -> Box<[temper_protocol_temper_dir::Fault]> {
    let row = root.project_temper_revision(project_charters::PROJECT).unwrap();
    root.forge.judge_temper_revision(row, root.forge.deployment_charters()).faults
}

fn overlay_change() -> Box<[Item]> {
    Box::new([Item { setting: Setting::Rules, edit: Edit::Reset }, overlay_item(overlay(0, Some(100)))])
}

fn assert_refused(reply: people::Reply, at: u32, setting: Setting, words: &[u8]) {
    assert_eq!(reply, people::Reply::Refused(people::Refusal::Judged { at, setting, why: words.into() }));
}

#[test]
fn party_changes_and_proposals_cannot_shrink_a_projects_first_wake() {
    for input in [change(), proposal()] {
        let (mut root, env) =
            owner_root_with_records(goal_config(), &resume_fixture::limits(), &[revision(1, FILE_WORDS)]);
        assert!(project_faults(&root).is_empty());
        let reply = settled(&mut root, &env, with_items(input, overlay_change()));
        assert_refused(reply, 1, Setting::Charter(CHARTER), OVERLAY_WORDS);
        assert_eq!(root.settings_revision(), 1);
    }
}

#[test]
fn a_run_continues_after_its_proposal_would_break_a_project_revision() {
    let world = run_root_with_records(goal_config(), &resume_fixture::limits(), &[revision(1, FILE_WORDS)]);
    assert!(project_faults(&world.0).is_empty());
    run_refusal_with(world, overlay_change(), OVERLAY_WORDS);
}

#[test]
fn adding_unnamed_alternatives_does_not_shrink_a_retained_projects_room() {
    for (items, limits, has_extra) in
        [(model_items(), resume_fixture::limits(), false), (limits_items(), no_alternatives(), true)]
    {
        let mut config = rest_configuration(true, has_extra);
        let charter = &mut config.core.defaults.charters[0];
        charter.name = Some(b"goal".as_slice().into());
        charter.policy.instructions = Box::new([]);
        // The file uses all the owned room: 105 - 53 (floor) - 8 (model) - 5 (offer).
        let (mut root, env) = owner_root_with_records(config, &limits, &[revision(1, 39)]);
        let offered = &root.forge.deployment_charters().offered[0];
        let before = (offered.bytes, offered.parts, offered.wakes);
        assert_eq!(offered.wakes[0].bytes, Some(39));
        assert!(project_faults(&root).is_empty());
        let reply = settled(&mut root, &env, with_items(change(), items));
        assert_eq!(reply, people::Reply::Outcome(people::Outcome::SettingsChanged { revision: 2 }));
        let offered = &root.forge.deployment_charters().offered[0];
        assert_eq!((offered.bytes, offered.parts, offered.wakes), before);
        assert!(project_faults(&root).is_empty());
    }
}

#[test]
fn settings_cannot_take_a_charter_name_a_project_still_uses() {
    const REMOVED: Setting = Setting::Charter(2);
    let mut config = goal_config();
    config.core.defaults.charters =
        Box::new([resume_fixture::charter(), crate::Charter { number: 2, ..deployment_charter(b"goal") }]);
    let mut limits = resume_fixture::limits();
    limits.tasks.charters = 2;
    let (mut root, env) = owner_root_with_records(config, &limits, &[revision(1, FILE_WORDS)]);
    assert!(project_faults(&root).is_empty());
    let items = Box::new([Item { setting: REMOVED, edit: Edit::Removed }]);
    let reply = settled(&mut root, &env, with_items(change(), items));
    assert_refused(
        reply,
        0,
        REMOVED,
        b"project Project 1's .temper/ at 1a2b3c4d5e6f would fail: .temper/charters/goal.md:2: `settings` names `goal`, which this deployment's settings don't offer",
    );
}

const OWN_MODEL: u32 = 39;
const STOCK_MODEL: u32 = 9;
const SOL: &[u8] = b"gpt-6.2-sol";
const STOCK_EFFORT: &[u8] = b"high";
// With no instructions or parts, the stock model's name (11) and default effort (4) fill this room.
const STOCK_ROOM: u64 = 15;
const SHORT_STOCK_ROOM: u64 = 14; // One byte short.

fn held_model(with_stock: bool) -> (crate::Config, crate::Record) {
    let mut config = resume_fixture::config(7);
    let mut own = settings::CatalogueModel { number: OWN_MODEL, ..added_model() };
    own.model.name = SOL.into();
    let mut charter = deployment_charter(b"implementer");
    charter.policy.model = own.model.clone();
    charter.policy.instructions = Box::new([]);
    config.core.defaults.charters = Box::new([charter]);
    if with_stock {
        let mut stock = settings::CatalogueModel {
            number: STOCK_MODEL,
            source: settings::ModelSource::Stock,
            estimated: false,
            ..own.clone()
        };
        stock.model.effort = Some(STOCK_EFFORT.into());
        stock.model.efforts = Box::new([STOCK_EFFORT.into()]);
        config.core.defaults.models = Box::new([stock]);
        config.core.settings.models = settings::catalogue::rows(&config.core.defaults.models);
    }
    let changed = settings::Record::Changed {
        setting: Setting::Model(OWN_MODEL),
        changed: settings::Changed { revision: 1, value: Some(Value::Model(Box::new(own))) },
    };
    (config, crate::Record::Core(core::Record::Core(core::CoreRecord::Settings(changed))))
}

fn holder_item(edit: Edit) -> Item {
    Item { setting: Setting::Model(OWN_MODEL), edit }
}

fn settings_entrance(root: &Domain, items: Box<[Item]>) -> SettingsEntrance {
    let core = core::test_access::core(&root.engine);
    let current = core.settings.current();
    let project = project_charters::PROJECT;
    SettingsEntrance {
        items: settings::returns::complete(current, items),
        values: PreviewValues::from_current(current),
        names: Box::new([(project, core.project_name(project).expect("fixture project").into())]),
    }
}

fn revision_model_refusal(with_stock: bool, edit: Edit) -> Option<people::Refusal> {
    let (config, holder) = held_model(with_stock);
    let project = project_charters::revision(&[(project_charters::IMPLEMENTER, project_charters::WORDS)]);
    let (mut root, env) = owner_root_with_records(config, &resume_fixture::limits(), &[holder, project]);
    // The kept project was judged against the restored deployment, not the binary's defaults.
    let current = core::test_access::core(&root.engine).settings.current();
    let kept = crate::deployment_charters::snapshot_after(
        current,
        root.forge.charters().review,
        &crate::limits::core_limits(&env.limits),
        &root.host_part,
        &[],
    );
    root.forge.give_deployment_charters(kept);
    assert!(project_faults(&root).is_empty(), "the revision is valid before editing the model");
    let entrance = settings_entrance(&root, Box::new([holder_item(edit)]));
    crate::deployment_charters::revision_refusal(&root, &entrance, &[])
}

#[test]
fn a_stock_return_preserves_the_projects_implicit_charter() {
    for edit in [Edit::Removed, Edit::Reset] {
        assert_eq!(revision_model_refusal(true, edit), None);
    }
}

#[test]
fn removing_the_holder_without_stock_breaks_the_projects_charter() {
    assert_eq!(
        revision_model_refusal(false, Edit::Removed),
        Some(people::Refusal::Judged {
            at: 0,
            setting: Setting::Model(OWN_MODEL),
            why: b"project Project 1's .temper/ at 1a2b3c4d5e6f would fail: .temper/charters/implementer.md: no `settings`, and this deployment offers no charter `implementer`".as_slice().into(),
        }),
    );
}

fn next_start_room_on_stock_return(allowance: u64) -> Option<people::Refusal> {
    let (config, holder) = held_model(true);
    let (mut root, _) = owner_root_with_records(config, &no_alternatives(), &[holder]);
    *root.host_part = HostPart { allowance, ..HostPart::EMPTY };
    // Temper checks room at this entrance when the change sets a next-start limit.
    let mut items = List::uncapped();
    items.push(holder_item(Edit::Removed)).expect("uncapped items");
    for item in limits_items() {
        items.push(item).expect("uncapped items");
    }
    let entrance = settings_entrance(&root, items.into_boxed());
    crate::route::room_refusal(&root, entrance.values.preview(), &entrance.items, &[])
}

#[test]
fn the_returned_model_fits_at_its_next_start_bound() {
    assert_eq!(next_start_room_on_stock_return(STOCK_ROOM), None);
}

#[test]
fn next_start_room_counts_the_stock_models_default_effort() {
    assert_eq!(
        next_start_room_on_stock_return(SHORT_STOCK_ROOM),
        Some(people::Refusal::Judged {
            at: 0,
            setting: Setting::Model(OWN_MODEL),
            why: b"charter 1 on a first wake is 15 bytes owned before its brief, past its allowance of 14; trim its text, parts or tool families".as_slice().into(),
        }),
    );
}

#[test]
fn settings_admit_a_fitting_file_an_unselected_model_and_an_already_faulting_file() {
    for (words, items, faults, changed_room) in [
        (FILE_WORDS, overlay_items(overlay(0, Some(99))), 0, true),
        (FILE_WORDS, model_items(), 0, false),
        (999, overlay_items(overlay(0, Some(100))), 1, true),
    ] {
        let (mut root, env) = owner_root_with_records(goal_config(), &resume_fixture::limits(), &[revision(1, words)]);
        let before = root.forge.deployment_charters().offered[0].wakes;
        assert_eq!(project_faults(&root).len(), faults);
        assert_eq!(
            settled(&mut root, &env, with_items(change(), items)),
            people::Reply::Outcome(people::Outcome::SettingsChanged { revision: 2 })
        );
        assert_eq!(root.forge.deployment_charters().offered[0].wakes != before, changed_room);
        assert_eq!(project_faults(&root).len(), faults);
    }
}

#[test]
fn the_first_project_number_and_first_touching_item_are_named() {
    let mut config = goal_config();
    let first = &config.core.seed_projects[0];
    config.core.seed_projects = Box::new([
        core::SeedProject { number: 1, name: first.name.clone(), policy: first.policy.clone() },
        core::SeedProject { number: 2, name: "Earlier by name".into(), policy: first.policy.clone() },
    ]);
    let mut limits = resume_fixture::limits();
    limits.authority.projects = 2;
    limits.people.projects = 3;
    let (mut root, env) = owner_root_with_records(config, &limits, &[revision(2, FILE_WORDS), revision(1, FILE_WORDS)]);
    let items = Box::new([model_item(), overlay_item(overlay(0, Some(100)))]);
    let reply = settled(&mut root, &env, with_items(change(), items));
    assert_refused(reply, 0, Setting::Model(NEW_MODEL), OVERLAY_WORDS);
}
