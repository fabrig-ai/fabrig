use super::*;
use crate::{floor, prepare_log};

const FLOOR_LAST: u64 = 100; // The stopped floor's last map commit.
const OLD_HEAD: u32 = 1; // The floor's live work holds its first settings revision.
const SETTINGS: [s::Setting; 3] = [s::Setting::Rules, s::Setting::Policy(1), s::Setting::Policy(2)];
const PROJECT: u32 = 1; // The floor's adopted project.

fn floor_log() -> Vec<u8> {
    let state = floor().join("state");
    let active = std::fs::read(state.join("active")).expect("floor generation");
    std::fs::read(state.join(log::initial_path(&active))).expect("kept log")
}

#[test]
fn floor_operator_commit_only_narrows_retired_charter_settings() {
    // The kept core-6 row's commit counter follows its layout, tag, ID and eight counters.
    const COMMITS: usize = 83;
    let mut bytes = floor_log();
    let suffix = prepare_log(&bytes);
    let (frames, used) = log::frames(&suffix, FLOOR_LAST);
    assert_eq!(used, suffix.len());
    let [(registry, registration), (operator, _)] = frames.as_slice() else { panic!("two fixture commits") };
    assert_eq!((*registry, *operator), (FLOOR_LAST + 1, FLOOR_LAST + 2));
    assert!(registration.iter().any(|op| matches!(op, Op::Put { key, .. }
        if matches!(keys::decode_own(key), Some(keys::Own::Layout { family, number: 9, id: 6 })
            if family.as_ref() == "jig-store-core"))));
    let registry_len = log::commit(*registry, registration).len();
    bytes.extend_from_slice(&suffix[..registry_len]);
    let (_, before) = log::map(&bytes);
    bytes.extend_from_slice(&suffix[registry_len..]);
    let (_, after) = log::map(&bytes);

    let header = keys::encode(&Key::Core(CoreKey::Deployment), 64).expect("deployment key");
    let project = keys::encode(&Key::People(people::Key::Policy(PROJECT)), 64).expect("project policy key");
    let newest = OLD_HEAD + 1;
    let allowed: BTreeSet<_> = SETTINGS
        .map(|setting| settings_key(s::Key::Changed(setting)))
        .into_iter()
        .chain([project.clone(), settings_key(s::Key::Held(newest)), header.clone()])
        .collect();
    let edited = after.keys().filter(|key| before.get(*key) != after.get(*key)).cloned().collect::<BTreeSet<_>>();
    assert_eq!(edited, allowed, "only the new revision, narrowed settings and deployment header change");
    assert!(before.keys().all(|key| after.contains_key(key)), "kept rows, including the previous head, remain");
    let (before_header, after_header) = (&before[&header], &after[&header]);
    assert_eq!(Reader::new(&after_header[COMMITS..]).u64(), Some(*operator));
    assert_eq!(&after_header[..COMMITS], &before_header[..COMMITS]);
    assert_eq!(&after_header[COMMITS + 8..], &before_header[COMMITS + 8..]);

    let layouts = Layouts::kept(&before);
    let (_, names) = kept_head(&before, &layouts);
    let prior = Change {
        store: &before,
        layouts: &layouts,
        names: &names,
        number: OLD_HEAD,
        items: Vec::new(),
        writes: Vec::new(),
    };
    let loaded = Change {
        store: &after,
        layouts: &layouts,
        names: &names,
        number: newest,
        items: Vec::new(),
        writes: Vec::new(),
    };
    for setting in SETTINGS {
        let s::Record::Default { default, .. } = prior.read(s::Key::Default(setting)) else { panic!("floor default") };
        let s::Record::Changed { changed, .. } = loaded.read(s::Key::Changed(setting)) else {
            panic!("operator value")
        };
        assert_eq!(changed.revision, newest);
        match (default.value, changed.value.expect("setting still offered")) {
            (s::Value::Rules(before), s::Value::Rules(mut after)) => {
                check_authority(&before.ceiling, &after.ceiling);
                after.ceiling = before.ceiling.clone();
                assert_eq!(before, after);
            }
            (s::Value::Policy(before), s::Value::Policy(after)) => check_policy(&before, *after),
            _ => panic!("settings kinds preserved"),
        }
    }
    check_policy(&project_policy(&prior, &project), project_policy(&loaded, &project));
    for charter in [1, 12] {
        assert!(!after.contains_key(&settings_key(s::Key::Changed(s::Setting::Charter(charter)))));
    }
    let s::Record::Revision { history: false, revision } = loaded.read(s::Key::Held(newest)) else {
        panic!("new settings head")
    };
    assert_eq!(
        (revision.head.number, revision.head.against, revision.head.by, revision.head.moved),
        (newest, OLD_HEAD, s::Decider::Party(1), false)
    );
    let expected =
        SETTINGS.into_iter().chain([s::Setting::ProjectPolicy { project: PROJECT }]).collect::<BTreeSet<_>>();
    assert_eq!(revision.items.iter().map(|item| item.setting).collect::<BTreeSet<_>>(), expected);
}

#[test]
fn operator_resets_retired_overlays_but_leaves_others_in_place() {
    const RETAINED_CHARTER: u32 = 2;
    let (last, mut store) = log::map(&floor_log());
    let registration = crate::frame_registry::frame_registry_commit(&store, last + 1);
    log::apply(&mut store, registration);
    let layouts = Layouts::kept(&store);
    let (_, names) = kept_head(&store, &layouts);
    let mut inserts = Change {
        store: &store,
        layouts: &layouts,
        names: &names,
        number: OLD_HEAD,
        items: Vec::new(),
        writes: Vec::new(),
    };
    let overlay = s::Overlay { instructions: b"A deployment's own words.".as_slice().into(), ..s::Overlay::empty() };
    for number in [1, 12, RETAINED_CHARTER] {
        inserts.save(&s::Record::Changed {
            setting: s::Setting::Charter(number),
            changed: s::Changed { value: Some(s::Value::Overlay(Box::new(overlay.clone()))), revision: OLD_HEAD },
        });
    }
    let inserts = inserts.writes;
    log::apply(&mut store, inserts);
    let operator = commit(&store, last + 2);
    let (mut frames, _) = log::frames(&operator, last + 1);
    let mut loaded = store.clone();
    log::apply(&mut loaded, frames.pop().expect("operator commit").1);
    for number in [1, 12] {
        let key = settings_key(s::Key::Changed(s::Setting::Charter(number)));
        assert!(!loaded.contains_key(&key), "retired charter {number}'s overlay is reset");
    }
    let kept = settings_key(s::Key::Changed(s::Setting::Charter(RETAINED_CHARTER)));
    assert_eq!(loaded.get(&kept), store.get(&kept), "the other overlay still follows its default");
}

fn project_policy(change: &Change<'_>, key: &[u8]) -> ConfiguredPolicy {
    let bytes = change.layouts.read(key, &change.store[key]);
    let people::Stored::Policy { value, .. } =
        codec::people::decode(&bytes, &PEOPLE_LIMITS, change.names).expect("policy row")
    else {
        panic!("project policy")
    };
    configured_policy(value)
}

fn check_authority(before: &authority::Authority, after: &authority::Authority) {
    use authority::Executor::Charter;
    let expected =
        before.delegation.kinds.iter().copied().filter(|kind| !matches!(kind, Charter(1 | 12))).collect::<Vec<_>>();
    assert_eq!(after.delegation.kinds.as_ref(), expected, "only the retired charters leave the delegation");
    let mut restored = after.clone();
    restored.delegation.kinds = before.delegation.kinds.clone();
    assert_eq!(before, &restored);
}

fn check_policy(before: &ConfiguredPolicy, mut after: ConfiguredPolicy) {
    check_authority(&before.policy.ceiling, &after.policy.ceiling);
    after.policy.ceiling = before.policy.ceiling.clone();
    for (old, new) in before.policy.roles.iter().zip(&mut after.policy.roles) {
        check_authority(&old.authority, &new.authority);
        new.authority = old.authority.clone();
    }
    assert_eq!(before, &after);
}
