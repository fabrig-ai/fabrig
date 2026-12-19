//! What an account is and what the store keeps of it.
//! An account and each of its sources are numbered by one counter that never gives a number
//! twice; a source's number is the number its grants and its runs' notices carry.
use alloc::boxed::Box;
use skein_lib::Wall;

/// The longest subject kept: an ID token's `sub` is at most 255 ASCII characters.
pub const SUBJECT: u32 = 255;
/// The longest display name a holder gives an account.
pub const DISPLAY: u32 = 64;
/// The longest program source's name.
pub const NAME: u32 = 32;

/// Maximum explicit payers of an account.
pub const USES: u32 = 16;

/// Whose work an account pays for.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Use {
    Party(u64),
    Project(u32),
}

/// Who holds an account: the deployment, or a party by its number.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Holder {
    Deployment,
    Party(u64),
}

/// A source's kind. A program's source keeps its name beside its kind.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    SignIn,
    Key,
    Program,
    None,
}

/// What runs' agents noticed of a source, kept with a wall reset so that it means the same
/// after a restart. The component says the rest of a source's state again.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Held {
    Limited { reset: Option<Wall> },
    Refused,
    Moving,
}

/// What an account's last list reads gave.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ListRecord {
    pub names: u64,
    pub read: Option<Wall>,
    pub tried: Option<Wall>,
    pub failure: Option<ReadFailure>,
    pub left_out: u32,
}

/// Why a list read failed, without provider words.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ReadFailure {
    Refused { status: u16 },
    Unreachable,
    Unreadable,
    Deadline,
    Agent,
    Room,
}

/// A record of the accounts' family: its counter, reservations, accounts, sources and facts.
/// An account's uses name exactly its payers, or leave the default.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Stored {
    /// What the provider says, kept apart from the account.
    Facts { account: u32, facts: Box<[crate::AccountFact]> },
    /// The number the counter gives next; no number below it is given again.
    Next { number: u32 },
    /// A lifetime reservation, retained after removal; also names unresolved host cleanup.
    Issued { number: u32, holder: Holder, name: Box<[u8]>, signed_out: bool },
    /// An empty subject is none: no signed-in source gave one.
    Account {
        number: u32,
        provider: u32,
        holder: Holder,
        place: u32,
        uses: Option<Box<[Use]>>,
        subject: Box<[u8]>,
        display: Box<[u8]>,
        list: Option<ListRecord>,
    },
    /// A source of an account at its place in the holder's order; the name is a program's,
    /// empty for every other kind.
    Source { account: u32, number: u32, place: u32, kind: Kind, name: Box<[u8]>, held: Option<Held> },
}

/// A record's key in the store.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Key {
    Next,
    Account { number: u32 },
    Source { account: u32, number: u32 },
    Issued { number: u32 },
    Facts { account: u32 },
}

impl Stored {
    #[must_use]
    pub const fn key(&self) -> Key {
        match self {
            Stored::Next { .. } => Key::Next,
            Stored::Facts { account, .. } => Key::Facts { account: *account },
            Stored::Issued { number, .. } => Key::Issued { number: *number },
            Stored::Account { number, .. } => Key::Account { number: *number },
            Stored::Source { account, number, .. } => Key::Source { account: *account, number: *number },
        }
    }
}

/// At most `bound` bytes.
pub(crate) fn within(bytes: &[u8], bound: u32) -> bool {
    match u32::try_from(bytes.len()) {
        Ok(length) => length <= bound,
        Err(_) => false,
    }
}

/// Explicit uses are bounded and contain no repeated payer.
pub(crate) fn valid_uses(uses: Option<&[Use]>) -> bool {
    let Some(uses) = uses else { return true };
    if uses.len() > skein_lib::length::usize_of(USES) {
        return false;
    }
    for (index, payer) in uses.iter().enumerate() {
        for other in uses.iter().take(index) {
            if payer == other {
                return false;
            }
        }
    }
    true
}
