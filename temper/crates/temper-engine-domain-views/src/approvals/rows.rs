//! Each watcher's changes waiting on a person's approval (domain/forge/change/questions.md, 2).
use alloc::boxed::Box;
use skein_lib::Wall;

/// Whether the watcher's review would count for the approval a row waits on (domain/forge/change/questions.md, 2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum YourReview {
    Counts,
    /// The watcher doesn't count as a person on the change's forge.
    NoAccount,
    /// Fewer members count as people there with the role than the approval asks.
    TooFew,
    /// The approval's role isn't the watcher's: an owner seeing the wait.
    OtherRole,
}

/// A change waiting on a person's approval, as one watcher sees it (domain/forge/change/questions.md, 2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ApprovalRow {
    pub task: u64,
    pub project: u32,
    /// The outermost goal above the change's task, if any.
    pub goal: Option<u64>,
    pub forge: u16,
    pub owner: Box<[u8]>,
    pub name: Box<[u8]>,
    pub pull: u64,
    pub title: Box<[u8]>,
    pub since: Wall,
    /// The approval it waits on: 0 for the deployment's rules, else the project.
    pub scope: u32,
    pub rule: u32,
    pub role: u32,
    pub required: u32,
    pub counted: u32,
    pub sets: Box<[ApprovalSet]>,
    pub whole: bool,
    pub yours: YourReview,
    pub signed: Box<[ApprovalPerson]>,
    pub can_sign: Box<[ApprovalPerson]>,
    pub can_sign_more: u32,
    pub size: Option<ApprovalSize>,
    /// When the sign-off wait goes overdue.
    pub bound: Option<Wall>,
}

/// The forge's counts narrowed for an approval row (client/forge/records.md, `approvals`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ApprovalSize {
    pub files: u32,
    pub additions: u32,
    pub deletions: u32,
    pub cut: bool,
}

/// A touched path set of this row's approval (domain/forge/change/questions.md, 2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ApprovalSet {
    pub number: u8,
    pub name: Box<[u8]>,
}

/// A signer at the head or a person who can still sign (domain/forge/change/questions.md, 2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ApprovalPerson {
    pub person: u64,
    pub name: Box<[u8]>,
}

/// One follow waiting on its person owner (temper/docs/design/client/forge/records.md, 12).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FollowNeed {
    pub project: u32,
    pub follow: u32,
    pub task: Option<u64>,
    pub title: Box<[u8]>,
    pub after: [u8; 32],
    pub change: Option<u64>,
    pub words: Box<[u8]>,
    pub others: u32,
    pub since: Wall,
    pub bound: Wall,
}

impl FollowNeed {
    /// Deeply owned row bytes in one whole delivery.
    #[must_use]
    pub fn owned_bytes(&self) -> usize {
        size_of::<Self>().saturating_add(self.title.len()).saturating_add(self.words.len())
    }
}

/// One project running the stock, shown to its owners (temper/docs/design/client/forge/records-stock.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct StockNeed {
    pub project: u32,
    pub commit: skein_forge::api::Commit,
    pub words: Box<[u8]>,
    pub since: Wall,
}

impl StockNeed {
    #[must_use]
    pub fn owned_bytes(&self) -> usize {
        size_of::<Self>().saturating_add(self.words.len())
    }
}

/// A role-file act waiting to be tried again (temper/docs/design/domain/forge/role-files.md, 9).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum RoleAct {
    Start,
    Change,
    End,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct RoleNeed {
    pub project: u32,
    pub path: Box<[u8]>,
    pub act: RoleAct,
    pub commit: skein_forge::api::Commit,
    pub words: Box<[u8]>,
    pub since: Wall,
}

impl RoleNeed {
    #[must_use]
    pub fn owned_bytes(&self) -> usize {
        size_of::<Self>().saturating_add(self.path.len()).saturating_add(self.words.len())
    }
}

/// One watcher's approvals document (client/forge/records.md).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Approvals {
    pub rows: Box<[ApprovalRow]>,
    /// The rows past the bound.
    pub more: u32,
    pub follows: Box<[FollowNeed]>,
    pub stock: Box<[StockNeed]>,
    pub role_files: Box<[RoleNeed]>,
}

impl Approvals {
    /// Deeply owned row bytes in one whole delivery (domain/forge/change/questions.md, 2).
    #[must_use]
    pub fn owned_bytes(&self) -> usize {
        let mut bytes = 0_usize;
        for row in &self.rows {
            bytes = bytes
                .saturating_add(size_of::<ApprovalRow>())
                .saturating_add(row.owner.len())
                .saturating_add(row.name.len())
                .saturating_add(row.title.len())
                .saturating_add(size_of_val(row.sets.as_ref()));
            for people in [&row.signed, &row.can_sign] {
                bytes = bytes.saturating_add(size_of_val(people.as_ref()));
                for person in people {
                    bytes = bytes.saturating_add(person.name.len());
                }
            }
            for set in &row.sets {
                bytes = bytes.saturating_add(set.name.len());
            }
        }
        for row in &self.follows {
            bytes = bytes.saturating_add(row.owned_bytes());
        }
        for row in &self.stock {
            bytes = bytes.saturating_add(row.owned_bytes());
        }
        for row in &self.role_files {
            bytes = bytes.saturating_add(row.owned_bytes());
        }
        bytes
    }
}
