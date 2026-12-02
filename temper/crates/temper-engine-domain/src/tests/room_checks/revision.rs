//! Settings entrances preserve the project's retained `.temper/` (temper/docs/design/protocol/temper-dir.md, 8.1).
use super::*;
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
