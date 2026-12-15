//! Settings inventory without values (client/domain/contract/documents.md, 1, and client/domain/contract/watches.md, 1.1).

use crate::{
    Core,
    documents::{Missing, Text},
};
pub use jig_domain_core_vocabulary::documents::settings::*;
use jig_domain_people as people;
use skein_lib::{List, Map};

pub(super) fn make(core: &Core, party: u64) -> Result<Settings, Missing> {
    if core.people.role(party, people::DEPLOYMENT).is_none() {
        return Err(Missing::NotAllowed);
    }
    Ok(inventory(core))
}

/// The root's settings context at the newest revision (domain/engine/settings-store.md, 1).
#[must_use]
pub fn inventory(core: &Core) -> Settings {
    let mut result = build(core);
    result.pending = List::with_capacity(core.settings.proposals().capacity());
    for (&(proposer, number), _) in core.settings.proposals() {
        result.pending.push(SettingsProposal { proposer, number }).expect("pending bound");
    }
    result
}

pub(crate) fn build(core: &Core) -> Settings {
    let current = core.settings.current();
    let mut names =
        Map::with_capacity(current.defaults.len().checked_add(current.changes.len()).expect("settings bounds"));
    for (&setting, _) in &current.defaults {
        names.insert(setting, ()).expect("default names");
    }
    for (&setting, _) in &current.changes {
        names.insert(setting, ()).expect("change names");
    }
    let mut settings =
        List::with_capacity(names.len().checked_add(current.applications.len()).expect("settings count"));
    for (&setting, ()) in &names {
        let (follows, last) = match current.changes.get(&setting) {
            Some(change) => {
                (if current.overlay(setting).is_some() { Follows::Overlay } else { Follows::Change }, change.revision)
            }
            None => (Follows::Default, current.defaults.get(&setting).expect("named default").revision),
        };
        let (name, shown) = match current.value(setting) {
            Some(value) => {
                let name = match current.default_value(setting) {
                    Some(default) => default.name(),
                    None => value.name(),
                };
                let shown = match value.as_template() {
                    Some(template) => Some(Text { bytes: template.shown.clone(), cut: false }),
                    None => None,
                };
                let name = match name {
                    Some(name) => Some(skein_lib::bytes::copy_of(name)),
                    None => None,
                };
                (name, shown)
            }
            None => (None, None),
        };
        settings
            .push(SettingLine { setting, name, shown, follows, last: Some(last), application: None })
            .expect("one line per setting");
    }
    for (&setting, state) in &current.applications {
        let (follows, last) = match state.follows {
            crate::settings::application::Follows::Default => (Follows::Default, None),
            crate::settings::application::Follows::Changed { revision }
            | crate::settings::application::Follows::Removed { revision } => (Follows::Change, Some(revision)),
        };
        settings
            .push(SettingLine { setting, name: None, shown: None, follows, last, application: Some(state.clone()) })
            .expect("one line per application setting");
    }
    let mut held = List::with_capacity(
        core.settings.held_revisions().heads.capacity().checked_add(1).expect("held inventory bound"),
    );
    for (&revision, head) in &core.settings.held_revisions().heads {
        held.push(HeldRevision { head: head.clone(), holders: core.tasks.holders(revision) }).expect("held inventory");
    }
    held.push(HeldRevision { head: current.newest_head().clone(), holders: core.tasks.holders(current.newest()) })
        .expect("newest held");
    Settings { newest: current.newest(), settings, held, pending: List::with_capacity(0) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{Changed, Current, Setting};
    use alloc::boxed::Box;

    fn current() -> Current {
        let mut config = crate::tests::config(1);
        config.defaults.templates = Box::new([crate::Template {
            cadence: None,
            name: None,
            resources: Box::new([]),
            number: 1,
            shown: Box::from(b"chat".as_slice()),
            executor: people::TemplateExecutor::Charter(1),
            contract: jig_domain_tasks::Contract::Report { words: 1 },
            shallower: 0,
            budget: people::TemplateBudget::Given,
            deadline: people::TemplateDeadline::None,
            tracked: None,
            flags: jig_domain_tasks::Flags::PLAIN,
            label: 0,
            grace: None,
            llm: None,
        }]);
        Current::new(config.defaults, &crate::tests::limits(), &[])
    }
    fn document(current: Current) -> Settings {
        let (mut core, _) = crate::tests::core();
        *core.settings.current_mut() = current;
        build(&core)
    }
    fn line(current: &Current) -> SettingLine {
        let mut copied = Current {
            fixed_providers: current.fixed_providers.clone(),
            resolved: Map::with_capacity(0),
            named_orders: Map::with_capacity(0),
            charter_capabilities: current.charter_capabilities,
            keys: current.keys,
            applications: Map::with_capacity(0),
            defaults: Map::with_capacity(current.defaults.capacity()),
            left_out: current.left_out.clone(),
            changes: Map::with_capacity(current.changes.capacity()),
            head: current.head.clone(),
            oldest: current.oldest,
        };
        for (&setting, value) in &current.defaults {
            copied.defaults.insert(setting, value.clone()).unwrap();
        }
        for (&setting, value) in &current.changes {
            copied.changes.insert(setting, value.clone()).unwrap();
        }
        for line in document(copied).settings.into_boxed() {
            if line.setting == Setting::Template(1) {
                return line;
            }
        }
        panic!("the inventory names template 1")
    }
    #[test]
    fn application_inventory_bound_prices_declared_lines_and_their_charters() {
        use crate::settings::{Kind, KindScope};
        let limits = crate::tests::limits();
        let base = document_bound(&limits, &[]).unwrap();
        for (scope, scopes) in [(KindScope::Deployment, 1), (KindScope::Project, limits.authority.projects)] {
            let kind = Kind { number: 7, scope, connector: 1, value_bytes: 64, per_scope: 3, charters: 2 };
            let lines = kind.per_scope * scopes;
            let bound = document_bound(&limits, &[kind]).unwrap();
            let expected = List::<SettingLine>::price(lines).unwrap()
                + u64::from(lines) * List::<u32>::price(u32::from(kind.charters)).unwrap();
            assert_eq!(bound - base, expected);
            let no_charters = Kind { charters: 0, ..kind };
            assert_eq!(
                bound - document_bound(&limits, &[no_charters]).unwrap(),
                u64::from(lines) * u64::from(kind.charters) * u64::try_from(size_of::<u32>()).unwrap(),
            );
            assert!(
                super::super::document_with_context_bound(&limits, &[kind]).unwrap()
                    > super::super::document_with_context_bound(&limits, &[]).unwrap()
            );
            assert!(
                crate::reads::answer_bound(&limits, &[kind]).unwrap()
                    > crate::reads::answer_bound(&limits, &[]).unwrap()
            );
        }
    }
    #[test]
    fn defaults_changes_removals_and_resets_keep_the_value_revision() {
        let mut current = current();
        let original = current.defaults.get(&Setting::Template(1)).unwrap().value.clone();
        assert_eq!(
            line(&current),
            SettingLine {
                setting: Setting::Template(1),
                name: None,
                shown: Some(Text { bytes: Box::from(b"chat".as_slice()), cut: false }),
                follows: Follows::Default,
                application: None,
                last: Some(1)
            }
        );
        current.changes.insert(Setting::Template(1), Changed { value: Some(original.clone()), revision: 2 }).unwrap();
        assert_eq!((line(&current).follows, line(&current).last), (Follows::Change, Some(2)));
        current.changes.insert(Setting::Template(1), Changed { value: None, revision: 3 }).unwrap();
        assert_eq!(
            line(&current),
            SettingLine {
                setting: Setting::Template(1),
                name: None,
                shown: None,
                follows: Follows::Change,
                last: Some(3),
                application: None
            }
        );
        let (writes, _) = crate::settings::apply(
            &mut current,
            &[crate::settings::Item { setting: Setting::Template(1), edit: crate::settings::Edit::Reset }],
            4,
        );
        assert_eq!(writes.len(), 2);
        assert_eq!((line(&current).follows, line(&current).last), (Follows::Default, Some(4)));
    }
    #[test]
    fn inventory_keeps_disjoint_removed_names_in_setting_order() {
        let mut current = current();
        current.changes.insert(Setting::Template(2), Changed { value: None, revision: 2 }).unwrap();
        let document = document(current);
        let settings = document.settings.into_boxed();
        let wanted = [
            Setting::Charter(1),
            Setting::Template(1),
            Setting::Template(2),
            Setting::Rules,
            Setting::Worker(1),
            Setting::Worker(2),
            Setting::Provider(1),
            Setting::Limits,
        ];
        assert_eq!(settings.len(), wanted.len());
        for (line, setting) in settings.iter().zip(wanted) {
            assert_eq!(line.setting, setting);
        }
        assert_eq!(document.held.get(0).unwrap().holders, 0);
        assert!(document.pending.is_empty());
    }
    #[test]
    fn inventory_uses_stock_and_own_names_separately_from_shown() {
        use crate::settings::{Default, Value};
        let mut current = current();
        let policy = crate::tests::config(1).seed_projects[0].policy.clone();
        current
            .defaults
            .insert(Setting::Policy(1), Default { revision: 1, value: Value::Policy(Box::new(policy)) })
            .unwrap();
        for (stock, own, stock_name, own_name) in [
            (Setting::Charter(1), Setting::Charter(33), b"implementer".as_slice(), Some(b"designer".as_slice())),
            (Setting::Template(1), Setting::Template(33), b"chat".as_slice(), Some(b"lean-goal".as_slice())),
            (Setting::Policy(1), Setting::Policy(33), b"standard".as_slice(), Some(b"lean-policy".as_slice())),
            (Setting::Template(1), Setting::Template(34), b"chat".as_slice(), None),
        ] {
            let default = &mut current.defaults.get_mut(&stock).unwrap().value;
            default.set_name(Some(stock_name));
            let mut earlier = default.clone();
            earlier.set_name(None);
            current.changes.insert(stock, Changed { value: Some(earlier.clone()), revision: 2 }).unwrap();
            earlier.set_name(own_name);
            current.changes.insert(own, Changed { value: Some(earlier), revision: 2 }).unwrap();
        }
        let document = document(current);
        for (setting, name) in [
            (Setting::Charter(1), Some(b"implementer".as_slice())),
            (Setting::Charter(33), Some(b"designer".as_slice())),
            (Setting::Template(1), Some(b"chat".as_slice())),
            (Setting::Template(33), Some(b"lean-goal".as_slice())),
            (Setting::Template(34), None),
            (Setting::Policy(1), Some(b"standard".as_slice())),
            (Setting::Policy(33), Some(b"lean-policy".as_slice())),
        ] {
            let mut found = None;
            for row in &document.settings {
                if row.setting == setting {
                    found = Some(row);
                    break;
                }
            }
            let row = found.expect("inventory row");
            assert_eq!(row.name.as_deref(), name, "{setting:?}");
            if let Setting::Template(_) = setting {
                assert_eq!(row.shown.as_ref().unwrap().bytes.as_ref(), b"chat");
            } else {
                assert!(row.shown.is_none());
            }
        }
    }

    #[test]
    fn application_inventory_keeps_changed_default_and_removed_states_without_values() {
        use crate::settings::application::{Follows as AppFollows, State};
        let (mut core, _) = crate::tests::core();
        core.settings.current_mut().applications = Map::with_capacity(3);
        let states = [
            State { follows: AppFollows::Default, size: 7, charters: Box::new([1]) },
            State { follows: AppFollows::Changed { revision: 2 }, size: 9, charters: Box::new([1]) },
            State { follows: AppFollows::Removed { revision: 3 }, size: 0, charters: Box::new([]) },
        ];
        for (number, state) in (1..).zip(&states) {
            core.settings
                .current_mut()
                .applications
                .insert(Setting::Application { kind: 4, scope: 0, number }, state.clone())
                .unwrap();
        }
        let inventory = build(&core);
        for (number, state) in (1..).zip(&states) {
            let mut found = false;
            for line in &inventory.settings {
                if line.setting == (Setting::Application { kind: 4, scope: 0, number }) {
                    assert_eq!(line.application.as_ref(), Some(state));
                    assert!(line.shown.is_none());
                    found = true;
                }
            }
            assert!(found);
        }
    }
}
