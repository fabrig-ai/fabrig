//! The edits a settings decision leaves (domain/engine/settings.md, 1–2).

use crate::{
    CoreKey, CoreRecord, Write,
    settings::{Changed, Current, Edit, Item, Key, Record, Setting},
};
use alloc::boxed::Box;
use jig_domain_contract::ModelMoves;
pub use jig_domain_core_vocabulary::settings::change::*;
use skein_lib::{List, Set};
#[must_use]
pub(crate) fn changes_current(current: &Current, items: &[Item]) -> bool {
    for item in items {
        if item_changes(current, items, item) {
            return true;
        }
    }
    false
}

#[must_use]
pub(crate) fn item_changes(current: &Current, items: &[Item], item: &Item) -> bool {
    if super::application::is_application(item.setting) || super::is_project_policy(item.setting) {
        return false;
    }
    let preview = super::preview::Preview::new(current);
    if super::returns::for_holder(preview, items, item.setting).is_some() {
        return true;
    }
    let before = current.value(item.setting);
    let after = match &item.edit {
        Edit::Set(value) => Some(value),
        Edit::Removed => {
            if let Some(value) = before {
                if let Some(provider) = value.as_provider() {
                    return !provider.withdrawn;
                }
                if let Some(worker) = super::workers::worker(before) {
                    return !worker.withdrawn;
                }
                if let Some(model) = value.as_model() {
                    return !model.withdrawn || model.source == super::ModelSource::List;
                }
            }
            None
        }
        Edit::Reset => preview.value(items, item.setting),
    };
    after != before
}
/// Apply only a checked, completed, nonempty set. Both persisted and held changes get the same stamp.
#[expect(clippy::too_many_lines, reason = "one checked edit stamps each kind and retains withdrawn identities")]
pub(crate) fn apply(current: &mut Current, items: &[Item], revision: u32) -> (List<Write>, Option<ModelMoves>) {
    let model_moves = super::returns::model_moves(current, items);
    let mut writes = List::with_capacity(
        u32::try_from(items.len())
            .expect("bounded items")
            .checked_mul(2)
            .expect("reset writes")
            .checked_add(current.resolved.capacity())
            .expect("resolution stamps"),
    );
    let mut returned = Set::with_capacity(current.left_out.len());
    let mut installed = Set::with_capacity(current.left_out.len());
    // Erases precede puts in memory so replacing a whole bounded kind needs no spare slot.
    for item in items {
        if super::is_project_policy(item.setting) {
            continue;
        }
        if let Some(ret) = super::returns::for_holder(super::preview::Preview::new(current), items, item.setting) {
            assert!(super::check::edit(items, ret.stock).is_some(), "return items completed");
            installed.insert(ret.stock).expect("one install per stock model");
            let default = current.left_out.remove(&ret.stock).expect("return's stock model");
            let previous = current.defaults.insert(ret.stock, default).expect("stock fits defaults");
            assert!(previous.is_none(), "left-out number has no default");
            returned.insert(ret.own).expect("one holder per stock model");
            drop(current.changes.remove(&ret.own));
            continue;
        }
        let erase = match item.edit {
            Edit::Reset => true,
            Edit::Removed => match item.setting {
                Setting::Provider(_) | Setting::Worker(_) | Setting::Model(_) => false,
                Setting::Charter(_)
                | Setting::Template(_)
                | Setting::Policy(_)
                | Setting::Rules
                | Setting::Limits
                | Setting::Application { .. }
                | Setting::ProjectPolicy { .. } => current.defaults.get(&item.setting).is_none(),
            },
            Edit::Set(_) => false,
        };
        if erase {
            drop(current.changes.remove(&item.setting));
        }
    }
    for item in items {
        if super::is_project_policy(item.setting) {
            continue;
        }
        let returned_holder = returned.contains(&item.setting);
        let value = match &item.edit {
            Edit::Removed if returned_holder => None,
            Edit::Set(value) => Some(Some(value.clone())),
            Edit::Removed => match item.setting {
                Setting::Provider(_) => match current.value(item.setting) {
                    Some(value) => match value.as_provider() {
                        Some(value) => {
                            let mut value = value.clone();
                            value.withdrawn = true;
                            Some(Some(super::Value::Provider(Box::new(value))))
                        }
                        None => None,
                    },
                    None => None,
                },
                Setting::Worker(_) => match super::workers::worker(current.value(item.setting)) {
                    Some(value) => {
                        let mut value = value.clone();
                        value.withdrawn = true;
                        Some(Some(super::Value::Worker(Box::new(value))))
                    }
                    None => None,
                },
                Setting::Model(_) => match current.value(item.setting) {
                    Some(super::Value::Model(value)) => {
                        let mut value = value.clone();
                        value.withdrawn = true;
                        if value.source == super::ModelSource::List {
                            value.source = super::ModelSource::Person;
                        }
                        Some(Some(super::Value::Model(value)))
                    }
                    Some(
                        super::Value::Provider(_)
                        | super::Value::Worker(_)
                        | super::Value::Overlay(_)
                        | super::Value::Charter(_)
                        | super::Value::Template(_)
                        | super::Value::Policy(_)
                        | super::Value::Rules(_)
                        | super::Value::Limits(_)
                        | super::Value::Application(_),
                    )
                    | None => None,
                },
                Setting::Charter(_)
                | Setting::Template(_)
                | Setting::Policy(_)
                | Setting::Rules
                | Setting::Limits
                | Setting::Application { .. }
                | Setting::ProjectPolicy { .. } => {
                    if current.defaults.get(&item.setting).is_some() {
                        Some(None)
                    } else {
                        None
                    }
                }
            },
            Edit::Reset => None,
        };
        let write = match value {
            Some(value) => {
                let changed = Changed { value, revision };
                let mut offered = changed.clone();
                if let Some(value) = &mut offered.value {
                    jig_domain_core_vocabulary::settings::names::fill(current, item.setting, value);
                }
                drop(current.changes.insert(item.setting, offered).expect("checked changed count"));
                Write::Save(crate::Record::Core(CoreRecord::Settings(Record::Changed {
                    setting: item.setting,
                    changed,
                })))
            }
            None => Write::Erase(crate::Key::Core(CoreKey::Settings(Key::Changed(item.setting)))),
        };
        if returned_holder || !installed.contains(&item.setting) {
            writes.push(write).expect("at most one change write per item");
        }
        if (item.edit == Edit::Reset || returned_holder)
            && let Some(default) = current.defaults.get_mut(&item.setting)
        {
            default.revision = revision;
            writes
                .push(Write::Save(crate::Record::Core(CoreRecord::Settings(Record::Default {
                    setting: item.setting,
                    default: default.clone(),
                }))))
                .expect("reset default write");
        }
    }
    (writes, model_moves)
}
