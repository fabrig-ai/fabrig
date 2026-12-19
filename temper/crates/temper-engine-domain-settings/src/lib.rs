//! The engine root's typed setting and work policy decisions.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod charter_room;
pub mod kinds;
pub mod playground;
pub mod project_charters;
pub mod startup;
pub mod stock_charters;
pub mod work;

#[cfg(test)]
mod tests;
