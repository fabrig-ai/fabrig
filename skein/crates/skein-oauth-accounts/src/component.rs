//! Account records, holds and owner lifecycle (oauth/accounts.md, sections 3 and 6).
//! Keeps one exchange binding and keeper ownership per account; knows no provider
//! identity or filesystem metadata. Owner requests, socket events and file
//! terminals enter through `down`, `up` and `filed`; `fire` advances their work.

#![expect(
    clippy::single_match,
    clippy::manual_let_else,
    reason = "explicit optional entity and socket presence cases at the owner boundary"
)]

use crate::accounts::Source;
use crate::exchange::{Exchange, OwnerLock, Stage, Web};
use crate::keeper::Store;
use crate::route::{self, Socket};
use crate::{Account, Asked, Ends, Event, Failure, Keeping, Limits, Refusal, Request, valid};
use skein_lib::{CryptoRng, Duration, Env, Id, Lifecycle, List, Queue, Slab, Time, earliest};
use skein_oauth::{self as oauth, SavedToken};

mod accounts;
mod lock;
mod names;
#[cfg(test)]
#[path = "component/nonce_tests.rs"]
mod nonce_tests;
mod private;
mod sign_in;
mod sign_out;
use alloc::boxed::Box;
#[cfg(test)]
pub(crate) use sign_in::draw;

#[cfg(test)]
pub(crate) fn refuse_refresh(
    component: &mut Component,
    env: &Env<Limits>,
    up: &mut Queue<Event>,
    io: &mut Queue<Lower>,
) {
    let id = component.entries.get(0).expect("account entry").binding.expect("refresh exchange");
    component.fail_exchange(env, id, Failure::Exchange(oauth::Failure::Refused), up, io);
}

#[cfg(test)]
pub(crate) fn redirect_read(component: &Component) -> bool {
    let id = component.entries.get(0).expect("account entry").binding.expect("sign-in exchange");
    component.exchanges.get(id).expect("bound exchange").listener.as_ref().expect("public listener").read.is_some()
}

/// An io request the owner sends on, translating component tokens to io tokens.
pub type Lower = skein_io::Request;

/// An io event the owner routes by the component token echoed as owner.
pub type LowerEvent = skein_io::Event;

/// A private keeper request or cancellation for the owner's `FileIo` (oauth/accounts.md, section 4).
/// Requests use `file_layer::step::down_until`; cancellations use `file_layer::cancel`.
/// The owner handles controls while `FileIo` is busy. A cancelled request still
/// queued by the owner is discarded with its one `file::Event::Cancelled`.
/// Queued requests expire at their stated deadline as well as active requests.
#[derive(Debug)]
pub enum FileLower {
    /// One file request, ending in its matching owner-token terminal.
    Request { request: skein_io::file::Request, deadline: Time },
    /// Stop this owner token's request; retain it until its file terminal.
    Cancel { owner: skein_lib::Token },
    /// Remove under this private root; the owner maps its token with `FileIo::descriptor`.
    Remove { owner: skein_lib::Token, root: skein_lib::Token, name: Box<[u8]>, directory: bool, deadline: Time },
}

/// Why the component cannot run its owner's configured accounts.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Unusable {
    /// More configured accounts than the account bound.
    Accounts { bound: u32 },
    /// A required bound is zero, inconsistent or the worst case overflows.
    Limits,
    /// A public client's registered redirect is not a supported loopback URI.
    Redirect { account: u32 },
    /// Plaintext configured outside loopback.
    Plaintext { account: u32 },
    /// A configured registration violates the existing client's contract.
    Registration { account: u32, failure: oauth::Failure },
    /// A keeper's startup record violates the client's record bounds.
    Record { account: u32, why: oauth::DecodeError },
    /// A private directory or file path exceeds io's path bound.
    Path { account: u32 },
    /// A terms endpoint lies on an origin this account was not given.
    Origin { account: u32 },
}

#[derive(Debug)]
pub(crate) enum Name {
    Free,
    Live { number: u32, wanted: bool },
    Removing { number: u32 },
}

pub(crate) enum State {
    Empty,
    Record {
        record: SavedToken,
        expiry: Time,
        lead: Time,
        earliest: Option<Time>,
        lending: Lending,
        refresh: Refresh,
        expiring: Expiring,
        rejection: Rejection,
    },
    // Startup wall metadata is turned into this process's monotonic deadline
    // at its first entrance, which is the first clock the owner supplies.
    Loaded {
        record: SavedToken,
    },
}

// Independent record lifecycles (skein/docs/foundation/programming-model.md, 5.4).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lending {
    Free,
    Held,
}

#[derive(Clone, Copy)]
pub(crate) enum Refresh {
    Untried,
    Due,
    Spent,
    DueAgain,
}

impl Refresh {
    fn due(self) -> bool {
        match self {
            Self::Due | Self::DueAgain => true,
            Self::Untried | Self::Spent => false,
        }
    }
    fn attempted(self) -> bool {
        match self {
            Self::Spent | Self::DueAgain => true,
            Self::Untried | Self::Due => false,
        }
    }
    fn request(self) -> Self {
        if self.attempted() { Self::DueAgain } else { Self::Due }
    }
    fn forgo(self) -> Self {
        if self.attempted() { Self::Spent } else { Self::Untried }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Expiring {
    Pending,
    Announced,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Rejection {
    Clear,
    Rejected,
}

// Account configuration, state and ownership (oauth/accounts.md, sections 2 and 4).
struct AccountEntry {
    name: Name,
    state: State,
    source: Source,
    binding: Option<Id<Exchange>>,
    store: Store,
}

impl AccountEntry {
    fn wanted(&self) -> bool {
        match &self.name {
            Name::Live { wanted, .. } => *wanted,
            Name::Removing { .. } | Name::Free => false,
        }
    }

    fn refresh_ready(&self, now: Time) -> bool {
        match &self.state {
            State::Record { earliest: Some(at), .. } => now >= *at,
            State::Empty | State::Loaded { .. } | State::Record { earliest: None, .. } => true,
        }
    }

    fn live(&self) -> bool {
        match &self.name {
            Name::Live { .. } => true,
            Name::Removing { .. } | Name::Free => false,
        }
    }

    fn is_removing(&self) -> bool {
        match &self.name {
            Name::Removing { .. } => true,
            Name::Live { .. } | Name::Free => false,
        }
    }

    fn refreshable(&self) -> bool {
        match &self.state {
            State::Record { record, .. } => record.refresh_token.is_some(),
            State::Empty | State::Loaded { .. } => false,
        }
    }
}

/// The owner's bounded accounts, exchanges and holds, ending with one Closed.
pub struct Component {
    entries: List<AccountEntry>,
    exchanges: Slab<Exchange>,
    /// The admission number the next exchange takes.
    admissions: u64,
    lifecycle: Lifecycle,
    crypto: CryptoRng,
    file_owner: u64,
    long_page: Box<[u8]>,
}

// skein/docs/design/oauth/README.md, 4: private exchanges carry credential bytes.
impl core::fmt::Debug for Component {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Component").field("lifecycle", &self.lifecycle).finish_non_exhaustive()
    }
}

impl Component {
    /// Checks accounts against the limits as making the component does, making nothing
    /// and taking no generator (oauth/accounts.md, 7).
    pub fn check(accounts: List<Account>, limits: &Limits) -> Result<(), Unusable> {
        drop(Self::configure(accounts, limits, None)?);
        Ok(())
    }

    /// Validates configuration; the owner keys its generator on a process-distinct stream.
    /// `application` names the listener's long page: 1 to `APPLICATION_BYTES` bytes of
    /// visible ASCII and spaces, or `Unusable::Limits` (skein/docs/design/oauth/accounts.md, 5 and 7).
    pub fn new(
        accounts: List<Account>,
        limits: &Limits,
        crypto: CryptoRng,
        application: &[u8],
    ) -> Result<Component, Unusable> {
        if application.is_empty() || application.len() > crate::APPLICATION_BYTES {
            return Err(Unusable::Limits);
        }
        for byte in application {
            if !(0x20..=0x7e).contains(byte) {
                return Err(Unusable::Limits);
            }
        }
        let mut component = Self::configure(accounts, limits, Some(crypto))?.expect("a generator makes the component");
        component.long_page = crate::listener::long_page(application);
        Ok(component)
    }

    #[expect(clippy::manual_map, reason = "explicit generator presence keeps step code free of closures")]
    fn configure(
        mut accounts: List<Account>,
        limits: &Limits,
        crypto: Option<CryptoRng>,
    ) -> Result<Option<Component>, Unusable> {
        if accounts.len() > limits.accounts {
            return Err(Unusable::Accounts { bound: limits.accounts });
        }
        if !valid(limits) {
            return Err(Unusable::Limits);
        }
        let mut component = match crypto {
            Some(crypto) => Some(Component {
                entries: List::with_capacity(limits.accounts),
                exchanges: Slab::with_capacity(limits.exchanges),
                admissions: 0,
                lifecycle: Lifecycle::Live,
                crypto,
                file_owner: 0,
                long_page: Box::new([]),
            }),
            None => None,
        };
        for index in 0..accounts.len() {
            let account = core::mem::replace(accounts.get_mut(index).expect("bounded account"), Account::HandedIn);
            let (source, state, store) = accounts::admit(index, account, limits)?;
            if let Some(component) = &mut component {
                let entry = AccountEntry {
                    name: Name::Live { number: index, wanted: false },
                    state,
                    source,
                    binding: None,
                    store,
                };
                match component.entries.push(entry) {
                    Ok(()) => {}
                    Err(AccountEntry { .. }) => unreachable!("validated accounts"),
                }
            }
        }
        Ok(component)
    }

    fn initialize(&mut self, env: &Env<Limits>) {
        for index in 0..self.entries.len() {
            let slot = &mut self.entries.get_mut(index).expect("account entry").state;
            let loaded = match slot {
                State::Loaded { .. } => true,
                State::Empty | State::Record { .. } => false,
            };
            if loaded {
                let prior = core::mem::replace(slot, State::Empty);
                match prior {
                    State::Loaded { record } => *slot = recorded(record, env, Lending::Free),
                    State::Empty | State::Record { .. } => unreachable!("loaded state was checked"),
                }
            }
        }
    }

    /// Handles one owner request, emitting into uncapped handoff queues.
    pub fn down(
        &mut self,
        env: &Env<Limits>,
        request: Request,
        up: &mut Queue<Event>,
        io: &mut Queue<Lower>,
        _files: &mut Queue<FileLower>,
    ) {
        self.initialize(env);
        let request = match self.named(request, up) {
            Some(request) => request,
            None => return,
        };
        match request {
            Request::Want { account, wanted } => self.want(account, wanted, up),
            Request::Remove { account } => {
                if !self.refused(account, Asked::Remove, up) {
                    self.remove(env, account, up, io);
                }
            }
            Request::SignOut { account } => self.sign_out(env, account, up, io),
            Request::SignIn { account, subject } => self.sign_in(env, account, subject, up, io),
            Request::Redirected { account, uri } => self.redirected(env, account, uri.expose(), up),
            Request::Return { account, location } => self.return_to(account, location),
            Request::Cancel { account } => match self.entries.get(account) {
                Some(AccountEntry { binding: Some(id), .. }) => {
                    let id = *id;
                    self.fail_exchange(env, id, Failure::Exchange(oauth::Failure::Cancelled), up, io);
                    self.collect(env, id, up, io);
                }
                Some(AccountEntry { binding: None, .. }) | None => {}
            },
            Request::HandIn { account, record } => self.hand_in(env, account, record, up),
            Request::Grant { account } => self.grant_request(env, account, up),
            Request::Rejected { account, generation } => {
                let entry = self.entries.get_mut(account).expect("account entry");
                let wanted = entry.wanted();
                let mut refresh = false;
                let mut repeated = false;
                match &mut entry.state {
                    State::Record { record, lending, rejection, refresh: renewal, .. }
                        if record.generation == generation =>
                    {
                        repeated = *rejection == Rejection::Rejected;
                        *rejection = Rejection::Rejected;
                        if *lending == Lending::Held || wanted {
                            match &entry.source {
                                Source::HandedIn => {
                                    *lending = Lending::Free;
                                    failed(entry.name.number(), Failure::Expired, up);
                                }
                                Source::SignIn { .. } => {
                                    if repeated {
                                        *lending = Lending::Free;
                                        failed(entry.name.number(), Failure::Expired, up);
                                    } else {
                                        *renewal = renewal.request();
                                        refresh = true;
                                    }
                                }
                            }
                        }
                    }
                    State::Empty | State::Record { .. } | State::Loaded { .. } => {}
                }
                if repeated {
                    self.end_exchange(env, account, io);
                } else if refresh
                    && self.lifecycle == Lifecycle::Live
                    && entry.binding.is_none()
                    && !self.exchanges.is_full()
                    && entry.refreshable()
                    && entry.refresh_ready(env.now)
                {
                    self.start_refresh(env, account, false, up);
                }
            }
            Request::Release { account } => self.release(account),
            Request::Kept { account, generation, keeping } => match self.entries.get(account) {
                Some(AccountEntry { store: Store::Owner, .. }) => self.kept(env, account, generation, keeping, up, io),
                Some(AccountEntry { store: Store::Private(_), .. }) | None => {}
            },
            Request::Locked { account, answer } => self.locked(env, account, answer, up, io),
            Request::Close => match self.lifecycle {
                Lifecycle::Live => {
                    self.lifecycle = Lifecycle::Closing;
                    self.settled(up);
                }
                Lifecycle::Closing | Lifecycle::Aborting | Lifecycle::Closed => {}
            },
            Request::Abort => match self.lifecycle {
                Lifecycle::Live | Lifecycle::Closing => {
                    self.lifecycle = Lifecycle::Aborting;
                    self.settled(up);
                }
                Lifecycle::Aborting | Lifecycle::Closed => {}
            },
        }
    }

    fn grant_request(&mut self, env: &Env<Limits>, account: u32, up: &mut Queue<Event>) {
        if self.refused(account, Asked::Grant, up) {
            return;
        }
        if self.wait_for_load(account, up) {
            return;
        }
        self.grant_loaded(env, account, up);
    }

    fn grant_loaded(&mut self, env: &Env<Limits>, account: u32, up: &mut Queue<Event>) {
        let entry = self.entries.get_mut(account).expect("account entry");
        match &mut entry.state {
            State::Record { lending: Lending::Held, .. } => {
                up.push(Event::Refused { account: entry.name.number(), asked: Asked::Grant, why: Refusal::Held });
                return;
            }
            State::Empty | State::Record { lending: Lending::Free, .. } => {}
            State::Loaded { .. } => unreachable!("initialized account"),
        }
        match entry.binding {
            Some(id) => {
                let exchange = self.exchanges.get_mut(id).expect("bound exchange");
                match exchange.stage {
                    Stage::Finished => grant(&mut entry.state, &entry.source, env.now, entry.name.number(), up),
                    Stage::Loading
                    | Stage::Locking
                    | Stage::Reading
                    | Stage::Running
                    | Stage::Keeping { .. }
                    | Stage::Forgetting { .. } => {
                        if exchange.pending_grant {
                            up.push(Event::Refused {
                                account: entry.name.number(),
                                asked: Asked::Grant,
                                why: Refusal::Held,
                            });
                            return;
                        }
                        set_held(&mut entry.state, Lending::Held);
                        exchange.pending_grant = true;
                    }
                }
            }
            None => {
                let needs_refresh = match &entry.source {
                    Source::HandedIn => false,
                    Source::SignIn { .. } => match &mut entry.state {
                        State::Record { lead, refresh, .. } => env.now >= *lead && !refresh.attempted(),
                        State::Empty => false,
                        State::Loaded { .. } => unreachable!("initialized account"),
                    },
                };
                if needs_refresh && entry.refreshable() && self.lifecycle == Lifecycle::Live {
                    if !entry.refresh_ready(env.now) {
                        self.grant_before_refresh(env, account, up);
                        return;
                    }
                    if self.exchanges.is_full() {
                        up.push(Event::Refused {
                            account: entry.name.number(),
                            asked: Asked::Grant,
                            why: Refusal::Full { bound: env.limits.exchanges },
                        });
                    } else {
                        set_held(&mut entry.state, Lending::Held);
                        self.start_refresh(env, account, true, up);
                    }
                } else {
                    grant(&mut entry.state, &entry.source, env.now, entry.name.number(), up);
                }
            }
        }
    }

    fn hand_in(&mut self, env: &Env<Limits>, account: u32, record: SavedToken, up: &mut Queue<Event>) {
        if self.refused(account, Asked::HandIn, up) {
            return;
        }
        let entry = self.entries.get_mut(account).expect("account entry");
        match &entry.source {
            Source::HandedIn => {}
            Source::SignIn { .. } => {
                up.push(Event::Refused { account: entry.name.number(), asked: Asked::HandIn, why: Refusal::Source });
                return;
            }
        }
        if record.refresh_token.is_some() {
            up.push(Event::Refused { account: entry.name.number(), asked: Asked::HandIn, why: Refusal::NotAccessOnly });
            return;
        }
        match oauth::encode_record(&record, &env.limits.client.document) {
            Ok(encoded) => drop(encoded),
            Err(why) => {
                up.push(Event::Refused {
                    account: entry.name.number(),
                    asked: Asked::HandIn,
                    why: Refusal::Record(why),
                });
                return;
            }
        }

        let lending = match &mut entry.state {
            State::Empty => Lending::Free,
            State::Record { record: prior, lending, .. } => {
                if record.generation <= prior.generation {
                    return;
                }
                *lending
            }
            State::Loaded { .. } => unreachable!("initialized account"),
        };
        entry.state = recorded(record, env, lending);
        if lending == Lending::Held {
            grant(&mut entry.state, &entry.source, env.now, entry.name.number(), up);
        }
    }

    fn refused(&self, account: u32, asked: Asked, up: &mut Queue<Event>) -> bool {
        let why = match self.lifecycle {
            Lifecycle::Closed | Lifecycle::Closing | Lifecycle::Aborting => Some(Refusal::Closed),
            Lifecycle::Live if account >= self.entries.len() => Some(Refusal::Account),
            Lifecycle::Live => None,
        };
        match why {
            Some(why) => {
                let entry = self.entries.get(account).expect("account entry");
                up.push(Event::Refused { account: entry.name.number(), asked, why });
                true
            }
            None => false,
        }
    }

    /// Routes one socket event by its component owner token.
    pub fn up(
        &mut self,
        env: &Env<Limits>,
        event: LowerEvent,
        up: &mut Queue<Event>,
        io: &mut Queue<Lower>,
        _files: &mut Queue<FileLower>,
    ) {
        self.initialize(env);
        let owner = match &event {
            LowerEvent::Connecting { owner, .. }
            | LowerEvent::Connected { owner }
            | LowerEvent::Stream { owner, .. }
            | LowerEvent::Failed { owner, .. }
            | LowerEvent::Closed { owner }
            | LowerEvent::Listening { owner, .. }
            | LowerEvent::Accepted { owner, .. }
            | LowerEvent::Output { owner, .. }
            | LowerEvent::Spawned { owner, .. }
            | LowerEvent::Exited { owner, .. }
            | LowerEvent::ChildUsage { owner, .. }
            | LowerEvent::Usage { owner, .. } => *owner,
            LowerEvent::Resized | LowerEvent::Window { .. } | LowerEvent::Shutdown { .. } => return,
        };
        let (id, socket) = route::exchange(owner);
        match self.exchanges.get_mut(id) {
            Some(exchange) => {
                match socket {
                    Socket::Web => match &mut exchange.web {
                        Some(web) => web.up(env, event, io),
                        None => {}
                    },
                    Socket::Listener | Socket::Callback => match &mut exchange.listener {
                        Some(listener) => {
                            listener.up(env, id, socket, event, io);
                            if listener.ready() && exchange.sign_in.is_some() {
                                let port = listener.bound_port();
                                sign_in::start(exchange, port);
                            }
                        }
                        None => {}
                    },
                }
                self.collect(env, id, up, io);
            }
            None => {}
        }
    }

    /// Advances one due account or one child transition.
    pub fn fire(
        &mut self,
        env: &Env<Limits>,
        up: &mut Queue<Event>,
        io: &mut Queue<Lower>,
        files: &mut Queue<FileLower>,
    ) {
        self.initialize(env);
        if self.removal_progress(env, up, io) {
            return;
        }
        // The oldest exchange with a turn takes it.
        let mut oldest = None;
        for (id, exchange) in &self.exchanges {
            let Some(admitted) = exchange.admitted else { continue };
            let Some(turn) = turn_of(exchange, self.lifecycle, env.now) else { continue };
            match oldest {
                Some((older, _, _)) if older < admitted => {}
                Some(_) | None => oldest = Some((admitted, id, turn)),
            }
        }
        if let Some((_, id, turn)) = oldest {
            match turn {
                Turn::Abort => {
                    self.exchanges.get_mut(id).expect("live exchange").aborted = true;
                    self.fail_exchange(env, id, Failure::Exchange(oauth::Failure::Cancelled), up, io);
                }
                Turn::Busy => {
                    self.exchanges.get_mut(id).expect("live exchange").lock = OwnerLock::Released;
                    self.fail_exchange(env, id, Failure::Busy, up, io);
                }
                Turn::Progress => self.progress(env, id, up, io),
            }
            self.collect(env, id, up, io);
            return;
        }
        if self.private_progress(env, up, io, files) {
            return;
        }
        if self.lifecycle != Lifecycle::Live {
            self.settled(up);
            return;
        }
        for account in 0..self.entries.len() {
            let entry = self.entries.get_mut(account).expect("account entry");
            if !entry.live() {
                continue;
            }
            let wanted = entry.wanted();
            let source = &entry.source;
            match &mut entry.state {
                State::Record { record, expiry, lead, earliest, lending, refresh, expiring, rejection } => {
                    if (*lending == Lending::Held || wanted) && !refresh.attempted() && env.now >= *lead {
                        match source {
                            Source::SignIn { .. } => {
                                *refresh = if record.refresh_token.is_none() { Refresh::Spent } else { Refresh::Due };
                            }
                            Source::HandedIn => {}
                        }
                    }
                    if env.now >= *expiry {
                        if *lending == Lending::Held && !refresh.due() && entry.binding.is_none() {
                            *lending = Lending::Free;
                            failed(entry.name.number(), Failure::Expired, up);
                            return;
                        }
                        *expiring = Expiring::Announced;
                    } else if record.refresh_token.is_none()
                        && env.now >= *lead
                        && *expiring == Expiring::Pending
                        && *rejection == Rejection::Clear
                    {
                        *expiring = Expiring::Announced;
                        up.push(Event::Expiring { account: entry.name.number(), generation: record.generation });
                        return;
                    }
                    if refresh.due()
                        && match earliest {
                            Some(at) => env.now >= *at,
                            None => true,
                        }
                        && entry.binding.is_none()
                        && !self.exchanges.is_full()
                        && record.refresh_token.is_some()
                    {
                        self.start_refresh(env, account, false, up);
                        return;
                    }
                }
                State::Empty => {}
                State::Loaded { .. } => unreachable!("initialized account"),
            }
        }
    }

    #[expect(clippy::too_many_lines, reason = "one exchange turn orders deadlines, client work and listener judgement")]
    fn progress(&mut self, env: &Env<Limits>, id: Id<Exchange>, up: &mut Queue<Event>, io: &mut Queue<Lower>) {
        let exchange = self.exchanges.get_mut(id).expect("bound exchange");
        match exchange.stage {
            Stage::Loading | Stage::Locking | Stage::Reading => return,
            Stage::Running | Stage::Keeping { .. } | Stage::Forgetting { .. } | Stage::Finished => {}
        }
        if let Some(web) = &mut exchange.web
            && due(web.next_deadline(), env.now)
        {
            web.fire(env.now, io);
            return;
        }
        if web_closing(exchange.web.as_ref()) && !exchange.above.is_empty() {
            if let Some(web) = &mut exchange.web {
                web.progress(env, io);
            }
            return;
        }
        if exchange.waiting() && exchange.above.is_empty() && due(exchange.next_deadline(), env.now) {
            if exchange.sign_in.is_some() {
                self.fail_exchange(env, id, Failure::Exchange(oauth::Failure::TimedOut), up, io);
                return;
            }
            exchange.client.step(oauth::Event::Tick { now: env.now }, &mut exchange.above);
            exchange.received();
            if let Some(listener) = &mut exchange.listener {
                listener.stop_waiting();
            }
            return;
        }
        let visit_ready = match &exchange.listener {
            Some(listener) => listener.ready(),
            None => true,
        };
        if visit_ready && let Some(url) = exchange.visit.take() {
            let entry = self.entries.get(exchange.account).expect("account entry");
            up.push(Event::Visit { account: entry.name.number(), url });
            return;
        }
        if let Some(request) = exchange.above.pop() {
            self.client_request(env, id, request, up, io);
            return;
        }
        match &mut exchange.listener {
            Some(listener) => {
                if let Some(failure) = listener.failure.take() {
                    self.fail_exchange(env, id, Failure::Exchange(failure), up, io);
                    return;
                }
                if let Some(read) = listener.read.take() {
                    match read {
                        crate::redirect::Read::Redirect(redirect) => {
                            let taken = sign_in::judge(exchange, redirect, env.now).is_ok();
                            exchange.listener.as_mut().expect("redirect listener").answer(taken);
                        }
                        crate::redirect::Read::Long { length, state } => {
                            let own = exchange.waiting() && exchange.client.awaits_state(state.expose(), env.now);
                            let listener = exchange.listener.as_mut().expect("redirect listener");
                            if own {
                                listener.answer_long(&self.long_page);
                                self.fail_exchange(
                                    env,
                                    id,
                                    Failure::LongRedirect { length, bound: env.limits.redirect_bytes },
                                    up,
                                    io,
                                );
                            } else {
                                listener.answer(false);
                            }
                        }
                    }
                    return;
                }
                if listener.has_work() {
                    listener.progress(env, io);
                    return;
                }
            }
            None => {}
        }
        match &mut exchange.web {
            Some(web) => {
                if let Some(failure) = web.failure.take() {
                    if exchange.signing_out() {
                        self.forget(env, id, false, up, io);
                    } else {
                        self.fail_exchange(env, id, Failure::Exchange(failure), up, io);
                    }
                    return;
                }
                if let Some(answer) = web.answer.take() {
                    exchange.client.step(oauth::Event::Http(answer), &mut exchange.above);
                    // A retry must settle this connection before starting another.
                    if !exchange.client.is_done() {
                        web.close(env, false, io);
                    }
                } else {
                    web.progress(env, io);
                }
                if web.closed() && web.answer.is_none() && (!exchange.client.is_done() || exchange.above.is_empty()) {
                    exchange.web = None;
                }
            }
            None => {}
        }
        if exchange.above.is_empty() && !web_closing(exchange.web.as_ref()) && due(exchange.next_deadline(), env.now) {
            exchange.client.step(oauth::Event::Tick { now: env.now }, &mut exchange.above);
            if exchange.client.is_done() {
                match &mut exchange.web {
                    Some(web) => web.close(env, true, io),
                    None => {}
                }
            }
        }
    }

    fn client_request(
        &mut self,
        env: &Env<Limits>,
        id: Id<Exchange>,
        request: oauth::Request,
        up: &mut Queue<Event>,
        io: &mut Queue<Lower>,
    ) {
        let exchange = self.exchanges.get_mut(id).expect("bound exchange");
        let entry = self.entries.get(exchange.account).expect("account entry");
        match request {
            oauth::Request::Http(request) => {
                let endpoint = match &entry.source {
                    Source::SignIn { registration, endpoint, origins, .. } => {
                        match accounts::endpoint(&request.endpoint, registration, endpoint, origins) {
                            Some(endpoint) => endpoint,
                            None => {
                                self.fail_exchange(
                                    env,
                                    id,
                                    Failure::Exchange(oauth::Failure::Unverified { check: oauth::Check::Keys }),
                                    up,
                                    io,
                                );
                                return;
                            }
                        }
                    }
                    Source::HandedIn => unreachable!("exchange source"),
                };
                let web = match Web::new(request, endpoint, &env.limits) {
                    Some(web) => web,
                    None => {
                        self.fail_exchange(env, id, Failure::Exchange(oauth::Failure::Malformed), up, io);
                        return;
                    }
                };
                assert!(exchange.web.is_none(), "previous socket settled before retry");
                exchange.web = Some(web);
                io.push(Lower::Connect {
                    owner: route::owner(id, Socket::Web),
                    addr: skein_io::Addr::Ip(endpoint.address),
                });
            }
            oauth::Request::Revoked { confirmed } => self.forget(env, id, confirmed, up, io),
            oauth::Request::Tokens { record, missing, profile } => {
                exchange.lock_candidate = Some((record, missing, profile));
                if !self.lock_write(env, id, up) {
                    self.keep_candidate(env, id, up, io);
                }
            }
            oauth::Request::Failed { failure } => self.fail_exchange(env, id, Failure::Exchange(failure), up, io),
            oauth::Request::Visit { url } => match &exchange.listener {
                Some(listener) if !listener.ready() => exchange.visit = Some(url),
                Some(_) | None => up.push(Event::Visit { account: entry.name.number(), url }),
            },
        }
    }

    fn kept(
        &mut self,
        env: &Env<Limits>,
        account: u32,
        generation: u64,
        keeping: Keeping,
        up: &mut Queue<Event>,
        io: &mut Queue<Lower>,
    ) {
        let Some(entry) = self.entries.get_mut(account) else { return };
        let Some(id) = entry.binding else { return };
        let exchange = self.exchanges.get_mut(id).expect("bound exchange");
        match self.lifecycle {
            Lifecycle::Aborting | Lifecycle::Closed => return,
            Lifecycle::Live | Lifecycle::Closing => {}
        }
        match &exchange.stage {
            Stage::Keeping { candidate, .. } if candidate.generation == generation => {}
            Stage::Keeping { .. }
            | Stage::Loading
            | Stage::Locking
            | Stage::Reading
            | Stage::Running
            | Stage::Forgetting { .. }
            | Stage::Finished => {
                return;
            }
        }
        exchange.return_location = None;
        let stage = core::mem::replace(&mut exchange.stage, Stage::Finished);
        exchange.received();
        exchange.visit = None;
        match stage {
            Stage::Keeping { candidate, missing, profile } => {
                let lending = if held(&entry.state) || exchange.pending_grant { Lending::Held } else { Lending::Free };
                match keeping {
                    Keeping::Kept => {
                        let generation = candidate.generation;
                        let subject = candidate.subject.clone();
                        entry.state = just_kept(candidate, env, lending);
                        if exchange.signing_in() {
                            up.push(Event::SignedIn {
                                account: entry.name.number(),
                                generation,
                                missing,
                                subject,
                                profile,
                            });
                        } else if !profile.is_empty() {
                            up.push(Event::Refreshed { account: entry.name.number(), generation, profile });
                        }
                        if lending == Lending::Held {
                            grant(&mut entry.state, &entry.source, env.now, entry.name.number(), up);
                        }
                    }
                    Keeping::NotKept => {
                        if exchange.signing_in() {
                            up.push(Event::Failed {
                                account: entry.name.number(),
                                ends: Ends::SignIn,
                                failure: Failure::NotKept,
                            });
                        }
                        if exchange.pending_grant {
                            grant(&mut entry.state, &entry.source, env.now, entry.name.number(), up);
                        }
                    }
                }
            }
            Stage::Loading
            | Stage::Locking
            | Stage::Reading
            | Stage::Running
            | Stage::Forgetting { .. }
            | Stage::Finished => {
                unreachable!("matching pending keep")
            }
        }
        match &mut exchange.web {
            Some(web) => web.close(env, false, io),
            None => {}
        }
        match &mut exchange.listener {
            Some(listener) => listener.close(env, false, io),
            None => {}
        }
        self.collect(env, id, up, io);
    }

    fn end_exchange(&mut self, env: &Env<Limits>, account: u32, io: &mut Queue<Lower>) {
        match self.entries.get_mut(account) {
            Some(entry @ AccountEntry { binding: Some(_), .. }) => {
                let id = entry.binding.expect("bound exchange");
                let exchange = self.exchanges.get_mut(id).expect("bound exchange");
                if exchange.signing_in() || exchange.signing_out() {
                    return;
                }
                exchange.aborted = true;
                match &mut entry.store {
                    Store::Private(keeper) => match &mut keeper.pending {
                        Some(pending) if exchange.file_active => pending.cancel = true,
                        Some(_) | None => {
                            if exchange.file_active {
                                keeper.next = None;
                                exchange.file_active = false;
                            }
                        }
                    },
                    Store::Owner => {}
                }
                exchange.stage = Stage::Finished;
                exchange.above.clear();
                exchange.client.step(oauth::Event::Cancel, &mut exchange.above);
                exchange.above.clear();
                match &mut exchange.web {
                    Some(web) => web.close(env, true, io),
                    None => {}
                }
            }
            Some(AccountEntry { binding: None, .. }) | None => {}
        }
    }

    fn fail_exchange(
        &mut self,
        env: &Env<Limits>,
        id: Id<Exchange>,
        failure: Failure,
        up: &mut Queue<Event>,
        io: &mut Queue<Lower>,
    ) {
        let exchange = self.exchanges.get_mut(id).expect("bound exchange");
        let entry = self.entries.get_mut(exchange.account).expect("account entry");
        let unfinished = match exchange.stage {
            Stage::Finished => false,
            Stage::Loading
            | Stage::Locking
            | Stage::Reading
            | Stage::Running
            | Stage::Keeping { .. }
            | Stage::Forgetting { .. } => true,
        };
        if unfinished {
            if exchange.signing_out() {
                up.push(Event::Failed { account: entry.name.number(), ends: Ends::SignOut, failure });
            }
            if exchange.signing_in() {
                up.push(Event::Failed { account: entry.name.number(), ends: Ends::SignIn, failure });
            }
            if !exchange.signing_in() && !exchange.signing_out() && !exchange.pending_grant && !held(&entry.state) {
                up.push(Event::Failed { account: entry.name.number(), ends: Ends::Refresh, failure });
            }
            if exchange.pending_grant || (!exchange.signing_in() && !exchange.signing_out() && held(&entry.state)) {
                set_held(&mut entry.state, Lending::Free);
                failed(entry.name.number(), failure, up);
            }
            if !exchange.signing_in() && failure == Failure::Exchange(oauth::Failure::Refused) {
                entry.state = State::Empty;
            }
        }
        match &mut entry.store {
            Store::Private(keeper) => match &mut keeper.pending {
                Some(pending) if exchange.file_active => pending.cancel = true,
                Some(_) | None => {
                    if exchange.file_active {
                        keeper.next = None;
                        exchange.file_active = false;
                    }
                }
            },
            Store::Owner => {}
        }
        exchange.stage = Stage::Finished;
        exchange.pending_grant = false;
        exchange.received();
        exchange.visit = None;
        exchange.sign_in = None;
        exchange.return_location = None;
        exchange.above.clear();
        exchange.client.step(oauth::Event::Cancel, &mut exchange.above);
        exchange.above.clear();
        match &mut exchange.web {
            Some(web) => web.close(env, true, io),
            None => {}
        }
        match &mut exchange.listener {
            Some(listener) => {
                let abort = failure == Failure::Exchange(oauth::Failure::Cancelled);
                if !abort {
                    listener.stop_waiting();
                }
                listener.close(env, abort, io);
            }
            None => {}
        }
    }

    // The live exchanges include detached sockets; a retired one stays in the slab, and in
    // its walks, until reclaim (programming-model.md, 5.2; oauth/accounts.md, 5), so each walk
    // skips it.
    fn insert_exchange(&mut self, mut exchange: Exchange) -> Id<Exchange> {
        exchange.admitted = Some(self.admissions);
        self.admissions = self.admissions.checked_add(1).expect("admissions fit a u64");
        match self.exchanges.insert(exchange) {
            Ok(id) => id,
            Err(_) => unreachable!("admitted exchange slot"),
        }
    }

    fn retire_exchange(&mut self, id: Id<Exchange>) {
        self.exchanges.get_mut(id).expect("live exchange").admitted = None;
        self.exchanges.retire(id);
    }

    fn account_has_exchanges(&self, account: u32) -> bool {
        for (_, exchange) in &self.exchanges {
            if exchange.admitted.is_some() && exchange.account == account {
                return true;
            }
        }
        false
    }

    fn has_exchanges(&self) -> bool {
        for (_, exchange) in &self.exchanges {
            if exchange.admitted.is_some() {
                return true;
            }
        }
        false
    }

    fn collect(&mut self, env: &Env<Limits>, id: Id<Exchange>, up: &mut Queue<Event>, io: &mut Queue<Lower>) {
        let exchange = self.exchanges.get_mut(id).expect("bound exchange");
        let entry = self.entries.get_mut(exchange.account).expect("account entry");
        match &exchange.web {
            Some(web)
                if web.closed()
                    && web.answer.is_none()
                    && (!exchange.client.is_done() || exchange.above.is_empty()) =>
            {
                exchange.web = None;
            }
            Some(_) | None => {}
        }
        if exchange.settled() {
            if exchange.lock == OwnerLock::Held {
                exchange.lock = OwnerLock::Released;
                up.push(Event::Unlock { account: entry.name.number() });
            }
            if entry.binding == Some(id) {
                entry.binding = None;
            }
            self.retire_exchange(id);
        } else if exchange.signing_in()
            && !exchange.file_active
            && exchange.lock == OwnerLock::Released
            && let Stage::Finished = exchange.stage
            && entry.binding == Some(id)
        {
            // A finished sign-in's sockets settle on their own; a pending keeper reply or a
            // lock keeps the account, since `Unlock` names only the account (oauth/accounts.md, 4
            // and 5).
            entry.binding = None;
        }
        self.listen_waiting(env, io);
        self.settled(up);
    }

    fn settled(&mut self, up: &mut Queue<Event>) {
        match self.lifecycle {
            Lifecycle::Live | Lifecycle::Closed => return,
            Lifecycle::Closing | Lifecycle::Aborting => {}
        }
        if self.removing() {
            return;
        }
        if self.has_exchanges() {
            return;
        }
        for entry in &self.entries {
            match &entry.store {
                Store::Private(keeper) if !keeper.closed => return,
                Store::Private(_) | Store::Owner => {}
            }
        }
        self.entries.clear();
        self.lifecycle = Lifecycle::Closed;
        up.push(Event::Closed);
    }

    /// Child work buffered for the owner to schedule before sleeping.
    #[must_use]
    pub fn has_work(&self) -> bool {
        if self.removal_has_work() {
            return true;
        }
        for entry in &self.entries {
            match &entry.store {
                Store::Private(keeper) => {
                    let abort_pending = match &keeper.pending {
                        Some(pending) => {
                            self.lifecycle == Lifecycle::Aborting
                                && pending.operation != crate::keeper::Operation::Close
                                && !pending.cancelled
                        }
                        None => false,
                    };
                    if keeper.has_work()
                        || abort_pending
                        || (self.lifecycle != Lifecycle::Live
                            && !keeper.closed
                            && keeper.pending.is_none()
                            && entry.binding.is_none())
                    {
                        return true;
                    }
                }
                Store::Owner => {}
            }
        }
        for (_, exchange) in &self.exchanges {
            if exchange.admitted.is_some()
                && (exchange.has_work() || (self.lifecycle == Lifecycle::Aborting && !exchange.aborted))
            {
                return true;
            }
        }
        if self.lifecycle == Lifecycle::Live && !self.exchanges.is_full() {
            for entry in &self.entries {
                if entry.live() && entry.binding.is_none() && entry.refreshable() {
                    match &entry.state {
                        State::Record { refresh, earliest: None, .. } if refresh.due() => return true,
                        State::Empty | State::Loaded { .. } | State::Record { .. } => {}
                    }
                }
            }
        }
        false
    }

    /// The earliest client, link, private file or live account deadline.
    #[must_use]
    pub fn next_deadline(&self) -> Option<Time> {
        let mut soonest = None;
        for entry in &self.entries {
            match &entry.store {
                Store::Private(keeper) => match &keeper.pending {
                    Some(pending) => match pending.deadline {
                        Some(deadline) => soonest = earliest(soonest, Some(deadline)),
                        None => {}
                    },
                    None => {}
                },
                Store::Owner => {}
            }
        }
        for (_, exchange) in &self.exchanges {
            if exchange.admitted.is_none() {
                continue;
            }
            if let OwnerLock::Waiting { until } = exchange.lock {
                soonest = earliest(soonest, Some(until));
            }
            if let Some(web) = &exchange.web {
                soonest = earliest(soonest, web.next_deadline());
            }
            if !web_closing(exchange.web.as_ref())
                && let Some(at) = exchange.next_deadline()
            {
                soonest = earliest(soonest, Some(at));
            }
        }
        for entry in &self.entries {
            if entry.binding.is_some() {
                continue;
            }
            if self.lifecycle != Lifecycle::Live || !entry.live() {
                continue;
            }
            let next = match &entry.state {
                State::Record { lead, earliest, expiry, lending, expiring, rejection, refresh, record } => {
                    match &entry.source {
                        Source::HandedIn | Source::SignIn { .. } if record.refresh_token.is_none() => {
                            if *expiring == Expiring::Pending && *rejection == Rejection::Clear {
                                Some(*lead)
                            } else if *lending == Lending::Held {
                                Some(*expiry)
                            } else {
                                None
                            }
                        }
                        Source::HandedIn => None,
                        Source::SignIn { .. } => {
                            let interested = *lending == Lending::Held || entry.wanted();
                            if interested
                                && record.refresh_token.is_some()
                                && (!refresh.attempted() || refresh.due())
                                && !self.exchanges.is_full()
                            {
                                let refresh = match earliest {
                                    Some(at) if refresh.due() => *at,
                                    Some(at) => (*at).max(*lead),
                                    None => *lead,
                                };
                                Some(if *lending == Lending::Held && *expiring == Expiring::Pending {
                                    refresh.min(*expiry)
                                } else {
                                    refresh
                                })
                            } else if *lending == Lending::Held && *expiring == Expiring::Pending {
                                Some(*expiry)
                            } else {
                                None
                            }
                        }
                    }
                }
                State::Empty | State::Loaded { .. } => None,
            };
            soonest = earliest(soonest, next);
        }
        soonest
    }

    /// Frees retired exchange slots at the owner's reclaim point.
    pub fn reclaim(&mut self) {
        self.exchanges.reclaim();
    }
}

/// What `fire` does for one exchange, in this order: abort it while the
/// component aborts, fail it once its wait for the owner's lock ends, or
/// advance its work or its due deadline.
enum Turn {
    Abort,
    Busy,
    Progress,
}

fn turn_of(exchange: &Exchange, lifecycle: Lifecycle, now: Time) -> Option<Turn> {
    if lifecycle == Lifecycle::Aborting && !exchange.aborted {
        return Some(Turn::Abort);
    }
    if let OwnerLock::Waiting { until } = exchange.lock
        && now >= until
    {
        return Some(Turn::Busy);
    }
    let link_due = match &exchange.web {
        Some(web) => due(web.next_deadline(), now),
        None => false,
    };
    if exchange.has_work() || link_due || (!web_closing(exchange.web.as_ref()) && due(exchange.next_deadline(), now)) {
        return Some(Turn::Progress);
    }
    None
}

fn just_kept(record: SavedToken, env: &Env<Limits>, lending: Lending) -> State {
    let half = Duration::from_nanos(record.remaining(env.wall).as_nanos().checked_div(2).expect("nonzero divisor"));
    let mut state = recorded(record, env, lending);
    match &mut state {
        State::Record { lead, .. } => {
            *lead = (*lead).max(env.now.saturating_add(half));
        }
        State::Empty | State::Loaded { .. } => unreachable!("record installed after keeping"),
    }
    state
}

fn recorded(record: SavedToken, env: &Env<Limits>, lending: Lending) -> State {
    let remaining = record.remaining(env.wall);
    let expiry = env.now.saturating_add(remaining);
    let lead = env
        .now
        .saturating_add(Duration::from_nanos(remaining.as_nanos().saturating_sub(env.limits.refresh_lead.as_nanos())));
    let mut earliest = None;
    if let Some(at) = record.earliest_refresh_at {
        earliest =
            Some(env.now.saturating_add(Duration::from_nanos(at.as_nanos().saturating_sub(env.wall.as_nanos()))));
    }
    let expiring = Expiring::Pending;
    let rejection = Rejection::Clear;
    State::Record { record, expiry, lead, earliest, lending, refresh: Refresh::Untried, expiring, rejection }
}

fn held(slot: &State) -> bool {
    match slot {
        State::Record { lending, .. } => *lending == Lending::Held,
        State::Empty | State::Loaded { .. } => false,
    }
}

fn set_held(slot: &mut State, value: Lending) {
    match slot {
        State::Record { lending, refresh, .. } => {
            *lending = value;
            if value == Lending::Free {
                *refresh = refresh.forgo();
            }
        }
        State::Empty | State::Loaded { .. } => {}
    }
}

fn grant(slot: &mut State, source: &Source, now: Time, account: u32, up: &mut Queue<Event>) {
    match slot {
        State::Record { record, expiry, lending, rejection, .. } if now < *expiry && *rejection == Rejection::Clear => {
            let missing = match source {
                Source::SignIn { registration, .. } => !oauth::missing_scopes(registration, record).is_empty(),
                Source::HandedIn => false,
            };
            if missing {
                *lending = Lending::Free;
                failed(account, Failure::NotGranted, up);
                return;
            }
            *lending = Lending::Held;
            up.push(Event::Granted {
                account,
                token: record.access_token.clone(),
                generation: record.generation,
                valid: expiry.saturating_since(now),
            });
        }
        State::Empty => failed(account, Failure::Expired, up),
        State::Record { lending, .. } => {
            *lending = Lending::Free;
            failed(account, Failure::Expired, up);
        }
        State::Loaded { .. } => unreachable!("initialized account"),
    }
}

fn failed(account: u32, failure: Failure, up: &mut Queue<Event>) {
    up.push(Event::Failed { account, ends: Ends::Grant, failure });
}

fn due(deadline: Option<Time>, now: Time) -> bool {
    match deadline {
        Some(deadline) => deadline <= now,
        None => false,
    }
}

fn web_closing(web: Option<&Web>) -> bool {
    match web {
        Some(web) => web.closing(),
        None => false,
    }
}
