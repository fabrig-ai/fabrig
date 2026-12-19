//! The playground's entry and frame.
#![forbid(unsafe_code)]

#[cfg(any(target_arch = "wasm32", test))]
mod playground;
