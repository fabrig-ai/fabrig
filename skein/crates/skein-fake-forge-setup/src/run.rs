//! One plan's real machine, and the need it waits on.
use alloc::boxed::Box;
use skein_forge_setup::{
    adopt::{self as forgejo_adopt, Adopt},
    check::{self as forgejo_check, Check},
    copy::{self as forgejo_copy, Copy},
    create::{self as forgejo_create, Create},
    github::{
        accept::{self, Accept},
        convert::{self, Convert},
        install::{self, Install},
        manifest::{self, Manifest},
        paste::{self, Paste},
        reachable::{self, Reachable},
        reconcile::{self, Reconcile},
    },
    host::Plan,
    item::{self, Bounds, Item},
    plan::{Event, Need},
    reconcile::{self as forgejo_reconcile, Reconcile as ForgejoReconcile},
    take_over::{self, TakeOver},
};
use skein_lib::Queue;

/// The machine of one plan.
#[derive(Debug)]
pub(crate) enum Machine {
    Manifest(Manifest),
    Convert(Convert),
    Paste(Box<Paste>),
    Install(Install),
    Accept(Accept),
    Reconcile(Box<Reconcile>),
    Reachable(Reachable),
    /// A Forgejo's Check.
    Check(Check),
    /// A Forgejo's Reconcile.
    ForgejoReconcile(Box<ForgejoReconcile>),
    /// A Forgejo's Adopt.
    Adopt(Box<Adopt>),
    /// A Forgejo's Create.
    Create(Box<Create>),
    /// A Forgejo's `TakeOver`.
    TakeOver(Box<TakeOver>),
    /// A Forgejo's Copy.
    Copy(Box<Copy>),
}
impl Machine {
    pub(crate) fn step(&mut self, event: Event, out: &mut Queue<Need>) {
        match self {
            Self::Manifest(machine) => manifest::step(machine, event, out),
            Self::Convert(machine) => convert::step(machine, event, out),
            Self::Paste(machine) => paste::step(machine, event, out),
            Self::Install(machine) => install::step(machine, event, out),
            Self::Accept(machine) => accept::step(machine, event, out),
            Self::Reconcile(machine) => reconcile::step(machine, event, out),
            Self::Reachable(machine) => reachable::step(machine, event, out),
            Self::Check(machine) => forgejo_check::step(machine, event, out),
            Self::ForgejoReconcile(machine) => forgejo_reconcile::step(machine, event, out),
            Self::Adopt(machine) => forgejo_adopt::step(machine, event, out),
            Self::Create(machine) => forgejo_create::step(machine, event, out),
            Self::TakeOver(machine) => take_over::step(machine, event, out),
            Self::Copy(machine) => forgejo_copy::step(machine, event, out),
        }
    }
}

/// What a run waits for from its owner.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Owner {
    Read(Item),
    Write,
}

#[derive(Debug)]
pub(crate) struct Run {
    pub(crate) forge: u16,
    pub(crate) writes: bool,
    pub(crate) name: &'static [u8],
    pub(crate) machine: Machine,
    pub(crate) owner: Option<Owner>,
    pub(crate) bounds: Bounds,
    /// Welcome's plan asks for the raw proof of its installation and repository.
    pub(crate) welcome: bool,
    /// The state this run drew, forgotten with the run's failure.
    pub(crate) drawn: Option<(crate::states::Purpose, Box<[u8]>)>,
}

/// The plan's name, as a failure at the App names it.
pub(crate) fn name(plan: &Plan) -> &'static [u8] {
    match plan {
        Plan::Manifest { .. } => b"manifest",
        Plan::Convert { .. } => b"convert",
        Plan::Paste { .. } => b"paste",
        Plan::Install { .. } => b"install",
        Plan::Accept { .. } => b"accept",
        Plan::Reconcile { .. } => b"reconcile",
        Plan::Check { .. } => b"check",
        Plan::TakeOver { .. } => b"take-over",
        Plan::Adopt { .. } => b"adopt",
        Plan::Create { .. } => b"create",
        Plan::Copy { .. } => b"copy",
        Plan::Reachable { .. } => b"reachable",
        Plan::WelcomeRepository { .. } => b"welcome-repository",
    }
}

/// Whether the plan may change the forge or the owner's items.
pub(crate) fn writes(plan: &Plan) -> bool {
    match plan {
        Plan::Reachable { .. } | Plan::WelcomeRepository { .. } => false,
        Plan::Manifest { .. }
        | Plan::Convert { .. }
        | Plan::Paste { .. }
        | Plan::Install { .. }
        | Plan::Accept { .. }
        | Plan::Reconcile { .. }
        | Plan::Check { .. }
        | Plan::TakeOver { .. }
        | Plan::Adopt { .. }
        | Plan::Create { .. }
        | Plan::Copy { .. } => true,
    }
}

/// An owner's read that does not fit its item is no value, as the real host reads it.
pub(crate) fn fitted(item: Item, value: Option<skein_lib::Secret>, bounds: &Bounds) -> Option<skein_lib::Secret> {
    match value {
        Some(bytes) if !item::fits(item, bytes.expose(), bounds) => None,
        other => other,
    }
}
