//! One root decision per input, with store terminals taken before decisions (service.md, 4).
use crate::{End, PartyOutput, route, stop, system::System};
use alloc::boxed::Box;
use jig_domain_core as core;
use jig_domain_core::engine::{self, Admit, application};
use jig_test_domain as root;
use skein_lib::{Duration, Env, Queue, Time, Wall};

#[expect(missing_debug_implementations, reason = "protocol account children hold credentials")]
pub struct Engine {
    pub(crate) domain: root::Domain,
    pub(crate) accounts: Option<crate::accounts::Accounts>,
    pub(crate) workers: Option<crate::workers::Workers>,
    pub(crate) clients: Option<crate::clients::Clients>,
    pub(crate) admission: Option<skein_lib::Token>,
    pub(crate) values: crate::values::Values,
    pub(crate) tools: crate::tools::Tools,
    pub(crate) charter_room: core::settings::charter_room::Room,
    check_restored_room: Option<()>,
    aborted: Option<()>,
    pub(crate) env: Env<root::Limits>,
    pub(crate) store: crate::store::Store,
    pub(crate) scripted_inputs: Queue<root::Event>,
    pub(crate) first_procedure: Option<jig_test_connector::Path>,
    workspace_plans: Queue<root::Event>,
    pub(crate) outputs: Queue<PartyOutput>,
    pub(crate) events: Queue<root::Event>,
    pub(crate) requests: Queue<root::Request>,
    pub(crate) systems: [System; 2],
    pub(crate) end: Option<End>,
    pub(crate) begin: bool,
    pub(crate) drain: Option<stop::Drain>,
    pub(super) blocked: bool,
    held: Queue<root::Event>,
    ready: bool,
    pub(crate) first_periods: skein_lib::List<(u32, u64)>,
    pub(crate) root_steps: u64,
}

pub(crate) struct Children {
    pub(crate) accounts: Option<crate::accounts::Accounts>,
    pub(crate) workers: Option<crate::workers::Workers>,
    pub(crate) clients: Option<crate::clients::Clients>,
}

impl Engine {
    pub(crate) fn new(
        config: root::Config,
        limits: &root::Limits,
        systems: [System; 2],
        children: Children,
        values: crate::values::Values,
        mut store: crate::store::Store,
        charter_room: jig_protocol_charter::Room,
    ) -> Self {
        let Children { accounts, workers, clients } = children;
        let mut events = Queue::uncapped();
        if accounts.is_some() || workers.is_some() {
            events.push(root::Event::Credential { number: 1, generation: 1, valid: Duration::from_nanos(u64::MAX) });
        }
        if !config.core.jobs.is_empty() {
            store.register_output();
        }
        Self {
            first_procedure: if config.first.procedures.is_empty() { None } else { Some(config.first.prefix.clone()) },
            domain: root::Domain::new(config, limits),
            accounts,
            workers,
            clients,
            admission: None,
            values,
            tools: crate::tools::Tools::new(&limits.engine),
            charter_room: charter_room.into_sizing(),
            check_restored_room: Some(()),
            aborted: None,
            env: Env { now: Time::ZERO, wall: Wall::EPOCH, limits: *limits },
            store,
            scripted_inputs: Queue::uncapped(),
            workspace_plans: Queue::uncapped(),
            outputs: Queue::uncapped(),
            events,
            requests: Queue::uncapped(),
            systems,
            end: None,
            begin: true,
            drain: None,
            blocked: false,
            held: Queue::uncapped(),
            ready: true,
            first_periods: skein_lib::List::with_capacity(limits.engine.authority.projects),
            root_steps: 0,
        }
    }
    pub const fn scripted_inputs(&mut self) -> &mut Queue<root::Event> {
        &mut self.scripted_inputs
    }
    /// Read output from the engine's live store for a scripted test.
    pub fn read_output(
        &mut self,
        owner: skein_lib::Token,
        read: jig_protocol_store::OutputRead,
        rows: u32,
        bytes: u64,
    ) {
        self.store.host.ask(jig_protocol_store::Request::Output { owner, read, rows, bytes });
    }

    pub fn take_output(&mut self) -> Option<(skein_lib::Token, jig_protocol_store::OutputAnswer)> {
        self.store.output.take()
    }

    /// Offer an application input to the ready engine on the same admission lane.
    pub fn application_in(&mut self, input: application::In) {
        self.scripted_inputs.push(root::Event::Engine(core::Event::Application(input)));
    }
    /// Announce an account event from the world at the component entrance.
    pub fn account(&mut self, event: jig_domain_accounts::Event) {
        self.events.push(root::Event::Engine(core::Event::Account(event)));
    }

    pub const fn parties_out(&mut self) -> &mut Queue<PartyOutput> {
        &mut self.outputs
    }

    /// Inject an engine command on an admitted worker channel, without a fleet placement policy.
    pub fn send_worker(&mut self, channel: skein_lib::Token, down: jig_domain_host::LinkDown) {
        self.workers.as_mut().expect("worker listener").send(
            self.env.now,
            channel,
            down,
            &self.values,
            &mut self.tools,
            &mut self.events,
        );
    }

    /// Hold workspace completions so a test can commit a wake before the next claim.
    pub fn hold_workspaces(&mut self) {
        self.domain.script_workspaces();
    }

    /// Deliver held workspace completions through the root's ordinary entrance.
    pub fn release_workspaces(&mut self) {
        while let Some(event) = self.domain.take_workspace() {
            self.workspace_plans.push(event);
        }
    }

    /// A test puts an application credential's later generation here before announcing it.
    pub fn put_application(&mut self, number: u32, generation: u64, value: skein_lib::Secret) {
        self.values.put_application(number, generation, value);
    }

    /// A test puts an account's grant here before announcing it, as the
    /// accounts component would: a key, until a key source comes (JP7).
    pub fn put_account(
        &mut self,
        account: u32,
        generation: u64,
        value: jig_protocol_accounts::table::Value,
        expires: Time,
    ) {
        self.values.accounts.granted(account, generation, value, expires).expect("a grant within the table's bounds");
    }

    fn checked_settings(&mut self, event: root::Event) -> Option<root::Event> {
        if !self.domain.ready() {
            return Some(event);
        }
        let root::Event::Engine(core::Event::Party(event)) = event else { return Some(event) };
        match self.charter_room.settings(self.domain.settings(), event) {
            Ok(event) => Some(root::Event::Engine(core::Event::Party(event))),
            Err((to, at, setting, failure)) => {
                let why = jig_domain_people::Refusal::Judged { at, setting, why: failure.words() };
                let reply = jig_domain_people::Reply::Refused(why);
                route::request(
                    self,
                    root::Request::Deliver(root::Delivery::Party(engine::party::Out::Reply { to, reply })),
                );
                None
            }
        }
    }

    pub(crate) fn step(&mut self, event: root::Event) {
        self.root_steps = self.root_steps.wrapping_add(1);
        let Some(event) = self.checked_settings(event) else { return };
        let watcher = match &mut self.clients {
            Some(clients) => clients.root_event(&event),
            None => None,
        };
        if let Err(event) = root::try_step(&mut self.domain, &self.env, event) {
            self.held.push(event);
            self.blocked = true;
        } else if watcher.is_some() {
            self.admission = watcher;
        }
    }

    #[must_use]
    pub fn next_deadline(&self) -> Option<Time> {
        if self.end.is_some() {
            let accounts = match &self.accounts {
                Some(accounts) => accounts.next_deadline(),
                None => None,
            };
            let workers = match &self.workers {
                Some(workers) => workers.host.next_deadline(),
                None => None,
            };
            let next = skein_lib::earliest(skein_lib::earliest(accounts, workers), self.store.host.next_deadline());
            return skein_lib::earliest(
                next,
                match &self.clients {
                    Some(clients) => clients.next_deadline(),
                    None => None,
                },
            );
        }
        let mut next = skein_lib::earliest(self.store.host.next_deadline(), self.values.accounts.next_expiry());
        // The engine can owe a decision before startup opens or while durability is pending.
        if self.domain.ready() && self.domain.journal_idle() {
            let deadline =
                engine::next_deadline(self.domain.engine(), self.env.now, self.env.wall, self.timer_admission());
            next = skein_lib::earliest(next, deadline);
        }
        if !self.domain.stopping() {
            for (_, deadline) in self.domain.connector_deadlines() {
                next = wall_deadline(next, deadline, &self.env);
            }
        }
        if let Some(accounts) = &self.accounts {
            next = skein_lib::earliest(next, accounts.next_deadline());
        }
        if let Some(workers) = &self.workers {
            next = skein_lib::earliest(next, workers.host.next_deadline());
        }
        if let Some(clients) = &self.clients {
            next = skein_lib::earliest(next, clients.next_deadline());
        }
        next
    }
    fn timer_admission(&self) -> Admit {
        if self.held.is_empty() { self.domain.timer_admission(&self.env.limits) } else { Admit::Finishing }
    }

    #[must_use]
    pub fn work_pending(&self, now: Time) -> bool {
        let components = self.store.work_pending(now)
            || (self.store.opened || self.end.is_some())
                && (match &self.accounts {
                    Some(accounts) => accounts.work_pending(now, self.store.host.mark_durable()),
                    None => false,
                } || match &self.workers {
                    Some(workers) => workers.host.work_pending(now),
                    None => false,
                } || match &self.clients {
                    Some(clients) => clients.work_pending(now),
                    None => false,
                });
        if self.end.is_some() || !self.store.opened || (self.begin && !self.listeners_open()) {
            return components;
        }
        let due = match self.next_deadline() {
            Some(deadline) => deadline <= now,
            None => false,
        };
        components
            || !self.store.host.above.is_empty()
            || !self.store.routed.is_empty()
            || self.begin
            || (!self.first_periods.is_empty() && self.domain.ready() && !self.blocked)
            || (self.domain.ready() && (!self.scripted_inputs.is_empty() || !self.workspace_plans.is_empty()))
            || (self.domain.ready()
                && self.drain.is_none()
                && match &self.clients {
                    Some(clients) => !clients.startup_frames.is_empty(),
                    None => false,
                })
            || ((self.event_pending() || !self.held.is_empty()) && !self.blocked)
            || (!self.held.is_empty() && self.passing())
            || self.ready
            || (due && (!self.blocked || !self.held.is_empty()))
    }
    fn event_pending(&self) -> bool {
        // Store answers take their own path; runtime inputs wait for decisions to open.
        self.domain.ready() && !self.events.is_empty()
    }
    fn passing(&self) -> bool {
        match self.events.iter().next() {
            Some(event) => root::class(event) == root::Class::Taken,
            None => false,
        }
    }

    pub(crate) fn listeners_open(&self) -> bool {
        (match &self.workers {
            Some(workers) => workers.host.opened(),
            None => true,
        }) && match &self.clients {
            Some(clients) => clients.opened(),
            None => true,
        }
    }
    pub(crate) fn abort_if_ended(&mut self) {
        match &self.end {
            Some(End::Aborted | End::Stopped(_)) => self.abort_components(),
            Some(End::Drained) | None => {}
        }
    }
    pub(crate) fn abort_components(&mut self) {
        if self.aborted.is_none() {
            self.aborted = Some(());
            self.store.close();
            if let Some(accounts) = &mut self.accounts {
                accounts.abort();
            }
            if !self.store.opened {
                self.clients = None;
            }
            if let Some(clients) = &mut self.clients {
                clients.down(jig_protocol_engine_clients::Event::Abort);
            }
            if let Some(workers) = &mut self.workers {
                if !self.store.opened {
                    for _ in 0..workers.host.io.len() {
                        let _unstarted = workers.host.io.pop();
                    }
                }
                workers.abort(self.env.now, &mut self.tools, &mut self.events);
            }
        }
    }
}

fn wall_deadline(next: Option<Time>, deadline: Option<Wall>, env: &Env<root::Limits>) -> Option<Time> {
    let Some(deadline) = deadline else {
        return next;
    };
    let span = Duration::from_nanos(deadline.as_nanos().saturating_sub(env.wall.as_nanos()));
    let time = env.now.saturating_add(span);
    Some(match next {
        Some(previous) => time.min(previous),
        None => time,
    })
}

pub fn iterate(engine: &mut Engine, now: Time, wall: Wall) {
    engine.env.now = now;
    engine.env.wall = wall;
    engine.store.host.clock(now, wall);
    engine.store.iterate();
    crate::store::answer(engine);
    if !engine.store.opened && engine.end.is_none() {
        return;
    }
    if let Some(accounts) = &mut engine.accounts {
        crate::accounts::iterate(accounts, now, wall, &mut engine.values, &mut engine.events, &mut engine.store);
    }
    if let Some(workers) = &mut engine.workers {
        workers.iterate(now, &mut engine.tools, &mut engine.events);
    }
    let starting = engine.begin || !engine.domain.ready();
    if let Some(clients) = &mut engine.clients {
        clients.starting = if starting { Some(()) } else { None };
        clients.iterate(
            now,
            wall,
            &mut engine.events,
            &engine.env.limits.connector,
            engine.env.limits.engine.documents.rows,
            &mut engine.accounts,
        );
    }
    clients_pass(engine);
    stop::advance(engine);
    if engine.end.is_some() {
        engine.abort_if_ended();
        return;
    }
    if let Some(clients) = &mut engine.clients {
        clients.startup_inputs(!starting && engine.drain.is_none(), &mut engine.events);
    }
    if engine.begin && !engine.listeners_open() {
        return;
    }
    if engine.begin {
        engine.begin = false;
        engine.step(root::Event::StartBegin { pending: engine.store.pending });
    } else if !engine.blocked && !engine.held.is_empty() {
        // A refused retry remains ahead of every younger held event.
        let mut younger = ::core::mem::replace(&mut engine.held, Queue::uncapped());
        let event = younger.pop().expect("oldest held component input");
        engine.step(event);
        for _ in 0..younger.len() {
            engine.held.push(younger.pop().expect("younger held component input"));
        }
    } else if !engine.blocked && engine.domain.ready() && !engine.first_periods.is_empty() {
        let last = engine.first_periods.len().checked_sub(1).expect("configured first period");
        let (project, budget) = *engine.first_periods.get(last).expect("configured first period");
        engine.first_periods.truncate(last);
        engine.step(root::Event::Engine(core::Event::Application(application::In::Period {
            project,
            period: 1,
            budget,
            next: None,
        })));
    } else if engine.held.is_empty() && !engine.blocked && engine.event_pending() {
        let event = engine.events.pop().expect("pending runtime input");
        engine.step(event);
    } else if engine.domain.ready()
        && let Some(event) = engine.scripted_inputs.pop()
    {
        engine.root_steps = engine.root_steps.wrapping_add(1);
        if let Some(event) = engine.checked_settings(event)
            && let Err(event) = root::try_step(&mut engine.domain, &engine.env, event)
        {
            engine.outputs.push(PartyOutput::Busy(Box::new(event)));
        }
    } else if engine.domain.ready()
        && let Some(event) = engine.workspace_plans.pop()
    {
        engine.step(event);
    } else if engine.domain.ready() && (!engine.blocked || !engine.held.is_empty()) {
        fire(engine);
    }
    pass(engine);
    release(engine);
    clients_pass(engine);
}

/// Completions pass held work in arrival order, up to the next new event.
fn pass(engine: &mut Engine) {
    if engine.held.is_empty() {
        return;
    }
    for _ in 0..engine.events.len() {
        if !engine.passing() {
            break;
        }
        let event = engine.events.pop().expect("passing component input");
        engine.step(event);
    }
}

fn clients_pass(engine: &mut Engine) {
    if let Some(clients) = &mut engine.clients {
        clients.advance(
            &mut engine.events,
            &engine.env.limits.connector,
            engine.env.limits.engine.documents.rows,
            &mut engine.accounts,
        );
        if engine.end.is_none() {
            clients.secrets_step(&mut engine.store);
        }
        clients.advance(
            &mut engine.events,
            &engine.env.limits.connector,
            engine.env.limits.engine.documents.rows,
            &mut engine.accounts,
        );
    }
}

fn release(engine: &mut Engine) {
    engine.ready = true;
    let mut empty = 0_u32;
    for _ in 0..engine.env.limits.routes {
        if engine.end.is_some() {
            break;
        }
        root::release(&mut engine.domain, &engine.env, &mut engine.requests);
        if engine.domain.start_phase() != Some(core::start::Phase::LoadCore)
            && (engine.domain.start_phase().is_some() || engine.domain.ready())
            && engine.check_restored_room.take().is_some()
            && let Err(failure) = engine.charter_room.current(engine.domain.settings())
        {
            engine.end = Some(End::Stopped(crate::Stop::StartCore {
                phase: Some(core::start::Phase::LoadCore),
                failure: failure.restore_failure(),
            }));
            break;
        }
        if !engine.first_periods.is_empty() && engine.domain.restored_deployment() {
            engine.first_periods.truncate(0);
        }
        if !engine.requests.is_empty() {
            engine.root_steps = engine.root_steps.wrapping_add(1);
        }
        if !engine.requests.is_empty() || engine.domain.quiescent() {
            engine.blocked = false;
        }
        if engine.requests.is_empty() {
            empty = empty.checked_add(1).expect("two empty passes");
        } else {
            empty = 0;
        }
        for _ in 0..engine.requests.len() {
            let request = engine.requests.pop().expect("bounded root output");
            route::request(engine, request);
            if engine.end.is_some() {
                break;
            }
        }
        if empty == 2 {
            engine.ready = false;
            break;
        }
    }
    if let Some(watcher) = engine.admission.take()
        && let Some(clients) = &mut engine.clients
    {
        clients.down(jig_protocol_engine_clients::Event::Admitted { watcher });
    }
    engine.domain.reclaim();
    stop::advance(engine);
}

fn fire(engine: &mut Engine) {
    let due = engine::due(engine.domain.engine(), engine.env.now, engine.env.wall, engine.timer_admission());
    // The root fires Advance only from release, after earlier outputs drain.
    if let Some(timer) = due
        && timer != core::Timer::Advance
    {
        engine.step(root::Event::Timer(timer));
        return;
    }
    if engine.domain.stopping() {
        return;
    }
    for (number, deadline) in engine.domain.connector_deadlines() {
        if let Some(deadline) = deadline
            && deadline <= engine.env.wall
        {
            engine.step(root::Event::ConnectorTimer { number });
            return;
        }
    }
}
