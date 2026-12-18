//! Boot parameters and mutability.
use alloc::boxed::Box;
/// Before and after.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Change {
    pub before: Boot,
    pub after: Boot,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Boot {
    pub params: Box<[Box<[u8]>]>,
    pub mutable: bool,
}
