//! The engine key of a named tools request.
use crate::jig::key::{Name, named};
pub use temper_client_domain_forge::key::TOOLS;
#[must_use]
pub fn engine(name: &Name) -> skein_lib::RequestKey {
    named(TOOLS, name)
}
