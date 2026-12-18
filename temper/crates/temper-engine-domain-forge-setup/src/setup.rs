//! The coordinator's one step entry, for GitHub forges and a connected Forgejo's Check (temper/docs/design/protocol/forge/engine.md, 6).
//!
//! Events in, requests out: the routing builds `Facts` off the engine before each step, does each request and
//! turns the root's GitHub requests, the host's terminals, the store's answers and the connection's news into
//! events. It stays the one that keeps the Forgejo and owned forges, making a forge, the plans' item reads and
//! writes, the carried rows, the parsing of the browser's queries and the pages it renders.
use crate::forgejo;
use crate::github::{self, Effect, Finished, Mark, OriginFor};
use crate::installations::{self, Change, Installations, Next, Told};
use crate::links::{self, BUSY_WHY, Due, Links, REQUEST_WHY, Visit as Waiting};
use crate::local::{self, Local, Unread};
use crate::making;
use crate::reading;
use crate::runs::{self, Extra, Kind, Run, Runs};
use alloc::boxed::Box;
use core::num::{NonZeroU32, NonZeroU64};
use skein_forge_setup::github::Lacking;
use skein_forge_setup::reconcile::{Failure, Outcome, Stage, Why};
use skein_forge_setup::{host, item};
use skein_lib::{Decimal, Duration, Map, Queue, Secret, Time, Token, Writer};
use temper_engine_domain_boundary::{SetupEnd, SetupOutcome};
use temper_engine_domain_forge_vocabulary as forge;
use temper_engine_domain_forge_vocabulary::{
    AcceptAnswer, AdminStop, AdoptionRefusal, ConnectAnswer, Connection, ForgeFull, ForgeRefusal, ForgeTable,
    InstallAnswer, ReachableAnswer,
};
use temper_protocol_records::Item;

/// The bounds the coordinator keeps to.
#[derive(Clone, Debug)]
pub struct Limits {
    /// `setup.runs`: how many runs the table can ever hold.
    pub runs: u32,
    /// `setup.states`: the links' pages, return states and waiting visits.
    pub states: u32,
    pub forges: u32,
    /// The installations one forge can accept.
    pub installations: u32,
    /// How long a link's state lives.
    pub life: Duration,
    /// `forge.name_bytes`: the longest owner or name a picker row carries.
    pub name_bytes: u32,
    /// The bits every run name carries, which tell the routing's tables whose it is.
    pub tag: u64,
    /// The address the setup listener answers on: where a manifest link starts.
    pub listener: Box<[u8]>,
}

/// What the routing reads off a configured forge's records and the engine.
#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(clippy::struct_excessive_bools, reason = "each fact is one yes or no the routing reads off the engine")]
pub struct Forge {
    /// The forge is GitHub: the coordinator's ticks start nothing on another.
    pub github: bool,
    /// The bot's login the records hold, which a Forgejo's Check names when the tokens answer as another user.
    pub bot: Option<Box<[u8]>>,
    /// The forge ended.
    pub ended: bool,
    /// The host serves the forge.
    pub served: bool,
    /// The forge cannot be reached.
    pub unreachable: bool,
    /// The forge waits on GitHub's API.
    pub waiting: bool,
    /// The root knows the forge as connected.
    pub connected: bool,
    /// The accepted installations the records keep, in order.
    pub accepted: Box<[u64]>,
    /// The forge holds App records.
    pub holds_app: bool,
    /// The kept App id and made mark are both valid and equal.
    pub mark: bool,
    /// What the forge's records and the root say to its start, when it has one and its step is due; none else.
    pub local: Option<local::LocalFact>,
    /// What the root's making rows ask of the forge, when the routing can make them.
    pub making: Option<making::Fact>,
}

/// What a step reads: the facts of the forges that are configured, and of the engine.
#[derive(Clone, Debug)]
pub struct Facts {
    /// The setup host runs: no drain, no closing, a host.
    pub open: bool,
    /// A tick may start what the forges are due: the loop's own turn, not a hint's.
    pub advancing: bool,
    /// How many runs the table takes now (`setup.runs`).
    pub figure: u32,
    pub forges: Map<u16, Forge>,
}

/// What the browser asks of GitHub's links, once the routing has parsed its query.
#[derive(Debug)]
pub enum Visit {
    /// `GET …/github/manifest`: the page held for the state.
    Page { state: Box<[u8]> },
    /// `GET …/github/redirect`: GitHub's redirect back with a code.
    Redirect { state: Box<[u8]>, code: Secret },
    /// `GET …/github/setup`: the setup URL, after an install or a member's request.
    Setup { installation: Option<NonZeroU64>, state: Option<Box<[u8]>>, request: bool },
}

/// What the routing answers a browser's visit with.
#[derive(Debug, PartialEq, Eq)]
pub enum Browser {
    /// The held page: the routing answers it with the forge's web.
    Manifest(Box<[u8]>),
    /// A redirect: 302 to the install link, 303 to the way back or to /forges.
    Location { status: u16, to: Box<[u8]> },
    /// The close-tab page of a connected forge.
    Connected,
    /// "This link has ended", with a reason or the default.
    Ended(Option<Box<[u8]>>),
    /// The organization member's request page.
    Request,
}

/// What happened.
#[derive(Debug)]
pub enum Event {
    /// A browser visits one of GitHub's links.
    Visit {
        forge: u16,
        call: Token,
        visit: Visit,
    },
    /// A person asks for the manifest page of a new App.
    Manifest {
        forge: u16,
        request: Token,
        back: Option<Box<[u8]>>,
    },
    /// A person's adoption asks the forge to give the bot access to the repository at `owner/name`.
    Access {
        forge: u16,
        request: Token,
        owner: Box<[u8]>,
        name: Box<[u8]>,
        expected: Option<NonZeroU64>,
    },
    /// A person asks for the link to install the App.
    Install {
        forge: u16,
        request: Token,
        back: Option<Box<[u8]>>,
    },
    /// The owner accepts an installation: stateless.
    Accept {
        forge: u16,
        request: Token,
        installation: NonZeroU64,
    },
    /// A person pastes an App's key to connect or to replace it. The routing has read the carried row and
    /// checked its digest: `app` is the App's id, or the words of why the pasted value cannot be used.
    Paste {
        forge: u16,
        request: Token,
        app: Result<NonZeroU64, &'static [u8]>,
    },
    /// A person pastes a connected Forgejo's tokens to connect or to replace them. The routing has read the
    /// carried row, whose values stay with it: `items` are the ones pasted, or the words of why the paste is
    /// refused.
    Tokens {
        forge: u16,
        request: Token,
        items: Result<Box<[Item]>, &'static [u8]>,
    },
    /// A person connects a managed Forgejo with an admin's token, and perhaps asks for a first repository. The
    /// routing has read the carried row, whose value stays with it: `pasted` says whether it is a token. `create`
    /// is the first repository's `Plan::Create`, built and checked, or the words it was refused with; it is acted on
    /// once the origin is kept.
    Admin {
        forge: u16,
        request: Token,
        pasted: Result<(), &'static [u8]>,
        create: Option<Result<host::Plan, &'static [u8]>>,
    },
    Reachable {
        forge: u16,
        request: Token,
        installation: Option<u64>,
        page: u32,
    },
    Welcome {
        forge: u16,
        request: Token,
        installation: u64,
        account: u64,
        login: Box<[u8]>,
    },
    /// A run ended in the host.
    Done {
        run: Token,
        outcome: Outcome,
    },
    Stop {
        run: Token,
        failure: Failure,
    },
    /// The host says the words of a making run, which reach its row on the stop.
    Said {
        run: Token,
        words: Box<[u8]>,
    },
    /// A making run's copy begins: the row says so.
    Copying {
        run: Token,
    },
    /// A run the routing refused or stopped for its own reasons ends: a live one is finished, otherwise its
    /// caller, if the coordinator holds it, is answered.
    Ended {
        run: Token,
        end: SetupEnd,
        full: Option<ForgeFull>,
    },
    /// A record the coordinator asked to keep is kept.
    Kept {
        keep: u64,
    },
    Connected {
        forge: u16,
    },
    Stopped {
        forge: u16,
    },
    Installation {
        forge: u16,
        id: u64,
        account: Option<(u64, Box<[u8]>)>,
        change: Change,
    },
    Account {
        forge: u16,
        id: u64,
        account: (u64, Box<[u8]>),
    },
    /// A forge with a start of its own is kept: it replaces the one it had.
    LocalKept {
        forge: u16,
        local: Local,
    },
    /// The box has restored: the starts waiting on it may go.
    Restored,
    /// The box asks the forge to start: the handover file is read again.
    LocalStarted {
        forge: u16,
    },
    /// The handover file's read ends: its value, none when there is no file, or why it is unreadable.
    HandoverRead {
        forge: u16,
        run: Token,
        result: Result<Option<Secret>, Unread>,
    },
    /// The handover file's removal ends.
    HandoverRemoved {
        forge: u16,
        run: Token,
        result: Result<(), i32>,
    },
    /// The first repository the forge's start makes is set, or taken away.
    LocalFirst {
        forge: u16,
        first: Option<local::First>,
    },
    /// Time passes: links expire and what the forges are due starts.
    Tick,
    /// The forge is removed.
    Forget {
        forge: u16,
    },
}

/// What the routing notes: the coordinator's own words, not the engine's.
#[derive(Debug)]
pub enum Note {
    /// The App lacks wanted access.
    ForgeLacking { number: u16, names: Box<[Lacking]> },
    /// A link's end the person sees.
    BoxLink { line: Box<[u8]> },
    /// A plan of the coordinator's stopped at the stage.
    ForgeSetupStopped { number: u16, plan: Plan, stage: Stage, why: Why },
    /// A forge's start stopped.
    LocalStopped { number: u16, stop: local::Stop },
    /// A forge's records are not this forge's, or cannot be read.
    ForgeNotConnected { number: u16, why: temper_protocol_records_forge::NotConnected },
}

/// The plan a stop note names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plan {
    /// A first repository's Create.
    Create,
    /// A person's adoption access check.
    Adopt,
    /// A start's `TakeOver`.
    TakeOver,
    /// A start's Reconcile.
    Reconcile,
}

/// What the routing does, in the order given.
#[derive(Debug)]
pub enum Request {
    /// Start the run in the host.
    Run {
        run: Token,
        plan: host::Plan,
    },
    /// The routing admits the plan itself: it holds GitHub's API wait and the words of an unreachable host.
    Admit {
        run: Token,
        plan: host::Plan,
    },
    /// Keep the record, then say `Kept { keep }`. An `Origin`'s bytes are the routing's: it alone knows the
    /// forge's address.
    Keep {
        keep: u64,
        forge: u16,
        item: Item,
        bytes: Secret,
    },
    /// Keep the run's pasted value of the item, which the routing holds, then say `Kept { keep }`.
    KeepPasted {
        keep: u64,
        forge: u16,
        run: Token,
        item: Item,
    },
    /// Connect the forge from its kept records.
    Connect {
        forge: u16,
    },
    /// Connect a managed Forgejo from the records its admin's Connect kept.
    ConnectLocal {
        forge: u16,
    },
    /// Hand the accepted set down to the connection.
    Installations {
        forge: u16,
        accepted: Box<[u64]>,
    },
    /// The installation's minted token goes.
    TokenRemoved {
        forge: u16,
        installation: u64,
    },
    Forge(Box<forge::Event>),
    /// Read the forge's handover file, then say `HandoverRead`.
    ReadHandover {
        forge: u16,
        run: Token,
    },
    /// Remove the forge's handover file, then say `HandoverRemoved`.
    RemoveHandover {
        forge: u16,
        run: Token,
    },
    /// A run's end no caller of the coordinator waits on: the root's, or the routing's own caller's.
    Setup {
        run: Token,
        end: SetupEnd,
    },
    Note(Note),
    /// The routing answers the browser's visit.
    Browser {
        call: Token,
        answer: Browser,
    },
}

/// Who asked, and what the answer is.
#[derive(Debug)]
enum Caller {
    Manifest {
        forge: u16,
        request: Token,
        back: Option<Box<[u8]>>,
    },
    Connect {
        forge: u16,
        request: Token,
        items: Box<[Item]>,
    },
    /// An admin's Connect: `stop` is what the failure maps to, `create` the first repository not yet started and
    /// `making` the names of the one that is.
    Admin {
        forge: u16,
        request: Token,
        stop: AdminStop,
        create: Option<Result<host::Plan, &'static [u8]>>,
        making: Option<Names>,
    },
    /// A person's adoption access check.
    Access {
        forge: u16,
        request: Token,
    },
    Install {
        forge: u16,
        request: Token,
        back: Option<Box<[u8]>>,
    },
    AcceptAsked {
        forge: u16,
        request: Token,
        installation: u64,
        stop: AdoptionRefusal,
    },
    Reachable {
        forge: u16,
        request: Token,
        welcome: Option<u64>,
    },
    Redirect {
        forge: u16,
        call: Token,
        back: Option<Box<[u8]>>,
        held: Option<Box<[u8]>>,
    },
    Accept {
        forge: u16,
        call: Token,
        back: Option<Box<[u8]>>,
        held: Option<Box<[u8]>>,
    },
}

/// The org and repository an admin's Create makes.
type Names = (Box<[u8]>, Box<[u8]>);

/// A keep the routing has yet to answer.
#[derive(Debug)]
pub(crate) enum Keep {
    Origin {
        forge: u16,
        run: Token,
        origin: OriginFor,
    },
    /// A pasted item of a Check, and the items to keep after it.
    Pasted {
        forge: u16,
        run: Token,
        login: Box<[u8]>,
        left: Box<[Item]>,
    },
    /// The origin of a Check, the last of its keeps.
    Checked {
        forge: u16,
        run: Token,
        login: Box<[u8]>,
    },
    /// The origin of an admin's Connect, kept after its Reconcile.
    AdminOrigin {
        forge: u16,
        run: Token,
    },
    /// The admin's token, the last of an admin's keeps.
    AdminToken {
        forge: u16,
        run: Token,
    },
    /// The origin of a start's Reconcile.
    LocalOrigin {
        forge: u16,
        run: Token,
    },
    Deleted {
        forge: u16,
    },
}

/// The coordinator: the runs in flight, the links, the installations, whom each run answers, the keeps waiting
/// on the store, and the names of its runs.
#[derive(Debug)]
pub struct Setup {
    pub(crate) runs: Runs<Extra>,
    links: Links,
    installations: Installations,
    callers: Map<Token, Caller>,
    keeps: Map<u64, Keep>,
    pub(crate) locals: Map<u16, Local>,
    pub(crate) held: Map<Token, making::Held>,
    next_keep: u64,
    next_run: u64,
    tag: u64,
    bound: u32,
    name_bytes: u32,
    listener: Box<[u8]>,
    now: Time,
}

pub(crate) const UNSERVED: &[u8] = b"setup host has no entry for this forge";
const ENDED: &[u8] = b"forge ended";
const BUSY: &[u8] = b"setup host: busy";
const HOLDS_APP: &[u8] = b"forge holds App records; Forget before making a new App";
const NOT_RUNNING: &[u8] = b"setup host is not running";
/// The longest words a stop gives.
const STOP_BYTES: usize = 256;

impl Setup {
    /// # Panics
    /// When the tables' size overflows.
    #[must_use]
    pub fn new(limits: &Limits) -> Self {
        Self {
            runs: Runs::new(limits.runs),
            links: Links::new(&links::Limits { forges: limits.forges, states: limits.states, life: limits.life }),
            installations: Installations::new(limits.forges, limits.installations),
            callers: Map::with_capacity(limits.runs),
            keeps: Map::with_capacity(limits.runs.checked_add(limits.forges).expect("setup keeps")),
            locals: Map::with_capacity(limits.forges),
            held: Map::with_capacity(limits.runs),
            next_keep: 1,
            next_run: 1,
            tag: limits.tag,
            bound: limits.installations,
            name_bytes: limits.name_bytes,
            listener: limits.listener.clone(),
            now: Time::ZERO,
        }
    }

    /// Where a manifest link starts, as the setup listener's address now is.
    pub fn set_listener(&mut self, listener: &[u8]) {
        self.listener = Box::from(listener);
    }

    /// The next name of a run: the routing names its own runs here too, so no two are alike.
    ///
    /// # Panics
    /// When the names run out.
    pub fn name(&mut self) -> Token {
        assert!(self.next_run < (1_u64 << 60_u32), "internal setup names");
        let run = Token::new(self.tag | self.next_run);
        self.next_run = self.next_run.checked_add(1).expect("setup run names");
        run
    }

    #[must_use]
    pub const fn runs(&self) -> &Runs<Extra> {
        &self.runs
    }

    pub const fn runs_mut(&mut self) -> &mut Runs<Extra> {
        &mut self.runs
    }

    #[must_use]
    pub const fn links(&self) -> &Links {
        &self.links
    }

    pub const fn links_mut(&mut self) -> &mut Links {
        &mut self.links
    }

    #[must_use]
    pub const fn installations(&self) -> &Installations {
        &self.installations
    }

    pub const fn installations_mut(&mut self) -> &mut Installations {
        &mut self.installations
    }

    /// The coordinator answers the run's caller.
    #[must_use]
    pub fn owns(&self, run: Token) -> bool {
        self.callers.contains_key(&run)
    }

    /// How many callers wait on the coordinator.
    #[must_use]
    pub fn callers(&self) -> u32 {
        self.callers.len()
    }

    /// Hold fewer callers than set at the start (a test's bound).
    pub fn limit_callers(&mut self, capacity: u32) {
        self.callers = Map::with_capacity(capacity);
    }

    /// The setup closes: nothing is due, and no caller is answered.
    pub fn close(&mut self, forges: &[u16]) {
        for forge in forges {
            self.installations.stopped(*forge);
        }
        self.links.close();
        self.callers = Map::with_capacity(self.callers.capacity());
        self.locals = Map::with_capacity(self.locals.capacity());
        self.held = Map::with_capacity(self.held.capacity());
    }

    /// The first moment the coordinator needs a step again.
    #[must_use]
    pub fn next_deadline(&self) -> Option<Time> {
        self.links.next_deadline()
    }

    /// One step: the event, read against the facts, and what the routing does next.
    pub fn step(&mut self, now: Time, facts: &Facts, event: Event, out: &mut Queue<Request>) {
        self.now = now;
        match event {
            Event::Visit { forge, call, visit } => self.visit(facts, forge, call, visit, out),
            Event::Manifest { forge, request, back } => self.manifest(facts, forge, request, back, out),
            Event::Install { forge, request, back } => self.install(facts, forge, request, back, out),
            Event::Accept { forge, request, installation } => self.accept(facts, forge, request, installation, out),
            Event::Paste { forge, request, app } => self.paste(facts, forge, request, app, out),
            Event::Tokens { forge, request, items } => self.tokens(facts, forge, request, items, out),
            Event::Admin { forge, request, pasted, create } => self.admin(facts, forge, request, pasted, create, out),
            Event::Access { forge, request, owner, name, expected } => {
                let repository = host::Repository::Path { owner, name, expected };
                self.access(facts, forge, request, repository, out);
            }
            Event::Reachable { forge, request, installation, page } => {
                let page = NonZeroU32::new(page).expect("admitted nonzero page");
                let plan = host::Plan::Reachable { forge, installation, page };
                self.read(facts, forge, request, None, plan, out);
            }
            Event::Welcome { forge, request, installation, account, login } => {
                let plan = host::Plan::WelcomeRepository { forge, installation, account, login };
                self.read(facts, forge, request, Some(installation), plan, out);
            }
            Event::Done { run, outcome } => self.done(facts, run, outcome, out),
            Event::Stop { run, failure } => self.stopped(facts, run, failure, out),
            Event::Said { run, words } => self.making_said(run, words),
            Event::Copying { run } => self.making_copying(run, out),
            Event::Ended { run, end, full } => self.end(facts, run, end, full, out),
            Event::Kept { keep } => self.kept(facts, keep, out),
            Event::Connected { forge } => self.installations.connected(forge),
            Event::Stopped { forge } => self.installations.stopped(forge),
            Event::Installation { forge, id, account, change } => {
                let mut told = Queue::with_capacity(installations::MOST);
                let accepted = accepted(facts, forge);
                self.installations.heard(forge, id, account, change, accepted, &mut told);
                tell(&mut told, out);
            }
            Event::Account { forge, id, account } => {
                let mut told = Queue::with_capacity(installations::MOST);
                self.installations.account(forge, id, account, &mut told);
                tell(&mut told, out);
            }
            Event::LocalKept { forge, local } => self.local_kept(forge, local),
            Event::Restored => self.restored(),
            Event::LocalStarted { forge } => self.local_started(facts, forge, out),
            Event::HandoverRead { forge, run, result } => self.handover_read(forge, run, result),
            Event::HandoverRemoved { forge, run, result } => self.handover_removed(forge, run, result),
            Event::LocalFirst { forge, first } => self.local_first(forge, first),
            Event::Tick => self.tick(facts, out),
            Event::Forget { forge } => self.forget(forge),
        }
    }

    /// The forge's one run, or its removal.
    #[must_use]
    pub fn busy(&self, forge: u16) -> bool {
        self.runs.busy(forge, self.installations.deleting(forge))
    }

    /// Why the forge takes no new writing request now: its one run is busy, or the tables are full.
    #[must_use]
    pub fn refusal(&self, facts: &Facts, forge: u16) -> Option<ForgeRefusal> {
        self.refusal_for(facts, self.busy(forge))
    }

    fn refusal_for(&self, facts: &Facts, busy: bool) -> Option<ForgeRefusal> {
        if busy {
            Some(ForgeRefusal::Busy)
        } else if let Some(figure) = self.runs.full(facts.figure) {
            Some(ForgeRefusal::Full(ForgeFull { table: ForgeTable::SetupRuns, figure }))
        } else if self.callers.len() == self.callers.capacity() {
            Some(ForgeRefusal::Busy)
        } else {
            None
        }
    }

    fn caller(&mut self, run: Token, caller: Caller) {
        self.callers.insert(run, caller).expect("public room checked");
    }

    fn manifest(
        &mut self,
        facts: &Facts,
        forge: u16,
        request: Token,
        back: Option<Box<[u8]>>,
        out: &mut Queue<Request>,
    ) {
        if let Some(why) = self.refusal(facts, forge) {
            out.push(connect_answered(forge, request, ConnectAnswer::Refused(why)));
            return;
        }
        let run = self.name();
        self.caller(run, Caller::Manifest { forge, request, back });
        let plan = host::Plan::Manifest { forge, target: skein_forge_setup::github::manifest::Target::Personal };
        self.request_plan(facts, run, plan, out);
    }

    fn visit(&mut self, facts: &Facts, forge: u16, call: Token, visit: Visit, out: &mut Queue<Request>) {
        match visit {
            Visit::Page { state } => {
                let answer = match self.links.page(self.now, forge, &state) {
                    Some(page) => Browser::Manifest(Box::from(page)),
                    None => Browser::Ended(None),
                };
                out.push(Request::Browser { call, answer });
            }
            Visit::Redirect { state, code } => self.redirect(facts, forge, call, state, code, out),
            Visit::Setup { installation, state, request } => {
                self.setup_visit(facts, forge, call, installation, state, request, out);
            }
        }
    }

    /// GitHub's redirect back with a code: the page is used once, and the code is converted into the App.
    fn redirect(
        &mut self,
        facts: &Facts,
        forge: u16,
        call: Token,
        state: Box<[u8]>,
        code: Secret,
        out: &mut Queue<Request>,
    ) {
        let live = self.links.take_page(self.now, forge, &state);
        let (back, held) = match self.links.take(self.now, forge, &state) {
            Some(back) => (back.back, Some(back.state)),
            None => (None, None),
        };
        if !live {
            out.push(Request::Browser { call, answer: Browser::Ended(None) });
            return;
        }
        if self.refused_visit(facts, forge, call, held.as_deref(), out) {
            return;
        }
        let run = self.name();
        self.caller(run, Caller::Redirect { forge, call, back, held });
        self.request_plan(facts, run, host::Plan::Convert { forge, code, state }, out);
    }

    #[expect(clippy::too_many_arguments, reason = "one visit's parts, as the routing parsed them")]
    fn setup_visit(
        &mut self,
        facts: &Facts,
        forge: u16,
        call: Token,
        installation: Option<NonZeroU64>,
        state: Option<Box<[u8]>>,
        request: bool,
        out: &mut Queue<Request>,
    ) {
        let ended = |out: &mut Queue<Request>| out.push(Request::Browser { call, answer: Browser::Ended(None) });
        if request {
            let back = match state {
                Some(state) => self.links.take(self.now, forge, &state),
                None => None,
            };
            let Some(back) = back else {
                ended(out);
                return;
            };
            self.way_ended(forge, Some(&back.state), REQUEST_WHY, out);
            out.push(Request::Browser { call, answer: Browser::Request });
            return;
        }
        let Some(installation) = installation else {
            ended(out);
            return;
        };
        let Some(state) = state else {
            if accepted(facts, forge).contains(&installation.get()) {
                out.push(Request::Browser {
                    call,
                    answer: Browser::Location { status: 303, to: Box::from(b"/forges".as_slice()) },
                });
            } else {
                ended(out);
            }
            return;
        };
        // The host alone authenticates/consumes the state; the coordinator holds its back and diagnostic ownership.
        let (back, held, until) = match self.links.take(self.now, forge, &state) {
            Some(return_to) => (return_to.back, Some(return_to.state), return_to.until),
            None => (None, None, self.now.saturating_add(self.links.life())),
        };
        let visit = Waiting { forge, call, installation, state, back, held, until };
        if !self.busy(forge) {
            self.accept_visit(facts, visit, out);
        // The forge's one run, as the reconcile after a manifest's Connected, ends first.
        } else if let Err(visit) = self.links.wait(visit) {
            self.accept_visit(facts, visit, out);
        }
    }

    /// Accept a setup visit's installation, or end the visit when the forge has no room for it.
    fn accept_visit(&mut self, facts: &Facts, visit: Waiting, out: &mut Queue<Request>) {
        let Waiting { forge, call, installation, state, back, held, .. } = visit;
        if self.refused_visit(facts, forge, call, held.as_deref(), out) {
            return;
        }
        let run = self.name();
        self.caller(run, Caller::Accept { forge, call, back, held });
        self.request_plan(facts, run, host::Plan::Accept { forge, installation, state: Some(state) }, out);
    }

    /// End the visit when its forge is busy or the tables are full.
    fn refused_visit(
        &self,
        facts: &Facts,
        forge: u16,
        call: Token,
        held: Option<&[u8]>,
        out: &mut Queue<Request>,
    ) -> bool {
        let Some(refusal) = self.refusal(facts, forge) else { return false };
        let reason = if let ForgeRefusal::Full(full) = refusal { Some(full_words(full.figure)) } else { None };
        self.way_ended(forge, held, reason.as_deref().unwrap_or(BUSY_WHY), out);
        out.push(Request::Browser { call, answer: Browser::Ended(reason) });
        true
    }

    /// Only the latest link's end reaches the row; a consumed later state still supersedes an older one.
    fn way_ended(&self, forge: u16, held: Option<&[u8]>, why: &[u8], out: &mut Queue<Request>) {
        if self.links.latest(forge, held) {
            out.push(Request::Forge(Box::new(forge::Event::WayEnded { forge, why: Box::from(why) })));
        }
    }

    /// The forges for which `busy` holds, for the links to read.
    fn busy_forges(&self) -> Box<[u16]> {
        let deleting = self.installations.rewriting();
        let room = self.runs.len().saturating_add(u32::try_from(deleting.len()).expect("rewrites"));
        let mut forges = skein_lib::List::with_capacity(room);
        for (_, run) in &self.runs {
            if run.kind != Kind::Reachable {
                forges.push(run.forge).expect("one forge per run");
            }
        }
        for forge in deleting {
            forges.push(forge).expect("one forge per removal");
        }
        forges.into_boxed()
    }

    fn paste(
        &mut self,
        facts: &Facts,
        forge: u16,
        request: Token,
        app: Result<NonZeroU64, &'static [u8]>,
        out: &mut Queue<Request>,
    ) {
        if let Some(why) = self.refusal(facts, forge) {
            out.push(connect_answered(forge, request, ConnectAnswer::Refused(why)));
            return;
        }
        let run = self.name();
        out.push(connect_answered(forge, request, ConnectAnswer::Connecting));
        self.caller(run, Caller::Connect { forge, request, items: Box::new([]) });
        match app {
            Ok(app) => self.request_plan(facts, run, host::Plan::Paste { forge, app }, out),
            Err(reason) => self.ended(run, SetupEnd::Stopped { forge, reason: Box::from(reason) }, None, out),
        }
    }

    /// A connected Forgejo's pasted tokens: Check asks the forge before any of them is kept.
    fn tokens(
        &mut self,
        facts: &Facts,
        forge: u16,
        request: Token,
        items: Result<Box<[Item]>, &'static [u8]>,
        out: &mut Queue<Request>,
    ) {
        if let Some(why) = self.refusal(facts, forge) {
            out.push(connect_answered(forge, request, ConnectAnswer::Refused(why)));
            return;
        }
        let run = self.name();
        out.push(connect_answered(forge, request, ConnectAnswer::Connecting));
        match items {
            Ok(items) => {
                self.caller(run, Caller::Connect { forge, request, items: in_order(&items) });
                self.request_plan(facts, run, host::Plan::Check { forge }, out);
            }
            Err(reason) => {
                self.caller(run, Caller::Connect { forge, request, items: Box::new([]) });
                self.ended(run, SetupEnd::Stopped { forge, reason: Box::from(reason) }, None, out);
            }
        }
    }

    fn admin(
        &mut self,
        facts: &Facts,
        forge: u16,
        request: Token,
        pasted: Result<(), &'static [u8]>,
        create: Option<Result<host::Plan, &'static [u8]>>,
        out: &mut Queue<Request>,
    ) {
        if let Some(why) = self.refusal(facts, forge) {
            out.push(connect_answered(forge, request, ConnectAnswer::Refused(why)));
            return;
        }
        let run = self.name();
        out.push(connect_answered(forge, request, ConnectAnswer::Connecting));
        // Local refusals stop as Other; a run's failure replaces it.
        self.caller(run, Caller::Admin { forge, request, stop: AdminStop::Other, create, making: None });
        match pasted {
            Ok(()) => self.request_plan(facts, run, host::Plan::Reconcile { forge, adopted: Box::new([]) }, out),
            Err(reason) => self.ended(run, SetupEnd::Stopped { forge, reason: Box::from(reason) }, None, out),
        }
    }

    /// A person's adoption asks on its path before the bot can locate the repository.
    fn access(
        &mut self,
        facts: &Facts,
        forge: u16,
        request: Token,
        repository: host::Repository,
        out: &mut Queue<Request>,
    ) {
        if self.refusal(facts, forge).is_some() {
            let answer = Err(AdoptionRefusal::InFlight);
            out.push(Request::Forge(Box::new(forge::Event::AccessAnswered { forge, request, answer })));
            return;
        }
        let run = self.name();
        self.caller(run, Caller::Access { forge, request });
        self.request_plan(facts, run, host::Plan::Adopt { forge, repository }, out);
    }

    /// An access run is done: the bot has the access.
    fn access_done(&mut self, token: Token, out: &mut Queue<Request>) {
        self.runs.remove(&token);
        let Some(Caller::Access { forge, request }) = self.callers.remove(&token) else {
            unreachable!("Adopt access has its public caller")
        };
        out.push(Request::Forge(Box::new(forge::Event::AccessAnswered { forge, request, answer: Ok(()) })));
    }

    /// An access run stopped: the person hears why, and the note says where.
    fn access_stopped(&mut self, token: Token, failure: &Failure, out: &mut Queue<Request>) {
        self.runs.remove(&token);
        let Some(Caller::Access { forge, request }) = self.callers.remove(&token) else {
            unreachable!("Adopt access has its public caller")
        };
        out.push(Request::Note(Note::ForgeSetupStopped {
            number: forge,
            plan: Plan::Adopt,
            stage: failure.step,
            why: failure.why,
        }));
        let answer = Err(forgejo::access_failure(failure.step, failure.why));
        out.push(Request::Forge(Box::new(forge::Event::AccessAnswered { forge, request, answer })));
    }

    fn access_run(&self, token: Token) -> bool {
        match self.callers.get(&token) {
            Some(Caller::Access { .. }) => true,
            Some(_) | None => false,
        }
    }

    /// An admin's run is done: Reconcile keeps the origin, Create tells the root the repository is made, then the
    /// admin's token is kept.
    fn admin_done(&mut self, token: Token, number: u16, outcome: Outcome, out: &mut Queue<Request>) {
        let run = self.runs.get(&token).expect("admin run lives");
        if run.kind == Kind::Reconcile {
            let keep = self.keep(Keep::AdminOrigin { forge: number, run: token });
            let bytes = Secret::new(Box::new([]));
            out.push(Request::Keep { keep, forge: number, item: Item::Origin, bytes });
            return;
        }
        let Outcome::Created { id, .. } = outcome else { unreachable!("Create returns its repository") };
        out.push(Request::Forge(Box::new(forge::Event::FirstMade { forge: number, id: id.get() })));
        self.keep_admin_token(token, number, out);
    }

    fn admin_run(&self, token: Token) -> bool {
        match self.callers.get(&token) {
            Some(Caller::Admin { .. }) => true,
            Some(_) | None => false,
        }
    }

    fn keep_admin_token(&mut self, run: Token, forge: u16, out: &mut Queue<Request>) {
        let keep = self.keep(Keep::AdminToken { forge, run });
        out.push(Request::KeepPasted { keep, forge, run, item: Item::AdminToken });
    }

    /// The origin of an admin's Connect is kept: the first repository is made, if one is asked, else the token is.
    fn admin_origin_kept(&mut self, facts: &Facts, forge: u16, run: Token, out: &mut Queue<Request>) {
        let Some(Caller::Admin { create, making, .. }) = self.callers.get_mut(&run) else {
            unreachable!("an admin run has its caller")
        };
        match create.take() {
            None => self.keep_admin_token(run, forge, out),
            Some(Err(reason)) => self.refused(facts, run, forge, Box::from(reason), out),
            Some(Ok(plan)) => {
                if let host::Plan::Create { org, repository, .. } = &plan {
                    *making = Some((org.clone(), repository.clone()));
                }
                self.runs.get_mut(&run).expect("admin run lives").kind = runs::kind(&plan);
                out.push(Request::Run { run, plan });
            }
        }
    }

    /// An admin's failed run: the root hears how it was refused; a Create's stop also tells the first repository
    /// failed, and says where.
    #[expect(clippy::disallowed_macros, reason = "closed credential-free Create diagnostic")]
    fn admin_stopped(&mut self, facts: &Facts, token: Token, failure: &Failure, out: &mut Queue<Request>) {
        let making = match self.callers.get_mut(&token) {
            Some(Caller::Admin { stop, making, .. }) => {
                *stop = forgejo::admin_stop(failure);
                making.take()
            }
            Some(_) | None => return,
        };
        let Some((org, repository)) = making else {
            let reason = failure_text(failure);
            self.finish(facts, token, SetupEnd::Stopped { forge: failure.forge, reason }, out);
            return;
        };
        let forge = failure.forge;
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
        let why = join(&[b"making ", &org, b"/", &repository, suffix.as_bytes()]);
        out.push(Request::Forge(Box::new(forge::Event::FirstFailed { forge, step })));
        out.push(Request::Note(Note::ForgeSetupStopped {
            number: forge,
            plan: Plan::Create,
            stage: failure.step,
            why: failure.why,
        }));
        self.finish(facts, token, SetupEnd::Stopped { forge, reason: bounded_reason(&why) }, out);
    }

    fn install(
        &mut self,
        facts: &Facts,
        forge: u16,
        request: Token,
        back: Option<Box<[u8]>>,
        out: &mut Queue<Request>,
    ) {
        // The engine's own run on the forge holds an Install rather than refusing it (protocol/setup/reconcile.md, 1).
        let held = self.runs.busy_internally(forge, self.installations.deleting(forge))
            && self.callers.len() < self.callers.capacity();
        if !held && let Some(why) = self.refusal(facts, forge) {
            let answer = InstallAnswer::Refused(why);
            out.push(Request::Forge(Box::new(forge::Event::InstallAnswered { forge, request, answer, stopped: None })));
            return;
        }
        let run = self.name();
        self.caller(run, Caller::Install { forge, request, back });
        self.request_plan(facts, run, host::Plan::Install { forge }, out);
    }

    fn accept(
        &mut self,
        facts: &Facts,
        forge: u16,
        request: Token,
        installation: NonZeroU64,
        out: &mut Queue<Request>,
    ) {
        if let Some(why) = self.refusal(facts, forge) {
            let answer = AcceptAnswer::Refused(why);
            out.push(Request::Forge(Box::new(forge::Event::AcceptAnswered { forge, request, answer, stopped: None })));
            return;
        }
        let run = self.name();
        let stop = AdoptionRefusal::InvalidAnswer;
        self.caller(run, Caller::AcceptAsked { forge, request, installation: installation.get(), stop });
        self.request_plan(facts, run, host::Plan::Accept { forge, installation, state: None }, out);
    }

    fn read(
        &mut self,
        facts: &Facts,
        forge: u16,
        request: Token,
        welcome: Option<u64>,
        plan: host::Plan,
        out: &mut Queue<Request>,
    ) {
        if let Some(why) = self.refusal_for(facts, self.runs.reading(forge)) {
            let answer = ReachableAnswer::Refused(why);
            out.push(Request::Forge(Box::new(forge::Event::ReachableAnswered { forge, request, answer })));
            return;
        }
        let run = self.name();
        self.caller(run, Caller::Reachable { forge, request, welcome });
        self.request_plan(facts, run, plan, out);
    }

    /// Admit, hold or refuse a plan of the coordinator's own callers.
    fn request_plan(&mut self, facts: &Facts, run: Token, plan: host::Plan, out: &mut Queue<Request>) {
        let number = runs::forge(&plan);
        let fact = facts.forges.get(&number);
        let admitting = runs::Facts {
            ended: match fact {
                Some(fact) => fact.ended,
                None => true,
            },
            open: facts.open,
            waiting: flag(fact, |fact| fact.waiting),
            unreachable: flag(fact, |fact| fact.unreachable),
            served: flag(fact, |fact| fact.served),
            holds_app: flag(fact, |fact| fact.holds_app),
            deleting: self.installations.deleting(number),
            held_room: self.links.has_room_for_install(),
            figure: facts.figure,
        };
        let stopped = |reason: &[u8]| SetupEnd::Stopped { forge: number, reason: Box::from(reason) };
        match runs::admit(&self.runs, &plan, &admitting) {
            runs::Admission::Refuse(runs::Refusal::Ended) => self.ended(run, stopped(ENDED), None, out),
            runs::Admission::Refuse(runs::Refusal::NotRunning) => self.ended(run, stopped(NOT_RUNNING), None, out),
            runs::Admission::Queue | runs::Admission::Refuse(runs::Refusal::Unreachable) => {
                out.push(Request::Admit { run, plan });
            }
            runs::Admission::Refuse(runs::Refusal::Unserved) => self.ended(run, stopped(UNSERVED), None, out),
            runs::Admission::Refuse(runs::Refusal::HoldsApp) => self.ended(run, stopped(HOLDS_APP), None, out),
            runs::Admission::Hold => {
                // An Install's link writes nothing: it waits for the engine's own run, never a person's.
                self.links.hold_install(self.now, run, number).expect("held Install had room");
            }
            runs::Admission::Refuse(runs::Refusal::Busy) => self.ended(run, stopped(BUSY), None, out),
            runs::Admission::Refuse(runs::Refusal::Full(figure)) => {
                let full = ForgeFull { table: ForgeTable::SetupRuns, figure };
                let end = SetupEnd::Stopped { forge: number, reason: full_words(figure) };
                self.ended(run, end, Some(full), out);
            }
            runs::Admission::Run => {
                let kind = runs::kind(&plan);
                let active =
                    Run { forge: number, kind, internal: false, extra: Extra::found(Connection::NotConnected) };
                self.runs.insert(run, active).expect("admitted host run");
                out.push(Request::Run { run, plan });
            }
        }
    }

    fn done(&mut self, facts: &Facts, token: Token, outcome: Outcome, out: &mut Queue<Request>) {
        let Some(run) = self.runs.get(&token) else { return };
        let (number, kind) = (run.forge, run.kind);
        let fact = match facts.forges.get(&number) {
            Some(fact) if !fact.ended => fact,
            Some(_) | None => {
                self.refused(facts, token, number, Box::from(ENDED), out);
                return;
            }
        };
        if kind == Kind::Making {
            self.making_done(token, outcome, out);
            return;
        }
        if kind == Kind::LocalTakeOver || kind == Kind::LocalReconcile || kind == Kind::Adopt {
            self.local_done(token, number, &outcome, out);
            return;
        }
        if self.admin_run(token) {
            self.admin_done(token, number, outcome, out);
            return;
        }
        if kind == Kind::LocalCreate {
            self.local_done(token, number, &outcome, out);
            return;
        }
        if self.access_run(token) {
            self.access_done(token, out);
            return;
        }
        if kind == Kind::Reachable {
            self.reached(token, outcome, out);
            return;
        }
        if kind == Kind::Check {
            self.checked(token, number, outcome, out);
            return;
        }
        let mut effects = Queue::with_capacity(github::MOST);
        github::done(kind, &outcome, Mark { kept: fact.mark }, &mut effects);
        while let Some(effect) = effects.pop() {
            if !self.perform(facts, token, number, effect, out) {
                return;
            }
        }
    }

    /// Check found the user the tokens answer as: keep what was pasted, then the origin, then tell the root.
    fn checked(&mut self, token: Token, number: u16, outcome: Outcome, out: &mut Queue<Request>) {
        let Outcome::Identity { login, .. } = outcome else { unreachable!("Check returns its identity") };
        let Some(Caller::Connect { items, .. }) = self.callers.get(&token) else {
            unreachable!("Check has its public caller")
        };
        let items = items.clone();
        self.keep_checked(token, number, login, &items, out);
    }

    /// Keep the first of the items left, or the origin when none is: the next waits for this one's `Kept`.
    fn keep_checked(&mut self, run: Token, forge: u16, login: Box<[u8]>, items: &[Item], out: &mut Queue<Request>) {
        let Some((item, left)) = items.split_first() else {
            let keep = self.keep(Keep::Checked { forge, run, login });
            let bytes = Secret::new(Box::new([]));
            out.push(Request::Keep { keep, forge, item: Item::Origin, bytes });
            return;
        };
        let item = *item;
        let keep = self.keep(Keep::Pasted { forge, run, login, left: Box::from(left) });
        out.push(Request::KeepPasted { keep, forge, run, item });
    }

    /// Do one effect of what follows a GitHub run's outcome or kept origin; `false` stops the rest.
    fn perform(&mut self, facts: &Facts, token: Token, number: u16, effect: Effect, out: &mut Queue<Request>) -> bool {
        match effect {
            Effect::Person(answer) => {
                out.push(Request::Forge(Box::new(forge::Event::PersonOf { forge: number, answer })));
            }
            Effect::Lacking(names) => out.push(Request::Note(Note::ForgeLacking { number, names })),
            Effect::KeepOrigin(origin) => {
                if !facts.forges.contains_key(&number) {
                    return false;
                }
                let keep = self.keep(Keep::Origin { forge: number, run: token, origin });
                let bytes = Secret::new(Box::new([]));
                out.push(Request::Keep { keep, forge: number, item: Item::Origin, bytes });
            }
            Effect::Installations => self.hand_down(facts, number, out),
            // The page is temper's: the routing holds it before it says Done.
            Effect::HoldPage { .. } => {}
            Effect::RunInstall => {
                self.runs.get_mut(&token).expect("conversion waits on Origin").kind = Kind::Follow;
                out.push(Request::Run { run: token, plan: host::Plan::Install { forge: number } });
            }
            Effect::Finish(finished) => {
                let outcome = match finished {
                    Finished::Done => SetupOutcome::Done,
                    Finished::Manifest { state } => SetupOutcome::Manifest { state },
                    Finished::Install { state, url } => SetupOutcome::Install { state, url },
                };
                self.finish(facts, token, SetupEnd::Done { forge: number, outcome }, out);
            }
            Effect::Restore | Effect::Ended | Effect::AppRecorded(_) | Effect::Connect => {
                unreachable!("the end of a run is for `finish`")
            }
        }
        true
    }

    pub(crate) fn keep(&mut self, keep: Keep) -> u64 {
        let number = self.next_keep;
        self.next_keep = self.next_keep.checked_add(1).expect("setup keep names");
        self.keeps.insert(number, keep).expect("bounded setup keeps");
        number
    }

    /// The accepted set goes down, its strays no longer strays.
    fn hand_down(&mut self, facts: &Facts, number: u16, out: &mut Queue<Request>) {
        let accepted: Box<[u64]> = Box::from(accepted(facts, number));
        let mut told = Queue::with_capacity(u32::try_from(accepted.len()).expect("accepted bound"));
        self.installations.handed(number, &accepted, &mut told);
        tell(&mut told, out);
        out.push(Request::Installations { forge: number, accepted });
    }

    fn stopped(&mut self, facts: &Facts, token: Token, failure: Failure, out: &mut Queue<Request>) {
        if let Some(Caller::AcceptAsked { forge, installation, .. }) = self.callers.get(&token) {
            let reason = self.accept_failure(facts, *forge, *installation, &failure);
            if let Some(Caller::AcceptAsked { stop, .. }) = self.callers.get_mut(&token) {
                *stop = reason;
            }
        }
        if let Some(Caller::Admin { stop, .. }) = self.callers.get_mut(&token) {
            *stop = forgejo::admin_stop(&failure);
        }
        let Some(run) = self.runs.get(&token) else { return };
        let (number, kind) = (run.forge, run.kind);
        if flag(facts.forges.get(&number), |fact| fact.ended) {
            self.refused(facts, token, number, Box::from(ENDED), out);
            return;
        }
        if kind == Kind::Making {
            self.making_stopped(token, &failure, out);
            return;
        }
        if kind == Kind::LocalTakeOver || kind == Kind::LocalReconcile || kind == Kind::Adopt {
            self.local_run_stopped(facts, token, &failure, out);
            return;
        }
        if self.admin_run(token) {
            self.admin_stopped(facts, token, &failure, out);
            return;
        }
        if kind == Kind::LocalCreate {
            self.local_run_stopped(facts, token, &failure, out);
            return;
        }
        if self.access_run(token) {
            self.access_stopped(token, &failure, out);
            return;
        }
        if kind == Kind::Reachable {
            self.runs.remove(&token);
            self.reached_with(token, reading::stopped(failure.why), out);
            return;
        }
        let mut reason = failure_text(&failure);
        if let Some(words) = github::stop_words(kind, &failure) {
            reason = Box::from(words);
        }
        if kind == Kind::Check
            && let Some(words) = forgejo::stop_words(bot(facts, number), &failure)
        {
            reason = words;
        }
        self.finish(facts, token, SetupEnd::Stopped { forge: failure.forge, reason }, out);
    }

    // client/forge/records.md: classify the structured stop, never its diagnostic text.
    fn accept_failure(&self, facts: &Facts, forge: u16, installation: u64, failure: &Failure) -> AdoptionRefusal {
        match failure.why {
            Why::Missing => AdoptionRefusal::NotFound,
            Why::Refused(_) | Why::KeyForm => AdoptionRefusal::NoAccess,
            Why::Down => AdoptionRefusal::Unreachable,
            Why::Unexpected if failure.step == Stage::Installation => {
                let ids = accepted(facts, forge);
                if ids.len() == usize::try_from(self.bound).expect("installation bound") && !ids.contains(&installation)
                {
                    AdoptionRefusal::TooLarge
                } else {
                    AdoptionRefusal::InvalidAnswer
                }
            }
            Why::Unexpected
            | Why::Taken
            | Why::Empty
            | Why::TimedOut
            | Why::NotAdmin
            | Why::BotIsAdmin
            | Why::Unmarked
            | Why::OtherUser
            | Why::OtherApp
            | Why::Unknown
            | Why::Busy
            | Why::Crowded => AdoptionRefusal::InvalidAnswer,
        }
    }

    /// A read's outcome becomes its caller's answer.
    fn reached(&mut self, token: Token, outcome: Outcome, out: &mut Queue<Request>) {
        self.runs.remove(&token);
        let Some(Caller::Reachable { forge, welcome, .. }) = self.callers.get(&token) else {
            unreachable!("Reachable has its public caller")
        };
        let read = match welcome {
            Some(installation) => reading::Read::Welcome { installation: *installation },
            None => reading::Read::Page,
        };
        let answer = reading::done(*forge, read, outcome, self.name_bytes);
        self.reached_with(token, answer, out);
    }

    fn reached_with(&mut self, token: Token, answer: ReachableAnswer, out: &mut Queue<Request>) {
        let Some(Caller::Reachable { forge, request, .. }) = self.callers.remove(&token) else {
            unreachable!("Reachable has its public caller")
        };
        out.push(Request::Forge(Box::new(forge::Event::ReachableAnswered { forge, request, answer })));
    }

    /// A run the routing ended on its own: finish it if it lives, else answer whoever waits.
    fn end(&mut self, facts: &Facts, run: Token, end: SetupEnd, full: Option<ForgeFull>, out: &mut Queue<Request>) {
        if self.runs.contains_key(&run) {
            self.finish(facts, run, end, out);
        } else {
            self.ended(run, end, full, out);
        }
    }

    fn refused(&mut self, facts: &Facts, run: Token, forge: u16, reason: Box<[u8]>, out: &mut Queue<Request>) {
        let end = SetupEnd::Stopped { forge, reason };
        if self.runs.contains_key(&run) {
            self.finish(facts, run, end, out);
        } else {
            self.ended(run, end, None, out);
        }
    }

    fn finish(&mut self, facts: &Facts, token: Token, end: SetupEnd, out: &mut Queue<Request>) {
        let run = self.runs.remove(&token).expect("terminal setup run");
        self.held.remove(&token);
        let stopped = match end {
            SetupEnd::Stopped { .. } => true,
            SetupEnd::Done { .. } => false,
        };
        let mut effects = Queue::with_capacity(github::MOST);
        github::finished(run.kind, run.internal, stopped, &mut effects);
        let (mut end, mut previous) = (Some(end), Some(run.extra.previous));
        while let Some(effect) = effects.pop() {
            match effect {
                Effect::Restore => {
                    let state = previous.take().expect("one restore per run");
                    if flag(facts.forges.get(&run.forge), |fact| !fact.ended) {
                        out.push(Request::Forge(Box::new(forge::Event::Connection { forge: run.forge, state })));
                    }
                }
                Effect::Ended => self.ended(token, end.take().expect("one end per run"), None, out),
                Effect::AppRecorded(app) => {
                    out.push(Request::Forge(Box::new(forge::Event::AppRecorded { forge: run.forge, app })));
                }
                Effect::Connect => out.push(Request::Connect { forge: run.forge }),
                Effect::Person(_)
                | Effect::Lacking(_)
                | Effect::KeepOrigin(_)
                | Effect::Installations
                | Effect::HoldPage { .. }
                | Effect::RunInstall
                | Effect::Finish(_) => unreachable!("the end of a run is only for its caller"),
            }
        }
    }

    /// Answer the run's caller with its end, or hand the end back when the coordinator holds none.
    fn ended(&mut self, run: Token, end: SetupEnd, full: Option<ForgeFull>, out: &mut Queue<Request>) {
        let Some(caller) = self.callers.remove(&run) else {
            out.push(Request::Setup { run, end });
            return;
        };
        if let SetupEnd::Stopped { reason, .. } = &end {
            out.push(Request::Note(Note::BoxLink { line: reason.clone() }));
        }
        let stopped = match &end {
            SetupEnd::Stopped { reason, .. } => Some(reason.clone()),
            SetupEnd::Done { .. } => None,
        };
        let event = |event: forge::Event| Request::Forge(Box::new(event));
        match caller {
            Caller::Manifest { forge, request, back } => {
                let answer = match end {
                    SetupEnd::Stopped { .. } if let Some(full) = full => {
                        ConnectAnswer::Refused(ForgeRefusal::Full(full))
                    }
                    SetupEnd::Done { outcome: SetupOutcome::Manifest { state }, .. } => {
                        let page = back.is_some();
                        let link = self.manifest_link(forge, &state, page);
                        self.links.hold(self.now, forge, state, back);
                        ConnectAnswer::Link(link)
                    }
                    SetupEnd::Done { .. } | SetupEnd::Stopped { .. } => {
                        out.push(event(forge::Event::ConnectEnded {
                            forge,
                            request,
                            connected: false,
                            why: stopped,
                            stop: None,
                        }));
                        ConnectAnswer::Connecting
                    }
                };
                out.push(connect_answered(forge, request, answer));
            }
            Caller::Connect { forge, request, .. } => {
                let connected = done(&end);
                out.push(event(forge::Event::ConnectEnded { forge, request, connected, why: stopped, stop: None }));
            }
            Caller::Admin { forge, request, stop, .. } => {
                let connected = done(&end);
                let stop = if connected { None } else { Some(stop) };
                out.push(event(forge::Event::ConnectEnded { forge, request, connected, why: stopped, stop }));
            }
            Caller::Install { forge, request, back } => {
                let answer = match end {
                    SetupEnd::Stopped { .. } if let Some(full) = full => {
                        InstallAnswer::Refused(ForgeRefusal::Full(full))
                    }
                    SetupEnd::Done { outcome: SetupOutcome::Install { state, url }, .. } => {
                        self.links.hold(self.now, forge, state, back);
                        InstallAnswer::Link(url)
                    }
                    SetupEnd::Done { .. } | SetupEnd::Stopped { .. } => InstallAnswer::Connecting,
                };
                let stopped = if full.is_some() { None } else { stopped };
                out.push(event(forge::Event::InstallAnswered { forge, request, answer, stopped }));
            }
            Caller::AcceptAsked { forge, request, installation, stop } => {
                let answer = match full {
                    Some(full) => AcceptAnswer::Refused(ForgeRefusal::Full(full)),
                    None => accept_answer(&end, installation, stop),
                };
                let stopped = if full.is_some() { None } else { stopped };
                out.push(event(forge::Event::AcceptAnswered { forge, request, answer, stopped }));
            }
            Caller::Redirect { forge, call, back, held } => {
                let answer = self.redirected(forge, back, held, end, full, out);
                out.push(Request::Browser { call, answer });
            }
            Caller::Accept { forge, call, back, held } => {
                let answer = match end {
                    SetupEnd::Done { .. } => match back {
                        Some(to) => Browser::Location { status: 303, to },
                        None => Browser::Connected,
                    },
                    SetupEnd::Stopped { reason, .. } => self.visit_stopped(forge, held, reason, full, out),
                };
                out.push(Request::Browser { call, answer });
            }
            Caller::Access { forge, request } => out.push(access_ended(forge, request, &end, full.is_some())),
            Caller::Reachable { forge, request, .. } => {
                let answer = match end {
                    SetupEnd::Stopped { .. } if let Some(full) = full => {
                        ReachableAnswer::Refused(ForgeRefusal::Full(full))
                    }
                    SetupEnd::Stopped { reason, .. } if reason.as_ref() == BUSY => {
                        ReachableAnswer::Refused(ForgeRefusal::Busy)
                    }
                    SetupEnd::Done { .. } | SetupEnd::Stopped { .. } => {
                        ReachableAnswer::ForgeRefused(AdoptionRefusal::Unreachable)
                    }
                };
                out.push(event(forge::Event::ReachableAnswered { forge, request, answer }));
            }
        }
    }

    /// What a conversion's end answers the browser that came back from GitHub.
    fn redirected(
        &mut self,
        forge: u16,
        back: Option<Box<[u8]>>,
        held: Option<Box<[u8]>>,
        end: SetupEnd,
        full: Option<ForgeFull>,
        out: &mut Queue<Request>,
    ) -> Browser {
        match end {
            SetupEnd::Done { outcome: SetupOutcome::Install { state, url }, .. } => {
                self.links.hold(self.now, forge, state, back);
                Browser::Location { status: 302, to: url }
            }
            SetupEnd::Done { .. } => {
                self.way_ended(forge, held.as_deref(), b"the setup host answered no install link", out);
                Browser::Ended(None)
            }
            SetupEnd::Stopped { reason, .. } => self.visit_stopped(forge, held, reason, full, out),
        }
    }

    /// A visit's run stopped: the way ends with the words, and the page shows them only for a full table.
    fn visit_stopped(
        &self,
        forge: u16,
        held: Option<Box<[u8]>>,
        reason: Box<[u8]>,
        full: Option<ForgeFull>,
        out: &mut Queue<Request>,
    ) -> Browser {
        self.way_ended(forge, held.as_deref(), &reason, out);
        Browser::Ended(if full.is_some() { Some(reason) } else { None })
    }

    fn manifest_link(&self, forge: u16, state: &[u8], page: bool) -> Box<[u8]> {
        let number = Decimal::of(u64::from(forge));
        let prefix = if page { b"/".as_slice() } else { self.listener.as_ref() };
        let parts = [prefix, b"forges/", number.as_bytes(), b"/github/manifest?state=", state];
        join(&parts)
    }

    fn kept(&mut self, facts: &Facts, keep: u64, out: &mut Queue<Request>) {
        let Some(keep) = self.keeps.remove(&keep) else { return };
        match keep {
            Keep::Origin { forge, run, origin } => {
                let Some(active) = self.runs.get(&run) else { return };
                let mut effects = Queue::with_capacity(github::MOST);
                github::kept(active.kind, origin, &mut effects);
                while let Some(effect) = effects.pop() {
                    if !self.perform(facts, run, forge, effect, out) {
                        return;
                    }
                }
            }
            Keep::Pasted { forge, run, login, left } => {
                if self.check_may_go_on(facts, run, forge, out) {
                    self.keep_checked(run, forge, login, &left, out);
                }
            }
            Keep::Checked { forge, run, login } => {
                if self.check_may_go_on(facts, run, forge, out) {
                    out.push(Request::Forge(Box::new(forge::Event::BotLogin { forge, login })));
                    self.finish(facts, run, SetupEnd::Done { forge, outcome: SetupOutcome::Done }, out);
                }
            }
            Keep::AdminOrigin { forge, run } => {
                if self.check_may_go_on(facts, run, forge, out) {
                    self.admin_origin_kept(facts, forge, run, out);
                }
            }
            Keep::AdminToken { forge, run } => {
                if self.check_may_go_on(facts, run, forge, out) {
                    out.push(Request::ConnectLocal { forge });
                    self.finish(facts, run, SetupEnd::Done { forge, outcome: SetupOutcome::Done }, out);
                }
            }
            Keep::LocalOrigin { forge, run } => self.local_origin_kept(facts, forge, run, out),
            Keep::Deleted { forge } => {
                self.installations.rewritten(forge);
                self.hand_down(facts, forge, out);
            }
        }
    }

    /// A Check hears its keep: it goes on while its run lives and its forge has not ended.
    fn check_may_go_on(&mut self, facts: &Facts, run: Token, forge: u16, out: &mut Queue<Request>) -> bool {
        if !self.runs.contains_key(&run) {
            return false;
        }
        if flag(facts.forges.get(&forge), |fact| !fact.ended) {
            return true;
        }
        self.refused(facts, run, forge, Box::from(ENDED), out);
        false
    }

    fn tick(&mut self, facts: &Facts, out: &mut Queue<Request>) {
        let mut ends = Queue::with_capacity(out.room());
        self.links.expire(self.now, out.room(), &mut ends);
        while let Some(end) = ends.pop() {
            out.push(Request::Forge(Box::new(forge::Event::WayEnded { forge: end.forge, why: Box::from(end.why) })));
        }
        self.release_visits(facts, out);
        if !facts.open || !facts.advancing {
            return;
        }
        self.tick_making(facts, out);
        self.tick_locals(facts, out);
        for (number, fact) in &facts.forges {
            if !fact.github || fact.ended || out.room() < 4 || self.busy(*number) {
                continue;
            }
            let slot = self.runs.len() < facts.figure;
            if !self.installations.wants(*number, fact.connected, slot, false) {
                continue;
            }
            match self.installations.next(*number, &fact.accepted, fact.connected, slot) {
                Some(Next::Rewrite { accepted }) => {
                    let keep = self.keep(Keep::Deleted { forge: *number });
                    let bytes = item::accepted_item(&accepted);
                    out.push(Request::Keep { keep, forge: *number, item: Item::Accepted, bytes });
                }
                Some(Next::Reconcile) => {
                    let run = self.name();
                    if !fact.served {
                        let end = SetupEnd::Stopped { forge: *number, reason: Box::from(UNSERVED) };
                        self.ended(run, end, None, out);
                        continue;
                    }
                    let active = Run {
                        forge: *number,
                        kind: Kind::Reconcile,
                        internal: true,
                        extra: Extra::found(Connection::NotConnected),
                    };
                    self.runs.insert(run, active).expect("admitted reconcile");
                    out.push(Request::Run {
                        run,
                        plan: host::Plan::Reconcile { forge: *number, adopted: Box::new([]) },
                    });
                }
                None => {}
            }
        }
    }

    /// The waiting visits whose forge is free are accepted, and those past their life ended.
    fn release_visits(&mut self, facts: &Facts, out: &mut Queue<Request>) {
        let most = (out.room() / 4).min(self.links.counts().visits);
        let mut due = Queue::with_capacity(most);
        let busy = self.busy_forges();
        self.links.due_visits(self.now, &busy, most, &mut due);
        while let Some(next) = due.pop() {
            match next {
                Due::Expired(visit) => {
                    self.way_ended(visit.forge, visit.held.as_deref(), BUSY_WHY, out);
                    let answer = Browser::Ended(None);
                    out.push(Request::Browser { call: visit.call, answer });
                }
                Due::Accept(visit) => self.accept_visit(facts, visit, out),
                Due::Install(_) | Due::Busy(_) => unreachable!("waiting visits settle as Accept or Expired"),
            }
        }
    }

    fn forget(&mut self, forge: u16) {
        self.installations.forget(forge);
        self.locals.remove(&forge);
        for run in self.links.forget(forge) {
            self.callers.remove(&run);
        }
        let mut gone = skein_lib::List::with_capacity(self.runs.len());
        for (token, run) in &self.runs {
            if run.forge == forge {
                gone.push(*token).expect("active runs");
            }
        }
        for token in gone.into_boxed() {
            self.runs.remove(&token);
            self.held.remove(&token);
        }
        let mut callers = skein_lib::List::with_capacity(self.callers.len());
        for (token, caller) in &self.callers {
            if caller.forge() == forge {
                callers.push(*token).expect("callers");
            }
        }
        for token in callers.into_boxed() {
            self.callers.remove(&token);
        }
        let mut keeps = skein_lib::List::with_capacity(self.keeps.len());
        for (number, keep) in &self.keeps {
            if keep.forge() == forge {
                keeps.push(*number).expect("keeps");
            }
        }
        for number in keeps.into_boxed() {
            self.keeps.remove(&number);
        }
    }
}

impl Caller {
    const fn forge(&self) -> u16 {
        match self {
            Self::Manifest { forge, .. }
            | Self::Connect { forge, .. }
            | Self::Admin { forge, .. }
            | Self::Access { forge, .. }
            | Self::Install { forge, .. }
            | Self::AcceptAsked { forge, .. }
            | Self::Reachable { forge, .. }
            | Self::Redirect { forge, .. }
            | Self::Accept { forge, .. } => *forge,
        }
    }
}

impl Keep {
    const fn forge(&self) -> u16 {
        match self {
            Self::Origin { forge, .. }
            | Self::Pasted { forge, .. }
            | Self::Checked { forge, .. }
            | Self::AdminOrigin { forge, .. }
            | Self::AdminToken { forge, .. }
            | Self::LocalOrigin { forge, .. }
            | Self::Deleted { forge } => *forge,
        }
    }
}

/// A yes or no of the forge's facts; a forge without facts says no.
pub(crate) fn flag(fact: Option<&Forge>, read: fn(&Forge) -> bool) -> bool {
    match fact {
        Some(fact) => read(fact),
        None => false,
    }
}

/// The bot's login the forge's records hold.
fn bot(facts: &Facts, forge: u16) -> Option<&[u8]> {
    match facts.forges.get(&forge) {
        Some(fact) => fact.bot.as_deref(),
        None => None,
    }
}

/// The pasted items in the order they are kept: the API token, the git token, the webhook secret.
fn in_order(items: &[Item]) -> Box<[Item]> {
    let mut ordered = skein_lib::List::with_capacity(3);
    for item in [Item::ApiToken, Item::GitToken, Item::WebhookSecret] {
        if items.contains(&item) {
            ordered.push(item).expect("one place per item");
        }
    }
    ordered.into_boxed()
}

fn connect_answered(forge: u16, request: Token, answer: ConnectAnswer) -> Request {
    Request::Forge(Box::new(forge::Event::ConnectAnswered { forge, request, answer }))
}

fn accepted(facts: &Facts, forge: u16) -> &[u64] {
    match facts.forges.get(&forge) {
        Some(fact) => &fact.accepted,
        None => &[],
    }
}

/// What the installations told, in the order given.
fn tell(told: &mut Queue<Told>, out: &mut Queue<Request>) {
    while let Some(told) = told.pop() {
        match told {
            Told::Event { forge, installation, state } => {
                out.push(Request::Forge(Box::new(forge::Event::Installation { forge, installation, state })));
            }
            Told::TokenRemoved { forge, installation } => out.push(Request::TokenRemoved { forge, installation }),
        }
    }
}

fn done(end: &SetupEnd) -> bool {
    match end {
        SetupEnd::Done { .. } => true,
        SetupEnd::Stopped { .. } => false,
    }
}

/// What an access check's end the routing handed back tells the person.
fn access_ended(forge: u16, request: Token, end: &SetupEnd, full: bool) -> Request {
    let why = match end {
        SetupEnd::Stopped { reason, .. } if full || reason.as_ref() == BUSY => AdoptionRefusal::InFlight,
        SetupEnd::Done { .. } | SetupEnd::Stopped { .. } => AdoptionRefusal::Unreachable,
    };
    Request::Forge(Box::new(forge::Event::AccessAnswered { forge, request, answer: Err(why) }))
}

fn accept_answer(end: &SetupEnd, installation: u64, stop: AdoptionRefusal) -> AcceptAnswer {
    if done(end) {
        AcceptAnswer::Accepted { installation }
    } else if let SetupEnd::Stopped { reason, .. } = end
        && reason.as_ref() == BUSY
    {
        AcceptAnswer::Refused(ForgeRefusal::Busy)
    } else {
        AcceptAnswer::ForgeRefused(stop)
    }
}

/// The words of a full table's refusal.
#[must_use]
pub fn full_words(figure: u32) -> Box<[u8]> {
    let digits = Decimal::of(u64::from(figure));
    let parts =
        [b"temper is setting up at most ".as_slice(), digits.as_bytes(), b" forges at once: try again when one ends."];
    join(&parts)
}

pub(crate) fn join(parts: &[&[u8]]) -> Box<[u8]> {
    let mut length = 0_usize;
    for part in parts {
        length = length.checked_add(part.len()).expect("bounded setup words");
    }
    let mut writer = Writer::new(length);
    for part in parts {
        writer.put(part).expect("measured words");
    }
    writer.finish()
}

/// The words of a stop, cut to 256 bytes at a character boundary.
pub(crate) fn bounded_reason(text: &[u8]) -> Box<[u8]> {
    Box::from(skein_lib::bytes::utf8_prefix(text, STOP_BYTES))
}

/// The diagnostic of a stopped run: its stage, subject and why, never a credential.
#[expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "failure has no credential; this is the diagnostic boundary"
)]
#[must_use]
pub fn failure_text(failure: &Failure) -> Box<[u8]> {
    alloc::format!(
        "setup {:?} {}: {:?}",
        failure.step,
        core::str::from_utf8(&failure.subject).unwrap_or("subject"),
        failure.why
    )
    .into_bytes()
    .into_boxed_slice()
}
