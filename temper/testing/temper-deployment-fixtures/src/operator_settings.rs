//! The operator's pre-deploy settings change (temper/docs/design/protocol/floor.md, 5).
mod layouts;
#[cfg(test)]
mod tests;
use crate::log;
use jig_domain_core::{ConfiguredPolicy, CoreKey, Key, authority, people, settings as s};
use jig_domain_core_vocabulary::{admission::policy::grants_to_authority, translate};
use jig_protocol_store::{codec, keys, people_v17, settings_v3};
use layouts::Layouts;
use skein_codec::Record as _;
use skein_kv::Op;
use skein_lib::Reader;
use std::collections::BTreeSet;

const SETTINGS_LIMITS: settings_v3::Limits = settings_v3::CEILINGS;
const PEOPLE_LIMITS: people_v17::Limits = people_v17::CEILINGS;
const RETIRED: [u32; 2] = [1, 12];

/// Append a settings revision after the frame registration, without rewriting the kept defaults
/// or moving live tasks off the revision they were made on.
pub(crate) fn commit(store: &log::Map, commit: u64) -> Box<[u8]> {
    let layouts = Layouts::kept(store);
    let (previous, names) = kept_head(store, &layouts);
    let number = previous.number + 1;
    let mut change = Change { store, layouts: &layouts, names: &names, number, items: Vec::new(), writes: Vec::new() };
    change.settings();
    change.projects();
    assert!(!change.items.is_empty(), "the kept copy predates the operator's settings change");
    change.items.sort_by_key(|item| item.setting);
    // Both images have live work holding their old head and no outstanding settings proposals.
    let items = std::mem::take(&mut change.items).into_boxed_slice();
    change.save(&s::Record::Revision {
        history: false,
        revision: s::Revision {
            head: s::Head {
                number,
                against: previous.number,
                at: skein_lib::Wall::from_nanos(previous.at),
                by: s::Decider::Party(1), // The fixtures' kept owner.
                proposal: None,
                moved: false,
            },
            items,
            applications: Box::new([]),
        },
    });
    // A settings decision also saves Extent. Neither history nor proposal numbers move.
    let extent = settings_key(s::Key::Extent);
    change.writes.push(Op::Put { value: store[&extent].clone(), key: extent });
    change.writes.push(log::deployment(store, commit));
    log::commit(commit, &change.writes)
}

fn kept_head(store: &log::Map, layouts: &Layouts) -> (settings_v3::Head, Vec<s::ModelName>) {
    let (number, bytes) = store
        .iter()
        .rev()
        .find_map(|(key, value)| {
            let Some(Key::Core(CoreKey::Settings(s::Key::Held(revision)))) = keys::decode(key) else { return None };
            Some((revision, layouts.read(key, value)))
        })
        .expect("kept settings head");
    let previous = settings_v3::Revision::decode(&SETTINGS_LIMITS, &mut Reader::new(&bytes)).expect("kept revision");
    assert_eq!(number, previous.head.number, "held key names its revision");
    let names = previous
        .models
        .into_boxed()
        .into_vec()
        .into_iter()
        .map(|name| s::ModelName { name: name.name, efforts: name.efforts.into_boxed() })
        .collect();
    (previous.head, names)
}

struct Change<'a> {
    store: &'a log::Map,
    layouts: &'a Layouts,
    names: &'a [s::ModelName],
    number: u32,
    items: Vec<s::RevisionItem>,
    writes: Vec<Op>,
}

impl Change<'_> {
    fn settings(&mut self) {
        // The golden worlds also carry a fixture policy 2. Clean each stored policy that
        // delegates to a retired charter, not just dev's stock policy 1.
        let settings: BTreeSet<_> = self
            .store
            .keys()
            .filter_map(|key| match keys::decode(key) {
                Some(Key::Core(CoreKey::Settings(s::Key::Default(setting) | s::Key::Changed(setting))))
                    if matches!(setting, s::Setting::Rules | s::Setting::Policy(_)) =>
                {
                    Some(setting)
                }
                _ => None,
            })
            .collect();
        for setting in settings {
            let current = s::Key::Changed(setting);
            let (mut value, replaced) = if self.store.contains_key(&settings_key(current)) {
                let s::Record::Changed { changed, .. } = self.read(current) else { unreachable!("changed value") };
                let Some(value) = changed.value else { continue };
                let replaced = s::Replaced::Value(value.clone());
                (value, replaced)
            } else {
                let s::Record::Default { default, .. } = self.read(s::Key::Default(setting)) else {
                    unreachable!("default value")
                };
                (default.value, s::Replaced::Default)
            };
            let changed = match &mut value {
                s::Value::Rules(rules) => narrow(&mut rules.ceiling),
                s::Value::Policy(policy) => narrow_policy(&mut policy.policy),
                _ => unreachable!("rules or policy value"),
            };
            if changed {
                self.items.push(s::RevisionItem { setting, edit: s::Edit::Set(value.clone()), replaced });
                self.save(&s::Record::Changed {
                    setting,
                    changed: s::Changed { value: Some(value), revision: self.number },
                });
            }
        }
        for number in RETIRED {
            let setting = s::Setting::Charter(number);
            let key = s::Key::Changed(setting);
            if !self.store.contains_key(&settings_key(key)) {
                continue;
            }
            let s::Record::Changed { changed, .. } = self.read(key) else { unreachable!("charter change") };
            if let Some(value @ s::Value::Overlay(_)) = changed.value {
                self.items.push(s::RevisionItem { setting, edit: s::Edit::Reset, replaced: s::Replaced::Value(value) });
                self.writes.push(Op::Erase { key: settings_key(key) });
                let s::Record::Default { mut default, .. } = self.read(s::Key::Default(setting)) else {
                    unreachable!("an overlay has a default")
                };
                default.revision = self.number;
                self.save(&s::Record::Default { setting, default });
            }
        }
    }

    fn projects(&mut self) {
        for (key, bytes) in self.store {
            let Some(Key::People(people::Key::Policy(project))) = keys::decode(key) else { continue };
            let people::Stored::Policy { name, value, .. } =
                codec::people::decode(&self.layouts.read(key, bytes), &PEOPLE_LIMITS, self.names)
                    .expect("kept project policy")
            else {
                unreachable!("project policy row")
            };
            let mut configured = configured_policy(value);
            let replaced = s::Replaced::Value(s::Value::Policy(Box::new(configured.clone())));
            if narrow_policy(&mut configured.policy) {
                let value = jig_domain_core_vocabulary::admission::policy::snapshot(
                    &configured.policy,
                    &configured.permissions,
                    &configured.templates,
                )
                .expect("snapshot of the narrowed project policy");
                self.items.push(s::RevisionItem {
                    setting: s::Setting::ProjectPolicy { project },
                    edit: s::Edit::Set(s::Value::Policy(Box::new(configured))),
                    replaced,
                });
                let row = people::Stored::Policy { project, name, value };
                let value = codec::people::encode(&row, &PEOPLE_LIMITS, self.names).expect("project policy row");
                self.writes.push(Op::Put { key: key.clone(), value: self.layouts.write(key, &value) });
            }
        }
    }

    fn read(&self, key: s::Key) -> s::Record {
        let encoded = settings_key(key);
        let bytes = self.layouts.read(&encoded, &self.store[&encoded]);
        codec::settings::decode(&key, &bytes, &SETTINGS_LIMITS, self.names).expect("kept settings row")
    }

    fn save(&mut self, row: &s::Record) {
        let key = settings_key(row.key());
        let value = codec::settings::encode(row, &SETTINGS_LIMITS, self.names).expect("fixture settings row");
        let value = self.layouts.write(&key, &value);
        self.writes.push(Op::Put { key, value });
    }
}

fn settings_key(key: s::Key) -> Box<[u8]> {
    keys::encode(&Key::Core(CoreKey::Settings(key)), 64).expect("settings key")
}

fn narrow_policy(policy: &mut authority::Policy) -> bool {
    let mut changed = narrow(&mut policy.ceiling);
    for role in &mut policy.roles {
        changed |= narrow(&mut role.authority);
    }
    changed
}

fn narrow(authority: &mut authority::Authority) -> bool {
    let kinds = &mut authority.delegation.kinds;
    let kept: Box<[_]> = kinds
        .iter()
        .copied()
        .filter(|kind| !matches!(kind, authority::Executor::Charter(number) if RETIRED.contains(number)))
        .collect();
    let changed = kept.len() != kinds.len();
    *kinds = kept;
    changed
}

// A revision records a project's policy in settings' vocabulary, not as the people row.
fn configured_policy(value: people::PolicyValue) -> ConfiguredPolicy {
    ConfiguredPolicy {
        name: None,
        policy: authority::Policy {
            ceiling: translate::people_authority(value.ceiling).expect("kept project ceiling"),
            escalation_role: value.escalation_role,
            projections: grants_to_authority(value.projections).expect("kept projections"),
            period_spend: value.period_spend,
            roles: value
                .roles
                .into_vec()
                .into_iter()
                .map(|role| authority::Role {
                    number: role.number,
                    authority: translate::people_authority(role.authority).expect("kept role authority"),
                    period_spend: role.period_spend,
                    requests: authority::Requests(role.requests),
                    decides: authority::Proposals(role.decides),
                })
                .collect(),
            requirements: value.requirements.into_vec().into_iter().map(translate::requirement_to_authority).collect(),
        },
        permissions: value.permissions,
        templates: value.templates,
    }
}
