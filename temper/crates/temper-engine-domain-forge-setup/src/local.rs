//! The start of an owned, managed or fake Forgejo: the handover file, `TakeOver`, Reconcile from the kept records and
//! the Origin keep, then the first repository and the adoptions of the fake's seeded repositories, then the connect.
//!
//! The coordinator keeps a `Local` for each such forge and steps it on the routing's events: the box's start, the
//! file's read and removal, the host's runs and the keeps. The routing keeps the configuration (the handover's path,
//! the limits, the identity) and the shell's file calls; it reads the records into `LocalFact` before each step.
use crate::runs::{Extra, Kind, Names, Run};
use crate::setup::{
    Facts, Forge, Keep, Note, Plan, Request, Setup, UNSERVED, bounded_reason, failure_text, flag, full_words, join,
};
use alloc::boxed::Box;
use core::num::NonZeroU64;
use skein_forge_setup::host;
use skein_forge_setup::reconcile::{Failure, Outcome, Stage, Why};
use skein_lib::{List, Queue, Secret, Token};
use temper_engine_domain_boundary::{SetupEnd, SetupOutcome};
use temper_engine_domain_forge_vocabulary as forge;
use temper_engine_domain_forge_vocabulary::{Connection, ForgeFull, ForgeTable, PersonAnswer};
use temper_protocol_records::Item;
use temper_protocol_records_forge::NotConnected;

/// Whose records the start reads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    /// An owned or fake forge, which the box's preparation sets up.
    Prepared,
    /// A managed forge, which the admin's Connect sets up.
    Managed,
}

/// What began the start, which decides what a stop shows the person.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trigger {
    Start,
    StartAsked,
    StartFake,
    Asked,
}

/// A restored forge's read after its reconcile.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ReadAgain {
    No,
    AfterReconcile,
    Reading,
}

/// Closed file refusals carry no file contents.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unread {
    NotAFile,
    TooLarge,
    Unsafe(skein_io::file::Unsafe),
    Kernel(i32),
}

/// Where the handover file is: asked of the routing, read, taken over, removed.
#[derive(Debug)]
pub enum FileStep {
    Idle,
    Reading { run: Token },
    Read(Result<Option<Secret>, Unread>),
    Removing { run: Token },
    Removed { run: Token, result: Result<(), i32> },
}

impl FileStep {
    const fn completed(&self) -> bool {
        match self {
            Self::Read(_) | Self::Removed { .. } => true,
            Self::Idle | Self::Reading { .. } | Self::Removing { .. } => false,
        }
    }

    /// No file call is under way or waiting to be taken up.
    #[must_use]
    pub const fn idle(&self) -> bool {
        match self {
            Self::Idle => true,
            Self::Read(_) | Self::Removed { .. } | Self::Reading { .. } | Self::Removing { .. } => false,
        }
    }
}

/// The first repository a start makes once its Origin is kept: the `Create` the routing built and checked, and the
/// names its words use.
#[derive(Debug)]
pub struct First {
    pub plan: host::Plan,
    pub org: Box<[u8]>,
    pub repository: Box<[u8]>,
}

/// One forge's start.
#[derive(Debug)]
pub struct Local {
    pub source: Source,
    pub trigger: Trigger,
    /// A start is due once the box has restored.
    pub pending: bool,
    pub restored: bool,
    pub read_again: ReadAgain,
    /// The admin's token the file held, until `TakeOver` is started with it.
    pub handover: Option<Secret>,
    pub file: FileStep,
    /// The first repository to make, until its `Create` is started.
    pub first: Option<First>,
    /// The fake's seeded repositories, counted from 1.
    pub repositories: u64,
    /// The repository an adoption is at: the next to look for, or the one whose `Adopt` runs. None when no adoption
    /// is pending.
    pub adopting: Option<u64>,
}

/// What the forge's admin record is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Admin {
    Missing,
    Unreadable,
    Valid,
}

/// What a start reads off the records and the root: which of them are fit for Reconcile.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LocalFact {
    pub admin: Admin,
    /// The origin the records hold is not this forge's, or is unreadable, and why.
    pub origin: Option<NotConnected>,
    /// The ids the root has adopted, which Reconcile keeps.
    pub adopted: Box<[u64]>,
}

/// Why a start stopped. The routing adds the handover's path to the notes it gives the shell.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Stop {
    NotPrepared,
    Stopped { plan: Plan, stage: Stage, why: Why },
    Missing,
    Busy,
    Full(ForgeFull),
    Removal { errno: i32 },
    Unreadable { why: Unread },
}

impl Setup {
    /// The forge's start.
    #[must_use]
    pub fn local(&self, forge: u16) -> Option<&Local> {
        self.locals.get(&forge)
    }

    /// The forge's start, as a test or the routing's fixtures set it up.
    pub fn local_mut(&mut self, forge: u16) -> Option<&mut Local> {
        self.locals.get_mut(&forge)
    }

    /// The start has a step to take now: a completed file call, or a pending start of a restored box, none of them
    /// while a making runs.
    #[must_use]
    pub fn local_due(&self, forge: u16) -> bool {
        if self.making(forge) {
            return false;
        }
        match self.locals.get(&forge) {
            Some(local) => local.pending && local.restored || local.file.completed(),
            None => false,
        }
    }

    /// A start-time adoption is pending, which reads the root's adopted ids on every tick.
    #[must_use]
    pub fn local_adopting(&self, forge: u16) -> bool {
        match self.locals.get(&forge) {
            Some(local) => local.adopting.is_some(),
            None => false,
        }
    }

    /// A pending adoption can start its next repository: the forge is free and the table has room.
    #[must_use]
    pub fn local_adoption_due(&self, forge: u16, figure: u32) -> bool {
        self.local_adopting(forge) && !self.busy(forge) && self.runs.full(figure).is_none()
    }

    pub(crate) fn local_kept(&mut self, forge: u16, local: Local) {
        self.locals.insert(forge, local).expect("one start per forge");
    }

    /// The first repository the start makes is set, or taken away.
    pub(crate) fn local_first(&mut self, forge: u16, first: Option<First>) {
        if let Some(local) = self.locals.get_mut(&forge) {
            local.first = first;
        }
    }

    pub(crate) fn restored(&mut self) {
        let mut forges = List::with_capacity(self.locals.len());
        for (forge, _) in &self.locals {
            forges.push(*forge).expect("one start per forge");
        }
        for forge in forges.into_boxed() {
            if let Some(local) = self.locals.get_mut(&forge) {
                local.restored = true;
            }
        }
    }

    fn making(&self, forge: u16) -> bool {
        for (_, run) in &self.runs {
            if run.forge == forge && run.kind == Kind::Making {
                return true;
            }
        }
        false
    }

    /// The box asks for the start: the file is read again, unless a making holds it back.
    pub(crate) fn local_started(&mut self, facts: &Facts, forge: u16, out: &mut Queue<Request>) {
        let making = self.making(forge);
        let busy = self.busy(forge);
        let Some(local) = self.locals.get_mut(&forge) else {
            // A forge with no local setup stays not connected.
            connection(facts, forge, Connection::NotConnected, out);
            return;
        };
        local.trigger = Trigger::Asked;
        local.read_again = ReadAgain::No;
        if making {
            local.pending = true;
            return;
        }
        local.pending = false;
        if !local.file.idle() || busy {
            self.local_stopped(facts, forge, Stop::Busy, out);
            return;
        }
        self.read_handover(forge, out);
        connection(facts, forge, Connection::Connecting, out);
    }

    /// A start stopped: the person hears why, and the forge's connection says so.
    pub(crate) fn local_stopped(&mut self, facts: &Facts, forge: u16, stop: Stop, out: &mut Queue<Request>) {
        let Some(local) = self.locals.get_mut(&forge) else { return };
        local.handover = None;
        local.read_again = ReadAgain::No;
        let state = match local.trigger {
            Trigger::Start => {
                if local.source == Source::Managed {
                    match &stop {
                        Stop::Stopped { .. } => Connection::SetUpFailed { why: local_failure(forge, &stop) },
                        Stop::Missing
                        | Stop::Busy
                        | Stop::Full(_)
                        | Stop::NotPrepared
                        | Stop::Removal { .. }
                        | Stop::Unreadable { .. } => Connection::NotConnected,
                    }
                } else {
                    Connection::NotConnected
                }
            }
            Trigger::StartAsked if stop == Stop::NotPrepared => Connection::NotSetUp,
            Trigger::StartFake | Trigger::StartAsked | Trigger::Asked => {
                Connection::SetUpFailed { why: local_failure(forge, &stop) }
            }
        };
        out.push(Request::Note(Note::LocalStopped { number: forge, stop }));
        connection(facts, forge, state, out);
    }

    /// Ask the routing to read the handover file, and wait for its answer.
    fn read_handover(&mut self, forge: u16, out: &mut Queue<Request>) {
        let run = self.name();
        let local = self.locals.get_mut(&forge).expect("local start");
        local.file = FileStep::Reading { run };
        out.push(Request::ReadHandover { forge, run });
    }

    pub(crate) fn handover_read(&mut self, forge: u16, run: Token, result: Result<Option<Secret>, Unread>) {
        let Some(local) = self.locals.get_mut(&forge) else { return };
        match &local.file {
            FileStep::Reading { run: active } if *active == run => local.file = FileStep::Read(result),
            FileStep::Idle
            | FileStep::Reading { .. }
            | FileStep::Read(_)
            | FileStep::Removing { .. }
            | FileStep::Removed { .. } => {}
        }
    }

    pub(crate) fn handover_removed(&mut self, forge: u16, run: Token, result: Result<(), i32>) {
        let Some(local) = self.locals.get_mut(&forge) else { return };
        match &local.file {
            FileStep::Removing { run: active } if *active == run => local.file = FileStep::Removed { run, result },
            FileStep::Idle
            | FileStep::Removing { .. }
            | FileStep::Read(_)
            | FileStep::Reading { .. }
            | FileStep::Removed { .. } => {}
        }
    }

    /// What the forges' starts and adoptions are due, one forge at a time, while there is room to say it.
    pub(crate) fn tick_locals(&mut self, facts: &Facts, out: &mut Queue<Request>) {
        for (number, fact) in &facts.forges {
            if fact.ended || out.room() < 4 || !self.locals.contains_key(number) {
                continue;
            }
            if !self.file_answer(facts, *number, out) {
                self.start_pending(facts, *number, out);
                self.adopt_next(facts, *number, out);
            }
        }
    }

    /// A completed file call goes on: a read starts the takeover, or the reconcile; a removal goes on to the
    /// reconcile.
    fn file_answer(&mut self, facts: &Facts, forge: u16, out: &mut Queue<Request>) -> bool {
        if self.making(forge) {
            return false;
        }
        let Some(local) = self.locals.get_mut(&forge) else { return false };
        if !local.file.completed() {
            return false;
        }
        match core::mem::replace(&mut local.file, FileStep::Idle) {
            FileStep::Read(Ok(value)) => {
                let after_reconcile = local.read_again == ReadAgain::Reading;
                if after_reconcile {
                    local.read_again = ReadAgain::No;
                }
                local.handover = value;
                if after_reconcile && local.handover.is_none() {
                    self.after_reconcile(facts, forge, out);
                } else {
                    self.start_local(facts, forge, out);
                }
            }
            FileStep::Read(Err(why)) => self.local_stopped(facts, forge, Stop::Unreadable { why }, out),
            FileStep::Removed { run, result } => {
                self.runs.remove(&run).expect("removal waits after TakeOver Done");
                match result {
                    Ok(()) => self.reconcile_local(facts, forge, out),
                    Err(errno) => self.local_stopped(facts, forge, Stop::Removal { errno }, out),
                }
            }
            FileStep::Idle | FileStep::Reading { .. } | FileStep::Removing { .. } => unreachable!("completed file IO"),
        }
        true
    }

    /// A restored box starts the forge it has pending: it reads the file first when it is prepared and holds none.
    fn start_pending(&mut self, facts: &Facts, forge: u16, out: &mut Queue<Request>) {
        if self.making(forge) {
            return;
        }
        let Some(local) = self.locals.get_mut(&forge) else { return };
        if !(local.restored && local.pending) {
            return;
        }
        if local.source == Source::Prepared && local.handover.is_none() {
            local.pending = false;
            self.read_handover(forge, out);
            connection(facts, forge, Connection::Connecting, out);
        } else {
            self.start_local(facts, forge, out);
        }
    }

    fn start_local(&mut self, facts: &Facts, forge: u16, out: &mut Queue<Request>) {
        let Some(fact) = facts.forges.get(&forge) else { return };
        if fact.ended {
            return;
        }
        let busy = self.busy(forge);
        let full = self.runs.full(facts.figure);
        let local = self.locals.get_mut(&forge).expect("local start");
        assert!(
            local.source != Source::Managed || local.handover.is_none(),
            "managed string form never stages TakeOver"
        );
        local.pending = false;
        if local.trigger == Trigger::StartFake && local.handover.is_none() {
            connection(facts, forge, Connection::NotSetUp, out);
            return;
        }
        if busy {
            self.local_stopped(facts, forge, Stop::Busy, out);
            return;
        }
        if let Some(figure) = full {
            let full = ForgeFull { table: ForgeTable::SetupRuns, figure };
            self.local_stopped(facts, forge, Stop::Full(full), out);
            return;
        }
        if !fact.served || fact.unreachable {
            self.local_stopped(facts, forge, Stop::Missing, out);
            return;
        }
        if let Some(admin_token) = local.handover.take() {
            self.local_run(facts, forge, Kind::LocalTakeOver, host::Plan::TakeOver { forge, admin_token }, out);
            return;
        }
        self.reconcile_local(facts, forge, out);
    }

    /// Start the run of a plan of the start's own: the forge is connecting meanwhile.
    fn local_run(&mut self, facts: &Facts, forge: u16, kind: Kind, plan: host::Plan, out: &mut Queue<Request>) {
        let run = self.name();
        let active = Run { forge, kind, internal: true, extra: Extra::found(Connection::NotConnected) };
        self.runs.insert(run, active).expect("admitted local run");
        connection(facts, forge, Connection::Connecting, out);
        out.push(Request::Run { run, plan });
    }

    /// Reconcile from the kept records, when they are fit for it.
    fn reconcile_local(&mut self, facts: &Facts, forge: u16, out: &mut Queue<Request>) {
        let Some(fact) = facts.forges.get(&forge) else { return };
        if fact.ended {
            return;
        }
        let Some(read) = &fact.local else {
            self.missing_admin(facts, forge, out);
            return;
        };
        match read.admin {
            Admin::Missing => {
                self.missing_admin(facts, forge, out);
                return;
            }
            Admin::Unreadable => {
                self.records_failed(facts, forge, NotConnected::Unreadable, out);
                return;
            }
            Admin::Valid => {}
        }
        if let Some(why) = &read.origin {
            self.records_failed(facts, forge, why.clone(), out);
            return;
        }
        let adopted = read.adopted.clone();
        self.local_run(facts, forge, Kind::LocalReconcile, host::Plan::Reconcile { forge, adopted }, out);
    }

    fn missing_admin(&mut self, facts: &Facts, forge: u16, out: &mut Queue<Request>) {
        let managed = match self.locals.get(&forge) {
            Some(local) => local.source == Source::Managed,
            None => return,
        };
        if managed {
            connection(facts, forge, Connection::NotConnected, out);
        } else {
            self.local_stopped(facts, forge, Stop::NotPrepared, out);
        }
    }

    #[expect(clippy::disallowed_macros, reason = "record refusal contains only public origin information")]
    fn records_failed(&mut self, facts: &Facts, forge: u16, why: NotConnected, out: &mut Queue<Request>) {
        let Some(local) = self.locals.get(&forge) else { return };
        if local.trigger != Trigger::Start {
            let text = alloc::format!("reconciling: {why}").into_bytes().into_boxed_slice();
            connection(facts, forge, Connection::SetUpFailed { why: bounded_reason(&text) }, out);
        }
        out.push(Request::Note(Note::ForgeNotConnected { number: forge, why }));
    }

    /// A start's run is done: `TakeOver` goes on to the removal of the file, Reconcile to the Origin's keep, Create to
    /// the adoptions, an Adopt to the next repository or the connect.
    pub(crate) fn local_done(&mut self, token: Token, forge: u16, outcome: &Outcome, out: &mut Queue<Request>) {
        let run = self.runs.get_mut(&token).expect("local run lives");
        if run.kind == Kind::LocalTakeOver {
            run.kind = Kind::LocalRemoval;
            self.locals.get_mut(&forge).expect("local takeover").file = FileStep::Removing { run: token };
            out.push(Request::RemoveHandover { forge, run: token });
            return;
        }
        if run.kind == Kind::LocalCreate {
            self.runs.remove(&token).expect("created run");
            let Outcome::Created { id, .. } = outcome else { unreachable!("Create returns its repository") };
            out.push(Request::Forge(Box::new(forge::Event::FirstMade { forge, id: id.get() })));
            self.begin_adoption(forge, out);
            return;
        }
        if run.kind == Kind::Adopt {
            let run = self.runs.remove(&token).expect("adopted run");
            if run.internal {
                self.adoption_done(forge, out);
            } else {
                // An adoption the root asked for ends for the root, not for the start.
                out.push(Request::Setup { run: token, end: SetupEnd::Done { forge, outcome: SetupOutcome::Done } });
            }
            return;
        }
        run.kind = Kind::LocalConnect;
        if let Outcome::Person { id } = outcome {
            let answer = match id {
                Some(id) => PersonAnswer::Is(id.get()),
                None => PersonAnswer::Gone,
            };
            out.push(Request::Forge(Box::new(forge::Event::PersonOf { forge, answer })));
        }
        let keep = self.keep(Keep::LocalOrigin { forge, run: token });
        let bytes = Secret::new(Box::new([]));
        out.push(Request::Keep { keep, forge, item: Item::Origin, bytes });
    }

    /// A start's run stopped: the person hears which plan, and where. A Create's stop also tells the root the first
    /// repository failed.
    pub(crate) fn local_run_stopped(
        &mut self,
        facts: &Facts,
        token: Token,
        failure: &Failure,
        out: &mut Queue<Request>,
    ) {
        let run = self.runs.remove(&token).expect("local run lives");
        if run.kind == Kind::LocalCreate {
            let names = run.extra.first.expect("Create retains the admitted names");
            create_stopped(facts, run.forge, &names, failure, out);
            return;
        }
        let plan = if run.kind == Kind::Adopt {
            if !run.internal {
                let reason = failure_text(failure);
                out.push(Request::Setup { run: token, end: SetupEnd::Stopped { forge: failure.forge, reason } });
                return;
            }
            if let Some(local) = self.locals.get_mut(&run.forge) {
                local.adopting = None;
            }
            Plan::Adopt
        } else if run.kind == Kind::LocalTakeOver {
            Plan::TakeOver
        } else {
            Plan::Reconcile
        };
        let stop = Stop::Stopped { plan, stage: failure.step, why: failure.why };
        self.local_stopped(facts, run.forge, stop, out);
    }

    /// The Origin of a start's Reconcile is kept: the file is read once more when the box asked for it, else the
    /// first repository and the adoptions go on.
    pub(crate) fn local_origin_kept(&mut self, facts: &Facts, forge: u16, run: Token, out: &mut Queue<Request>) {
        if !self.runs.contains_key(&run) {
            return;
        }
        self.runs.remove(&run).expect("reconcile waits for Origin Kept");
        if flag(facts.forges.get(&forge), |fact: &Forge| fact.ended) {
            return;
        }
        let again = match self.locals.get_mut(&forge) {
            Some(local) if local.read_again == ReadAgain::AfterReconcile => {
                local.read_again = ReadAgain::Reading;
                true
            }
            Some(_) | None => false,
        };
        if again {
            self.read_handover(forge, out);
        } else {
            self.after_reconcile(facts, forge, out);
        }
    }

    /// The start's Reconcile is behind it: the first repository is made, if one is set, else the adoptions begin.
    fn after_reconcile(&mut self, facts: &Facts, forge: u16, out: &mut Queue<Request>) {
        if !flag(facts.forges.get(&forge), |fact: &Forge| !fact.ended) {
            return;
        }
        let Some(local) = self.locals.get(&forge) else { return };
        if local.first.is_none() {
            self.begin_adoption(forge, out);
            return;
        }
        if let Some(figure) = self.runs.full(facts.figure) {
            let full = ForgeFull { table: ForgeTable::SetupRuns, figure };
            self.local_stopped(facts, forge, Stop::Full(full), out);
            return;
        }
        let Some(first) = self.locals.get_mut(&forge).expect("local start").first.take() else { return };
        let run = self.name();
        let names = Names { org: first.org, repository: first.repository };
        let extra = Extra { making: None, words: None, first: Some(names), previous: Connection::NotConnected };
        self.runs.insert(run, Run { forge, kind: Kind::LocalCreate, internal: true, extra }).expect("room checked");
        out.push(Request::Run { run, plan: first.plan });
    }

    /// The adoptions begin at the first repository, or the forge connects when it has none.
    fn begin_adoption(&mut self, forge: u16, out: &mut Queue<Request>) {
        let Some(local) = self.locals.get_mut(&forge) else { return };
        if local.repositories == 0 {
            out.push(Request::ConnectLocal { forge });
        } else {
            local.adopting = Some(1);
        }
    }

    /// An Adopt is done: the next repository waits for the tick, the last one connects the forge.
    fn adoption_done(&mut self, forge: u16, out: &mut Queue<Request>) {
        let Some(local) = self.locals.get_mut(&forge) else { return };
        match local.adopting {
            Some(id) if id < local.repositories => local.adopting = id.checked_add(1),
            Some(_) => {
                local.adopting = None;
                out.push(Request::ConnectLocal { forge });
            }
            None => {}
        }
    }

    /// The next repository the root has not adopted is adopted, when the forge is free and the table has room; none
    /// left connects the forge.
    fn adopt_next(&mut self, facts: &Facts, forge: u16, out: &mut Queue<Request>) {
        let Some(local) = self.locals.get(&forge) else { return };
        let (Some(from), repositories) = (local.adopting, local.repositories) else { return };
        if self.busy(forge) || self.runs.full(facts.figure).is_some() {
            return;
        }
        let Some(fact) = facts.forges.get(&forge) else { return };
        let Some(read) = &fact.local else { return };
        let mut next = None;
        for id in from..=repositories {
            if !read.adopted.contains(&id) {
                next = NonZeroU64::new(id);
                break;
            }
        }
        let Some(id) = next else {
            self.locals.get_mut(&forge).expect("local start").adopting = None;
            out.push(Request::ConnectLocal { forge });
            return;
        };
        let run = self.name();
        let local = self.locals.get_mut(&forge).expect("local start");
        if !fact.served {
            local.adopting = None;
            let end = SetupEnd::Stopped { forge, reason: Box::from(UNSERVED) };
            out.push(Request::Setup { run, end });
            return;
        }
        local.adopting = Some(id.get());
        let active = Run { forge, kind: Kind::Adopt, internal: true, extra: Extra::found(Connection::NotConnected) };
        self.runs.insert(run, active).expect("admitted adoption");
        let plan = host::Plan::Adopt { forge, repository: host::Repository::Id(id) };
        out.push(Request::Run { run, plan });
    }
}

/// The first repository's Create stopped: the root hears where, the person hears what was being made.
#[expect(clippy::disallowed_macros, reason = "closed credential-free Create diagnostic")]
fn create_stopped(facts: &Facts, forge: u16, names: &Names, failure: &Failure, out: &mut Queue<Request>) {
    let step = match failure.step {
        Stage::Admin => forge::CreateStep::Admin,
        Stage::Org => forge::CreateStep::Org,
        Stage::Repository => forge::CreateStep::Repository,
        Stage::File => forge::CreateStep::File,
        Stage::Bot | Stage::Token | Stage::App | Stage::Installation | Stage::Person | Stage::State => {
            unreachable!("host Create stopped outside its stages")
        }
    };
    let suffix = alloc::format!(": {:?} ({:?})", failure.step, failure.why);
    let why = join(&[b"making ", &names.org, b"/", &names.repository, suffix.as_bytes()]);
    out.push(Request::Forge(Box::new(forge::Event::FirstFailed { forge, step })));
    out.push(Request::Note(Note::ForgeSetupStopped {
        number: forge,
        plan: Plan::Create,
        stage: failure.step,
        why: failure.why,
    }));
    connection(facts, forge, Connection::SetUpFailed { why: bounded_reason(&why) }, out);
}

/// The forge's connection, when the forge is configured and has not ended.
fn connection(facts: &Facts, forge: u16, state: Connection, out: &mut Queue<Request>) {
    if flag(facts.forges.get(&forge), |fact: &Forge| !fact.ended) {
        out.push(Request::Forge(Box::new(forge::Event::Connection { forge, state })));
    }
}

/// What a stopped start tells the person, which no credential is in.
#[expect(clippy::disallowed_macros, reason = "closed credential-free setup diagnostic")]
fn local_failure(forge: u16, why: &Stop) -> Box<[u8]> {
    let text = match why {
        Stop::NotPrepared => Box::from(b"the box's preparation left no handover".as_slice()),
        Stop::Missing => Box::from(b"taking the handover: setup host missing".as_slice()),
        Stop::Busy => Box::from(b"taking the handover: setup host busy".as_slice()),
        Stop::Full(full) => full_words(full.figure),
        Stop::Stopped { plan, stage, why } => {
            let action = match plan {
                Plan::TakeOver => "taking the handover",
                Plan::Reconcile => "reconciling",
                Plan::Adopt => "adopting",
                Plan::Create => "making",
            };
            alloc::format!("{action}: {stage:?}: {why:?}").into_bytes().into_boxed_slice()
        }
        Stop::Removal { errno } => alloc::format!("removing the handover: forge {forge}'s admin_token: errno {errno}")
            .into_bytes()
            .into_boxed_slice(),
        Stop::Unreadable { why } => alloc::format!("the handover is unreadable: forge {forge}'s admin_token: {why:?}")
            .into_bytes()
            .into_boxed_slice(),
    };
    bounded_reason(&text)
}
