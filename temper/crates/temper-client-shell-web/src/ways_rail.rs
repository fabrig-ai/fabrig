//! Local browser enhancement of the Settings rail.
mod replay;
#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(target_arch = "wasm32")]
pub(crate) use web::Rail;
