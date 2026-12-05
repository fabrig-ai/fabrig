//! Local browser enhancement of the Settings rail
//! (temper/docs/design/client/pages/chat/conversation.md, 3).
mod replay;
#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(target_arch = "wasm32")]
pub(crate) use web::Rail;
