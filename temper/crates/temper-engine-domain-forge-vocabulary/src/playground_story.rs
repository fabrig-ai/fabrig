//! A composition's typed playground story (temper/docs/design/playground.md, 5.1).
use alloc::boxed::Box;

/// A screenplay-local binding, not a task ID.
pub type Name = Box<[u8]>;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Story {
    pub project: Box<[u8]>,
    pub owner: Box<[u8]>,
    pub name: Box<[u8]>,
    pub landing: Box<[u8]>,
    pub prelude: Box<[Act]>,
    pub arrival: Arrival,
    pub tours: Box<[Tour]>,
}

impl Story {
    /// The empty Widget fixture, with no acts, arrival marks or tours.
    pub fn widget() -> Self {
        Self {
            project: b"Demo".as_slice().into(),
            owner: b"playground".as_slice().into(),
            name: b"widget".as_slice().into(),
            landing: b"main".as_slice().into(),
            prelude: Box::new([]),
            arrival: Arrival::default(),
            tours: Box::new([]),
        }
    }

    /// Owner, repository and landing branch for the fake forge's setup entry.
    pub fn repository(&self) -> (&[u8], &[u8], &[u8]) {
        (&self.owner, &self.name, &self.landing)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Act {
    Chat {
        name: Name,
        words: Box<[u8]>,
        ask_temper: bool,
    },
    /// Goals in the order of the offer document, empty except for a milestone.
    Accept {
        name: Name,
        chat: Name,
        way: Box<[u8]>,
        goals: Box<[Name]>,
    },
    /// Words begin with the work's title.
    Work {
        name: Name,
        way: Box<[u8]>,
        words: Box<[u8]>,
        after: Box<[Name]>,
    },
    /// Includes setting the ordinary project triager.
    Triager {
        name: Name,
        words: Box<[u8]>,
    },
    /// Waits for the named pieces to land on the project's home; sends no request.
    Await {
        landed: Box<[Name]>,
    },
}

/// Marks bind to typed receipts of the same attempt. An empty set does not wait.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Arrival {
    pub landed: Box<[Name]>,
    pub question: Option<Name>,
    pub triager: Option<Name>,
    pub checking: Option<Triaged>,
    pub landing: Option<Name>,
    pub brief: bool,
}

/// A change with this exact title and with the named role as requester.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Triaged {
    pub role: Name,
    pub title: Box<[u8]>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Tour {
    pub name: Name,
    pub title: Box<[u8]>,
    pub length: Box<[u8]>,
    pub request: Box<[u8]>,
    pub steps: Box<[TourStep]>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TourStep {
    pub title: Box<[u8]>,
    pub words: Box<[u8]>,
    pub points_at: Option<TourPoint>,
    pub when: TourWhen,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TourPoint {
    Offer,
    ChatWork,
    Work,
    Need,
    FailedCheck,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TourWhen {
    Request,
    Offer,
    Accepted,
    ConcurrentGoals,
    CiFailed,
    CiPassedAgain,
    Question,
    Landed,
    MilestoneEnded,
}
