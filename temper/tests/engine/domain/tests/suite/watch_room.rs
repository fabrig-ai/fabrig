//! The watch room's world: a signed-in direct driver under chosen limits.
use temper_engine_domain as root;
use temper_engine_domain_world::{direct::Driver, store::Store, walking};

const SEED: u64 = 91; // The direct driver's configuration.

pub(super) fn driver_with_limits(limits: &root::Limits) -> Driver {
    let mut driver = Driver::configured(Store::new(), [walking::config(SEED), walking::config(SEED)], limits);
    driver.settle();
    driver.sign_in();
    driver.settle();
    driver
}
