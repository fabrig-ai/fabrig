//! Keys' bytes against the order Rust derives (protocol/store/keys.md, 1.1, protocol/store/testing.md, 1).
use super::fixtures;
use crate::keys;
use jig_domain_core_vocabulary::{CoreKey, Key};
use skein_lib::Rng;

#[test]
fn an_opening_key_is_the_escaped_worker_name_after_wires() {
    let key = keys::Own::Opening("w\0é".into());
    let expected = &[0, 5, b'w', 0, 255, 0xc3, 0xa9, 0, 0];
    assert_eq!(keys::encode_own(&key, 9).as_deref(), Some(expected.as_slice()));
    assert_eq!(keys::decode_own(expected), Some(key.clone()));
    assert_eq!(keys::encode_own(&key, 8), None);
    assert_eq!(keys::decode_own(&[0, 5, 255, 0, 0]), None, "worker names are UTF-8");
    assert_eq!(keys::decode_own(&[0, 5, b'w', 0, 0, 0]), None, "no trailing bytes");
    let names = ["", "a", "a\0", "a\0b", "aa", "w1", "w2", "é"];
    let mut previous = keys::encode_own(&keys::Own::Wires, 64).expect("wires key");
    for name in names {
        let key = keys::Own::Opening(name.into());
        let encoded = keys::encode_own(&key, 64).expect("opening key");
        assert!(encoded > previous);
        assert_eq!(keys::decode_own(&encoded), Some(key));
        previous = encoded;
    }
}

#[test]
fn attempt_hold_and_live_cold_keys_keep_their_tags_census_names_and_big_endian_order() {
    use jig_domain_tasks::Key as T;
    let keys = [
        (T::Attempt { task: 1, attempt: 255 }, "tasks.attempts"),
        (T::Attempt { task: 1, attempt: 256 }, "tasks.attempts"),
        (T::Hold { task: 1, position: 2 }, "tasks.holds"),
        (T::Hold { task: 2, position: 1 }, "tasks.holds"),
        (T::LiveCold(1), "tasks.live-cold"),
    ];
    let expected: [&[u8]; 5] = [
        &[1, 1, 22, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 255],
        &[1, 1, 22, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 1, 0],
        &[1, 1, 23, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 2],
        &[1, 1, 23, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 1],
        &[1, 1, 24, 0, 0, 0, 0, 0, 0, 0, 1],
    ];
    let mut previous = None;
    for ((key, name), expected) in keys.into_iter().zip(expected) {
        let key = Key::Tasks(key);
        let bytes = keys::encode(&key, fixtures::KEY_LIMIT).unwrap();
        assert_eq!(&*bytes, expected);
        assert_eq!(keys::decode(expected), Some(key.clone()));
        assert!(keys::KEYSPACES.contains(&(&expected[..3], name)));
        if let Some((old, old_bytes)) = previous {
            assert!(old < key);
            assert!(old_bytes < bytes);
        }
        previous = Some((key, bytes));
    }
}

fn samples() -> core::ops::Range<u32> {
    0..500
}

#[test]
fn core_and_people_keys_sort_as_bytes_as_they_derive() {
    let mut rng = Rng::new(0x5701_e001);
    for _ in 0_u32..2_000 {
        let left = fixtures::key(&mut rng);
        let right = fixtures::key(&mut rng);
        let left_bytes = keys::encode(&left, fixtures::KEY_LIMIT).expect("within the key limit");
        let right_bytes = keys::encode(&right, fixtures::KEY_LIMIT).expect("within the key limit");
        assert_eq!(left.cmp(&right), left_bytes.cmp(&right_bytes), "{left:?} against {right:?}");
    }
}
#[test]
fn every_generated_key_decodes_to_itself() {
    let mut rng = Rng::new(0x5701_e002);
    for _ in samples() {
        let key = fixtures::key(&mut rng);
        let bytes = keys::encode(&key, fixtures::KEY_LIMIT).expect("within the key limit");
        assert_eq!(keys::decode(&bytes), Some(key));
    }
}
#[test]
fn own_keys_sort_as_bytes_as_they_derive() {
    let mut rng = Rng::new(0x5701_e003);
    for _ in 0_u32..2_000 {
        let left = fixtures::own(&mut rng);
        let right = fixtures::own(&mut rng);
        let left_bytes = keys::encode_own(&left, fixtures::KEY_LIMIT).expect("within the key limit");
        let right_bytes = keys::encode_own(&right, fixtures::KEY_LIMIT).expect("within the key limit");
        assert_eq!(left.cmp(&right), left_bytes.cmp(&right_bytes), "{left:?} against {right:?}");
    }
}
#[test]
fn every_generated_own_key_decodes_to_itself() {
    let mut rng = Rng::new(0x5701_e013);
    for _ in 0_u32..2_000 {
        let key = fixtures::own(&mut rng);
        let bytes = keys::encode_own(&key, fixtures::KEY_LIMIT).expect("within the key limit");
        assert_eq!(keys::decode_own(&bytes), Some(key));
    }
}
#[test]
fn the_old_layouts_tag_is_reserved_and_has_no_census_name() {
    assert_eq!(keys::decode_own(&[0, 3]), None);
    assert_eq!(crate::census::name(&[0, 3], crate::Keyspaces::NONE), "");
    for (prefix, _) in keys::KEYSPACES {
        assert_ne!(*prefix, [0, 3]);
    }
}

#[test]
fn a_key_with_bytes_left_over_does_not_decode() {
    assert_eq!(keys::decode(&[1, 0, 0, 0]), None);
    assert_eq!(keys::decode_own(&[0, 0, 0]), None);
}
#[test]
fn a_key_past_its_limit_is_none() {
    assert_eq!(keys::encode(&Key::Core(CoreKey::Deployment), 2), None);
    assert_eq!(keys::encode_own(&keys::Own::Format, 1), None);
}
#[test]
fn the_installations_key_names_no_account_and_an_accounts_key_reads_its_numbers() {
    let installation = keys::installation(fixtures::KEY_LIMIT).expect("within the key limit");
    assert_eq!(keys::decode(&installation), None);
    for (key, expected) in [
        (jig_domain_accounts::Key::Facts { account: 7 }, &[1, 4, 5, 0, 0, 0, 0, 0, 0, 0, 7][..]),
        (jig_domain_accounts::Key::Facts { account: u32::MAX }, &[1, 4, 5, 0, 0, 0, 0, 255, 255, 255, 255][..]),
    ] {
        let key = Key::Accounts(key);
        let bytes = keys::encode(&key, fixtures::KEY_LIMIT).expect("within key limit");
        assert_eq!(bytes.as_ref(), expected);
        assert_eq!(keys::decode(&bytes), Some(key));
    }
    let source = Key::Accounts(jig_domain_accounts::Key::Source { account: 3, number: 4 });
    let bytes = keys::encode(&source, fixtures::KEY_LIMIT).expect("within the key limit");
    assert_eq!(&*bytes, &[1, 4, 2, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 4]);
    let mut wide = bytes.clone();
    *wide.get_mut(10).expect("the account's low byte") = 0;
    *wide.get_mut(6).expect("past a u32") = 1;
    assert_eq!(keys::decode(&wide), None, "a number past the child's u32 names no source");
}
#[test]
fn an_application_key_carries_tag_two_and_strips_back() {
    let bytes = keys::application(&[0, 1, 255], 4).expect("at the key limit");
    assert_eq!(&*bytes, &[2, 0, 1, 255]);
    assert_eq!(keys::of_application(&bytes), Some(&[0, 1, 255][..]));
}
#[test]
fn an_application_key_past_its_limit_is_none() {
    assert_eq!(keys::application(&[0, 1, 255], 3), None);
}
#[test]
fn an_unknown_or_short_key_does_not_decode() {
    for bytes in [&[][..], &[1, 0, 255], &[1, 0, 2, 0], &[1, 2, 6], &[2, 0, 0]] {
        assert_eq!(keys::decode(bytes), None, "{bytes:?}");
    }
    for bytes in [&[][..], &[0, 255], &[0, 1, 0], &[1, 0]] {
        assert_eq!(keys::decode_own(bytes), None, "{bytes:?}");
    }
}
#[test]
fn an_application_key_must_have_its_owners_tag() {
    assert_eq!(keys::of_application(&[]), None);
    assert_eq!(keys::of_application(&[1, 0]), None);
}

#[test]
fn retention_keys_sort_by_stage_then_wall_time_then_number() {
    use jig_domain_tasks::{Key as TaskKey, RetentionStage as Stage};
    use skein_lib::Wall;
    let mut previous = Key::Tasks(TaskKey::Summary(u64::MAX));
    for (stage, since, number) in [
        (Stage::Turns, 5, 9),
        (Stage::Turns, 6, 1),
        (Stage::Turns, 6, 2),
        (Stage::Record, 0, 0),
        (Stage::Summary, 0, 0),
        (Stage::Forgotten, 0, 0),
        (Stage::Proposal, 0, 0),
    ] {
        let key = Key::Tasks(TaskKey::Retention { stage, since: Wall::from_nanos(since), number });
        assert!(previous < key);
        let bytes = keys::encode(&key, fixtures::KEY_LIMIT).unwrap();
        assert!(keys::encode(&previous, fixtures::KEY_LIMIT).unwrap() < bytes);
        assert_eq!(keys::decode(&bytes), Some(key.clone()));
        previous = key;
    }
    assert_eq!(crate::census::name(&[1, 1, 30], crate::Keyspaces::NONE), "tasks.summaries");
    assert_eq!(crate::census::name(&[1, 1, 31], crate::Keyspaces::NONE), "tasks.retention");
}

#[test]
fn ended_work_keys_sort_by_project_then_newest_then_task() {
    use jig_domain_tasks::EndedWorkByProject;
    use skein_lib::Wall;

    let mut previous = keys::encode(&Key::Tasks(jig_domain_tasks::Key::Work(u64::MAX)), fixtures::KEY_LIMIT).unwrap();
    let (mut work, mut index) = (None, None);
    for family in &crate::STORE_FAMILIES {
        if family.name == "jig-store-tasks" {
            for ty in family.types {
                match ty.number {
                    24 => work = ty.keys.first(),
                    25 => {
                        assert_eq!(ty.variant, Some("ended_work_by_project"));
                        index = ty.keys.first();
                    }
                    _ => {}
                }
            }
        }
    }
    let index = index.expect("ended-work range registered as type 25");
    assert_eq!(index.from, &[1, 1, 0x21]);
    assert_eq!(work.expect("work range registered as type 24").to, index.from);
    assert_eq!(crate::census::name(index.from, crate::Keyspaces::NONE), "tasks.ended-work-by-project");
    for (project, at, task) in [(1, 90, 8), (1, 90, 9), (1, 80, 2), (2, 95, 1)] {
        let key = Key::Tasks(EndedWorkByProject { project, ended_at: Wall::from_nanos(at), task }.key());
        let bytes = keys::encode(&key, fixtures::KEY_LIMIT).unwrap();
        assert!(bytes.starts_with(index.from));
        assert!(previous < bytes, "project {project}, time {at}, task {task}");
        assert_eq!(keys::decode(&bytes), Some(key));
        previous = bytes;
    }
}

#[test]
fn ended_tracked_keys_sort_by_project_then_newest_then_task() {
    use jig_domain_tasks::EndedTrackedByProject;
    use skein_lib::Wall;

    const TAG: &[u8] = &[1, 1, 0x22];
    const ORDERED: [(u32, u64, u64); 4] = [(7, 30, 43), (7, 30, 44), (7, 10, 41), (8, 40, 45)];
    let mut previous = None;
    for (project, at, task) in ORDERED {
        let key = Key::Tasks(EndedTrackedByProject { project, ended_at: Wall::from_nanos(at), task }.key());
        let bytes = keys::encode(&key, fixtures::KEY_LIMIT).expect("tracked index key fits");
        assert!(bytes.starts_with(TAG));
        assert_eq!(keys::decode(&bytes), Some(key));
        if let Some(prior) = previous {
            assert!(prior < bytes, "project {project}, time {at}, task {task}");
        }
        previous = Some(bytes);
    }
}

#[test]
fn the_census_names_the_ended_tracked_index() {
    const TAG: &[u8] = &[1, 1, 0x22];
    assert_eq!(crate::census::name(TAG, crate::Keyspaces::NONE), "tasks.ended-tracked-by-project");
}

#[test]
fn tasks_keys_sort_as_bytes_as_they_derive() {
    let mut rng = Rng::new(0x5701_e014);
    for _ in samples() {
        let left = Key::Tasks(fixtures::tasks_key(&mut rng));
        let right = Key::Tasks(fixtures::tasks_key(&mut rng));
        let left_bytes = keys::encode(&left, fixtures::KEY_LIMIT).expect("within the key limit");
        let right_bytes = keys::encode(&right, fixtures::KEY_LIMIT).expect("within the key limit");
        assert_eq!(left.cmp(&right), left_bytes.cmp(&right_bytes), "{left:?} against {right:?}");
    }
}
#[test]
fn notes_keys_with_shared_pattern_prefixes_sort_as_they_derive() {
    let mut rng = Rng::new(0x5701_e015);
    for _ in 0_u32..2_000 {
        let left = Key::Notes(fixtures::pattern_key(fixtures::pattern(&mut rng).segments));
        let right = Key::Notes(fixtures::pattern_key(fixtures::pattern(&mut rng).segments));
        let left_bytes = keys::encode(&left, fixtures::KEY_LIMIT).expect("within the key limit");
        let right_bytes = keys::encode(&right, fixtures::KEY_LIMIT).expect("within the key limit");
        assert_eq!(left.cmp(&right), left_bytes.cmp(&right_bytes), "{left:?} against {right:?}");
    }
}
#[test]
fn a_shorter_pattern_sorts_before_its_extension() {
    use alloc::boxed::Box;
    use jig_domain_notes as notes;
    for scope in [
        notes::Scope::Project { project: u32::MAX },
        notes::Scope::Goal { project: u32::MAX, goal: u64::MAX },
        notes::Scope::Resources {
            project: u32::MAX,
            connector: u16::MAX,
            pattern: notes::Pattern { segments: Box::new([]), last: notes::Last::Open(Box::new([])) },
        },
    ] {
        let project = Key::Notes(notes::Key::Line { scope, name: u64::MAX });
        let party = Key::Notes(notes::Key::Line { scope: notes::Scope::Party { party: 0 }, name: 0 });
        let bytes = keys::encode(&party, fixtures::KEY_LIMIT).expect("party key fits");
        assert_eq!(bytes.get(3), Some(&4));
        assert_eq!(keys::decode(&bytes), Some(party.clone()));
        assert!(project < party);
        assert!(keys::encode(&project, fixtures::KEY_LIMIT).unwrap() < bytes);
    }
    let short = Key::Notes(fixtures::pattern_key(Box::new([])));
    let longer = Key::Notes(fixtures::pattern_key(Box::new([Box::new([])])));
    let short_bytes = keys::encode(&short, fixtures::KEY_LIMIT).expect("within the key limit");
    let longer_bytes = keys::encode(&longer, fixtures::KEY_LIMIT).expect("within the key limit");
    assert!(short < longer, "derived list order puts an empty list first");
    assert!(short_bytes < longer_bytes, "end mark sorts before a segment mark");
}

#[test]
fn acted_keys_round_trip_after_the_ended_read_tag() {
    use jig_domain_people::{ActKey, Key as PeopleKey};
    let key = Key::People(PeopleKey::Acted(ActKey { connector: u16::MAX, key: [255; 16] }));
    let bytes = keys::encode(&key, fixtures::KEY_LIMIT).expect("bounded acted key");
    assert_eq!(bytes.get(2), Some(&8));
    assert_eq!(keys::decode(&bytes), Some(key.clone()));
    let ended = Key::People(PeopleKey::EndedRead { task: u64::MAX, party: u64::MAX });
    assert!(ended < key);
    assert!(keys::encode(&ended, fixtures::KEY_LIMIT).expect("bounded ended key") < bytes);
}

#[test]
fn settings_subfamilies_and_history_follow_their_domain_order() {
    use jig_domain_core_vocabulary::settings::{Key as SettingKey, Setting};
    let settings = [
        SettingKey::Default(Setting::Charter(1)),
        SettingKey::Default(Setting::Charter(256)),
        SettingKey::Default(Setting::Template(1)),
        SettingKey::Default(Setting::Policy(1)),
        SettingKey::Default(Setting::Rules),
        SettingKey::Default(Setting::Application { kind: 1, scope: 0, number: 1 }),
        SettingKey::Default(Setting::ProjectPolicy { project: 1 }),
        SettingKey::Default(Setting::Model(1)),
        SettingKey::Default(Setting::Worker(1)),
        SettingKey::Default(Setting::Provider(1)),
        SettingKey::Default(Setting::Limits),
        SettingKey::Changed(Setting::Charter(1)),
        SettingKey::Changed(Setting::Model(1)),
        SettingKey::Held(1),
        SettingKey::Charter { charter: 1, revision: 2 },
        SettingKey::Proposal { proposer: jig_domain_people::Proposer::Task(1), proposal: 1 },
        SettingKey::Proposal { proposer: jig_domain_people::Proposer::Party(1), proposal: 1 },
        SettingKey::Extent,
        SettingKey::History(1),
        SettingKey::History(255),
        SettingKey::History(256),
        SettingKey::History(u32::MAX),
    ];
    let mut previous_key = Key::Core(CoreKey::EscalationDecision { task: 1, revision: 1 });
    let mut previous = keys::encode(&previous_key, fixtures::KEY_LIMIT).unwrap();
    for setting in settings {
        let key = Key::Core(CoreKey::Settings(setting));
        let bytes = keys::encode(&key, fixtures::KEY_LIMIT).unwrap();
        assert!(previous < bytes, "{setting:?} follows its predecessor");
        assert!(previous_key < key, "{key:?} follows {previous_key:?} in derived order");
        assert_eq!(keys::decode(&bytes), Some(key.clone()));
        previous_key = key;
        previous = bytes;
    }
}

#[test]
fn a_deletion_key_round_trips_under_tag_nine() {
    use jig_domain_people::Key as PeopleKey;
    for project in [0, 1, u32::MAX] {
        let key = Key::People(PeopleKey::Deletion(project));
        let bytes = keys::encode(&key, fixtures::KEY_LIMIT).expect("bounded deletion key");
        assert_eq!(bytes.get(2), Some(&9));
        assert_eq!(keys::decode(&bytes), Some(key.clone()));
        assert!(
            PeopleKey::Acted(jig_domain_people::ActKey { connector: u16::MAX, key: [255; 16] })
                < PeopleKey::Deletion(project)
        );
        assert!(PeopleKey::Deletion(project).live());
    }
}

#[test]
fn every_written_family_has_one_unique_census_name() {
    assert_eq!(crate::census::name(&[0, 13], crate::Keyspaces::NONE), "component.floor");
    assert_eq!(crate::census::name(&[0, 0], crate::Keyspaces::NONE), "component.format");
    assert_eq!(crate::census::name(&[1, 0, 5], crate::Keyspaces::NONE), "core.terminals");
    for (index, &(prefix, name)) in keys::KEYSPACES.iter().enumerate() {
        assert!(!name.is_empty() && name.len() <= 48 && name.contains('.'), "OWNER.FAMILY: {name}");
        for byte in name.bytes() {
            assert!(byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'.' || byte == b'-');
        }
        for &(other_prefix, other_name) in keys::KEYSPACES.get(..index).expect("earlier names") {
            assert_ne!(prefix, other_prefix);
            assert_ne!(name, other_name);
        }
    }
    let mut rng = Rng::new(0x6300);
    for _ in 0_u32..10_000 {
        let key = fixtures::key(&mut rng);
        assert_census_name(&keys::encode(&key, fixtures::KEY_LIMIT).unwrap());
        let key = fixtures::own(&mut rng);
        assert_census_name(&keys::encode_own(&key, fixtures::KEY_LIMIT).unwrap());
    }
    // These keys do not occur in the shared ordering generator.
    for key in [
        Key::People(jig_domain_people::Key::Deleted(1)),
        Key::People(jig_domain_people::Key::Public(1)),
        Key::People(jig_domain_people::Key::Deletion(1)),
        Key::People(jig_domain_people::Key::Acted(jig_domain_people::ActKey { connector: 1, key: [0; 16] })),
        Key::Accounts(jig_domain_accounts::Key::Facts { account: 1 }),
    ] {
        assert_census_name(&keys::encode(&key, fixtures::KEY_LIMIT).unwrap());
    }
    for key in [keys::Own::Wires, keys::Own::Opening("worker".into())] {
        assert_census_name(&keys::encode_own(&key, fixtures::KEY_LIMIT).unwrap());
    }
    assert_census_name(&keys::installation(fixtures::KEY_LIMIT).unwrap());
}

fn assert_census_name(key: &[u8]) {
    let length = if key.first() == Some(&keys::COMPONENT) { 2 } else { 3 };
    let prefix = key.get(..length).expect("complete encoded key");
    let mut names = 0_u32;
    for &(named, _) in keys::KEYSPACES {
        if named == prefix {
            names = names.checked_add(1).expect("bounded names");
        }
    }
    assert_eq!(names, 1, "one name for the writer's prefix {prefix:?}");
}

fn core_limits() -> jig_domain_core_vocabulary::Limits {
    fixtures::CORE_LIMITS
}

fn people_limits() -> crate::people_v17::Limits {
    crate::codec::people::limits(&core_limits()).expect("within people's ceilings")
}

fn people_round_trip(row: jig_domain_people::Stored) {
    let limits = people_limits();
    let names = fixtures::configured_model_names(&[b"first", b"second", b"third"]);
    let bytes = crate::codec::people::encode(&row, &limits, &names).expect("within people's bounds");
    assert_eq!(crate::codec::people::decode(&bytes, &limits, &names), Ok(row));
}

#[test]
fn a_deleted_mark_round_trips_with_its_number_only_key() {
    for project in [0, 2, u32::MAX] {
        people_round_trip(jig_domain_people::Stored::Deleted { project });
        let key = Key::People(jig_domain_people::Key::Deleted(project));
        assert!(jig_domain_people::Key::Deleted(project).live());
        let bytes = keys::encode(&key, fixtures::KEY_LIMIT).expect("mark key fits");
        let mut expected = [1, 2, 11, 0, 0, 0, 0, 0, 0, 0, 0];
        for (target, byte) in expected.iter_mut().skip(3).zip(u64::from(project).to_be_bytes()) {
            *target = byte;
        }
        assert_eq!(bytes.as_ref(), &expected);
        assert_eq!(keys::decode(&bytes), Some(key));
        let mut oversized = bytes;
        *oversized.get_mut(6).expect("project high word") = 1;
        assert_eq!(keys::decode(&oversized), None);
    }
}

#[test]
fn a_deletion_row_round_trips_at_each_step() {
    use jig_domain_people::{DeletionStep, Stored};
    for step in [DeletionStep::Tasks, DeletionStep::Rows, DeletionStep::Release] {
        for grace in [None, Some(skein_lib::Duration::from_millis(5000))] {
            people_round_trip(Stored::Deletion { project: u32::MAX, step, grace });
        }
    }
    let key = Key::People(jig_domain_people::Key::Deletion(u32::MAX));
    let bytes = keys::encode(&key, fixtures::KEY_LIMIT).expect("deletion key fits");
    assert_eq!(bytes.as_ref(), &[1, 2, 9, 0, 0, 0, 0, 255, 255, 255, 255]);
    assert_eq!(keys::decode(&bytes), Some(key));
    let mut oversized = bytes;
    *oversized.get_mut(6).expect("project high word") = 1;
    assert_eq!(keys::decode(&oversized), None);
}
