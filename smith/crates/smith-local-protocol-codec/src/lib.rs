//! The local store's record codecs.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
extern crate alloc;

#[rustfmt::skip]
#[path = "generated/local_store.rs"]
pub mod local_store_v1;
