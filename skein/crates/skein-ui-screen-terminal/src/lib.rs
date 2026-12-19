//! Full-screen keys, drawing and terminal.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
extern crate alloc;
mod keys;
pub use keys::{Decoder, Key};
mod command;
pub use command::{Command, alias, command};
mod draw;
pub use draw::{ASK_BACKGROUND, Depth, ENTER, LEAVE, draw, draw_bound};
mod terminal;
pub use terminal::{Background, Settings, Terminal};
#[cfg(test)]
mod tests;
