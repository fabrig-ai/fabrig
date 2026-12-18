//! What follows the end of each GitHub run, decided from the run's kind and outcome
//! (temper/docs/design/protocol/setup/github.md, 2, and temper/docs/design/protocol/forge/engine.md, 6).
//!
//! The routing reads the facts off the engine, asks here what comes next and does the effects in the order given.
use crate::runs::Kind;
use alloc::boxed::Box;
use skein_forge::github::document::Account;
use skein_forge_setup::github::Lacking;
use skein_forge_setup::reconcile;
use skein_lib::Queue;
use temper_engine_domain_forge_vocabulary::{AppWay, PersonAnswer};

/// The most effects one step puts out.
pub const MOST: u32 = 4;

/// Which kept origin a run waits on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OriginFor {
    Convert,
    Paste,
}

/// How a run's end is told to the root.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Finished {
    Done,
    Manifest { state: Box<[u8]> },
    Install { state: Box<[u8]>, url: Box<[u8]> },
}

/// What the routing does next, in the order given.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Effect {
    /// The root learns whose App it is.
    Person(PersonAnswer),
    /// The App lacks wanted access: a note, never an end.
    Lacking(Box<[Lacking]>),
    /// Keep the forge's origin, then ask `kept`.
    KeepOrigin(OriginFor),
    /// Reread the forge's installations.
    Installations,
    /// Render the manifest form and hold it under its state.
    HoldPage { state: Box<[u8]>, target: Box<[u8]>, manifest: Box<[u8]> },
    /// The run becomes Follow and its Install plan starts.
    RunInstall,
    /// End the run.
    Finish(Finished),
    /// Put back the connection the run found.
    Restore,
    /// Tell the run's end to its caller and the root.
    Ended,
    /// The root records how the App came to be.
    AppRecorded(AppWay),
    /// Connect the forge.
    Connect,
}

/// What the kept rows say of the App: its id and made mark are both valid and equal.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Mark {
    pub kept: bool,
}

/// Whether the kind is a GitHub setup run.
#[must_use]
pub const fn is_github(kind: Kind) -> bool {
    match kind {
        Kind::Manifest
        | Kind::Convert
        | Kind::Paste
        | Kind::Install
        | Kind::Follow
        | Kind::Accept
        | Kind::Reconcile => true,
        Kind::Check
        | Kind::LocalTakeOver
        | Kind::LocalRemoval
        | Kind::LocalReconcile
        | Kind::LocalCreate
        | Kind::AdminReconcile
        | Kind::AdminCreate
        | Kind::LocalConnect
        | Kind::Adopt
        | Kind::Reachable
        | Kind::Access
        | Kind::Making => false,
    }
}

/// The App's kept mark and account identify the person (temper/docs/design/protocol/setup/github.md, 2).
fn person(mark: Mark, owner: Option<&skein_forge::github::document::AppOwner>) -> PersonAnswer {
    match owner {
        Some(owner) if mark.kept && owner.kind == Account::User => PersonAnswer::Is(owner.id),
        _ => PersonAnswer::NotTheirs,
    }
}

/// What follows a run's outcome. A kind that is no GitHub kind but reaches the same tail (an adoption's last
/// repository) gets the tail alone.
///
/// # Panics
///
/// On an outcome of a plan the routing does not stage here.
pub fn done(kind: Kind, outcome: &reconcile::Outcome, mark: Mark, out: &mut Queue<Effect>) {
    match (kind, outcome) {
        (Kind::Convert, reconcile::Outcome::Made { owner })
        | (Kind::Paste | Kind::Reconcile, reconcile::Outcome::Lacking { owner, .. }) => {
            out.push(Effect::Person(person(mark, owner.as_ref())));
        }
        _ => {}
    }
    if kind == Kind::Convert {
        out.push(Effect::KeepOrigin(OriginFor::Convert));
        return;
    }
    if kind == Kind::Paste {
        if let reconcile::Outcome::Lacking { lacking, .. } = outcome
            && !lacking.is_empty()
        {
            out.push(Effect::Lacking(lacking.clone()));
        }
        out.push(Effect::KeepOrigin(OriginFor::Paste));
        return;
    }
    if kind == Kind::Accept || kind == Kind::Reconcile {
        out.push(Effect::Installations);
    }
    match outcome {
        reconcile::Outcome::Manifest { state, target, manifest } => {
            out.push(Effect::HoldPage { state: state.clone(), target: target.clone(), manifest: manifest.clone() });
            out.push(Effect::Finish(Finished::Manifest { state: state.clone() }));
        }
        reconcile::Outcome::Install { state, url } => {
            out.push(Effect::Finish(Finished::Install { state: state.clone(), url: url.clone() }));
        }
        reconcile::Outcome::Lacking { lacking, .. } => {
            if !lacking.is_empty() {
                out.push(Effect::Lacking(lacking.clone()));
            }
            out.push(Effect::Finish(Finished::Done));
        }
        reconcile::Outcome::Made { .. } | reconcile::Outcome::Person { .. } | reconcile::Outcome::Nothing => {
            out.push(Effect::Finish(Finished::Done));
        }
        reconcile::Outcome::Identity { .. }
        | reconcile::Outcome::WelcomeRepository(_)
        | reconcile::Outcome::Reachable { .. }
        | reconcile::Outcome::Copied { .. }
        | reconcile::Outcome::Created { .. } => {
            unreachable!("later plans are not staged")
        }
    }
}

/// What follows a kept origin.
pub fn kept(kind: Kind, origin: OriginFor, out: &mut Queue<Effect>) {
    match (kind, origin) {
        (Kind::Convert, OriginFor::Convert) => out.push(Effect::RunInstall),
        (Kind::Paste, OriginFor::Paste) => out.push(Effect::Finish(Finished::Done)),
        _ => unreachable!("a run waits on the origin of its own kind"),
    }
}

/// What follows a run's removal from the table, whether it ended in `Done` or stopped.
pub fn finished(kind: Kind, internal: bool, stopped: bool, out: &mut Queue<Effect>) {
    if kind == Kind::Convert {
        out.push(Effect::Restore);
    }
    if !internal || stopped {
        out.push(Effect::Ended);
    }
    if kind == Kind::Follow {
        out.push(Effect::AppRecorded(AppWay::Manifest));
        out.push(Effect::Connect);
    }
}

/// The words a stopped run gives in place of the general ones.
#[must_use]
pub fn stop_words(kind: Kind, failure: &reconcile::Failure) -> Option<&'static [u8]> {
    match (kind, failure.why) {
        (Kind::Convert, reconcile::Why::Refused(404)) => {
            Some(b"setup conversion refused (404): the App may exist on GitHub without temper holding its key")
        }
        (Kind::Paste, reconcile::Why::KeyForm) => {
            Some(b"The key isn't a GitHub App private key: paste its .pem file whole.")
        }
        (Kind::Paste, reconcile::Why::Refused(401)) => {
            Some(b"GitHub refused the App's id and key (401): check both are the same App's.")
        }
        _ => None,
    }
}
