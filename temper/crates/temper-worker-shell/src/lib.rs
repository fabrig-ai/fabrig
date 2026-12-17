//! The worker's half of a start and program-login, for every binary that runs a worker (temper/docs/design/protocol/binaries.md, 1 and 5).
use std::{
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};
mod binary;
#[cfg(test)]
mod configuration_tests;
pub mod fetch;
pub mod lines;
pub mod served;
pub use binary::{WORKER, main};
use temper_shell::directories::EnvironmentEntry;
pub mod agent;
pub mod program_login;
pub mod worker;
pub use program_login::PROGRAM_LOGIN;

/// Where a worker's agents keep each model request (temper/docs/design/draft/dogfood-hacks.md, 2.13).
#[must_use]
pub fn dump_llm(environment: &[EnvironmentEntry]) -> Option<PathBuf> {
    let value = temper_shell::environment::INTERNAL_DUMP_LLM.value(environment)?;
    match std::path::absolute(path(value)) {
        Ok(directory) => Some(directory),
        Err(why) => {
            use std::io::Write;
            drop(writeln!(std::io::stderr(), "temper serve: TEMPER_INTERNAL_DUMP_LLM: {why}"));
            None
        }
    }
}
fn path(bytes: &[u8]) -> &Path {
    Path::new(std::ffi::OsStr::from_bytes(bytes))
}
#[cfg(test)]
mod tests;

#[doc(hidden)]
pub mod testing;
