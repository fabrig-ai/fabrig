//! The crate graph and vocabulary guard for the kit's source tree.

pub mod client_names;
pub mod manifest;
pub mod repository;

pub use files::Files;

mod accounts;
mod files;
mod names;
mod tools;

#[cfg(test)]
use repository as tree;
#[cfg(test)]
mod tests;
