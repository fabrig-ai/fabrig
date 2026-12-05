//! A bounded LLM component over skein's connection pool.
//! It keeps endpoint names, the last charter's account-to-endpoint bindings,
//! two grant generations per account, and a context for each accepted call.
//! It holds one exact request awaiting its prompt record and tracks Responses
//! summary refusals. It never knows session retry policy, host credential
//! acquisition, or provider wire grammar. `from_domain`, `from_below`, `fire`
//! and `reclaim` route one bounded pass; `close` ends the retained pool.
//! Accepted calls have one typed terminal.
//! Contract: protocol/llm.md, sections 1, 6 to 10.

use alloc::boxed::Box;
use core::fmt;

use skein_io::{Event as IoEvent, Request as IoRequest};
use skein_lib::{Env, Map, Queue, Set, Time, Token, bytes};
use skein_llm::Credential;
use skein_llm_connection as connection;
use smith_domain::{Event as DomainEvent, GrantName, llm, run};

use crate::boundary::{FromDomain, ToDomain};
use crate::{Cause, Context, EndpointOptions, Endpoints, Error, GrantError, Grants, Receiving, Refusal};

/// Startup receiving and capacity bounds for the LLM component.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ComponentLimits {
    /// Translation and receiving bounds.
    pub translation: crate::Limits,
    /// The connection pool and child-machine bounds.
    pub connection: connection::Limits,
    /// Largest Complete receiving contract admitted by this service.
    pub receiving: Receiving,
    /// Maximum retained charter result and delivery rule bytes per call.
    pub contract_bytes: u64,
    /// Maximum main and sub-agent LLMs whose grant bindings a start retains.
    pub llms: u32,
    /// Maximum distinct credential accounts.
    pub accounts: u32,
    /// Maximum bearer and provider account-id bytes in one grant.
    pub grant_value_bytes: u32,
}

/// A startup configuration problem.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ComponentError {
    /// A configured endpoint and the translator disagree on client bounds.
    ClientLimits,
    /// A configured count, receiving contract or edge bound is invalid.
    Limits,
    /// The grant table could not be allocated at its bound.
    Grants(GrantError),
    /// The resolved endpoint list cannot initialize the connection pool.
    Connection(connection::EndpointError),
}

struct Active {
    context: Context,
    provider: skein_llm::Provider,
    observation: Option<crate::Observation>,
    deltas: crate::Deltas,
    asking: Option<Asking>,
}

// An observed start waits here until its prompt record is encoded. An asking
// call also keeps a replacement input, with the original grant and deadline.
struct Prepared {
    owner: Token,
    endpoint: u32,
    prompt: skein_llm::Prompt,
    credential: Option<Credential>,
    deadlines: connection::Deadlines,
    whole: Time,
    drop_reasoning: bool,
    reasoning_summary: bool,
}

struct Asking {
    account: Option<u32>,
    replacement: Box<Prepared>,
}

// Configured endpoint and account (not grant generation), then the exact
// model bytes from an admitted request. Only typed provider refusals add keys.
type SummaryRefusals = Map<(u32, Option<u32>), Map<Box<[u8]>, ()>>;

impl Prepared {
    fn new(
        owner: Token,
        prompt: skein_llm::Prompt,
        credential: Option<Credential>,
        deadlines: smith_domain::session::Deadlines,
        options: &EndpointOptions,
        reasoning_summary: bool,
    ) -> Prepared {
        Prepared {
            owner,
            endpoint: options.index,
            prompt,
            credential,
            deadlines: connection::Deadlines {
                connect: Some(options.connect),
                handshake: Some(options.handshake),
                head: Some(deadlines.head),
                idle: Some(deadlines.idle),
                whole: None,
            },
            whole: deadlines.whole,
            drop_reasoning: options.drop_reasoning(),
            reasoning_summary,
        }
    }

    fn without_summary(&self) -> Prepared {
        let credential = match &self.credential {
            Some(credential) => Some(Credential { scheme: credential.scheme, value: credential.value.clone() }),
            None => None,
        };
        Prepared {
            owner: self.owner,
            endpoint: self.endpoint,
            prompt: self.prompt.clone(),
            credential,
            deadlines: self.deadlines,
            whole: self.whole,
            drop_reasoning: self.drop_reasoning,
            reasoning_summary: false,
        }
    }

    fn request(self, now: Time) -> connection::Request {
        connection::Request::Start {
            call: self.owner,
            endpoint: self.endpoint,
            prompt: self.prompt,
            credential: self.credential,
            deadlines: connection::Deadlines { whole: Some(self.whole.saturating_since(now)), ..self.deadlines },
            drop_reasoning: self.drop_reasoning,
            reasoning_summary: self.reasoning_summary,
        }
    }
}

/// Named endpoints, grants and the connection child for active calls.
pub struct Component {
    limits: ComponentLimits,
    options: Map<u32, EndpointOptions>,
    bindings: Map<(u32, u32), ()>,
    grants: Grants,
    active: Map<Token, Active>,
    next: Set<Token>,
    connection: connection::Component,
    events: Queue<connection::Event>,
    measures: Queue<crate::Measure>,
    prepared: Option<Prepared>,
    replacements: Map<Token, Box<Prepared>>,
    summary_refusals: SummaryRefusals,
    closing: bool,
    closed: bool,
}

impl fmt::Debug for Component {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Component")
            .field("active", &self.active.len())
            .field("grants", &"[redacted]")
            .finish_non_exhaustive()
    }
}

fn clients_valid(limits: &ComponentLimits, endpoints: &Endpoints) -> bool {
    for endpoint in endpoints.destinations() {
        let native = endpoint.limits;
        let maximum = limits.translation.client;
        let completion_fits = match crate::completion_bound(&native, limits.receiving.decoded_call_bytes) {
            Some(bytes) => bytes <= limits.receiving.max_completion_bytes,
            None => false,
        };
        if native.request > maximum.request
            || native.tools > maximum.tools
            || native.history_items > maximum.history_items
            || native.output_items > maximum.output_items
            || native.detail_bytes > maximum.detail_bytes
            || native.strings > maximum.strings
            || native.answer > maximum.answer
            || !completion_fits
        {
            return false;
        }
    }
    true
}

/// Whether the component's counts, receiving contract and endpoint edge bounds
/// are usable (programming-model.md, section 6.3).
#[must_use]
pub fn component_valid(limits: &ComponentLimits, endpoints: &Endpoints) -> bool {
    let pool = &limits.connection;
    if limits.accounts == 0
        || limits.llms == 0
        || limits.accounts.checked_mul(2).is_none()
        || pool.endpoints == 0
        || pool.connections == 0
        || pool.calls == 0
        || pool.per_endpoint == 0
        || pool.connections < pool.calls
        || pool.per_endpoint > pool.connections
        || endpoints.destinations().len() > pool.endpoints
        || !crate::valid(&limits.translation, &limits.receiving)
        || !clients_valid(limits, endpoints)
    {
        return false;
    }
    for endpoint in endpoints.destinations() {
        let mut native = endpoint.limits;
        native.http.request = match skein_llm::client::request_head(&endpoint.llm, &endpoint.credential, &native) {
            Ok(head) => head,
            Err(_) => return false,
        };
        let Some(reservation) = skein_llm::client::largest_reservation(&native) else {
            return false;
        };
        if reservation > pool.memory || skein_llm::client::encoder_bound(&native).is_none() {
            return false;
        }
        match &endpoint.transport {
            connection::Transport::Tls { .. } => {
                if pool.tls.read == 0
                    || pool.tls.send == 0
                    || pool.tls.records < skein_tls::client::MAX_RECORD
                    || pool.tls.read.checked_add(skein_tls::client::MAX_PLAINTEXT).is_none()
                    || skein_tls::client::room_for(pool.tls.send).is_none()
                {
                    return false;
                }
            }
            connection::Transport::Plaintext => {}
        }
    }
    true
}

impl Component {
    /// Keeps rendered bodies for the owner (smith/docs/design/protocol/agent.status.md).
    pub fn keep_bodies(&mut self) {
        self.connection.keep_bodies();
    }

    /// Takes the next prepared request body.
    pub fn pop_body(&mut self) -> Option<connection::Body> {
        self.connection.pop_body()
    }

    /// Validate the configured endpoint and pool bounds before the loop.
    pub fn new(limits: &ComponentLimits, endpoints: Endpoints) -> Result<Component, ComponentError> {
        if !clients_valid(limits, &endpoints) {
            return Err(ComponentError::ClientLimits);
        }
        if !component_valid(limits, &endpoints) {
            return Err(ComponentError::Limits);
        }
        let grants = match Grants::new(limits.accounts, limits.grant_value_bytes) {
            Ok(grants) => grants,
            Err(error) => return Err(ComponentError::Grants(error)),
        };
        let (destinations, options) = endpoints.into_parts();
        let connection = match connection::Component::new(destinations, &limits.connection) {
            Ok(connection) => connection,
            Err(error) => return Err(ComponentError::Connection(error)),
        };
        Ok(Component {
            limits: *limits,
            options,
            bindings: Map::with_capacity(limits.llms),
            grants,
            active: Map::with_capacity(limits.connection.calls),
            next: Set::with_capacity(limits.connection.calls),
            connection,
            events: Queue::uncapped(),
            measures: Queue::uncapped(),
            prepared: None,
            replacements: Map::with_capacity(limits.connection.calls),
            summary_refusals: Map::uncapped(),
            closing: false,
            closed: false,
        })
    }

    /// The number of observations waiting for the owner to drain.
    #[must_use]
    pub fn pending_measures(&self) -> u32 {
        self.measures.len()
    }

    /// The oldest content or transport observation; drained before routing terminals.
    pub fn pop_measure(&mut self) -> Option<crate::Measure> {
        self.measures.pop()
    }

    /// Whether every retained observation was drained before another component entrance.
    #[must_use]
    pub fn measures_drained(&self) -> bool {
        self.measures.is_empty() && self.prepared.is_none()
    }

    /// The owner encoded this prompt observation; release its exact request to the connection.
    pub fn prompt_recorded(
        &mut self,
        env: &Env<ComponentLimits>,
        owner: Token,
        to_domain: &mut Queue<ToDomain>,
        io: &mut Queue<IoRequest>,
    ) {
        let prepared = self.prepared.take().expect("one translated request owes its prompt observation");
        assert_eq!(prepared.owner, owner, "the observed prompt belongs to the held request");
        self.submit(env, prepared, to_domain, io);
    }

    /// Replace the last start's account-to-endpoint bindings before installing its grants.
    pub fn bind_grants(&mut self, charter: &run::Charter) -> Result<(), GrantError> {
        self.bindings = Map::with_capacity(self.limits.llms);
        for llm in core::iter::once(&charter.llm).chain(charter.models.iter()) {
            if let Some(account) = llm.account {
                match self.bindings.insert((account, llm.endpoint.0), ()) {
                    Ok(_) => {}
                    Err(_) => return Err(GrantError::Full),
                }
            }
        }
        Ok(())
    }

    /// Install a validated generation from the channel or a colocated host.
    pub fn grant(&mut self, name: GrantName, credential: Credential, lapses: Time) -> Result<(), GrantError> {
        if credential.value.is_empty() {
            return Err(GrantError::Scheme);
        }
        for ((account, endpoint), ()) in &self.bindings {
            if *account == name.account {
                let options = self.options.get(endpoint).ok_or(GrantError::Scheme)?;
                let bounds = skein_llm::client::CredentialLimits { value: self.limits.grant_value_bytes };
                if skein_llm::client::check_credential(&credential, &bounds).is_err() {
                    return Err(GrantError::Bounds);
                }
                let accepted = match options.provider {
                    skein_llm::Provider::OpenAi => true,
                    skein_llm::Provider::Anthropic => match credential.scheme {
                        skein_llm::Scheme::Key => true,
                        skein_llm::Scheme::Bearer => false,
                    },
                };
                if !accepted {
                    return Err(GrantError::Scheme);
                }
            }
        }
        self.grants.grant(name, credential, lapses)
    }

    /// Route one root-domain request to the connection child.
    pub fn from_domain(
        &mut self,
        env: &Env<ComponentLimits>,
        request: FromDomain,
        to_domain: &mut Queue<ToDomain>,
        io: &mut Queue<IoRequest>,
    ) {
        assert!(self.measures.is_empty(), "the owner drains observations before another entrance");
        match request {
            FromDomain::Complete { owner, grant, prompt, deadlines, bounds, outcome, deliver, observation, deltas } => {
                self.start(
                    env,
                    owner,
                    grant,
                    prompt,
                    deadlines,
                    bounds,
                    outcome,
                    deliver,
                    observation,
                    deltas,
                    to_domain,
                    io,
                );
            }
            FromDomain::Yield { .. } | FromDomain::Close { .. } => {}
            FromDomain::Cancel { owner } => {
                if self.cancel_replacement(owner, to_domain) {
                    return;
                }
                self.next.remove(&owner);
                let child_env = self.child_env(env);
                self.connection.down(&child_env, connection::Request::Cancel { call: owner }, &mut self.events, io);
                self.route(env.now, to_domain);
            }
        }
    }

    /// Route one io answer to the connection child.
    pub fn from_below(
        &mut self,
        env: &Env<ComponentLimits>,
        event: IoEvent,
        to_domain: &mut Queue<ToDomain>,
        io: &mut Queue<IoRequest>,
    ) {
        assert!(self.measures.is_empty(), "the owner drains observations before another entrance");
        let child_env = self.child_env(env);
        self.connection.up(&child_env, event, &mut self.events, io);
        self.route(env.now, to_domain);
    }

    /// Advance one bounded pass of deadlines and buffered connection work.
    pub fn fire(&mut self, env: &Env<ComponentLimits>, to_domain: &mut Queue<ToDomain>, io: &mut Queue<IoRequest>) {
        assert!(self.measures.is_empty(), "the owner drains observations before another entrance");
        if let Some(replacement) = self.pop_replacement() {
            self.submit(env, replacement, to_domain, io);
            return;
        }
        let child_env = self.child_env(env);
        if let Some(call) = self.next.pop_first() {
            self.connection.down(&child_env, connection::Request::Next { call }, &mut self.events, io);
        }
        self.connection.fire(&child_env, &mut self.events, io);
        self.route(env.now, to_domain);
    }

    /// The next transport or pending replacement deadline, if any.
    #[must_use]
    pub fn next_deadline(&self) -> Option<Time> {
        let mut earliest = self.connection.next_deadline();
        for (_, replacement) in &self.replacements {
            earliest = Some(match earliest {
                Some(at) => at.min(replacement.whole),
                None => replacement.whole,
            });
        }
        earliest
    }

    /// Whether buffered child work remains ready without another io answer.
    #[must_use]
    pub fn has_work(&self) -> bool {
        !self.events.is_empty()
            || !self.next.is_empty()
            || self.prepared.is_some()
            || !self.replacements.is_empty()
            || self.connection.has_work()
    }

    /// Release settled child slots at the service's reclaim point.
    pub fn reclaim(&mut self) {
        self.connection.reclaim();
    }

    /// The owner has ended its run; close every retained physical connection.
    pub fn close(&mut self, env: &Env<ComponentLimits>, to_domain: &mut Queue<ToDomain>, io: &mut Queue<IoRequest>) {
        assert!(self.measures.is_empty(), "the owner drains observations before another entrance");
        self.closing = true;
        for _ in 0..self.replacements.len() {
            let replacement = self.pop_replacement().expect("one pending replacement per pass");
            self.submit(env, replacement, to_domain, io);
        }
        let child_env = self.child_env(env);
        self.connection.down(&child_env, connection::Request::Close, &mut self.events, io);
        self.route(env.now, to_domain);
    }

    /// The owner interrupts teardown; abort every retained call and physical connection.
    pub fn abort(&mut self, env: &Env<ComponentLimits>, to_domain: &mut Queue<ToDomain>, io: &mut Queue<IoRequest>) {
        assert!(self.measures.is_empty(), "the owner drains observations before another entrance");
        self.closing = true;
        for _ in 0..self.replacements.len() {
            let (&owner, _) = self.replacements.first().expect("one pending replacement per pass");
            assert!(self.cancel_replacement(owner, to_domain), "selected pending replacement can be cancelled");
        }
        let child_env = self.child_env(env);
        self.connection.down(&child_env, connection::Request::Abort, &mut self.events, io);
        self.route(env.now, to_domain);
    }

    /// The pool reported that every call and socket has settled.
    #[must_use]
    pub const fn closed(&self) -> bool {
        self.closed
    }

    fn child_env(&self, env: &Env<ComponentLimits>) -> Env<connection::Limits> {
        Env { now: env.now, wall: env.wall, limits: self.limits.connection }
    }

    #[expect(clippy::too_many_arguments, reason = "one domain Complete")]
    fn start(
        &mut self,
        env: &Env<ComponentLimits>,
        owner: Token,
        grant: Option<GrantName>,
        prompt: llm::Prompt,
        deadlines: smith_domain::session::Deadlines,
        bounds: Receiving,
        outcome: run::outcome::OutcomeSpec,
        deliver: Option<run::outcome::ChangeSpec>,
        observation: Option<crate::Observation>,
        deltas: crate::Deltas,
        to_domain: &mut Queue<ToDomain>,
        io: &mut Queue<IoRequest>,
    ) {
        if bounds.max_completion_bytes > self.limits.receiving.max_completion_bytes
            || bounds.max_completion_blocks > self.limits.receiving.max_completion_blocks
            || bounds.decoded_call_bytes > self.limits.receiving.decoded_call_bytes
            || bounds.max_failure_bytes > self.limits.receiving.max_failure_bytes
        {
            Self::local_failure(owner, llm::Failure::ApplicationLimit, bounds.max_failure_bytes, to_domain);
            return;
        }
        if self.active.contains_key(&owner) {
            Self::refusal(
                owner,
                Error::Invalid { cause: Cause::Smith(Refusal::Owner) },
                bounds.max_failure_bytes,
                to_domain,
            );
            return;
        }
        let Some(options) = self.options.get(&prompt.endpoint.0) else {
            Self::refusal(
                owner,
                Error::Invalid { cause: Cause::Smith(Refusal::UnknownEndpoint) },
                bounds.max_failure_bytes,
                to_domain,
            );
            return;
        };
        let credential = match self.grants.credential(grant, env.now) {
            Ok(credential) => credential,
            Err(GrantError::Missing | GrantError::Lapsed) => {
                Self::local_failure(owner, llm::Failure::Unauthorized, bounds.max_failure_bytes, to_domain);
                return;
            }
            Err(GrantError::Bounds | GrantError::Stale | GrantError::Full | GrantError::Scheme) => {
                Self::refusal(
                    owner,
                    Error::Invalid { cause: Cause::Smith(Refusal::Grant) },
                    bounds.max_failure_bytes,
                    to_domain,
                );
                return;
            }
        };
        let purpose = prompt.purpose;
        let translation = crate::Limits { client: options.client, ..self.limits.translation };
        let (mut translated, context) =
            match crate::prompt::prepare_component(owner, prompt, outcome, deliver, bounds, &translation) {
                Ok(prepared) => prepared,
                Err(error) => {
                    Self::refusal(owner, error, bounds.max_failure_bytes, to_domain);
                    return;
                }
            };
        if let Err(error) = translated.output_ceiling(options.provider, translated.max_output_tokens.unwrap_or(0)) {
            Self::refusal(owner, Error::from_client(error), bounds.max_failure_bytes, to_domain);
            return;
        }
        let account = match grant {
            Some(name) => Some(name.account),
            None => None,
        };
        if let Some(event) =
            crate::guard::check(purpose, &mut translated, credential.as_ref(), options, owner, bounds.max_failure_bytes)
        {
            Self::domain_event(event, to_domain);
            return;
        }
        // Validate before copying either the observed part or inputs to a retry.
        let asks_summary = self.asks_summary(options, account, &translated);
        let reasoning_summary = if observation.is_some() || asks_summary {
            match fit_summary(&translated, credential.as_ref(), options, asks_summary) {
                Ok(keep) => keep,
                Err(error) => {
                    Self::refusal(owner, Error::from_client(error), bounds.max_failure_bytes, to_domain);
                    return;
                }
            }
        } else {
            false
        };
        if self.active.len() == self.limits.connection.calls {
            Self::refusal(owner, Error::Limit, bounds.max_failure_bytes, to_domain);
            return;
        }
        let prepared = Prepared::new(owner, translated, credential, deadlines, options, reasoning_summary);
        // At most one replacement input per logical call slot. Byte, item and
        // replay bounds are the admitted request's; the grant has its own cap.
        let asking = if reasoning_summary {
            Some(Asking { account, replacement: Box::new(prepared.without_summary()) })
        } else {
            None
        };
        let active = Active { context, provider: options.provider, observation, deltas, asking };
        self.record_or_submit(env, active, prepared, to_domain, io);
    }

    fn asks_summary(&self, options: &EndpointOptions, account: Option<u32>, prompt: &skein_llm::Prompt) -> bool {
        options.provider == skein_llm::Provider::OpenAi
            && prompt.reasoning_effort.is_some()
            && match self.summary_refusals.get(&(options.index, account)) {
                Some(models) => !models.contains_key(prompt.model.as_ref()),
                None => true,
            }
    }

    fn record_or_submit(
        &mut self,
        env: &Env<ComponentLimits>,
        active: Active,
        prepared: Prepared,
        to_domain: &mut Queue<ToDomain>,
        io: &mut Queue<IoRequest>,
    ) {
        let owner = prepared.owner;
        let observation = active.observation;
        let client = active.context.limits.client;
        let previous = self.active.insert(owner, active).ok().expect("one context per bounded call slot");
        assert!(previous.is_none(), "the owner was not already calling");
        if let Some(observation) = observation {
            let prompt = crate::capture::prompt(&prepared.prompt, observation, &client)
                .expect("the owner's cursor and translated replay were admitted");
            self.measures.push(crate::Measure::Prompt { at: env.now, owner, prompt });
            assert!(self.prepared.is_none(), "the owner releases each prompt before the next entrance");
            self.prepared = Some(prepared);
        } else {
            self.submit(env, prepared, to_domain, io);
        }
    }

    fn submit(
        &mut self,
        env: &Env<ComponentLimits>,
        prepared: Prepared,
        to_domain: &mut Queue<ToDomain>,
        io: &mut Queue<IoRequest>,
    ) {
        let owner = prepared.owner;
        let child_env = self.child_env(env);
        self.connection.down(&child_env, prepared.request(env.now), &mut self.events, io);
        self.next.insert(owner).expect("one pending demand per admitted call");
        self.route(env.now, to_domain);
    }

    fn pop_replacement(&mut self) -> Option<Prepared> {
        let (&owner, _) = self.replacements.first()?;
        Some(*self.replacements.remove(&owner).expect("the selected replacement"))
    }

    fn cancel_replacement(&mut self, owner: Token, to_domain: &mut Queue<ToDomain>) -> bool {
        if self.replacements.remove(&owner).is_none() {
            return false;
        }
        let active = self.active.remove(&owner).expect("the pending replacement still owns the call");
        self.measures.push(crate::Measure::Terminal { owner, measures: connection::Measures::none() });
        Self::domain_event(crate::cancelled(active.context), to_domain);
        true
    }

    fn summary_fallback(
        &mut self,
        now: Time,
        owner: Token,
        evidence: skein_llm::client::Evidence,
        report: &skein_llm::Report,
    ) -> bool {
        let Some(active) = self.active.get_mut(&owner) else { return false };
        if active.asking.is_none() || !skein_llm::client::is_summary_refusal(active.provider, evidence, report) {
            return false;
        }
        let Asking { account, replacement } = active.asking.take().expect("the refused call asked for summaries");
        let key = (replacement.endpoint, account);
        if !self.summary_refusals.contains_key(&key) {
            self.summary_refusals.insert(key, Map::uncapped()).expect("worker-lifetime endpoint and account tuples");
        }
        let models = self.summary_refusals.get_mut(&key).expect("the refused endpoint and account");
        if !models.contains_key(replacement.prompt.model.as_ref()) {
            models.insert(replacement.prompt.model.clone(), ()).expect("worker-lifetime refused models");
            self.measures.push(crate::Measure::SummaryUnsupported { at: now });
        }
        if self.closing {
            return false;
        }
        // The child's first terminal released its call. Resubmit on a later
        // entrance so notice handoff, the whole deadline and cancellation
        // still run before the replacement can send.
        let previous =
            self.replacements.insert(owner, replacement).ok().expect("the replacement uses the original call slot");
        assert!(previous.is_none(), "an asking call can schedule only one replacement");
        true
    }

    fn record_closed(&mut self) {
        assert!(!self.closed, "one pool close terminal");
        self.closed = true;
    }

    fn route(&mut self, now: Time, to_domain: &mut Queue<ToDomain>) {
        // One finite child entrance produced these events; routing never adds
        // child events, so draining this snapshot empties the hand-off.
        for _ in 0..self.events.len() {
            let Some(event) = self.events.pop() else {
                break;
            };
            match event {
                connection::Event::Closed => self.record_closed(),
                connection::Event::Refused { call, why } => {
                    self.next.remove(&call);
                    let active = self.active.remove(&call);
                    let maximum = match &active {
                        Some(active) => active.context.receiving.max_failure_bytes,
                        None => 0,
                    };
                    let error = match why {
                        connection::Refusal::Memory { reservation, bound } => {
                            Self::local_failure(
                                call,
                                llm::Failure::Limit { which: llm::Limit::Pool { reservation }, bound },
                                maximum,
                                to_domain,
                            );
                            continue;
                        }
                        connection::Refusal::Endpoint => {
                            Error::Invalid { cause: Cause::Smith(Refusal::UnknownEndpoint) }
                        }
                        connection::Refusal::Calls { bound: _ } => Error::Limit,
                        connection::Refusal::Closed => unreachable!("the service closes the pool after its answer"),
                        connection::Refusal::Client(error) => Error::from_client(error),
                    };
                    Self::refusal(call, error, maximum, to_domain);
                }
                connection::Event::Delta { call, delta } => {
                    self.delta(now, call, delta, to_domain);
                    self.next.insert(call).expect("one pending demand per admitted call");
                }
                connection::Event::Block { call, block: _ } => {
                    self.next.insert(call).expect("one pending demand per admitted call");
                }
                connection::Event::Completed { call, completion, measures } => {
                    self.next.remove(&call);
                    if let Some(active) = self.active.remove(&call) {
                        self.measures.push(crate::Measure::Terminal { owner: call, measures });
                        if active.observation.is_some() {
                            let completion = crate::capture::completion(&completion, &active.context.limits.client)
                                .expect("the observed client admitted its bounded blocks and replay");
                            self.measures.push(crate::Measure::Completion { at: now, owner: call, completion });
                        }
                        match crate::completion(active.context, active.provider, completion) {
                            Ok(event) => Self::domain_event(event, to_domain),
                            Err(error) => {
                                Self::refusal(call, error, self.limits.translation.client.detail_bytes, to_domain);
                            }
                        }
                    }
                }
                connection::Event::Failed { call, failure, evidence, report, detail, measures } => {
                    self.next.remove(&call);
                    if self.summary_fallback(now, call, evidence, &report) {
                        continue;
                    }
                    if let Some(active) = self.active.remove(&call) {
                        self.measures.push(crate::Measure::Terminal { owner: call, measures });
                        match crate::failed(active.context, failure, evidence, detail, report) {
                            Ok(event) => Self::domain_event(event, to_domain),
                            Err(error) => {
                                Self::refusal(call, error, self.limits.translation.client.detail_bytes, to_domain);
                            }
                        }
                    }
                }
                connection::Event::Cancelled { call, measures } => {
                    self.next.remove(&call);
                    if let Some(active) = self.active.remove(&call) {
                        self.measures.push(crate::Measure::Terminal { owner: call, measures });
                        Self::domain_event(crate::cancelled(active.context), to_domain);
                    }
                }
            }
        }
    }

    fn delta(&mut self, now: Time, call: Token, delta: skein_llm::Delta, to_domain: &mut Queue<ToDomain>) {
        match delta {
            skein_llm::Delta::Text { index, content_index: _, text } => {
                let count = u32::try_from(text.len()).expect("the client admitted a u32 text bound");
                to_domain.push(ToDomain::Text { owner: call, bytes: count });
                let live = match self.active.get(&call) {
                    Some(active) => active.deltas.text,
                    None => false,
                };
                if live {
                    self.measures.push(crate::Measure::Delta { at: now, owner: call, block: index, text });
                }
            }
            skein_llm::Delta::Reasoning { text, .. } => {
                let count = u32::try_from(text.len()).expect("the client admitted a u32 text bound");
                to_domain.push(ToDomain::Text { owner: call, bytes: count });
            }
            skein_llm::Delta::ToolStart { index, id, name } => {
                if self.input_wanted(call) {
                    self.measures.push(crate::Measure::Call { at: now, owner: call, index, id, name });
                }
            }
            skein_llm::Delta::ToolArguments { index, delta } => {
                if self.input_wanted(call) {
                    self.measures.push(crate::Measure::Arguments { at: now, owner: call, index, bytes: delta });
                }
            }
        }
    }

    fn input_wanted(&self, owner: Token) -> bool {
        match self.active.get(&owner) {
            Some(active) => active.deltas.input,
            None => false,
        }
    }

    fn domain_event(event: DomainEvent, to_domain: &mut Queue<ToDomain>) {
        match event {
            DomainEvent::Below(smith_domain::Below::Completed { owner, completion }) => {
                to_domain.push(ToDomain::Completed { owner, completion });
            }
            DomainEvent::Below(smith_domain::Below::Failed { owner, failure, evidence, detail, report }) => {
                to_domain.push(ToDomain::Failed { owner, failure, evidence, detail, report });
            }
            DomainEvent::Below(smith_domain::Below::Cancelled { owner }) => {
                to_domain.push(ToDomain::Cancelled { owner });
            }
            DomainEvent::HostReturned { .. }
            | DomainEvent::Start(_)
            | DomainEvent::Message { .. }
            | DomainEvent::PartKept { .. }
            | DomainEvent::Acknowledge { .. }
            | DomainEvent::Grant { .. }
            | DomainEvent::Renewals { .. }
            | DomainEvent::Cancel { .. }
            | DomainEvent::Disconnected { .. }
            | DomainEvent::Drain { .. }
            | DomainEvent::Delivered { .. }
            | DomainEvent::Below(
                smith_domain::Below::Classified { .. }
                | smith_domain::Below::Usage { .. }
                | smith_domain::Below::Done { .. }
                | smith_domain::Below::Read { .. }
                | smith_domain::Below::HooksProbed { .. }
                | smith_domain::Below::Checked { .. }
                | smith_domain::Below::BuiltinResult { .. }
                | smith_domain::Below::ProgramBackgroundEnded { .. }
                | smith_domain::Below::JobEnded { .. }
                | smith_domain::Below::ReadVersion { .. }
                | smith_domain::Below::Aborted { .. },
            ) => {
                unreachable!("translation returns only LLM terminals")
            }
        }
    }

    fn refusal(owner: Token, error: Error, maximum: u32, to_domain: &mut Queue<ToDomain>) {
        Self::domain_event(crate::refusal(owner, error, maximum), to_domain);
    }

    fn local_failure(owner: Token, failure: llm::Failure, maximum: u32, to_domain: &mut Queue<ToDomain>) {
        let detail: &[u8] = match &failure {
            llm::Failure::Unauthorized => b"credential unavailable",
            llm::Failure::Invalid => unreachable!("invalid local failures carry a named cause through refusal"),
            llm::Failure::ApplicationLimit => b"completion exceeds local capacity",
            llm::Failure::Limit { which: llm::Limit::Pool { .. }, .. } => b"connection pool memory limit exceeded",
            llm::Failure::Limit { .. } => b"local receiving limit exceeded",
            llm::Failure::Protocol
            | llm::Failure::Cancelled
            | llm::Failure::Overloaded
            | llm::Failure::RateLimited { .. }
            | llm::Failure::Unavailable
            | llm::Failure::TimedOut { .. }
            | llm::Failure::ContextTooLong
            | llm::Failure::SignedOut
            | llm::Failure::Program { .. }
            | llm::Failure::Untooled
            | llm::Failure::SessionGone
            | llm::Failure::Refused
            | llm::Failure::Unsupported
            | llm::Failure::Exhausted { .. } => b"local completion failed",
        };
        let length = detail.len().min(usize::try_from(maximum).expect("u32 fits usize"));
        to_domain.push(ToDomain::Failed {
            owner,
            failure,
            evidence: llm::Evidence::Unsent,
            report: llm::Report::none(),
            detail: bytes::copy_of(detail.get(..length).expect("clipped fixed local diagnostic")),
        });
    }
}

fn fit_summary(
    prompt: &skein_llm::Prompt,
    credential: Option<&Credential>,
    options: &EndpointOptions,
    asks_summary: bool,
) -> Result<bool, skein_llm::Error> {
    let measure = skein_llm::client::measure_with_summary;
    match measure(prompt, credential, &options.endpoint, &options.client, asks_summary) {
        Ok(_) => Ok(asks_summary),
        Err(skein_llm::Error::Limit { which: skein_llm::Cap::Request | skein_llm::Cap::RequestHead, .. })
            if asks_summary =>
        {
            // A local omission is not evidence that the endpoint refuses summaries.
            measure(prompt, credential, &options.endpoint, &options.client, false)?;
            Ok(false)
        }
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grants_install_only_the_schemes_the_bound_dialect_takes() {
        use skein_lib::Duration;
        use skein_llm::{Endpoint, Provider, Scheme};
        for (provider, scheme, expected) in [
            (Provider::OpenAi, Scheme::Bearer, Ok(())),
            (Provider::OpenAi, Scheme::Key, Ok(())),
            (Provider::Anthropic, Scheme::Key, Ok(())),
            (Provider::Anthropic, Scheme::Bearer, Err(GrantError::Scheme)),
        ] {
            let client = skein_llm_kit::limits();
            let stated = crate::Stated::from_tools(&crate::tests::tools(), client.input).expect("tool bounds");
            let translation = crate::fixture::small(client, stated);
            let limits = crate::fixture::component(translation, Duration::from_secs(1)).expect("component limits");
            let endpoint = match provider {
                Provider::OpenAi => Endpoint::openai(),
                Provider::Anthropic => Endpoint::anthropic(),
            };
            let endpoints = Endpoints::new(
                Box::new([crate::ConfiguredEndpoint {
                    name: llm::Endpoint(0),
                    connect: Duration::from_secs(1),
                    handshake: Duration::from_secs(1),
                    destination: connection::Endpoint {
                        limits: client,
                        credential: skein_llm::client::CredentialLimits { value: 128 },
                        address: core::net::SocketAddr::from(([127, 0, 0, 1], 443)),
                        transport: connection::Transport::Plaintext,
                        llm: endpoint,
                    },
                    oversized_reasoning: crate::OversizedReasoning::Fail,
                }]),
                1,
            )
            .expect("one endpoint");
            let mut component = Component::new(&limits, endpoints).expect("component");
            component.bindings.insert((7, 0), ()).expect("bound account");
            let name = GrantName { account: 7, generation: 1 };
            let credential = match scheme {
                Scheme::Bearer => Credential::bearer(b"fixture".as_slice().into()),
                Scheme::Key => Credential::key(b"fixture".as_slice().into()),
            };
            assert_eq!(component.grant(name, credential, Time::from_nanos(100)), expected, "{provider:?} {scheme:?}");
            match expected {
                Ok(()) => {
                    let installed = component.grants.read(name, Time::ZERO).expect("installed grant");
                    assert_eq!(installed.scheme, scheme);
                    assert_eq!(installed.value.as_ref(), b"fixture");
                    skein_llm::client::check_credential(
                        &installed,
                        &skein_llm::client::CredentialLimits { value: 128 },
                    )
                    .expect("installed credential fits its value bound");
                }
                Err(_) => assert_eq!(component.grants.read(name, Time::ZERO).err(), Some(GrantError::Missing)),
            }
        }
    }

    #[test]
    fn local_failure_diagnostics_name_the_failure_class_and_keep_the_bound() {
        for (failure, expected) in [
            (llm::Failure::ApplicationLimit, b"completion exceeds local capacity".as_slice()),
            (llm::Failure::Unauthorized, b"credential unavailable".as_slice()),
            (
                llm::Failure::Limit { which: llm::Limit::Pool { reservation: 100 }, bound: 99 },
                b"connection pool memory limit exceeded".as_slice(),
            ),
        ] {
            for maximum in [0, 5, 128] {
                let mut out = Queue::uncapped();
                Component::local_failure(Token::new(7), failure, maximum, &mut out);
                let Some(ToDomain::Failed { owner, failure: reported, evidence, detail, .. }) = out.pop() else {
                    panic!("local failure terminal");
                };
                assert_eq!(owner, Token::new(7));
                assert_eq!(reported, failure);
                assert_eq!(evidence, llm::Evidence::Unsent);
                assert_eq!(
                    detail.as_ref(),
                    &expected[..expected.len().min(usize::try_from(maximum).expect("test cap"))]
                );
                assert!(out.is_empty());
            }
        }
    }
}
