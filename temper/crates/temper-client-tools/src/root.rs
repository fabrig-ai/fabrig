//! The tools' shared client and exhaustive owner routing (client/ctl/README.md, 4).
pub(crate) mod call_style;
use crate::jig::{self, runner};
use alloc::{boxed::Box, collections::BTreeMap};
pub use call_style::CallStyle;
use call_style::{DIRECTORY_PREFIX, tool_number};
use jig_client::{Client, Told};
use skein_lib::{Env, List, Queue, Time};
use temper_client_domain_forge::owner::Owner;
use temper_client_protocol_wire::waits;
use temper_client_tools_attention::amend;
use temper_client_tools_forge::Context;
pub(crate) use temper_client_tools_forge::DIAGNOSTIC_PREFIX;
pub use temper_client_tools_forge::{Limits, RUNNER};
#[derive(Debug)]
pub struct Root {
    client: Client,
    unlinked: bool,
    runner: runner::Runner,
    style: CallStyle,
    adopter: crate::forge::Adopter,
    maker: crate::making::Maker,
    forges: crate::forges::Forges,
    changes: crate::change::Changes,
    documents: crate::documents::Documents,
    files: crate::chat_files::Files,
    accepts: crate::change::accept::Accepts,
    landings: crate::landing::Landings,
    devices: crate::push::Devices,
    attention: crate::attention::Attention,
    decisions: crate::decided::Decisions,
    dials: crate::dial::Dials,
    findings: crate::finding::Findings,
    follows: crate::follow::Follows,
    tiers: crate::tier::Tiers,
    ways: crate::way::Ways,
    next: Option<u32>,
    recovery: crate::recovery::Recovery,
    deadline: Option<Time>,
    patience: BTreeMap<u32, (u32, Time)>,
    retries: BTreeMap<jig_client::Key, jig_client::Retry>,
}
#[derive(Debug)]
pub enum Event {
    Client {
        event: jig_client::Event,
    },
    Call {
        number: u32,
        call: jig::call::Call,
        json: bool,
        value: Option<skein_lib::Secret>,
    },
    /// The host has read all of this message's file arguments in argv order.
    MessageFiles {
        number: u32,
        call: jig::call::Call,
        json: bool,
        files: Box<[Box<[u8]>]>,
    },
}
#[derive(Debug)]
pub enum Request {
    Client {
        request: jig_client::Request,
    },
    /// What the unlinked client asks, which its host carries (jig's client/domain/client/vocabulary.md, 1.4).
    Unlinked {
        request: jig_client::UnlinkedRequest,
    },
    Ready,
    Record {
        number: u32,
        record: skein_lib::Secret,
    },
    Kept {
        line: Box<[u8]>,
    },
    WaitingForWays {
        until: Time,
        line: Box<[u8]>,
    },
    Progress {
        line: Box<[u8]>,
    },
    Printed {
        number: u32,
        printed: jig::Printed,
    },
    Fact {
        fact: temper_client_domain_forge::owner::Fact,
    },
}
impl Root {
    /// # Errors
    /// Refuses client limits that cannot be represented.
    pub fn new(limits: &Limits, seed: u64) -> Result<Self, jig_client::Unusable> {
        Self::with_call_style(limits, seed, CallStyle::Shell)
    }
    /// # Errors
    /// Refuses client limits that cannot be represented.
    pub fn with_call_style(limits: &Limits, seed: u64, style: CallStyle) -> Result<Self, jig_client::Unusable> {
        Ok(Self::with_client(Client::new(&limits.domain.client, seed)?, seed, false, limits.tools.rows, style))
    }
    /// # Errors
    /// Refuses client limits that cannot be represented.
    pub fn unlinked(limits: &Limits, seed: u64) -> Result<Self, jig_client::Unusable> {
        Self::unlinked_with_call_style(limits, seed, CallStyle::Shell)
    }
    /// # Errors
    /// Refuses client limits that cannot be represented.
    pub fn unlinked_with_call_style(
        limits: &Limits,
        seed: u64,
        style: CallStyle,
    ) -> Result<Self, jig_client::Unusable> {
        Ok(Self::with_client(Client::unlinked(&limits.domain.client, seed)?, seed, true, limits.tools.rows, style))
    }
    fn with_client(client: Client, seed: u64, unlinked: bool, rows: u32, style: CallStyle) -> Self {
        let mut runner = runner::Runner::new(RUNNER.asker(), crate::key::TOOLS, seed);
        runner.parts(style.parts());
        let mut root = Self {
            client,
            unlinked,
            runner,
            style,
            adopter: crate::forge::Adopter::new(),
            maker: crate::making::Maker::new(),
            forges: crate::forges::Forges::new(),
            changes: crate::change::Changes::new(),
            documents: crate::documents::Documents::new(),
            files: crate::chat_files::Files::new(rows),
            accepts: crate::change::accept::Accepts::new(),
            landings: crate::landing::Landings::new(),
            devices: crate::push::Devices::new(),
            attention: crate::attention::Attention::new(rows),
            decisions: crate::decided::Decisions::new(rows, seed),
            dials: crate::dial::Dials::new(rows),
            findings: crate::finding::Findings::new(),
            follows: crate::follow::Follows::new(),
            tiers: crate::tier::Tiers::new(),
            ways: crate::way::Ways::new(rows),
            next: Some(1),
            recovery: crate::recovery::Recovery::new(),
            deadline: None,
            patience: BTreeMap::new(),
            retries: BTreeMap::new(),
        };
        root.changed();
        root
    }
    fn changed(&mut self) {
        // Every mutating entry point settles this snapshot after draining and
        // reclaiming. Between inputs the absolute deadlines cannot change.
        self.deadline = deadline(self);
    }
    #[must_use]
    pub fn client(&self) -> &Client {
        &self.client
    }
    /// The latest call's act, or the kept act it joined, last answered for retry
    /// (client/ctl/results.md, 3). An in-flight retry keeps that last answer.
    #[must_use]
    pub fn last_retry(&self) -> Option<jig_client::Retry> {
        let (prefix, _) = self.patience.last_key_value()?;
        for (key, why) in &self.retries {
            if key.number >> 32u32 == u64::from(*prefix) {
                return Some(*why);
            }
            for (local, kept) in &self.recovery.joined {
                if kept == key && local.number >> 32u32 == u64::from(*prefix) {
                    return Some(*why);
                }
            }
        }
        None
    }
    /// A change's supplemental read is outstanding, including retry after a
    /// restart. A condition wait's host keeps its link deadline while this holds.
    #[must_use]
    pub fn change_read_pending(&self) -> bool {
        self.changes.reading()
    }
    /// A playground start is now waiting on its row rather than its kept key.
    #[must_use]
    pub fn playground_read_pending(&self) -> bool {
        self.forges.playground_read_pending()
    }
    #[must_use]
    pub fn kept(&self) -> u32 {
        self.runner.kept(&self.client)
    }
    #[must_use]
    pub fn replayed(&self) -> bool {
        match crate::forge::me(&self.client) {
            Some(me) => self.recovery.replayed(&self.client, me.party.number),
            None => false,
        }
    }
    #[must_use]
    pub fn unanswered(&self) -> Box<[u8]> {
        match runner::acts::me(&self.runner, &self.client) {
            Some(me) => self.recovery.unanswered(&self.client, me.party.number),
            None => Box::default(),
        }
    }
    /// Used only by the direct, human-facing CLI activity JSON command.
    pub fn show_activity_thinking(&mut self) {
        self.runner.show_activity_thinking();
    }
    pub fn kept_json(&mut self, json: bool) {
        self.runner.kept_json(json);
        self.adopter.kept_json(json);
        self.accepts.json = json;
        self.maker.kept_json(json);
        self.findings.json = json;
        self.follows.kept_json(json);
        self.tiers.json = json;
        self.ways.json = json;
        self.forges.kept_json(json);
        self.devices.kept_json(json);
        self.changed();
    }
}
#[expect(clippy::too_many_lines, reason = "routing keeps the bounded ctl call admissions together")]
pub fn step(root: &mut Root, env: &Env<Limits>, event: Event, out: &mut Queue<Request>) {
    let mut client = Queue::uncapped();
    let mut child = Queue::uncapped();
    match event {
        Event::Client { event } => {
            if let jig_client::Event::Start { .. } | jig_client::Event::StartUnlinked { .. } = &event {
                root.runner.start(&mut child);
            }
            if let jig_client::Event::Start { kept } = &event {
                root.recovery.load(kept, &link_limits(env));
            }
            if let jig_client::Event::StartUnlinked { kept } = &event {
                root.recovery.load_rows(kept);
            }
            step_client(root, env, event, &mut client);
        }
        Event::Call { number, call, .. } if call.tool == jig::rows::UPGRADE_SETTINGS_AT => {
            let printed = match jig::call::value(&call, 0) {
                Some(jig::call::Value::Text(bytes)) => jig::settings_file::upgrade(bytes, &env.limits.tools),
                _ => jig::render::failure(b"settings file: FILE: input not loaded", false, 1),
            };
            out.push(Request::Printed { number, printed });
        }
        event @ (Event::Call { .. } | Event::MessageFiles { .. }) => {
            let (number, call, json, value, files) = match event {
                Event::Call { number, call, json, value } => (number, call, json, value, None),
                Event::MessageFiles { number, call, json, files } => (number, call, json, None, Some(files)),
                Event::Client { .. } => unreachable!("call events"),
            };
            let active = root
                .runner
                .calls()
                .checked_add(root.findings.calls())
                .expect("bounded calls")
                .checked_add(root.maker.calls())
                .expect("bounded calls")
                .checked_add(root.adopter.calls())
                .expect("bounded calls")
                .checked_add(root.forges.calls())
                .expect("bounded calls")
                .checked_add(root.follows.calls())
                .expect("bounded calls")
                .checked_add(root.landings.calls())
                .expect("bounded calls")
                .checked_add(root.changes.calls())
                .expect("bounded calls");
            let active = active
                .saturating_add(root.devices.calls())
                .saturating_add(root.attention.calls())
                .saturating_add(root.decisions.calls())
                .saturating_add(root.dials.calls())
                .saturating_add(root.tiers.calls())
                .saturating_add(root.accepts.calls())
                .saturating_add(root.ways.calls())
                .saturating_add(root.documents.calls())
                .saturating_add(root.files.calls());
            if active >= usize::try_from(env.limits.tools.rows).expect("rows fit") {
                let mut printed = jig::render::failure(b"call limit", json, 1);
                if call.tool == jig::rows::EXPORT_AT {
                    printed.file = jig::FileEnd::Remove;
                }
                out.push(Request::Printed { number, printed });
            } else if let Some(call_number) = root.next {
                root.next = call_number.checked_add(1);
                root.patience
                    .insert(call_number, (number, env.now.saturating_add(crate::limits::call_deadline(&call))));
                let table = crate::table::TOOLS;
                let name = table.get(usize::from(call.tool)).expect("parsed tool").name;
                let called = runner::Called { number, call_number, call, json, value };
                let parts = root.style.parts();
                let context = parts.forge_context();
                if called.call.tool == crate::table::TASK_FILE_AT
                    || crate::chat_files::paths(&called.call).is_some()
                    || files.is_some()
                {
                    crate::chat_files::call(&mut root.files, env, called, files, &mut child);
                } else if crate::push::owns(&called.call) {
                    crate::push::call(&mut root.devices, &root.client, env, called, &mut child);
                } else if crate::attention::owns(name) {
                    crate::attention::call(
                        &mut root.attention,
                        crate::forge::me(&root.client),
                        env.limits.domain.forge,
                        &env.limits.tools,
                        table,
                        called,
                        &mut child,
                    );
                } else if crate::decided::owns(name) {
                    crate::decided::call(
                        &mut root.decisions,
                        crate::forge::me(&root.client),
                        env.limits.domain.forge,
                        &env.limits.tools,
                        table,
                        called,
                        &mut child,
                    );
                } else if crate::dial::owns(name) {
                    crate::dial::call(
                        &mut root.dials,
                        crate::forge::me(&root.client),
                        &env.limits.tools,
                        table,
                        called,
                        &mut child,
                    );
                } else if crate::finding::owns(&called.call) {
                    crate::finding::call(&mut root.findings, &root.client, env, called, &mut child);
                } else if crate::making::owns(name) {
                    crate::making::call(&mut root.maker, &root.client, env, called, &mut child, &context);
                } else if crate::tier::owns(&called.call) {
                    crate::tier::call(&mut root.tiers, &root.client, env, called, &mut child);
                } else if crate::follow::owns(&called.call) {
                    crate::follow::call(&mut root.follows, &root.client, env, called, &mut child);
                } else if crate::documents::owns(&called.call) {
                    crate::documents::call(&mut root.documents, env, called, &mut child);
                } else if crate::landing::owns(&called.call) {
                    crate::landing::call(&mut root.landings, &root.client, env, called, &mut child);
                } else if crate::way::owns(&called.call) {
                    crate::way::call(
                        &mut root.ways,
                        &mut root.runner,
                        &root.client,
                        env,
                        called,
                        &mut child,
                        root.style.parts(),
                    );
                } else if crate::change::accept::owns(&called.call) {
                    crate::change::accept::call(&mut root.accepts, &root.client, env, called, &mut child);
                } else if crate::change::owns(&called.call) {
                    crate::change::call(&mut root.changes, &root.client, env, called, &mut child);
                } else if crate::forges::owns(name) {
                    crate::forges::call(&mut root.forges, &root.client, env, called, &mut child, parts, &context);
                } else if name == crate::adopt::ROW.name {
                    crate::forge::call(&mut root.adopter, &root.client, &env.limits, called, &mut child);
                } else {
                    runner::call(&mut root.runner, &root.client, &tools_env(env), called, &mut child);
                }
            } else {
                let mut printed = jig::render::failure(b"call number exhausted", json, 1);
                if call.tool == jig::rows::EXPORT_AT {
                    printed.file = jig::FileEnd::Remove;
                }
                out.push(Request::Printed { number, printed });
            }
        }
    }
    drain(root, env, &mut client, &mut child, out);
    root.client.reclaim();
    root.changed();
}
enum ClientOutput {
    Linked(jig_client::Request),
    Unlinked(jig_client::UnlinkedRequest),
}
fn step_client(root: &mut Root, env: &Env<Limits>, event: jig_client::Event, out: &mut Queue<ClientOutput>) {
    if root.unlinked {
        let mut requests = Queue::uncapped();
        root.client.step_unlinked(env.now, env.wall, event, &mut requests);
        while let Some(request) = requests.pop() {
            out.push(ClientOutput::Unlinked(request));
        }
    } else {
        let mut requests = Queue::uncapped();
        root.client.step(env.now, env.wall, event, &mut requests);
        while let Some(request) = requests.pop() {
            out.push(ClientOutput::Linked(request));
        }
    }
}
fn tools_env(env: &Env<Limits>) -> Env<jig::Limits> {
    env.with(env.limits.tools)
}
fn drain(
    root: &mut Root,
    env: &Env<Limits>,
    client: &mut Queue<ClientOutput>,
    child: &mut Queue<runner::Out>,
    out: &mut Queue<Request>,
) {
    // Settle admitted calls: owner fan-out is bounded by their retained state;
    // subsequent engine, storage and timer answers arrive in later inputs.
    while !client.is_empty() || !child.is_empty() {
        let client_outputs_dispatched = client.is_empty();
        if !client_outputs_dispatched {
            let request = client.pop().expect("client output pending");
            match request {
                ClientOutput::Linked(request) => match request {
                    jig_client::Request::Told { told } => route(root, env, told, child, out),
                    // M4's Authorize place answers it
                    jig_client::Request::Approval(_) | jig_client::Request::Authorized(_) => {}
                    request @ (jig_client::Request::AskedLink(_)
                    | jig_client::Request::Exchange { .. }
                    | jig_client::Request::OpenStream { .. }
                    | jig_client::Request::CloseStream
                    | jig_client::Request::Save { .. }
                    | jig_client::Request::Erase { .. }
                    | jig_client::Request::ServiceCredential { .. }) => {
                        root.recovery.output(&request, &link_limits(env));
                        out.push(Request::Client { request });
                    }
                },
                ClientOutput::Unlinked(request) => match request {
                    jig_client::UnlinkedRequest::Told { told } => route(root, env, told, child, out),
                    jig_client::UnlinkedRequest::ApprovalAct(_)
                    | jig_client::UnlinkedRequest::AskedLink(_)
                    | jig_client::UnlinkedRequest::Approval(_)
                    | jig_client::UnlinkedRequest::Authorized(_) => {}
                    request @ (jig_client::UnlinkedRequest::Down { .. } | jig_client::UnlinkedRequest::SignOut) => {
                        root.recovery.output_unlinked(&request);
                        out.push(Request::Unlinked { request });
                    }
                },
            }
        } else if let Some(request) = child.pop() {
            // All client outputs, including a retired request's erase, have
            // been taken. A follow-on ask may now reuse its engine name.
            root.client.reclaim();
            match request {
                runner::Out::Client { event } => {
                    if let jig_client::Event::Send { key, name: Some(name), request } = &event
                        && let Some(me) = crate::forge::me(&root.client)
                        && let Some(kept) = root.recovery.same(*name, request, me.party.number, &root.client)
                    {
                        root.recovery.joined.insert(*key, kept);
                        if let Some(pending) = root.client.pending(kept)
                            && let jig_client::Progress::Retrying { why: jig_client::Retry::Full { .. } } =
                                pending.progress
                        {
                            route(root, env, Told::Pending { key: kept }, child, out);
                        }
                    } else {
                        step_client(root, env, event, client);
                    }
                }
                runner::Out::Record { number, record } => out.push(Request::Record { number, record }),
                runner::Out::Ready => out.push(Request::Ready),
                runner::Out::Kept { line } => out.push(Request::Kept { line }),
                runner::Out::WaitingForWays { call_number, until, line } => {
                    if let Some((_, deadline)) = root.patience.get_mut(&call_number) {
                        *deadline = until.saturating_add(crate::limits::DEADLINE);
                    }
                    out.push(Request::WaitingForWays { until, line });
                }
                runner::Out::Progress { line } => out.push(Request::Progress { line }),
                runner::Out::Printed { number, mut printed } => {
                    root.files.finish(number, &mut printed);
                    let mut finished = List::with_capacity(env.limits.tools.rows);
                    for (prefix, (call, _)) in &root.patience {
                        if *call == number {
                            finished.push(*prefix).expect("bounded calls");
                        }
                    }
                    for prefix in &finished {
                        root.patience.remove(prefix);
                    }
                    out.push(Request::Printed { number, printed });
                }
                runner::Out::DraftAmendment { called, task } => {
                    let prepared = match runner::acts::me(&root.runner, &root.client) {
                        Some(me) => amend::prepare(&called.call, &task, me, &env.limits.tools, root.style.parts()),
                        None => Err(runner::acts::Failed::Fixed(b"signed out")),
                    };
                    runner::acts::prepared(&mut root.runner, &root.client, &tools_env(env), *called, prepared, child);
                }
            }
        }
    }
    assert!(client.is_empty() && child.is_empty(), "client and child hand-offs settled");
}
fn past_patience(root: &Root, env: &Env<Limits>, key: jig_client::Key, room_at: skein_lib::Wall) -> bool {
    let prefix = u32::try_from(key.number >> 32u32).expect("call prefix");
    let Some((_, until)) = root.patience.get(&prefix) else { return false };
    room_at.as_nanos().saturating_sub(env.wall.as_nanos()) > until.as_nanos().saturating_sub(env.now.as_nanos())
}
fn route(root: &mut Root, env: &Env<Limits>, told: Told, child: &mut Queue<runner::Out>, out: &mut Queue<Request>) {
    if let Told::Pending { key } = &told
        && let Some(pending) = root.client.pending(*key)
        && let jig_client::Progress::Retrying { why } = pending.progress
    {
        root.retries.insert(*key, why);
    }
    if let Told::Answered { key, .. } = &told {
        root.retries.remove(key);
    }
    if let Told::Pending { key } = &told
        && let Some(pending) = root.client.pending(*key)
        && let jig_client::Progress::Retrying { why: jig_client::Retry::Full { held, room_at } } = pending.progress
    {
        let own = past_patience(root, env, *key, room_at);
        let mut refused = List::with_capacity(env.limits.tools.rows);
        for (local, kept) in &root.recovery.joined {
            if kept == key && past_patience(root, env, *local, room_at) {
                refused.push(*local).expect("bounded calls");
            }
        }
        for local in &refused {
            root.recovery.joined.remove(local);
            route_owner(
                root,
                env,
                Told::Answered { key: *local, outcome: jig_client::Outcome::Full { held, room_at } },
                child,
                out,
            );
        }
        if own {
            // End only this call. The engine key stays in the small store,
            // with its recovery bookkeeping, for another call once room returns.
            route_owner(
                root,
                env,
                Told::Answered { key: *key, outcome: jig_client::Outcome::Full { held, room_at } },
                child,
                out,
            );
            return;
        }
    }
    if let Told::Kept { key, .. } = &told {
        jig::key::reserve(&mut root.next, *key);
        root.recovery.kept(*key);
    }
    if let Told::Answered { key, outcome } = &told {
        root.recovery.answered(*key);
        let mut joined = List::with_capacity(env.limits.tools.rows);
        for (local, kept) in &root.recovery.joined {
            if kept == key {
                joined.push(*local).expect("bounded calls");
            }
        }
        if !joined.is_empty() {
            // Clear the restored owners' bookkeeping without printing a second answer.
            let mut discard = Queue::uncapped();
            route_owner(root, env, told.clone(), &mut discard, out);
            for key in &joined {
                root.recovery.joined.remove(key);
                route_owner(root, env, Told::Answered { key: *key, outcome: outcome.clone() }, child, out);
            }
            return;
        }
    }
    route_owner(root, env, told, child, out);
}
fn link_limits(env: &Env<Limits>) -> jig_client_protocol_link::Limits {
    jig_client_protocol_link::Limits::new(env.limits.domain.client.domain, env.limits.domain.client.exchanges)
        .expect("checked client limits")
}
fn route_owner(
    root: &mut Root,
    env: &Env<Limits>,
    told: Told,
    child: &mut Queue<runner::Out>,
    out: &mut Queue<Request>,
) {
    let asker = match &told {
        Told::Link { .. } | Told::Dropped { .. } => RUNNER.asker(),
        Told::Kept { key, .. } | Told::Pending { key } | Told::Answered { key, .. } => key.asker,
        Told::Changed { handle } | Told::Text { handle } | Told::Ended { handle, .. } | Told::Page { handle, .. } => {
            handle.asker
        }
    };
    let me_changed = match &told {
        Told::Changed { handle } => handle.asker == RUNNER.asker() && handle.number == 0,
        Told::Link { .. }
        | Told::Pending { .. }
        | Told::Answered { .. }
        | Told::Kept { .. }
        | Told::Dropped { .. }
        | Told::Text { .. }
        | Told::Ended { .. }
        | Told::Page { .. } => false,
    };
    match Owner::of(asker) {
        Some(Owner::Runner) => runner::told(&mut root.runner, &root.client, &tools_env(env), told, child),
        Some(Owner::Forge) => {
            match &told {
                Told::Kept { key, request } => runner::told(
                    &mut root.runner,
                    &root.client,
                    &tools_env(env),
                    Told::Kept { key: *key, request: request.clone() },
                    child,
                ),
                Told::Answered { key, .. } => root.runner.forget_kept(*key),
                Told::Link { .. }
                | Told::Pending { .. }
                | Told::Dropped { .. }
                | Told::Changed { .. }
                | Told::Text { .. }
                | Told::Ended { .. }
                | Told::Page { .. } => {}
            }
            crate::way::told(&mut root.ways, &root.client, env, &told, child, root.style.parts());
            if let Told::Page { handle, page } = &told {
                crate::way::page(&mut root.ways, &root.client, env, *handle, page, child, root.style.parts());
            }
            crate::push::told(&mut root.devices, &root.client, env, &told, child);
            crate::attention::told(
                &mut root.attention,
                &root.client,
                env.limits.domain.forge,
                &env.limits.tools,
                root.style.parts(),
                &told,
                child,
            );
            crate::decided::told(
                &mut root.decisions,
                &root.client,
                &env.limits.domain,
                &env.limits.tools,
                root.style.parts(),
                &told,
                child,
            );
            crate::dial::told(
                &mut root.dials,
                &root.client,
                env.limits.domain.forge,
                &env.limits.tools,
                root.style.parts(),
                &told,
                child,
            );
            let parts = root.style.parts();
            let context = parts.forge_context();
            crate::finding::told(&mut root.findings, &root.client, env, &told, child);
            crate::making::told(&mut root.maker, &root.client, env, &told, child, parts, &context);
            crate::tier::told(&mut root.tiers, env, &told, child);
            crate::follow::told(&mut root.follows, &root.client, env, &told, child);
            crate::landing::told(&mut root.landings, &root.client, env, &told, child, root.style.parts());
            crate::documents::told(&mut root.documents, &root.client, env, &told, child, root.style.parts());
            if let Some(words) = crate::chat_files::told(&mut root.files, &root.client, env, &told, child) {
                runner::call(&mut root.runner, &root.client, &tools_env(env), words, child);
            }
            crate::change::told(&mut root.changes, &root.client, env, &told, child, root.style.parts());
            crate::forges::told(&mut root.forges, &root.client, env, &told, child, parts, &context, &SHELL_PARTS);
            crate::change::accept::told(&mut root.accepts, &root.client, env, &told, child);
            crate::forge::told(&mut root.adopter, &env.limits, told, child, parts, &context);
        }
        Some(Owner::Pages) | None => {
            out.push(Request::Fact { fact: temper_client_domain_forge::owner::Fact::UnknownAsker });
        }
    }
    if me_changed {
        me_ready(root, env, child);
    }
}

fn me_ready(root: &mut Root, env: &Env<Limits>, child: &mut Queue<runner::Out>) {
    let parts = root.style.parts();
    let context = parts.forge_context();
    crate::way::ready(&mut root.ways, &mut root.runner, &root.client, env, child, root.style.parts());
    crate::push::ready(&mut root.devices, &root.client, env, child);
    let me = crate::forge::me(&root.client);
    let table = crate::table::TOOLS;
    crate::attention::ready(&mut root.attention, me, env.limits.domain.forge, table, child);
    crate::decided::ready(&mut root.decisions, me, env.limits.domain.forge, table, child);
    crate::dial::ready(&mut root.dials, me, child);
    crate::finding::ready(&mut root.findings, &root.client, env, child);
    crate::change::accept::ready(&mut root.accepts, &root.client, env, child);
    crate::making::ready(&mut root.maker, &root.client, env, child, &context);
    crate::tier::ready(&mut root.tiers, &root.client, env, child);
    crate::follow::ready(&mut root.follows, &root.client, env, child);
    crate::landing::ready(&mut root.landings, &root.client, env, child);
    crate::change::ready(&mut root.changes, &root.client, env, child);
    crate::forge::ready(&mut root.adopter, &root.client, &env.limits, child);
    crate::forges::ready(&mut root.forges, &root.client, env, child, parts, &context);
}
pub fn fire(root: &mut Root, env: &Env<Limits>, out: &mut Queue<Request>) {
    let mut client = Queue::uncapped();
    let mut child = Queue::uncapped();
    if root.unlinked {
        let mut requests = Queue::uncapped();
        root.client.fire_unlinked(env.now, env.wall, &mut requests);
        while let Some(request) = requests.pop() {
            client.push(ClientOutput::Unlinked(request));
        }
    } else {
        let mut requests = Queue::uncapped();
        root.client.fire(env.now, env.wall, &mut requests);
        while let Some(request) = requests.pop() {
            client.push(ClientOutput::Linked(request));
        }
    }
    drain(root, env, &mut client, &mut child, out);
    crate::way::fire(&mut root.ways, &root.client, env, &mut child);
    jig::wait::fire(&mut root.runner, &root.client, &tools_env(env), &mut child);
    crate::making::fire(&mut root.maker, &root.client, env, &mut child);
    crate::change::fire(&mut root.changes, env, &mut child, root.style.parts());
    crate::landing::fire(&mut root.landings, env, &mut child);
    root.files.fire(env.now, &mut child);
    let parts = root.style.parts();
    crate::forges::fire(&mut root.forges, &root.client, env, &mut child, parts, &parts.forge_context());
    drain(root, env, &mut client, &mut child, out);
    root.client.reclaim();
    root.changed();
}
/// Settle once after routing the iteration (jig/docs/design/client/domain/root.md, 3).
pub fn settle(root: &mut Root, env: &Env<Limits>, out: &mut Queue<Request>) {
    let mut requests = Queue::uncapped();
    root.client.settle(env.now, env.wall, &mut requests);
    let mut client = Queue::uncapped();
    while let Some(request) = requests.pop() {
        client.push(ClientOutput::Linked(request));
    }
    let mut child = Queue::uncapped();
    drain(root, env, &mut client, &mut child, out);
    root.changed();
}
#[must_use]
pub fn next_deadline(root: &Root) -> Option<Time> {
    root.deadline
}
fn deadline(root: &Root) -> Option<Time> {
    root.client
        .next_deadline()
        .into_iter()
        .chain(jig::wait::next_deadline(&root.runner))
        .chain(root.forges.next_deadline())
        .chain(root.maker.next_deadline())
        .chain(root.changes.next_deadline())
        .chain(root.landings.next_deadline())
        .chain(root.files.next_deadline())
        .chain(root.ways.next_deadline())
        .min()
}

#[cfg(test)]
#[path = "tests/root.rs"]
mod tests;

/// Forge parts use the domain's shared words and whole resource paths.
#[derive(Debug)]
pub struct Parts {
    style: CallStyle,
}
pub static SHELL_PARTS: Parts = Parts { style: CallStyle::Shell };
pub static MCP_PARTS: Parts = Parts { style: CallStyle::Mcp };
impl CallStyle {
    fn parts(self) -> &'static Parts {
        match self {
            Self::Shell => &SHELL_PARTS,
            Self::Mcp => &MCP_PARTS,
        }
    }
}
impl Parts {
    pub(crate) fn forge_context(&self) -> Context {
        Context { tools: crate::table::TOOLS, mcp: self.is_mcp() }
    }
    pub(crate) fn is_mcp(&self) -> bool {
        match self.style {
            CallStyle::Shell => false,
            CallStyle::Mcp => true,
        }
    }
}

impl jig::render::Parts for Parts {
    fn inbox_watch(&self) -> Option<jig_client::Watchable> {
        Some(crate::attention::offers_watch())
    }
    fn inbox_delivery(&self, record: &jig_client::Family, inbox: &mut runner::inbox::Inbox) -> bool {
        crate::inbox::delivery(record, inbox)
    }
    fn inbox_need_parts(&self) -> Option<List<jig_client::contract::PartAsk>> {
        Some(temper_client_domain_forge::parts::need_asks())
    }
    fn card_about(&self, row: &jig_client::contract::InboxEntry) -> Option<(u64, u64)> {
        let card = temper_client_domain_forge::parts::need(row)?.card?;
        Some((card.asker, card.question))
    }
    fn inbox_offers_text(&self, inbox: &runner::inbox::Inbox, out: &mut jig::render::Text) {
        crate::inbox::offers_text(
            inbox,
            self,
            tool_number(crate::change::accept::ROW.name),
            tool_number(crate::attention::OFFERS.name),
            out,
        );
    }
    fn inbox_offers_json(&self, inbox: &runner::inbox::Inbox, out: &mut skein_json::writer::Encoder) {
        crate::inbox::offers_json(inbox, out);
    }
    fn task_details_read(&self, project: u32, task: u64) -> Option<jig_client::Readable> {
        Some(crate::copy::read(project, task))
    }
    fn task_details_has_copy(&self, page: &jig_client::Readout) -> Option<bool> {
        crate::copy::present(page)
    }
    fn recorded_copy_chat(&self, task: &jig_client::contract::Task) -> bool {
        crate::copy::recorded_chat(task)
    }
    fn copy_person_delegate(&self, delegate: &jig_client::contract::LiveDelegate) -> bool {
        temper_client_domain_forge::parts::copy_person_delegate(delegate)
    }
    fn task_details_watch(&self, task: u64) -> Option<jig_client::Watchable> {
        Some(crate::copy::watch(task))
    }
    fn task_details_offered(&self, record: &jig_client::Family) -> bool {
        crate::copy::offered(record)
    }
    fn task_details_text(&self, details: jig::render::TaskDetails<'_>, out: &mut jig::render::Text) {
        crate::copy::text(details, out);
    }
    fn task_details_json(&self, details: jig::render::TaskDetails<'_>, out: &mut skein_json::writer::Encoder) {
        crate::copy::json(details, out);
    }
    fn opening_read(&self, call: &jig::call::Call) -> Option<jig_client::Readable> {
        if call.tool == crate::status::AT { Some(crate::status::read()) } else { None }
    }
    fn extra_read(&self, reading: &runner::reads::Reading) -> Option<(u32, jig_client::Readable)> {
        match crate::settings::inventory_next(reading) {
            Some(read) => Some(read),
            None => crate::milestone::next(reading),
        }
    }
    fn extra_watch(&self, reading: &runner::reads::Reading) -> Option<(u32, jig_client::Watchable)> {
        crate::goal::next(reading)
    }
    fn print_read(
        &self,
        reading: &runner::reads::Reading,
        me: Option<&jig_client::contract::Me>,
        client: &Client,
        handle: jig_client::Handle,
        limits: &jig::Limits,
    ) -> Option<jig::Printed> {
        if reading.called.call.tool == jig::rows::MILESTONE_LIST_AT
            || reading.called.call.tool == jig::rows::MILESTONE_SHOW_AT
        {
            Some(crate::milestone::print(reading, me, client, handle, limits, self))
        } else if reading.called.call.tool == jig::rows::GOAL_SHOW_AT {
            Some(crate::goal::print(reading, me, client, handle, limits, self))
        } else if reading.called.call.tool == crate::charter::CHARTER_COPY_AT {
            Some(crate::charter::print(reading, client, handle, limits))
        } else if reading.called.call.tool == crate::status::AT {
            Some(crate::status::print(reading, client, handle, limits, self))
        } else {
            None
        }
    }

    fn file_setting(&self, call: &jig::call::Call) -> Option<jig::names::Kind> {
        (call.tool == crate::charter::CHARTER_COPY_AT).then_some(jig::names::Kind::Charter)
    }
    fn prepare_setting(&self, call: &mut jig::call::Call, me: Option<&jig_client::contract::Me>) -> bool {
        crate::settings::resolve_project(call, me)
    }
    fn setting_selector(&self, call: &jig::call::Call) -> Option<jig_client::contract::Setting> {
        crate::settings::selector(call)
    }
    fn setting_name_kind(&self, call: &jig::call::Call) -> Option<jig::names::Kind> {
        crate::settings::name_kind(call)
    }
    fn application_read(&self, query: runner::application::Query) -> jig_client::Readable {
        crate::settings::read(query)
    }
    fn application_answer(
        &self,
        query: runner::application::Query,
        page: &jig_client::Readout,
    ) -> Option<runner::application::Answer> {
        crate::settings::decode(query, page)
    }
    fn setting_name(&self, setting: jig_client::contract::Setting, out: &mut jig::render::Text) -> bool {
        crate::settings::name(setting, out)
    }
    fn setting_value(&self, kind: u32, bytes: &[u8], out: &mut skein_json::writer::Encoder) -> bool {
        crate::settings::render(kind, bytes, out)
    }
    fn setting_notice_text(
        &self,
        setting: jig_client::contract::Setting,
        me: Option<&jig_client::contract::Me>,
        page: &jig_client::Readout,
        out: &mut jig::render::Text,
    ) {
        crate::settings::notice_text(setting, me, page, out);
    }
    fn setting_details_text(&self, kind: u32, page: &jig_client::Readout, out: &mut jig::render::Text) {
        crate::settings::details_text(kind, page, out);
    }
    fn setting_details_json(&self, kind: u32, page: &jig_client::Readout, out: &mut skein_json::writer::Encoder) {
        crate::settings::details_json(kind, page, out);
    }
    fn diagnostic_prefix(&self) -> &'static [u8] {
        DIAGNOSTIC_PREFIX
    }
    fn command_prefix(&self) -> &'static [u8] {
        DIRECTORY_PREFIX
    }
    fn host_tool(&self, name: &[u8]) -> Option<u8> {
        call_style::find_tool(name)
    }
    fn print_call(&self, call: &jig::call::Call, shell_prefix: &[u8], shell: jig::render::ShellCall<'_>) -> Box<[u8]> {
        call_style::print(self.style, call, shell_prefix, shell)
    }
    fn project_charter_directory(&self) -> &'static [u8] {
        b".temper/charters/"
    }
    fn failures_recovery(&self) -> &'static [u8] {
        b"the engine's log names each failure (temper help hold), then "
    }
    fn phrasebook(&self, text: u32) -> skein_ui::phrases::Phrasebook {
        temper_client_domain_forge::words::phrasebook(text)
    }
    fn role_words(
        &self,
        text: jig_client::contract::Text,
        ways: &[jig::call::Value],
        may_set: &[jig::call::Value],
        may_tighten: &[jig::call::Value],
        hears: &[jig::call::Value],
        words_limit: u32,
    ) -> Result<(jig_client::contract::Text, Box<[u8]>), runner::acts::Failed> {
        crate::role_grant::words(text, ways, may_set, may_tighten, hears, words_limit)
    }
    fn release_again_refusal(&self, task: &jig_client::contract::Task) -> Option<&'static [u8]> {
        if task.chip.executor
            == (jig_client::contract::ChipExecutor::Procedure {
                connector: temper_client_protocol_wire::FORGE,
                kind: 2,
            })
        {
            Some(b"task release: a change has no run of its own to repeat: release its hold, and it decides afresh")
        } else {
            None
        }
    }
    fn wait_step(&self, code: u32) -> Option<&'static [u8]> {
        waits::step_name(code)
    }
    fn wait_thing(&self, code: u32) -> Option<(&'static [u8], &'static [u8])> {
        let name = waits::thing_name(code)?;
        Some((name, if code == waits::THING_PULL { b" #" } else { b" " }))
    }
    fn wait_thing_is_wall(&self, code: u32) -> bool {
        waits::thing_is_wall(code)
    }
    fn wait_thing_number(&self, code: u32, number: u64, out: &mut jig::render::Text) -> bool {
        let Some(head) = waits::thing_head(code, number) else { return false };
        out.put(&head);
        true
    }
    fn wait_thing_suffix(&self, code: u32) -> &'static [u8] {
        waits::thing_suffix(code)
    }
    fn task_next(&self, task: &jig_client::contract::Task, out: &mut jig::render::Text) {
        if let jig_client::contract::TaskContractDocument::Change { connector, kind: 1, .. } = task.result_contract
            && connector == temper_client_protocol_wire::FORGE
        {
            out.put(b"next: ");
            out.put(&crate::change::show_call(task.chip.task, None, self));
            out.put(b"\n");
        }
    }
    fn owner_part(&self, part: &jig_client::contract::Part, out: &mut jig::render::Text) {
        crate::forge::part(part, out);
    }
    fn part(&self, part: &jig_client::contract::ApplicationPart, out: &mut jig::render::Text) {
        crate::forge::result_part(part, out);
    }
    fn change_kind(&self, connector: u16, kind: u16, out: &mut jig::render::Text) {
        crate::forge::change_kind(connector, kind, out);
    }
    fn change(
        &self,
        kind: u16,
        part: &jig_client::contract::Part,
        words: &jig_client::contract::DocumentText,
        out: &mut jig::render::Text,
    ) {
        crate::forge::change(kind, part, words, out);
    }
}

#[cfg(test)]
#[path = "tests/fixtures/root_acts.rs"]
pub(crate) mod act_fixture;

impl Root {
    #[must_use]
    pub fn file_end(&self, number: u32) -> jig::FileEnd {
        runner::file_end(&self.runner, number)
    }
    pub fn recorded(
        &mut self,
        env: &Env<Limits>,
        number: u32,
        result: Result<(), Box<[u8]>>,
        out: &mut Queue<Request>,
    ) {
        let mut client = Queue::uncapped();
        let mut child = Queue::uncapped();
        runner::recorded(&mut self.runner, &self.client, &tools_env(env), number, result, &mut child);
        drain(self, env, &mut client, &mut child, out);
        self.client.reclaim();
        self.changed();
    }
}
