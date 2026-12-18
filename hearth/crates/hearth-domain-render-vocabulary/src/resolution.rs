//! A resolution run's decoded install identity.
use alloc::boxed::Box;
/// A package's identity, ordered by name, architecture, then version.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Inst {
    pub name: Box<[u8]>,
    pub architecture: Box<[u8]>,
    pub version: Box<[u8]>,
}
