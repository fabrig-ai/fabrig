//! temper's native client and terminal shell (client/README.md, section 2).
#![forbid(unsafe_code)]
#[cfg(test)]
extern crate self as temper_client_shell_terminal;
pub mod address;
pub mod client;
pub mod diagnostics;
/// Terminal rendering fixtures shared by tests.
pub mod golden {
    /// The rendered frame for an adoption refused because the repository was not found.
    pub const ADOPT_REFUSED_NOT_FOUND: &[u8] = include_bytes!("tests/golden/adopt_refused_not_found.txt");
}
pub mod limits;
pub mod route;
pub mod terminal;
#[cfg(test)]
mod tests;
