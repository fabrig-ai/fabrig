//! Durable setup needs and held manifest pages (protocol/forge/engine.md, 6).
pub(crate) mod diagnostics;
pub mod lifecycle;
pub(crate) mod making;
pub(crate) mod public;
mod routes;
pub use routes::INLINE_STYLE;
pub(crate) use routes::{MANIFEST_SCRIPT_HASH, MANIFEST_STYLE_HASH, PAGE_STYLE_HASH, busy};
mod runtime;
mod settings;
use alloc::boxed::Box;
use jig_protocol_store::Event as StoreEvent;
use lifecycle::{Kind, Purpose, Run};
pub(crate) use runtime::keep;
pub(crate) use settings::prepare;
use skein_forge_setup::{host, reconcile};
use skein_lib::{CryptoRng, Duration, Env, Map, Queue, Secret, Time, Token, Wall};
use temper_engine_domain as root;
use temper_engine_domain_forge::{ForgeFull, ForgeTable};
use temper_engine_domain_forge_setup::links::{Due, Limits as LinkLimits, Links};
use temper_protocol_records::Item;

/// Plans are staged in the protocol layer: the root names them, never their credentials.
pub(crate) struct Layer {
    component: Option<host::Host>,
    runtime: Option<runtime::Runtime>,
    pending: Option<(host::Settings, CryptoRng)>,
    waiting_for_webhooks: bool,
    pub(crate) env: Env<host::Limits>,
    pub(crate) above: Queue<host::Event>,
    pub(crate) io: Queue<skein_io::Request>,
    pub(crate) closed: bool,
    closing: bool,
    served: Map<u16, host::Forge>,
    unserved: Map<u16, &'static [u8]>,
    pub(crate) staged: Map<Token, host::Plan>,
    runs: Map<Token, Run>,
    public: Map<Token, public::Caller>,
    links: Links,
    pastes: Map<u64, u16>,
    erases: Map<Token, u16>,
    lifecycle: lifecycle::Lifecycle,
    writes: Map<Token, Write>,
    next_write: u64,
    listener: Box<[u8]>,
    value_bytes: u32,
    #[cfg(test)]
    pub(crate) answers: Queue<(Token, host::Answer)>,
    #[cfg(test)]
    membership: Queue<host::Request>,
    /// A test that plays the plans holds here every request the layer makes of them; none reaches a host, and
    /// the test answers with the host's events in `above` (temper/docs/design/testing/checks.md, 1).
    #[cfg(test)]
    pub(crate) script: Option<Queue<host::Request>>,
}
struct Write {
    forge: u16,
    purpose: Purpose,
    number: u64,
    value: Secret,
}
impl Layer {
    pub(crate) fn serves(&self, forge: u16) -> bool {
        self.served.contains_key(&forge)
    }
    pub(crate) fn git_program(&self, mode: temper_engine_domain_forge::Mode) -> Option<Box<[u8]>> {
        match &self.runtime {
            Some(runtime) => runtime.git_program(mode),
            None => None,
        }
    }
    #[cfg(test)]
    pub(crate) fn fixture_locals(&mut self, entries: &[crate::settings::Setup]) {
        for setup in entries {
            if let Some(local) = self.lifecycle.local_mut(setup.entry.forge) {
                local.path =
                    temper_forge_setup::place::Place { directory: setup.entry.directory.clone(), user: Box::new([]) }
                        .path(temper_forge_setup::place::File::AdminToken);
                local.handover = setup.handover.clone();
                if let temper_forge_setup::setup::Mode::Fake(_) = setup.entry.mode {
                    local.trigger = lifecycle::Trigger::Start;
                }
                if let temper_forge_setup::setup::Mode::Fake(fake) = &setup.entry.mode {
                    local.repositories = skein_lib::len_u64(fake.repositories.len());
                }
            }
        }
    }
    /// Keep the shell-resolved endpoint before the forge joins setup (temper/docs/design/protocol/forge/engine.md, 6).
    pub(crate) fn resolved(&mut self, endpoint: crate::ForgeRuntime) {
        if let Some(runtime) = &mut self.runtime {
            runtime.resolved(endpoint);
        }
    }
    /// The same resolved API socket and transport that the setup plans use.
    pub(crate) fn link_endpoint(
        &self,
        forge: u16,
        api: &temper_engine_domain_forge::Address,
    ) -> Option<crate::clients::fetch::Endpoint> {
        self.runtime.as_ref()?.link_endpoint(forge, api)
    }
    /// Replace a held setup entry with the shell's resolved address (temper/docs/design/protocol/setup/init.md, 6).
    pub(crate) fn replace_endpoint(&mut self, forge: u16, address: core::net::SocketAddr) {
        let Some(entry) = self.served.get_mut(&forge) else { return };
        entry.address = skein_io::Addr::Ip(address);
        let entry = entry.clone();
        if let Some((settings, _)) = &mut self.pending {
            for index in 0..settings.forges.len() {
                let configured = settings.forges.get_mut(index).expect("pending setup forge");
                if configured.number() == forge {
                    *configured = entry;
                    break;
                }
            }
        } else if self.component.is_some() {
            self.down(host::Request::Remove { forge });
            self.down(host::Request::Add(entry));
        }
    }
    #[cfg(test)]
    pub(crate) fn startup_restored(&self) -> bool {
        self.lifecycle.startup_restored()
    }
    /// Consume the listener's typed bind result before any setup plan can copy Given.
    pub(crate) fn webhooks_listening(&mut self, addr: core::net::SocketAddr) {
        if let Some((settings, _)) = &mut self.pending {
            for index in 0..settings.forges.len() {
                if let host::Kind::Forgejo(given) = &mut settings.forges.get_mut(index).expect("configured forge").kind
                    && given.listener.is_some()
                {
                    given.listener = Some(addr);
                }
            }
        }
        if let Some(runtime) = &mut self.runtime {
            runtime.listening(addr);
        }
        self.waiting_for_webhooks = false;
    }
    pub(crate) fn records_only(&self, forge: u16) -> bool {
        self.lifecycle.local(forge).is_some()
    }
    pub(crate) fn new(
        settings: host::Settings,
        limits: host::Limits,
        crypto: CryptoRng,
        life: Duration,
        value_bytes: u32,
        installations: u32,
    ) -> Self {
        let mut listener: Box<[u8]> = Box::new([]);
        let mut served = Map::with_capacity(limits.forges);
        for forge in &settings.forges {
            served.insert(forge.number(), forge.clone()).expect("configured host forges");
            if let host::Kind::GitHub(given) = &forge.kind {
                listener.clone_from(&given.url);
            }
        }
        Self {
            listener,
            component: None,
            runtime: None,
            pending: Some((settings, crypto)),
            waiting_for_webhooks: false,
            env: Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
            above: Queue::uncapped(),
            io: Queue::uncapped(),
            closed: false,
            closing: false,
            served,
            unserved: Map::with_capacity(limits.forges),
            staged: Map::with_capacity(limits.runs),
            runs: Map::with_capacity(limits.runs),
            public: Map::with_capacity(limits.runs),
            links: Links::new(&LinkLimits { forges: limits.forges, states: limits.states, life }),
            pastes: Map::with_capacity(limits.forges),
            erases: Map::with_capacity(limits.forges),
            lifecycle: lifecycle::Lifecycle::new(limits.forges, installations),
            writes: Map::with_capacity(limits.runs.checked_add(limits.forges).expect("setup writes")),
            next_write: 1,
            value_bytes,
            #[cfg(test)]
            answers: Queue::with_capacity(64),
            #[cfg(test)]
            membership: Queue::uncapped(),
            #[cfg(test)]
            script: None,
        }
    }
    pub(crate) fn down(&mut self, request: host::Request) {
        #[cfg(test)]
        match &request {
            host::Request::Add(_) | host::Request::Remove { .. } => self.membership.push(request.clone()),
            host::Request::Run { .. } | host::Request::Answer { .. } | host::Request::Close | host::Request::Abort => {}
        }
        #[cfg(test)]
        if let host::Request::Answer { run, answer } = &request {
            self.answers.push((*run, answer.clone()));
        }
        #[cfg(test)]
        if let Some(script) = &mut self.script {
            match &request {
                host::Request::Close | host::Request::Abort => self.above.push(host::Event::Closed),
                host::Request::Add(_)
                | host::Request::Remove { .. }
                | host::Request::Run { .. }
                | host::Request::Answer { .. } => {}
            }
            script.push(request);
            return;
        }
        self.component.as_mut().expect("host started after records load").down(
            &self.env,
            request,
            &mut self.above,
            &mut self.io,
        );
    }
    pub(crate) fn up(&mut self, event: skein_io::Event) {
        self.component.as_mut().expect("host owns IO").up(
            &self.env,
            crate::accounts::untag(event),
            &mut self.above,
            &mut self.io,
        );
    }
    pub(crate) fn close(&mut self) {
        if self.closing || self.closed {
            return;
        }
        self.closing = true;
        self.lifecycle.adoptions = Map::with_capacity(self.env.limits.forges);
        self.lifecycle.reconcile = Map::with_capacity(self.env.limits.forges);
        self.links.close();
        self.public = Map::with_capacity(self.env.limits.runs);
        self.staged = Map::with_capacity(self.env.limits.runs);
        if self.component.is_some() {
            self.down(host::Request::Close);
        } else {
            self.pending = None;
            self.closed = true;
        }
    }
    pub(crate) fn next_deadline(&self) -> Option<Time> {
        let host = match &self.component {
            Some(host) => host.next_deadline(),
            None => None,
        };
        skein_lib::earliest(host, self.links.next_deadline())
    }
    pub(crate) fn work_pending(&self, now: Time) -> bool {
        !self.above.is_empty() || !self.io.is_empty() || due(self.next_deadline(), now) || self.waiting_ready()
    }
    fn waiting_ready(&self) -> bool {
        self.links.ready(&self.busy_forges())
    }
    /// The forges for which `busy` holds, for the links to read.
    fn busy_forges(&self) -> Box<[u16]> {
        let mut forges = skein_lib::List::with_capacity(self.runs.len().saturating_add(self.lifecycle.deleting.len()));
        for (_, run) in &self.runs {
            if run.kind != Kind::Reachable {
                forges.push(run.forge).expect("one forge per run");
            }
        }
        for (forge, ()) in &self.lifecycle.deleting {
            forges.push(*forge).expect("one forge per removal");
        }
        forges.into_boxed()
    }
    /// The forges for which `busy_internally` holds.
    fn internal_forges(&self) -> Box<[u16]> {
        let mut forges = skein_lib::List::with_capacity(self.runs.len());
        for (_, run) in &self.runs {
            if run.kind != Kind::Reachable && self.busy_internally(run.forge) {
                forges.push(run.forge).expect("one forge per run");
            }
        }
        forges.into_boxed()
    }
    fn run_full(&self) -> Option<ForgeFull> {
        let figure = self.env.limits.runs;
        if self.runs.len() == figure { Some(ForgeFull { table: ForgeTable::SetupRuns, figure }) } else { None }
    }
    /// The forge's one run: a live run of it, or its removal (protocol/setup/owned.md, 5).
    pub(crate) fn busy(&self, forge: u16) -> bool {
        if self.lifecycle.deleting.contains_key(&forge) {
            return true;
        }
        for (_, run) in &self.runs {
            if run.forge == forge && run.kind != Kind::Reachable {
                return true;
            }
        }
        false
    }
    pub(super) fn reading(&self, forge: u16) -> bool {
        for (_, run) in &self.runs {
            if run.forge == forge && run.kind == Kind::Reachable {
                return true;
            }
        }
        false
    }
    /// Busy with the engine's own runs alone: the reconcile after a connect, at a start or on a hint.
    pub(super) fn busy_internally(&self, forge: u16) -> bool {
        if self.lifecycle.deleting.contains_key(&forge) {
            return false;
        }
        let mut any = false;
        for (_, run) in &self.runs {
            if run.forge == forge && run.kind != Kind::Reachable {
                if !run.internal {
                    return false;
                }
                any = true;
            }
        }
        any
    }
    /// A served page stays available for reload, until its own clock/count evicts it.
    pub(crate) fn page(&self, forge: u16, state: &[u8], now: Time) -> Option<&[u8]> {
        self.links.page(now, forge, state)
    }
    pub(crate) fn lifecycle_ready(&self, engine: &crate::engine::Engine) -> bool {
        !self.closing
            && self.component.is_some()
            && (self.lifecycle.ready(&self.runs, self.env.limits.runs, &engine.domain) || making::ready(engine))
    }
}
/// Stop serving a removed forge, including events already queued by its host
/// (temper/docs/design/protocol/forge/engine.md, 3).
pub(crate) fn forget(engine: &mut crate::engine::Engine, forge: u16) {
    engine.clients.link_forget(forge);
    if let Some(mut waiting) = engine.forge.github_waiting.remove(&forge) {
        for _ in 0..waiting.plans.len() {
            let plan = waiting.plans.pop().expect("waiting plan count");
            let run = match plan {
                crate::forge::github::Plan::Requested { run, .. } | crate::forge::github::Plan::Running { run, .. } => {
                    run
                }
            };
            engine.setup.public.remove(&run);
        }
    }
    let layer = &mut engine.setup;
    layer.served.remove(&forge);
    layer.unserved.remove(&forge);
    layer.lifecycle.forget(forge);
    if let Some(runtime) = &mut layer.runtime {
        runtime.forget(forge);
    }
    let mut runs = skein_lib::List::with_capacity(layer.runs.len());
    for (token, active) in &layer.runs {
        if active.forge == forge {
            runs.push(*token).expect("active runs");
        }
    }
    for run in runs.into_boxed() {
        layer.runs.remove(&run);
        layer.public.remove(&run);
    }
    let mut staged = skein_lib::List::with_capacity(layer.staged.len());
    for (token, plan) in &layer.staged {
        if self::forge(plan) == forge {
            staged.push(*token).expect("staged runs");
        }
    }
    for token in staged.into_boxed() {
        layer.staged.remove(&token);
        layer.public.remove(&token);
    }
    let mut pastes = skein_lib::List::with_capacity(layer.pastes.len());
    for (number, pending) in &layer.pastes {
        if *pending == forge {
            pastes.push(*number).expect("pending pastes");
        }
    }
    for number in pastes.into_boxed() {
        layer.pastes.remove(&number);
    }
    let mut erases = skein_lib::List::with_capacity(layer.erases.len());
    for (token, pending) in &layer.erases {
        if *pending == forge {
            erases.push(*token).expect("pending erases");
        }
    }
    for token in erases.into_boxed() {
        layer.erases.remove(&token);
    }
    let mut writes = skein_lib::List::with_capacity(layer.writes.len());
    for (token, pending) in &layer.writes {
        if pending.forge == forge {
            writes.push(*token).expect("pending writes");
        }
    }
    for token in writes.into_boxed() {
        layer.writes.remove(&token);
    }
    for run in layer.links.forget(forge) {
        layer.public.remove(&run);
    }
    if let Some((settings, _)) = &mut layer.pending {
        let mut forges = skein_lib::List::with_capacity(layer.env.limits.forges);
        for configured in core::mem::replace(&mut settings.forges, skein_lib::List::with_capacity(0)).into_boxed() {
            if configured.number() != forge {
                forges.push(configured).expect("remaining setup forges");
            }
        }
        settings.forges = forges;
    } else if layer.component.is_some() {
        layer.down(host::Request::Remove { forge });
    }
}
/// Name the forge before gating, including plans whose connected path is staged later.
fn forge(plan: &host::Plan) -> u16 {
    match plan {
        host::Plan::Manifest { forge, .. }
        | host::Plan::Convert { forge, .. }
        | host::Plan::Install { forge }
        | host::Plan::Accept { forge, .. }
        | host::Plan::Reconcile { forge, .. }
        | host::Plan::Adopt { forge, .. }
        | host::Plan::Create { forge, .. }
        | host::Plan::Copy { forge, .. }
        | host::Plan::Paste { forge, .. }
        | host::Plan::Check { forge }
        | host::Plan::TakeOver { forge, .. }
        | host::Plan::WelcomeRepository { forge, .. }
        | host::Plan::Reachable { forge, .. } => *forge,
    }
}
pub(crate) fn request(engine: &mut crate::engine::Engine, run: Token) {
    let Some(plan) = engine.setup.staged.remove(&run) else { return };
    request_plan(engine, run, plan);
}
pub(crate) fn request_plan(engine: &mut crate::engine::Engine, run: Token, plan: host::Plan) {
    let number = forge(&plan);
    if engine.domain.forge_ended(number) {
        ended(engine, run, root::SetupEnd::Stopped { forge: number, reason: Box::from(b"forge ended".as_slice()) });
    } else if engine.drain.is_some() || engine.setup.closing || engine.setup.component.is_none() {
        ended(
            engine,
            run,
            root::SetupEnd::Stopped { forge: number, reason: Box::from(b"setup host is not running".as_slice()) },
        );
    } else if let Some(waiting) = engine.forge.github_waiting.get_mut(&number) {
        waiting.plans.push(crate::forge::github::Plan::Requested { run, plan });
    } else if let Some(host) = engine.forge.unreachable(number) {
        ended(engine, run, root::SetupEnd::Stopped { forge: number, reason: crate::forge::unreachable_text(&host) });
    } else if !engine.setup.served.contains_key(&number) {
        let reason = match engine.setup.unserved.get(&number) {
            Some(reason) => *reason,
            None => b"setup host has no entry for this forge",
        };
        ended(engine, run, root::SetupEnd::Stopped { forge: number, reason: Box::from(reason) });
    } else if matches_app_plan(&plan) && lifecycle::has_app(engine, number) {
        ended(
            engine,
            run,
            root::SetupEnd::Stopped {
                forge: number,
                reason: Box::from(b"forge holds App records; Forget before making a new App".as_slice()),
            },
        );
    } else if is_install(&plan)
        && engine.setup.busy_internally(number)
        && engine.setup.links.hold_install(engine.env.now, run, number).is_ok()
    {
        // An Install's link writes nothing: it waits for the engine's own run, never a person's.
    } else if plan_busy(engine, number, &plan) {
        ended(
            engine,
            run,
            root::SetupEnd::Stopped { forge: number, reason: Box::from(b"setup host: busy".as_slice()) },
        );
    } else if let Some(full) = engine.setup.run_full() {
        let end = root::SetupEnd::Stopped { forge: number, reason: run_full_words(full.figure) };
        if !public::ended(engine, run, &end, Some(full)) {
            engine.events.push(root::Event::Setup { run, end });
        }
    } else {
        let kind = lifecycle::kind(&plan);
        engine
            .setup
            .runs
            .insert(
                run,
                Run {
                    making: None,
                    words: None,
                    first: None,
                    forge: number,
                    kind,
                    internal: false,
                    previous: engine.domain.forge_connection(number),
                },
            )
            .expect("admitted host run");
        if kind == Kind::Convert {
            lifecycle::state(engine, number, temper_engine_domain_forge::Connection::Connecting);
        }
        run_plan(engine, run, plan);
    }
}
/// Run each held Install whose forge is free, or end it busy past the state's life.
fn release(engine: &mut crate::engine::Engine) {
    let mut due = Queue::with_capacity(engine.events.room() / 4);
    let (busy, internal) = (engine.setup.busy_forges(), engine.setup.internal_forges());
    engine.setup.links.due_installs(engine.env.now, &busy, &internal, due.capacity(), &mut due);
    while let Some(next) = due.pop() {
        match next {
            Due::Install(held) => {
                engine
                    .setup
                    .staged
                    .insert(held.run, host::Plan::Install { forge: held.forge })
                    .expect("held run was staged");
                request(engine, held.run);
            }
            Due::Busy(held) => {
                let reason = Box::from(b"setup host: busy".as_slice());
                ended(engine, held.run, root::SetupEnd::Stopped { forge: held.forge, reason });
            }
            Due::Accept(_) | Due::Expired(_) => unreachable!("held Installs settle as Install or Busy"),
        }
    }
}
fn plan_busy(engine: &crate::engine::Engine, forge: u16, plan: &host::Plan) -> bool {
    if lifecycle::kind(plan) == Kind::Reachable { engine.setup.reading(forge) } else { engine.setup.busy(forge) }
}
fn is_install(plan: &host::Plan) -> bool {
    match plan {
        host::Plan::Install { .. } => true,
        host::Plan::Manifest { .. }
        | host::Plan::Convert { .. }
        | host::Plan::Accept { .. }
        | host::Plan::Reconcile { .. }
        | host::Plan::Paste { .. }
        | host::Plan::Check { .. }
        | host::Plan::TakeOver { .. }
        | host::Plan::Adopt { .. }
        | host::Plan::Create { .. }
        | host::Plan::Copy { .. }
        | host::Plan::WelcomeRepository { .. }
        | host::Plan::Reachable { .. } => false,
    }
}
fn matches_app_plan(plan: &host::Plan) -> bool {
    match plan {
        host::Plan::Manifest { .. } | host::Plan::Convert { .. } => true,
        host::Plan::Install { .. }
        | host::Plan::Accept { .. }
        | host::Plan::Reconcile { .. }
        | host::Plan::Paste { .. }
        | host::Plan::Check { .. }
        | host::Plan::TakeOver { .. }
        | host::Plan::Adopt { .. }
        | host::Plan::Create { .. }
        | host::Plan::Copy { .. }
        | host::Plan::WelcomeRepository { .. }
        | host::Plan::Reachable { .. } => false,
    }
}
pub(super) fn run_full_words(figure: u32) -> Box<[u8]> {
    let digits = skein_lib::Decimal::of(u64::from(figure));
    let parts =
        [b"temper is setting up at most ".as_slice(), digits.as_bytes(), b" forges at once: try again when one ends."];
    let mut length = 0_usize;
    for part in parts {
        length = length.checked_add(part.len()).expect("bounded setup refusal");
    }
    let mut writer = skein_lib::Writer::new(length);
    for part in parts {
        writer.put(part).expect("measured refusal");
    }
    writer.finish()
}
fn ended(engine: &mut crate::engine::Engine, run: Token, end: root::SetupEnd) {
    if public::ended(engine, run, &end, None) {
        return;
    }
    engine.events.push(root::Event::Setup { run, end });
}
fn begin(engine: &mut crate::engine::Engine) {
    if !engine.forge_records.loading()
        && !engine.setup.waiting_for_webhooks
        && engine.end.is_none()
        && engine.drain.is_none()
        && let Some((settings, crypto)) = engine.setup.pending.take()
    {
        match host::Host::new(&engine.setup.env.limits, settings, crypto) {
            Ok(host) => {
                engine.setup.component = Some(host);
                if let Some(runtime) = &mut engine.setup.runtime {
                    let initial = core::mem::replace(&mut runtime.initial, skein_lib::List::with_capacity(0));
                    engine.setup.served = Map::with_capacity(engine.setup.env.limits.forges);
                    for record in initial.into_boxed() {
                        engine.setup.down(host::Request::Remove { forge: record.number });
                        keep(engine, &record);
                    }
                }
            }
            Err(why) => {
                let mut found = jig_protocol_config::Problems::empty();
                settings::problems(why, &mut found);
                engine.end = Some(crate::End::Stopped(crate::Stop::Start(found)));
            }
        }
    }
}
pub(crate) fn advance(engine: &mut crate::engine::Engine) {
    engine.setup.env.now = engine.env.now;
    engine.setup.env.wall = engine.env.wall;
    begin(engine);
    release(engine);
    public::expire(engine);
    routes::advance(engine);
    if let Some(host) = &mut engine.setup.component
        && due(host.next_deadline(), engine.env.now)
    {
        host.fire(&engine.setup.env, &mut engine.setup.above, &mut engine.setup.io);
    }
    for _ in 0..engine.setup.above.len() {
        if engine.events.room() < engine.forge_records.bounds.installations.checked_add(4).expect("setup event room")
            || engine.notes.room() == 0
        {
            break;
        }
        let event = engine.setup.above.pop().expect("host output count");
        if (engine.setup.closing || engine.end.is_some()) && event != host::Event::Closed {
            continue;
        }
        match event {
            host::Event::Need { run, need } => {
                let Some(active) = engine.setup.runs.get(&run) else { continue };
                let forge = active.forge;
                match need {
                    host::Need::Read(item) => {
                        let value = read_item(engine, run, forge, item);
                        engine.setup.down(host::Request::Answer { run, answer: host::Answer::Read(value) });
                    }
                    host::Need::Write { item, bytes } => {
                        if item == skein_forge_setup::item::Item::Copying {
                            making::copying(engine, run);
                            continue;
                        }
                        let item = item_record(item).expect("host never writes Pasted");
                        let purpose =
                            if item == Item::WebhookSecret { Purpose::HostSecret(run) } else { Purpose::Host(run) };
                        lifecycle::keep(engine, forge, item, bytes.expose(), purpose);
                    }
                }
            }
            host::Event::Done { run, outcome } => lifecycle::done(engine, run, outcome),
            host::Event::Stop { run, failure } => lifecycle::stopped(engine, run, failure),
            host::Event::Said { run, words } => making::said(engine, run, words),
            host::Event::Closed => engine.setup.closed = true,
        }
        if engine.end.is_some() {
            break;
        }
    }
    lifecycle::advance(engine);
}
pub(crate) fn answer(engine: &mut crate::engine::Engine, event: StoreEvent) {
    if let StoreEvent::Erased { owner } = event {
        if let Some(forge) = engine.setup.erases.remove(&owner)
            && !engine.setup.closing
            && engine.drain.is_none()
            && engine.end.is_none()
        {
            lifecycle::connect(engine, forge);
        }
        return;
    }
    if let StoreEvent::Kept { owner } = event {
        let Some(write) = engine.setup.writes.remove(&owner) else { return };
        if !engine.setup.served.contains_key(&write.forge) {
            return;
        }
        engine.forge_records.rows.push(write.number, write.value, engine.setup.value_bytes);
        if !engine.setup.closing {
            lifecycle::kept(engine, write.purpose);
        }
    } else {
        lifecycle::writes_failed(engine);
        crate::stop::unavailable(engine, b"forge records");
    }
}
fn item_record(item: skein_forge_setup::item::Item) -> Option<Item> {
    use skein_forge_setup::item::Item as I;
    Some(match item {
        I::AdminToken => Item::AdminToken,
        I::ApiToken => Item::ApiToken,
        I::GitToken => Item::GitToken,
        I::User => Item::User,
        I::WebhookSecret => Item::WebhookSecret,
        I::AppMade => Item::AppMade,
        I::AppId => Item::AppId,
        I::AppSlug => Item::AppSlug,
        I::AppKey => Item::AppKey,
        I::Accepted => Item::Accepted,
        I::Pasted | I::Copying => return None,
    })
}
#[expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "failure has no credential; this is the diagnostic boundary"
)]
fn failure_text(failure: &reconcile::Failure) -> Box<[u8]> {
    alloc::format!(
        "setup {:?} {}: {:?}",
        failure.step,
        core::str::from_utf8(&failure.subject).unwrap_or("subject"),
        failure.why
    )
    .into_bytes()
    .into_boxed_slice()
}
fn due(at: Option<Time>, now: Time) -> bool {
    match at {
        Some(at) => at <= now,
        None => false,
    }
}
pub(crate) fn tag(mut request: skein_io::Request) -> skein_io::Request {
    if let skein_io::Request::Connect { owner, .. } = &mut request {
        assert!(owner.raw() < (1_u64 << 60_u32), "setup token fits prefix");
        *owner = Token::new(owner.raw() | crate::tokens::SETUP);
    }
    request
}
#[cfg(test)]
#[path = "tests/setup_scopes.rs"]
mod scopes_tests;
#[cfg(test)]
#[path = "tests/setup.rs"]
pub(crate) mod tests;

/// Every setup path, including internal follow-ups, crosses the same unresolved-host gate.
pub(crate) fn run_plan(engine: &mut crate::engine::Engine, run: Token, plan: host::Plan) {
    let number = forge(&plan);
    if engine.domain.forge_ended(number) {
        lifecycle::refused(engine, run, number, Box::from(b"forge ended".as_slice()));
    } else if let Some(waiting) = engine.forge.github_waiting.get_mut(&number) {
        waiting.plans.push(crate::forge::github::Plan::Running { run, plan });
    } else if let Some(host) = engine.forge.unreachable(number) {
        lifecycle::refused(engine, run, number, crate::forge::unreachable_text(&host));
    } else {
        engine.setup.down(host::Request::Run { run, plan });
    }
}

fn read_item(
    engine: &crate::engine::Engine,
    run: Token,
    forge: u16,
    item: skein_forge_setup::item::Item,
) -> Option<Secret> {
    if let Some(public::Caller::Connect { pasted, .. }) = engine.setup.public.get(&run) {
        match pasted {
            Some(public::Pasted::App(value)) if item == skein_forge_setup::item::Item::Pasted => {
                return Some(value.clone());
            }
            Some(public::Pasted::Admin(value)) if item == skein_forge_setup::item::Item::AdminToken => {
                return Some(value.clone());
            }
            Some(public::Pasted::Tokens(items)) => {
                if let Some(record) = item_record(item) {
                    for (code, value) in items {
                        if *code == record.code() {
                            return Some(value.clone());
                        }
                    }
                    return match engine.forge_records.rows.forge(forge) {
                        Some(rows) => match rows.get(record) {
                            Ok(value) => Some(Secret::new(Box::from(value))),
                            Err(_) => None,
                        },
                        None => None,
                    };
                }
            }
            Some(public::Pasted::App(_) | public::Pasted::Admin(_)) | None => {}
        }
        if item == skein_forge_setup::item::Item::AdminToken {
            return None; // A caller's admin read never falls back to records or adoptions.
        }
    }
    if item == skein_forge_setup::item::Item::Copying {
        return making::read(engine, run);
    }
    if item == skein_forge_setup::item::Item::Pasted {
        return None;
    }
    let item = item_record(item).expect("record item");
    let files = match engine.setup.lifecycle.adoptions.get(&forge) {
        Some(adoption) => adoption.files.as_ref(),
        None => None,
    };
    let value = match (files, item) {
        (Some(adoption), Item::AdminToken) => Some(adoption.admin_token.expose()),
        (Some(adoption), Item::WebhookSecret) => match &adoption.access.webhook_secret {
            Some(secret) => Some(secret.expose()),
            None => None,
        },
        _ => match engine.forge_records.rows.forge(forge) {
            Some(rows) => rows.get(item).ok(),
            None => None,
        },
    };
    match value {
        Some(bytes) => Some(Secret::new(Box::from(bytes))),
        None => None,
    }
}

#[cfg(test)]
#[path = "tests/forge_gone.rs"]
mod gone_tests;

pub(crate) fn set_file(layer: &mut Layer, forge: u16, file: temper_forge_setup::setup_file::SetupFile) {
    runtime::set_file(layer, forge, file);
}
