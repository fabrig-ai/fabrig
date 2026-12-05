//! A chat's file directories and the checkout's side of their exchanges
//! (temper/docs/design/domain/copies/files.md, 2, 3.4 and 4.1).
use alloc::boxed::Box;
use skein_lib::Token;

pub const PIECE_BYTES: u32 = 65_536;
pub const WAITING_FILES: u32 = 16;
pub const UNHANDED_FILES: u32 = 16;
const NAME_BYTES: usize = 128;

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

#[derive(PartialEq, Eq, Debug)]
pub enum Ask {
    WaitingPiece { number: u64, offset: u32 },
    Received { numbers: Box<[u64]> },
    Hand { name: Box<[u8]>, size: u32, sha256: [u8; 32], offset: u32, bytes: Box<[u8]> },
}

#[derive(PartialEq, Eq, Debug)]
pub enum Answer {
    Piece { bytes: Box<[u8]> },
    NotWaiting,
    Kept,
    Handed,
    Unadmitted { words: Box<[u8]> },
    Unanswered,
}

#[derive(PartialEq, Eq, Debug)]
pub struct Report {
    pub unhanded: Box<[Unhanded]>,
    pub more: u32,
}

impl Report {
    #[must_use]
    pub fn empty() -> Self {
        Self { unhanded: Box::new([]), more: 0 }
    }
}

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

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Place {
    pub workspace: Token,
    pub directory: Box<[u8]>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Operation {
    Make,
    List,
    Read { name: Box<[u8]>, file_bytes: u32, turn_bytes: Option<u32> },
    Write { name: Box<[u8]>, offset: u32, bytes: Box<[u8]> },
    Rename { from: Box<[u8]>, to: Box<[u8]> },
    Remove { name: Box<[u8]> },
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Done {
    Listed(Box<[Entry]>),
    Read(Box<[u8]>),
    NotRegular,
    TooLarge,
    PastTurn,
}

// Sorted by the raw name, not the name as printed in the ending answer.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Entry {
    pub name: Box<[u8]>,
    pub regular: bool,
}

#[must_use]
#[expect(clippy::disallowed_methods, reason = "checks UTF-8 and Unicode control characters at the file name boundary")]
pub fn valid_name(name: &[u8]) -> bool {
    if name.is_empty() || name.len() > NAME_BYTES || name.starts_with(b".") || name.contains(&b'/') {
        return false;
    }
    let Ok(text) = core::str::from_utf8(name) else { return false };
    for character in text.chars() {
        if character.is_control() {
            return false;
        }
    }
    true
}

pub(crate) fn report_name(name: &[u8]) -> Box<[u8]> {
    let text = skein_lib::bytes::utf8_replaced(name);
    skein_lib::bytes::utf8_prefix(&text, NAME_BYTES).into()
}
