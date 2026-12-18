//! Shared setup over existing fixtures and the standard client harness.
use skein_fake_person::{Find, Step};
use skein_ui::Role;
use temper_client_domain::Address;

pub fn press(role: Role, name: &[u8]) -> Step<Address> {
    Step::Press { find: Find::exactly_named(role, name) }
}
