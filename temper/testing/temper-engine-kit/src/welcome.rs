//! The welcome the deployment shows its people: the setting that turns it on or off, and whether the root shows it.
use crate::D;
use jig_domain_core::settings::{Edit, Item, Setting};
use temper_engine_domain::Tool;
use temper_engine_domain_forge::settings;
use temper_engine_domain_world::kinds;

const KIND: u32 = 20;

/// The setting that says whether the welcome is shown.
#[must_use]
pub fn welcome_item(shown: bool) -> Item {
    kinds::item(KIND, 0, 1, &settings::Value::Welcome(settings::Welcome { shown }))
}

/// The call that proposes `item`, a welcome item, to the owners against the revision `against`.
#[must_use]
pub fn welcome_proposal(against: u32, item: Item, reason: &str) -> Tool {
    let kinds = kinds::decoded(std::slice::from_ref(&item));
    Tool::ProposeSettings { against, items: Box::new([item]), reason: reason.as_bytes().into(), kinds, more: false }
}

/// The edit that resets the welcome setting to the deployment's default.
#[must_use]
pub fn welcome_reset() -> Item {
    Item { setting: Setting::Application { kind: KIND, scope: 0, number: 1 }, edit: Edit::Reset }
}

impl D {
    /// Whether the root shows the welcome now.
    #[must_use]
    pub fn welcome_shown(&self) -> bool {
        self.world.root.welcome()
    }
}
