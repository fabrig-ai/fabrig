//! Portable UI trees, building and diffs (ui/tree.md, section 1, and ui/README.md, sections 5 and 7).

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;
mod binding;
pub(crate) mod builder;
pub mod date;
pub(crate) mod diff;
pub mod flow;
pub mod highlight;
mod limits;
pub mod look;
pub mod markdown;
pub mod outline;
pub mod phrases;
pub mod scene;
pub(crate) mod tree;
mod view;

pub use binding::{Act, Binding, BoundAct, LogEdge, number, takes};
pub use builder::{Builder, Slot, SlotId};
pub use diff::{Attribute, Made, Patch, diff};
pub use limits::{Limits, valid};
pub use tree::{
    Drawing, DrawingKind, EntryKind, Fraction, Key, MenuButton, Modifier, Node, NodeId, Owner, Picture, Region, Role,
    Run, Shortcut, SlotRef, Sort, Source, Spans, State, Style, TextRun, Tree, Value,
};
pub use view::View;

#[cfg(test)]
pub(crate) mod tests;
