//! The setup runs in flight and the rule that admits, holds, queues or refuses a plan
//! (temper/docs/design/protocol/forge/engine.md, 6).
//!
//! A forge has one writing run at a time, beside any number of Reachable reads. The routing keeps what each run
//! carries beyond that in `extra`, tells `admit` the facts it reads off the engine, and does what it answers.
use alloc::boxed::Box;
use alloc::collections::btree_map;
use skein_forge_setup::host;
use skein_lib::{Map, Token};
use temper_engine_domain_forge_vocabulary::{Connection, MakingKey};

/// What a run is doing, which decides whether it writes and who started it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Manifest,
    Convert,
    Paste,
    Check,
    Install,
    Accept,
    Reconcile,
    LocalTakeOver,
    LocalRemoval,
    LocalReconcile,
    LocalCreate,
    AdminReconcile,
    AdminCreate,
    LocalConnect,
    Adopt,
    Follow,
    Reachable,
    Access,
    Making,
}

/// The kind of run a plan starts.
#[must_use]
pub fn kind(plan: &host::Plan) -> Kind {
    match plan {
        host::Plan::Manifest { .. } => Kind::Manifest,
        host::Plan::Convert { .. } => Kind::Convert,
        host::Plan::Install { .. } => Kind::Install,
        host::Plan::Accept { .. } => Kind::Accept,
        host::Plan::Reconcile { .. } => Kind::Reconcile,
        host::Plan::Adopt { repository, .. } => match repository {
            host::Repository::Path { .. } => Kind::Access,
            host::Repository::Id(_) => Kind::Adopt,
        },
        host::Plan::Create { .. } => Kind::LocalCreate,
        host::Plan::Copy { .. } => Kind::Making,
        host::Plan::Paste { .. } => Kind::Paste,
        host::Plan::TakeOver { .. } => Kind::LocalTakeOver,
        host::Plan::Check { .. } => Kind::Check,
        host::Plan::Reachable { .. } | host::Plan::WelcomeRepository { .. } => Kind::Reachable,
    }
}

/// What a first set-up carries to its end: the playground's or the person's own first repository.
#[derive(Debug)]
pub struct Intent {
    pub playground: bool,
    pub sample: bool,
    pub label: Box<[u8]>,
    pub org: Box<[u8]>,
    pub repository: Box<[u8]>,
}

/// What a run carries beside its forge, kind and origin: the routing's own parts of a run, kept with it.
#[derive(Debug)]
pub struct Extra {
    pub making: Option<MakingKey>,
    pub words: Option<Box<[u8]>>,
    pub first: Option<Intent>,
    /// The connection to put back when a conversion stops.
    pub previous: Connection,
}

impl Extra {
    /// A run that carries nothing but the connection it found.
    #[must_use]
    pub const fn found(previous: Connection) -> Self {
        Self { making: None, words: None, first: None, previous }
    }
}

/// A run in flight: its forge, what it does, whether the engine started it, and what the routing carries with it.
#[derive(Debug)]
pub struct Run<P> {
    pub forge: u16,
    pub kind: Kind,
    pub internal: bool,
    pub extra: P,
}

/// The runs in flight, bounded by `setup.runs`.
#[derive(Debug)]
pub struct Runs<P> {
    runs: Map<Token, Run<P>>,
}

impl<P> Runs<P> {
    #[must_use]
    pub const fn new(figure: u32) -> Self {
        Self { runs: Map::with_capacity(figure) }
    }

    /// Keep the run under the token, replacing one it has; a full table hands the run back.
    ///
    /// # Errors
    /// The run, when its token is new and every slot is taken.
    pub fn insert(&mut self, token: Token, run: Run<P>) -> Result<(), Run<P>> {
        match self.runs.insert(token, run) {
            Ok(_) => Ok(()),
            Err((_, run)) => Err(run),
        }
    }

    #[must_use]
    pub fn get(&self, token: &Token) -> Option<&Run<P>> {
        self.runs.get(token)
    }

    pub fn get_mut(&mut self, token: &Token) -> Option<&mut Run<P>> {
        self.runs.get_mut(token)
    }

    pub fn remove(&mut self, token: &Token) -> Option<Run<P>> {
        self.runs.remove(token)
    }

    #[must_use]
    pub fn contains_key(&self, token: &Token) -> bool {
        self.runs.contains_key(token)
    }

    #[must_use]
    pub fn len(&self) -> u32 {
        self.runs.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.runs.is_empty()
    }

    pub fn iter(&self) -> btree_map::Iter<'_, Token, Run<P>> {
        self.runs.iter()
    }

    /// The run with the least token.
    #[must_use]
    pub fn first(&self) -> Option<(&Token, &Run<P>)> {
        self.runs.first()
    }

    /// The forge's one writing run: a live run of it that is not a read, or its removal.
    #[must_use]
    pub fn busy(&self, forge: u16, deleting: bool) -> bool {
        if deleting {
            return true;
        }
        for (_, run) in self {
            if run.forge == forge && run.kind != Kind::Reachable {
                return true;
            }
        }
        false
    }

    /// A Reachable read of the forge is live.
    #[must_use]
    pub fn reading(&self, forge: u16) -> bool {
        for (_, run) in self {
            if run.forge == forge && run.kind == Kind::Reachable {
                return true;
            }
        }
        false
    }

    /// Busy with the engine's own runs alone: the reconcile after a connect, at a start or on a hint.
    #[must_use]
    pub fn busy_internally(&self, forge: u16, deleting: bool) -> bool {
        if deleting {
            return false;
        }
        let mut any = false;
        for (_, run) in self {
            if run.forge == forge && run.kind != Kind::Reachable {
                if !run.internal {
                    return false;
                }
                any = true;
            }
        }
        any
    }

    /// The figure, when every slot it names is taken. The routing names the live `setup.runs` each time: a
    /// limit set after the table was made applies at once.
    #[must_use]
    pub fn full(&self, figure: u32) -> Option<u32> {
        if self.runs.len() == figure { Some(figure) } else { None }
    }
}

impl<'a, P> IntoIterator for &'a Runs<P> {
    type Item = (&'a Token, &'a Run<P>);
    type IntoIter = btree_map::Iter<'a, Token, Run<P>>;

    fn into_iter(self) -> Self::IntoIter {
        self.runs.iter()
    }
}

/// What `admit` reads off the engine about the plan's forge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(clippy::struct_excessive_bools, reason = "each fact is one yes or no the routing reads off the engine")]
pub struct Facts {
    /// The forge ended.
    pub ended: bool,
    /// The setup host runs: no drain, no closing, a host.
    pub open: bool,
    /// The forge waits on GitHub's API.
    pub waiting: bool,
    /// The forge cannot be reached.
    pub unreachable: bool,
    /// The host serves the forge.
    pub served: bool,
    /// The forge holds App records.
    pub holds_app: bool,
    /// The forge's removal is under way.
    pub deleting: bool,
    /// The links have room to hold an Install.
    pub held_room: bool,
    /// How many runs the table takes now (`setup.runs`).
    pub figure: u32,
}

/// Why a plan is refused, in the order `admit` checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Ended,
    NotRunning,
    Unreachable,
    Unserved,
    HoldsApp,
    Busy,
    Full(u32),
}

/// What to do with a plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Admission {
    /// Start its run.
    Run,
    /// Wait for GitHub's API.
    Queue,
    /// Hold an Install behind the engine's own run.
    Hold,
    Refuse(Refusal),
}

/// Admit, queue, hold or refuse a plan, the first gate that applies deciding.
#[must_use]
pub fn admit<P>(runs: &Runs<P>, plan: &host::Plan, facts: &Facts) -> Admission {
    let forge = forge(plan);
    let kind = kind(plan);
    if facts.ended {
        Admission::Refuse(Refusal::Ended)
    } else if !facts.open {
        Admission::Refuse(Refusal::NotRunning)
    } else if facts.waiting {
        Admission::Queue
    } else if facts.unreachable {
        Admission::Refuse(Refusal::Unreachable)
    } else if !facts.served {
        Admission::Refuse(Refusal::Unserved)
    } else if (kind == Kind::Manifest || kind == Kind::Convert) && facts.holds_app {
        Admission::Refuse(Refusal::HoldsApp)
    } else if kind == Kind::Install && runs.busy_internally(forge, facts.deleting) && facts.held_room {
        // An Install's link writes nothing: it waits for the engine's own run, never a person's.
        Admission::Hold
    } else if if kind == Kind::Reachable { runs.reading(forge) } else { runs.busy(forge, facts.deleting) } {
        Admission::Refuse(Refusal::Busy)
    } else if let Some(figure) = runs.full(facts.figure) {
        Admission::Refuse(Refusal::Full(figure))
    } else {
        Admission::Run
    }
}

/// The forge a plan is for.
#[must_use]
pub fn forge(plan: &host::Plan) -> u16 {
    match plan {
        host::Plan::Manifest { forge, .. }
        | host::Plan::Convert { forge, .. }
        | host::Plan::Paste { forge, .. }
        | host::Plan::Install { forge }
        | host::Plan::Accept { forge, .. }
        | host::Plan::Reconcile { forge, .. }
        | host::Plan::Check { forge }
        | host::Plan::TakeOver { forge, .. }
        | host::Plan::Adopt { forge, .. }
        | host::Plan::Create { forge, .. }
        | host::Plan::Copy { forge, .. }
        | host::Plan::Reachable { forge, .. }
        | host::Plan::WelcomeRepository { forge, .. } => *forge,
    }
}
