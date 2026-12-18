//! The canonical encoding of hearth's values, and a tree entry's path.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod encode;
pub mod hash;
pub mod path;

#[cfg(test)]
mod tests;
