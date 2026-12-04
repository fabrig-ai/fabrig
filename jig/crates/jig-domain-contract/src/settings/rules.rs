//! Deployment authority settings (jig/docs/design/domain/authority.md, 3–6 and 10).
use crate::effects::Judge;
use alloc::boxed::Box;
use skein_lib::{Duration, Wall};

/// Whether decisions judge spend against their budgets (domain/authority-budgets.md, 2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Budgets {
    On,
    Off,
}

/// Root-owned deployment configuration admitted by `Domain::new`; hard ceilings apply to every
/// later check. (domain/authority.md, section 6, and domain/authority-checks.md, section 1.4).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Rules {
    /// Deployment authority ceiling, admitted under `Limits`.
    pub ceiling: Authority,
    /// Deployment spend ceiling for a period; this value does not keep a period ledger.
    pub period_spend: u64,
    /// Exclusive lower bound of an offered run budget, strictly below the maximum.
    pub minimum_run_spend: u64,
    /// Inclusive run cap, no greater than the deployment authority's spend.
    pub maximum_run_spend: u64,
    /// Validated connector-scoped kind preorder, bounded by `Limits::implications`.
    pub implies: Implies,
    /// Deployment effect requirements, bounded by `Limits::requirements`.
    pub requirements: Box<[Requirement]>,
}

/// Whether a verdict holds at application or was observed before the decision.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Guard {
    /// The effect's system checks this state as it applies the effect.
    Guarded,
    /// The verdict must have been observed within this interval.
    Observed { freshness: Duration },
}

/// One requirement on an exact effect kind and a resource pattern.
/// The requirement's meaning belongs to its judging connector (domain/authority.md, section 10).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Requirement {
    pub connector: u16,
    pub kind: u16,
    /// Resources to which it applies, bounded by segment and byte limits.
    pub pattern: Pattern,
    pub judge: Judge,
    pub guard: Guard,
    pub must_be_guarded: bool,
}

/// What a task may do. Each collection is bounded before the root admits it.
/// Root-supplied permission value, ordered componentwise; checked inputs must fit the configured
/// collection and byte limits. (domain/authority.md, sections 3–5).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Authority {
    pub tools: Tools,
    /// The models its runs may use, and so their LLM providers. Permission comparisons
    /// distinguish literal ALL from a frozen named set, including all 64 configured models.
    pub models: Models,
    /// Resource grants, bounded by `Limits::grants` at admission.
    pub grants: Box<[Grant]>,
    /// Executor, lifetime task-count and depth ceiling.
    pub delegation: Delegation,
    /// Spend and wall-time ceiling, rather than current available funding.
    pub budget: Budget,
    pub notes: Scopes,
    /// Connector resource patterns on which this task may write notes.
    pub note_resources: Box<[ResourceScope]>,
}

/// Up to 64 tool families, one bit each. Configuration assigns the bits,
/// including each connector's read family; the root translates them.
/// Configuration-selected tool-family bits; authority interprets no connector-specific family
/// names. (domain/authority.md, sections 3–5).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Tools(/** Up to 64 configured family bits; inclusion is a bit-set subset test. */ pub u64);

/// Up to 64 configured models, one bit each in configuration's order. The rules, a policy or
/// a role that names fewer narrows them (domain/authority.md, sections 3
/// and 6).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Models {
    /// Every model, including models configured later.
    All,
    /// A frozen configured-model mask, including all 64 bits or none.
    Named(u64),
}

impl Models {
    /// Reordering and removal affect effective authority, never a retained ask's identity.
    #[must_use]
    pub fn remap(self, moved: &[u64; 64]) -> Self {
        match self {
            Self::All => Self::All,
            Self::Named(bits) => {
                let mut result = 0;
                for (bit, today) in moved.iter().enumerate() {
                    if bits.checked_shr(u32::try_from(bit).expect("bounded bit")).unwrap_or(0) & 1 == 1 {
                        result |= today;
                    }
                }
                Self::Named(result)
            }
        }
    }

    pub const NONE: Self = Self::Named(0);
    pub const ALL: Self = Self::All;

    #[must_use]
    pub const fn bits(self) -> u64 {
        match self {
            Self::All => u64::MAX,
            Self::Named(bits) => bits,
        }
    }

    #[must_use]
    pub const fn is_all(self) -> bool {
        match self {
            Self::All => true,
            Self::Named(_) => false,
        }
    }

    /// Preserve the selector tag across a vocabulary boundary.
    #[must_use]
    pub const fn from_parts(bits: u64, all: bool) -> Self {
        if all { Self::All } else { Self::Named(bits) }
    }

    #[must_use]
    pub const fn and(self, other: Self) -> Self {
        if self.is_all() && other.is_all() { Self::All } else { Self::Named(self.bits() & other.bits()) }
    }

    #[must_use]
    pub const fn or(self, other: Self) -> Self {
        if self.is_all() || other.is_all() { Self::All } else { Self::Named(self.bits() | other.bits()) }
    }

    #[must_use]
    pub const fn at_most(self, other: Self) -> bool {
        match (self, other) {
            (Self::All | Self::Named(_), Self::All) => true,
            (Self::All, Self::Named(_)) => false,
            (Self::Named(a), Self::Named(b)) => a & !b == 0,
        }
    }

    #[must_use]
    pub const fn run_by(self, executor: Executor) -> Self {
        match executor {
            Executor::Procedure(_) | Executor::Job(_) => Self::NONE,
            Executor::Charter(_) | Executor::Role(_) => self,
        }
    }
}

/// Note scopes relative to the task: goal, project and deployment.
/// Connector resource patterns are carried in `Authority::note_resources`.
/// (domain/authority.md, sections 3–5).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Scopes(/** Scope bits: goal 1, project 2 and deployment 4. */ pub u8);

impl Scopes {
    /// Goal-relative note scope.
    pub const GOAL: Scopes = Scopes(1);

    /// Project-relative note scope.
    pub const PROJECT: Scopes = Scopes(2);

    /// Deployment-relative note scope.
    pub const DEPLOYMENT: Scopes = Scopes(4);
}

/// One connector resource pattern permitted as a note scope.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ResourceScope {
    pub connector: u16,
    pub pattern: Pattern,
}

/// An effect or read of one connector's kind on the resources a pattern covers.
/// Permission for one connector's kind and the resources covered by its pattern.
/// (domain/authority.md, sections 3–5).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Grant {
    pub connector: u16,
    /// Granted kind, including configured implied kinds.
    pub kind: u16,
    /// Covered resources, bounded by segment and byte limits.
    pub pattern: Pattern,
}

/// Exact base segments, followed by the terminal's matching rule.
/// Owned resource coverage value; base and terminal bytes have the configured name limits.
/// (domain/authority.md, sections 3–5).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Pattern {
    /// Exact base segments, bounded by the configured segment and byte limits.
    pub segments: Box<[Box<[u8]>]>,
    /// Terminal coverage rule after the base.
    pub last: Last,
}

/// Terminal coverage after the exact base; even an empty terminal is one literal segment.
/// (domain/authority.md, sections 3–5).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Last {
    /// One additional segment exactly equal to this, with no descendants.
    Exact(/** Literal additional segment, bounded by `Limits::segment_bytes` at admission. */ Box<[u8]>),
    /// One additional segment beginning with this prefix, and all its descendants.
    Open(
        /** Prefix of the additional segment, bounded by `Limits::segment_bytes`; empty covers any additional segment. */
         Box<[u8]>,
    ),
}

/// Executors local to authority, numbered by configuration or project policy.
/// Configuration or project-policy identifier for a permitted executor, with no executor state
/// retained here. (domain/authority.md, sections 3–5).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Executor {
    /// Permission to delegate to an application job kind (jig/docs/design/domain/authority.md, 3).
    Job(u32),
    /// An agent running a configured charter.
    Charter(u32),
    /// A configured procedure executor.
    Procedure(u32),
    /// A person executor addressed to a project role.
    Role(u32),
}

impl Executor {
    /// This executor's identity as used in the authority contract.
    #[must_use]
    pub const fn contract(self) -> crate::ops::AuthorityExecutor {
        use crate::ops::AuthorityExecutor;
        match self {
            Self::Charter(number) => AuthorityExecutor::Charter(number),
            Self::Procedure(number) => AuthorityExecutor::Procedure(number),
            Self::Role(number) => AuthorityExecutor::Role(number),
            Self::Job(number) => AuthorityExecutor::Job(number),
        }
    }
}

/// Lifetime descendant capacity and executor permissions; direct creation also consumes a task slot
/// and a depth level. (domain/authority.md, sections 3–5).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Delegation {
    /// Permitted executors, bounded by `Limits::executors` at admission; duplicates do not widen
    /// permission.
    pub kinds: Box<[Executor]>,
    /// Lifetime task creation ceiling; current remaining capacity is supplied separately.
    pub tasks: u32,
    /// Maximum descendant depth; zero permits no delegation.
    pub depth: u32,
}

/// Spend authority and latest permitted wall time; current spend and reservations are separate
/// accounting inputs. (domain/authority.md, sections 3–5).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Budget {
    /// Maximum allotment in the deployment's unit; authority does not choose that unit.
    pub spend: u64,
    /// Latest ending wall time; `None` is later than every finite deadline.
    pub deadline: Option<Wall>,
}

/// On one connector, granting `kind` also grants `implies`.
/// Root-configured connector-kind inclusion pair, validated as part of `Implies`.
/// (domain/authority.md, sections 4–5).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Implication {
    pub connector: u16,
    pub kind: u16,
    /// Kind included by granting `kind` on this connector.
    pub implies: u16,
}

/// A connector-scoped preorder. Equality is implicit; all other transitive
/// consequences must be present. Cycles and duplicate entries are permitted.
/// The private table can only be made by validating bounded configuration.
/// Validated bounded connector-kind preorder; queries retain no connector state and emit no child
/// events. (domain/authority.md, sections 4–5).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Implies {
    pairs: Box<[Implication]>,
}

impl Implies {
    /// Refuses past the configured pair limit or if the table is not transitively closed.
    /// Validation scans at most `max_pairs` cubed; queries scan at most `max_pairs`, and neither
    /// allocates. Admit owned `pairs` under `max_pairs` and require explicit transitive closure;
    /// return `None` for excess or invalid configuration. Takes ownership without allocating
    /// additional storage.
    #[must_use]
    pub fn new(pairs: Box<[Implication]>, max_pairs: u32) -> Option<Implies> {
        if pairs.len() > usize::try_from(max_pairs).ok()? {
            return None;
        }
        let table = Implies { pairs };
        for first in &table.pairs {
            for second in &table.pairs {
                if first.connector == second.connector
                    && first.implies == second.kind
                    && !table.allows(first.connector, second.implies, first.kind)
                {
                    return None;
                }
            }
        }
        Some(table)
    }

    /// Whether a grant of `given` includes `needed` on this connector. Pure query: does granting
    /// `given` include `needed` on `connector`? Equality is implicit; scans at most the admitted
    /// pair count with no allocation or output.
    #[must_use]
    pub fn allows(&self, connector: u16, needed: u16, given: u16) -> bool {
        if needed == given {
            return true;
        }
        for pair in &self.pairs {
            if pair.connector == connector && pair.kind == given && pair.implies == needed {
                return true;
            }
        }
        false
    }

    /// Borrow every validated configured row in its original order, including duplicates.
    /// Equality remains implicit; this accessor allocates nothing and adds no consequences.
    #[must_use]
    pub fn entries(&self) -> &[Implication] {
        &self.pairs
    }

    /// Pure query of the constructor-bounded implication-pair count; duplicates count as retained
    /// entries.
    #[must_use]
    pub fn len(&self) -> u32 {
        u32::try_from(self.pairs.len()).expect("constructor bounds pairs by a u32")
    }

    /// Pure query returning whether this bounded value has no entries or deficits; emits no output
    /// and allocates nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.pairs.is_empty()
    }
}
