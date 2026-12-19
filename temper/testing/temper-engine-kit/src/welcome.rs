//! The welcome the deployment shows its people: the setting that turns it on or off, and whether the root shows it.
use crate::D;
use jig_domain_core::settings::{Edit, Item, Setting};
use temper_engine_domain_forge::settings;
use temper_engine_domain_world::kinds;

const KIND: u32 = 20;

/// The item that sets whether the welcome is shown, or resets the setting to the deployment's default where
/// `shown` is none.
#[must_use]
pub fn welcome_item(shown: Option<bool>) -> Item {
    match shown {
        Some(shown) => kinds::item(KIND, 0, 1, &settings::Value::Welcome(settings::Welcome { shown })),
        None => Item { setting: Setting::Application { kind: KIND, scope: 0, number: 1 }, edit: Edit::Reset },
    }
}

impl D {
    /// Whether the root shows the welcome now.
    #[must_use]
    pub fn welcome_shown(&self) -> bool {
        self.world.root.welcome()
    }
}
