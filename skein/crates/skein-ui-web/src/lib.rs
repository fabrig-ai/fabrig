//! Browser parts, usable independently (ui/web/README.md, 4.1).
#![forbid(unsafe_code)]

pub mod bridge;
pub mod clipboard;
pub mod dom;
pub mod files;
pub mod inbox;
pub mod log;
mod look;
pub mod mapping;
mod navigation;
pub mod page;
pub mod screen;
pub mod svg;
pub use look::Look;

#[cfg(target_arch = "wasm32")]
pub use wasm_bindgen::prelude::wasm_bindgen;

#[cfg(test)]
mod tests;

pub mod fetch;
pub mod hidden;
pub mod platform;
pub mod store;
pub mod transport;

pub mod history;
pub mod restart;
pub mod tab;
pub mod timer;
pub mod title;
