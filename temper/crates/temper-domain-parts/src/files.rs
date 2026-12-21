//! A chat's file directories, waiting files, and what could not be handed back.

use alloc::boxed::Box;

/// A chat's file directories and waiting file metadata.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FilesItem {
    pub received: Box<[u8]>,
    pub to_hand: Box<[u8]>,
    pub waiting: Box<[WaitingFile]>,
    pub hand: HandBounds,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct WaitingFile {
    pub number: u64,
    pub name: Box<[u8]>,
    pub size: u32,
    pub sha256: [u8; 32],
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct HandBounds {
    pub file_bytes: u32,
    pub files: u32,
    pub bytes: u32,
}

/// An entry still in the chat's hand directory and why it stayed there.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Unhanded {
    pub name: Box<[u8]>,
    pub why: Unhand,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Unhand {
    NotRegular,
    Name,
    TooLarge,
    PastTurn,
    Unreadable,
    Refused { words: Box<[u8]> },
    Unanswered,
}
