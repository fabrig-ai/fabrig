//! Read-only settings at a proposed edit, for a connector's own admission checks.
use super::{
    Changed, CharterCapabilities, Current, Default, Edit, Item, Setting, Value, catalogue, charters, check, overlaid,
};
use crate::{Charter, Limits};
use alloc::boxed::Box;
use skein_lib::{List, Map};

#[cfg(test)]
#[path = "preview/tests.rs"]
mod tests;

/// The settings values an entrance judgement can use. No revision history or other engine state is copied.
#[derive(Hash, Debug)]
pub struct PreviewValues {
    defaults: Map<Setting, Default>,
    changes: Map<Setting, Changed>,
    left_out: Map<Setting, Default>,
    capabilities: Option<CharterCapabilities>,
}

impl PreviewValues {
    #[must_use]
    pub fn from_current(current: &Current) -> Self {
        let mut defaults = Map::uncapped();
        let mut changes = Map::uncapped();
        for (&setting, value) in &current.defaults {
            if carried(setting) {
                defaults.insert(setting, value.clone()).expect("uncapped preview defaults");
            }
        }
        for (&setting, value) in &current.changes {
            if carried(setting) {
                changes.insert(setting, value.clone()).expect("uncapped preview changes");
            }
        }
        Self { defaults, changes, left_out: current.left_out.clone(), capabilities: current.charter_capabilities }
    }

    /// The charter and catalogue values of a configuration, before any restore.
    #[must_use]
    pub fn configured_charters(
        charters: &[Charter],
        models: &[super::CatalogueModel],
        capabilities: Option<CharterCapabilities>,
    ) -> Self {
        let mut defaults = Map::uncapped();
        for charter in charters {
            defaults
                .insert(
                    Setting::Charter(charter.number),
                    Default { value: Value::Charter(Box::new(charter.clone())), revision: 1 },
                )
                .expect("uncapped charter defaults");
        }
        for model in models {
            defaults
                .insert(
                    Setting::Model(model.number),
                    Default { value: Value::Model(Box::new(model.clone())), revision: 1 },
                )
                .expect("uncapped model defaults");
        }
        Self { defaults, changes: Map::uncapped(), left_out: Map::with_capacity(0), capabilities }
    }

    #[must_use]
    pub const fn preview(&self) -> Preview<'_> {
        Preview {
            defaults: &self.defaults,
            changes: &self.changes,
            left_out: &self.left_out,
            charter_capabilities: self.capabilities,
        }
    }
}

const fn carried(setting: Setting) -> bool {
    match setting {
        Setting::Charter(_) | Setting::Model(_) | Setting::Limits => true,
        Setting::Template(_)
        | Setting::Policy(_)
        | Setting::Provider(_)
        | Setting::Worker(_)
        | Setting::Rules
        | Setting::Application { .. }
        | Setting::ProjectPolicy { .. } => false,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Preview<'a> {
    pub(super) defaults: &'a Map<Setting, Default>,
    pub(super) changes: &'a Map<Setting, Changed>,
    pub(super) left_out: &'a Map<Setting, Default>,
    charter_capabilities: Option<CharterCapabilities>,
}

impl<'a> Preview<'a> {
    #[must_use]
    pub const fn new(current: &'a Current) -> Self {
        Self {
            defaults: &current.defaults,
            changes: &current.changes,
            left_out: &current.left_out,
            charter_capabilities: current.charter_capabilities,
        }
    }

    #[must_use]
    pub fn offered(self, items: &[Item]) -> List<Setting> {
        self.offered_values(false, items)
    }

    #[must_use]
    pub fn value(self, items: &'a [Item], setting: Setting) -> Option<&'a Value> {
        self.overlay_value(false, items, setting)
    }

    #[must_use]
    pub fn charter(self, number: u32, items: &[Item], limits: &Limits) -> Option<Charter> {
        let charter = self.charter_from(number, false, items, self.defaults)?;
        let models = catalogue::overlay_values(self, false, items);
        charters::resolved(&charter, &models, limits)
    }

    /// Assemble the charter to price, without appending the catalogue's other models.
    #[must_use]
    pub fn charter_for_room(self, number: u32, items: &[Item], limits: &Limits) -> Option<Charter> {
        let charter = self.charter_from(number, false, items, self.defaults)?;
        let models = catalogue::overlay_values(self, false, items);
        Some(charters::for_room(&charter, &models, limits))
    }

    #[must_use]
    pub const fn charter_capabilities(self) -> Option<CharterCapabilities> {
        self.charter_capabilities
    }

    pub(super) fn base_value(self, defaults: bool, setting: Setting) -> Option<&'a Value> {
        if !defaults && let Some(change) = self.changes.get(&setting) {
            return change.value.as_ref();
        }
        Some(&self.defaults.get(&setting)?.value)
    }

    pub(super) fn overlay_value(self, defaults: bool, items: &'a [Item], setting: Setting) -> Option<&'a Value> {
        match check::edit(items, setting) {
            Some(Edit::Set(value)) => Some(value),
            Some(Edit::Removed) => self.returned_default(items, setting),
            Some(Edit::Reset) => self.base_value(true, setting).or(self.returned_default(items, setting)),
            None => self.base_value(defaults, setting),
        }
    }

    /// The binary's value where these items return an omitted stock default.
    #[must_use]
    pub fn returned_default(self, items: &[Item], setting: Setting) -> Option<&'a Value> {
        super::returns::for_stock(self, items, setting)?;
        Some(&self.left_out.get(&setting)?.value)
    }

    pub(super) fn offered_values(self, defaults: bool, items: &[Item]) -> List<Setting> {
        let count = self
            .defaults
            .len()
            .checked_add(self.changes.len())
            .expect("settings union")
            .checked_add(u32::try_from(items.len()).expect("bounded items"))
            .expect("overlay names");
        let mut names = Map::with_capacity(count);
        for (&setting, _) in self.defaults {
            names.insert(setting, ()).expect("default names");
        }
        if !defaults {
            for (&setting, _) in self.changes {
                names.insert(setting, ()).expect("change names");
            }
            for item in items {
                if !super::application::is_application(item.setting) {
                    names.insert(item.setting, ()).expect("overlay names");
                }
            }
        }
        let mut result = List::with_capacity(names.len());
        for (&setting, ()) in &names {
            if self.overlay_value(defaults, items, setting).is_some() {
                result.push(setting).expect("offered names");
            }
        }
        result
    }

    pub(super) fn charter_from(
        self,
        number: u32,
        defaults: bool,
        items: &[Item],
        supplied: &Map<Setting, Default>,
    ) -> Option<Charter> {
        let setting = Setting::Charter(number);
        let (value, explicit) = self.charter_value(setting, defaults, items, supplied)?;
        let mut charter = match value {
            Value::Charter(charter) if explicit => return Some(charter.as_ref().clone()),
            Value::Charter(charter) => charter.as_ref().clone(),
            Value::Overlay(_) => supplied.get(&setting)?.value.as_charter()?.clone(),
            Value::Template(_)
            | Value::Policy(_)
            | Value::Rules(_)
            | Value::Model(_)
            | Value::Limits(_)
            | Value::Provider(_)
            | Value::Worker(_)
            | Value::Application(_) => return None,
        };
        if let Some(link) = self.charter_capabilities
            && number == link.target
            && link.source != number
            && let Some((source, _)) = self.charter_value(Setting::Charter(link.source), defaults, items, supplied)
        {
            if let Some(source) = source.as_charter() {
                CharterCapabilities::inherit(&mut charter, source);
            } else if let Value::Overlay(overlay) = source
                && let Some(base) = supplied.get(&Setting::Charter(link.source))
                && let Some(base) = base.value.as_charter()
            {
                CharterCapabilities::inherit(&mut charter, &overlaid(base, overlay));
            }
        }
        if let Value::Overlay(overlay) = value {
            charter = overlaid(&charter, overlay);
        }
        Some(charter)
    }
    fn charter_value(
        self,
        setting: Setting,
        defaults: bool,
        items: &'a [Item],
        supplied: &'a Map<Setting, Default>,
    ) -> Option<(&'a Value, bool)> {
        match check::edit(items, setting) {
            Some(Edit::Set(value)) => return Some((value, true)),
            Some(Edit::Removed) => return None,
            None if !defaults => {
                if let Some(change) = self.changes.get(&setting) {
                    return Some((change.value.as_ref()?, true));
                }
            }
            Some(Edit::Reset) | None => {}
        }
        Some((&supplied.get(&setting)?.value, false))
    }
}
