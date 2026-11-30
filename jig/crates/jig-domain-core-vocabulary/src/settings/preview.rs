//! Read-only settings at a proposed edit, for a connector's own admission checks.
use super::{Current, Item, Setting, Value, catalogue, charters, check};
use crate::{Charter, Limits};
use skein_lib::List;

#[derive(Clone, Copy, Debug)]
pub struct Preview<'a> {
    current: &'a Current,
}

impl<'a> Preview<'a> {
    #[must_use]
    pub const fn new(current: &'a Current) -> Self {
        Self { current }
    }

    #[must_use]
    pub fn offered(self, items: &[Item]) -> List<Setting> {
        check::offered(self.current, false, items)
    }

    #[must_use]
    pub fn value(self, items: &'a [Item], setting: Setting) -> Option<&'a Value> {
        check::overlay_value(self.current, false, items, setting)
    }

    #[must_use]
    pub fn charter(self, number: u32, items: &[Item], limits: &Limits) -> Option<Charter> {
        let charter = self.current.made_charter(number, false, items)?;
        let models = catalogue::overlay(self.current, false, items);
        charters::resolved(&charter, &models, limits)
    }

    #[must_use]
    pub const fn charter_capabilities(self) -> Option<super::CharterCapabilities> {
        self.current.charter_capabilities
    }
}
