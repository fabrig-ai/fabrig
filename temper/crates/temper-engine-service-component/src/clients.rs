//! The clients child and secret-free root handoffs (client/README.md, 2 and client/engine.md; jig's
//! protocol/service.md, 3).
//! Local links stay apart from printed links (client/tui/directory.md, 1).
use crate::settings::Seeds;
use alloc::boxed::Box;
use jig_domain_core as core;
use jig_domain_core::people;
use jig_protocol_config::{self as config, Path, Problems, What};
use jig_protocol_engine_clients as kit;
pub use jig_protocol_engine_clients::LINK_SECRET_BYTES;
use jig_protocol_engine_clients_http as http;
use skein_io as io;
use skein_lib::{Env, List, Map, Queue, Time, Token, Wall};
use temper_engine_domain as root;

/// The URL a printed link's secret opens, as serve prints it, with no line feed (protocol/setup/box-supervision.md, 1).
#[must_use]
pub fn first_link_url(
    address: ::core::net::SocketAddr,
    public: Option<&crate::startup::application::Origin>,
    secret: &skein_lib::Secret,
) -> Box<[u8]> {
    printed::link_public(address, public, secret)
}
#[cfg(test)]
mod admission_tests;
pub mod bundle;
pub mod fetch;
pub mod forge_sign_in;
mod github;
pub mod google;
pub(crate) mod person_link;
#[cfg(test)]
mod playground_tests;
pub(crate) mod policy;
pub(crate) mod printed;
mod provider;
pub(crate) mod push;
/// Simultaneous push sends reserved by the composing process.
pub use push::PUSHES_IN_FLIGHT;
pub use temper_engine_service_vocabulary::clients::*;
pub(crate) const PLAYGROUND_STARTS: u32 = 8;

/// Facts about the clients socket after its bind completes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoundClients {
    pub address: ::core::net::SocketAddr,
    pub public_origin: bool,
    pub local_sign_in: bool,
}

#[expect(missing_debug_implementations, reason = "clients hold pending OAuth secrets")]
#[expect(
    clippy::struct_excessive_bools,
    reason = "sign-in settings, printed-link use, and its pending document mark are independent of client lifecycle"
)]
pub struct Clients {
    local_sign_in: bool,
    /// Bound address awaiting the system's note routing.
    pub(crate) listening: Option<::core::net::SocketAddr>,
    pub(crate) address: io::Addr,
    public: Option<crate::startup::application::Origin>,
    directories: config::Directories,
    component: kit::Component,
    initial: Option<kit::Settings>,
    provider_documents: Option<provider::Documents>,
    provider_replies: Map<Token, provider::Reply>,
    next_provider: u64,
    provider_changes: Queue<(skein_lib::ReplyTo, kit::ProviderClientChange)>,
    server: crate::server::Server,
    mount: http::Mount,
    mount_env: Env<http::Limits>,
    mount_out: Queue<http::Request>,
    server_out: Queue<crate::server::Routed>,
    waiting: Map<Token, (skein_http::server::Call, Option<::core::net::IpAddr>)>,
    replies: Map<Token, bundle::Reply>,
    forge_pages: Map<Token, github::Reply>,
    person_links: person_link::Links,
    pub(crate) google: Option<google::Google>,
    pub(crate) pushes: push::Runner,
    google_replies: Map<Token, google::Reply>,
    pub(crate) github_calls: Queue<(Token, skein_http::server::Call)>,
    pub(crate) query_bytes: u32,
    send: u32,
    pub(super) bundle: Option<bundle::Bundle>,
    // Set from the trusted bundle once; runtime forge metas do not change the declaration.
    handed_preview: bool,
    pub(crate) forge_sign_in: forge_sign_in::Entries,
    pending_forge_metas: Option<Box<[u8]>>,
    component_closed: bool,
    stopping: Option<()>,

    secret: Option<skein_lib::Secret>,
    local_secret: Option<skein_lib::Secret>,
    linked: bool,
    linked_changed: bool,
    pub(crate) env: Env<kit::Limits>,
    out: Queue<kit::Request>,
    pub(crate) io: Queue<io::Request>,
    pub(crate) links: Queue<Box<[u8]>>,
    pub(crate) notes: Queue<crate::Note>,
    pub(crate) local_links: Queue<Box<[u8]>>,
    pub(crate) secrets: Queue<kit::SecretsRequest>,
    pub(crate) closed: bool,
    pending: bool,
    server_queued: bool,
    pub(crate) starting: Option<()>,
    pub(crate) early: Queue<root::Event>,
    // Bounded by the clients component's watch admission; only frame watches wait here.
    pub(crate) held_me: Queue<root::PartyInput>,
    endings: kit::host::Endings,
    bridge: kit::host::Bridge,
    #[cfg(test)]
    pub(crate) secret_terminals: Option<Queue<kit::SecretOwner>>,
    // The read view for this clients pass (temper/docs/design/protocol/setup/playground.md).
    pub(crate) deployment: crate::family::Deployment,
    pub(crate) program_environment: Box<[u8]>,
    pub(crate) playground: Option<temper_engine_domain_forge::Playground>,
    playground_starts: Map<Token, root::Event>,
    playground_reads: Queue<crate::HandoverRead>,
    playground_ready: Queue<root::Event>,
    pub(crate) playground_preparing: bool,
    next_playground: u64,
    playground_carries: Queue<kit::SecretsRequest>,
}
impl Clients {
    /// The printed link signed a person in since start (client/forge/records.md).
    pub(crate) const fn linked(&self) -> bool {
        self.linked
    }

    pub(crate) fn take_linked_changed(&mut self) -> bool {
        ::core::mem::replace(&mut self.linked_changed, false)
    }

    pub(crate) fn playground_admitted(&mut self) {
        if self.playground_starts.is_empty() && self.playground_ready.is_empty() {
            self.playground_preparing = false;
        }
    }
    pub(crate) fn playground_read(&mut self) -> Option<crate::HandoverRead> {
        self.playground_reads.pop()
    }
    pub(crate) fn owns_playground_read(&self, run: Token) -> bool {
        self.playground_starts.contains_key(&run)
    }

    /// The service reads the file at each start and carries its bytes as a
    /// pasted LLM key's (protocol/setup/playground.md). The shell's private read removes
    /// one final LF, as it does for a handover.
    pub(crate) fn playground_read_answer(
        &mut self,
        run: Token,
        answer: Result<Option<skein_lib::Secret>, crate::HandoverUnread>,
    ) {
        let value = match answer {
            Ok(Some(value)) if !value.expose().is_empty() && value.expose().len() <= 4096 => Some(value),
            Ok(Some(_) | None) | Err(_) => None,
        };
        if let Some(value) = value {
            if let Some(root::Event::Party(root::PartyInput::Application { carried, .. })) =
                self.playground_starts.get_mut(&run)
            {
                *carried = Some(core::Carried { number: 0, digest: skein_lib::sha256::digest(value.expose()) });
            }
            self.playground_carries.push(kit::SecretsRequest::Carry {
                exchange: run,
                value,
                kind: kit::CarriedKind::Key,
            });
        } else {
            self.playground_carried(run, None);
        }
    }
    fn playground_carried(&mut self, run: Token, number: Option<u64>) {
        let Some(mut event) = self.playground_starts.remove(&run) else { return };
        if let root::Event::Party(root::PartyInput::Application { carried, .. }) = &mut event {
            match number {
                Some(number) => {
                    carried.as_mut().expect("carried demo digest").number = number;
                }
                None => *carried = None,
            }
        }
        self.playground_ready.push(event);
    }

    #[expect(clippy::too_many_lines, reason = "startup constructs bounded queues beside the client component")]
    #[expect(
        clippy::too_many_arguments,
        reason = "the owned machine supplies the printed link's person beside existing startup inputs"
    )]
    pub fn new(
        directories: &config::Directories,
        config: &config::Engine,
        clients: &crate::startup::application::Clients,
        seeds: &Seeds,
        limits: &crate::limits::Limits,
        sign_in: Option<&crate::settings::SignIn>,
        _machine: Option<&temper_forge_setup::machine::OwnedMachine>,
        files: &[(Box<[u8]>, skein_lib::Secret)],
    ) -> Result<Self, Problems> {
        if !crate::server::valid(&crate::limits::server(&config.limits)) {
            return Err(config::clients::invalid(What::Bound));
        }
        let config::Address::Addr(listener) = &clients.listener else {
            return Err(config::clients::invalid(What::Form));
        };
        let link_provider = config::clients::link_provider(config);
        let link = if config.clients.link {
            let provider = match sign_in {
                Some(sign_in) => sign_in.provider,
                None => link_provider.ok_or(config::clients::invalid(What::Refers))?,
            };
            let owner = config::clients::link_owner(config, provider).ok_or(config::clients::invalid(What::Refers))?;
            Some(people::Identity {
                key: owner.identity.clone(),
                login: match sign_in {
                    Some(sign_in) => google::member_login(sign_in, &owner.identity.subject)
                        .ok_or(config::clients::invalid(What::Refers))?,
                    None => match owner.identity.subject.strip_suffix(b"@localhost") {
                        Some(login) if config.clients.provider.is_some() && skein_forge_setup::given::login(login) => {
                            Box::from(login)
                        }
                        Some(_) | None => Box::from(b"owner".as_slice()),
                    },
                },
                name: match sign_in {
                    Some(sign_in) => google::member_login(sign_in, &owner.identity.subject)
                        .ok_or(config::clients::invalid(What::Refers))?,
                    None => Box::from(b"Owner".as_slice()),
                },
            })
        } else {
            None
        };
        let application = application(
            config,
            link,
            kit::host::served(kit::Served {
                family: Some(temper_client_protocol_wire::number(temper_client_protocol_wire::Owner::Forge)),
                version: temper_client_protocol_wire::CLIENT_VERSION,
                layout: temper_client_protocol_wire::CLIENT_LAYOUT,
            }),
        );
        // The provider owns its signer; construct the initial settings twice without cloning it.
        let settings = || -> Result<kit::Settings, Problems> {
            let provider = match &config.clients.provider {
                Some(provider) => match config::clients::provider_issuer(
                    provider,
                    files,
                    provider::urls(clients, *listener)?,
                    &config.limits.clients,
                ) {
                    Ok(issuer) => Some(issuer),
                    Err(problem) => return Err(provider::problem(problem)),
                },
                None => None,
            };
            Ok(kit::Settings {
                private: temper_engine_smith::private(),
                first_link: seeds.first_link,
                link_secret: seeds.link_secret.clone(),
                local_secret: seeds.local_secret.clone(),
                provider,
                addresses: match &config.clients.provider {
                    Some(provider) => provider.addresses.clone(),
                    None => Box::new([]),
                },
                ..config::clients::settings(config, &application, seeds.crypto.clone(), seeds.seed)
            })
        };
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: config.limits.clients };
        let mut out = Queue::uncapped();
        let initial = settings()?;
        let provider_documents = match &initial.provider {
            Some(issuer) => Some(provider::Documents { discovery: issuer.discovery(), keys: issuer.key_set() }),
            None => None,
        };
        if config.limits.clients.public.on() {
            for kind in &initial.public {
                if kind.bound > config.limits.clients.public.answer_bytes {
                    let mut problems = Problems::empty();
                    problems
                        .push(Path::root().member(b"clients").member(b"public").member(b"answer_bytes"), What::Bound);
                    return Err(problems);
                }
            }
        }
        let component = kit::Component::new(initial, &env, &mut out).or(Err(config::clients::invalid(What::Bound)))?;
        Ok(Self {
            local_sign_in: application.link.is_some(),
            listening: None,
            address: *listener,
            public: clients.public.clone(),
            directories: directories.clone(),
            component,
            initial: Some(settings()?),
            provider_documents,
            provider_replies: Map::with_capacity(crate::limits::server(&config.limits).connections),
            next_provider: 1,
            provider_changes: Queue::uncapped(),
            server: crate::server::Server::new(*listener, &crate::limits::server(&config.limits)),
            mount: http::Mount::new(
                http::Settings {
                    max_age: config.limits.clients.public.max_age,
                    ..http_settings(clients.public.as_ref())
                },
                &config.limits.clients_http,
            ),
            mount_env: Env { now: Time::ZERO, wall: Wall::EPOCH, limits: config.limits.clients_http },
            mount_out: Queue::uncapped(),
            server_out: Queue::uncapped(),
            waiting: Map::with_capacity(crate::limits::server(&config.limits).connections),
            replies: Map::with_capacity(crate::limits::server(&config.limits).connections),
            google: None,
            pushes: push::Runner::new(),
            google_replies: Map::with_capacity(crate::limits::server(&config.limits).connections),
            forge_pages: Map::with_capacity(crate::limits::server(&config.limits).connections),
            person_links: person_link::Links::new(limits, seeds),
            github_calls: Queue::with_capacity(crate::limits::server(&config.limits).connections),
            query_bytes: 2048,
            send: crate::limits::server(&config.limits).http.send,
            bundle: None,
            handed_preview: false,
            forge_sign_in: forge_sign_in::Entries::new(&[], &[], None, None, 0),
            pending_forge_metas: None,
            component_closed: false,
            stopping: None,

            secret: None,
            local_secret: None,
            linked: false,
            linked_changed: false,
            env,
            out,
            io: Queue::uncapped(),
            links: Queue::uncapped(),
            notes: Queue::uncapped(),
            local_links: Queue::uncapped(),
            secrets: Queue::uncapped(),
            closed: false,
            pending: true,
            server_queued: false,
            starting: Some(()),
            early: Queue::uncapped(),
            held_me: Queue::uncapped(),
            endings: kit::host::Endings::new(limits.root.journal.commits),
            bridge: kit::host::Bridge::new(Token::new(crate::tokens::CLIENTS).tag()),
            #[cfg(test)]
            secret_terminals: None,
            deployment: crate::family::Deployment { welcome: false, owned: false, program_login: None, push: None },
            program_environment: Box::new([]),
            playground: None,
            playground_starts: Map::with_capacity(PLAYGROUND_STARTS),
            playground_reads: Queue::with_capacity(PLAYGROUND_STARTS),
            playground_ready: Queue::with_capacity(PLAYGROUND_STARTS),
            playground_preparing: false,
            next_playground: 1,
            playground_carries: Queue::with_capacity(PLAYGROUND_STARTS),
        })
    }
    /// Hold the bundle the binary read at start.
    pub(crate) fn adopt_bundle(&mut self, bundle: bundle::Bundle) {
        self.handed_preview = bundle.declares_handed_preview();
        self.bundle = Some(bundle);
    }
    fn print_link(&mut self) {
        if let Some(listener) = self.server.listening()
            && let Some(secret) = self.secret.take()
        {
            self.links.push(printed::link_public(listener, self.public.as_ref(), &secret));
        }
        if let Some(listener) = self.server.listening()
            && let Some(secret) = self.local_secret.take()
        {
            self.local_links.push(printed::link_public(listener, self.public.as_ref(), &secret));
        }
    }
    #[must_use]
    pub fn next_deadline(&self) -> Option<Time> {
        skein_lib::earliest(
            skein_lib::earliest(
                skein_lib::earliest(self.pushes.next_deadline(), self.person_links.deadline()),
                skein_lib::earliest(self.component.next_deadline(), self.server.next_deadline()),
            ),
            match &self.google {
                Some(google) => google.next_deadline(),
                None => None,
            },
        )
    }
    #[must_use]
    pub fn work_pending(&self, now: Time) -> bool {
        self.work_pending_with_secrets(now, true)
    }
    // The service holds secret work until its startup mark is durable;
    // listener and transport work can run before that mark.
    pub(crate) fn work_pending_with_secrets(&self, now: Time, secrets_ready: bool) -> bool {
        self.root_outputs_pending()
            || !self.closed && self.starting.is_none() && !self.links.is_empty()
            || self.transport_pending(now, secrets_ready)
    }
    pub(crate) fn root_outputs_pending(&self) -> bool {
        !self.closed && (!self.early.is_empty() || !self.github_calls.is_empty())
    }
    /// Protocol work excludes outputs waiting for the enclosing service to read them.
    pub(crate) fn transport_pending(&self, now: Time, secrets_ready: bool) -> bool {
        !self.closed
            && ((match &self.google {
                Some(google) => google.work_pending(),
                None => false,
            }) || self.pushes.work_pending()
                || self.person_links.pending()
                || self.pending
                || self.stopping.is_none() && self.forge_sign_in.waiting()
                || secrets_ready && !self.secrets.is_empty()
                || self.endings.ready()
                || secrets_ready && !self.playground_carries.is_empty()
                || !self.playground_ready.is_empty()
                || !self.provider_changes.is_empty()
                || !self.out.is_empty()
                || !self.io.is_empty()
                || match self.next_deadline() {
                    Some(at) => at <= now,
                    None => false,
                })
    }
    pub(crate) fn provider_client(&mut self, reply: skein_lib::ReplyTo, change: kit::ProviderClientChange) {
        self.provider_changes.push((reply, change));
    }
    pub fn down(&mut self, event: kit::Event) {
        if let kit::Event::Stop | kit::Event::Close | kit::Event::Abort = &event {
            self.stopping = Some(());
            self.pending = true;
            self.initial = None;
        }
        if let kit::Event::Stop = &event {
            self.server.stop(&mut self.server_out);
        }
        if let kit::Event::Close = &event {
            self.server.close(&mut self.server_out);
        }
        if let kit::Event::Abort = &event {
            self.held_me.clear();
            self.server.abort(&mut self.server_out);
        }
        if !self.component_closed {
            self.component.down(&self.env, event, &mut self.out);
            self.pending = true;
        }
    }
    /// The component has served nothing and its secrets gate was never begun.
    pub(crate) fn close_before_mark(&mut self) {
        self.down(kit::Event::Close);
        self.component_closed = true;
        self.out.clear();
        self.secrets.clear();
    }
    pub(crate) fn abort(&mut self, unstarted: bool) {
        self.down(kit::Event::Abort);
        if unstarted {
            self.io = Queue::uncapped();
            self.closed = true;
        }
    }
    #[must_use]
    pub fn opened(&self) -> bool {
        self.server.opened()
    }
    pub(crate) fn listener_facts(&self) -> Option<BoundClients> {
        let address = self.server.listening()?;
        Some(BoundClients { address, public_origin: self.public.is_some(), local_sign_in: self.local_sign_in })
    }
    pub fn up(&mut self, event: io::Event) -> bool {
        let owner = event_owner(&event);
        if let Some(owner) = owner
            && owner.raw() & push::PUSH != 0
        {
            self.pushes.up(event, self.env.now, self.env.wall, &mut self.io);
            return true;
        }
        if let Some(owner) = owner
            && owner.raw() & (1_u64 << 59_u32) != 0
        {
            self.google_up(event);
            return true;
        }
        if let Some(owner) = owner
            && owner.raw() & person_link::FETCH != 0
        {
            self.person_links.up(owner, self.env.now, self.env.wall, event, &mut self.io);
            return true;
        }
        let event = untag(event);
        let mut failed = false;
        if let io::Event::Failed { owner, .. } | io::Event::Closed { owner } = &event
            && *owner == Token::new(0)
            && self.stopping.is_none()
        {
            failed = true;
        }
        if let io::Event::Listening { addr, .. } = &event
            && let Some(address) = addr.socket()
        {
            let mut hosts = List::with_capacity(2);
            if let Some(origin) = &self.public {
                hosts.push(origin.name.clone()).expect("public host");
            }
            hosts.push(printed::address_text(address).expect("bound listener address")).expect("one listener host");
            self.mount.down(&self.mount_env, http::Event::Listening { hosts });
        }
        let previous = self.server.listening();
        // The server must observe the terminal bind event before the engine
        // aborts, or it waits forever for the listener to finish opening.
        self.server.up(event, &mut self.server_out);
        if self.server.listening() != previous {
            self.listening = self.server.listening();
        }
        self.print_link();
        self.pending = true;
        !failed
    }
    fn server_answer(&mut self, call: Token, request: skein_http::server::Request) {
        let request = match request {
            skein_http::server::Request::Respond(mut response) => {
                policy::add(&mut response);
                skein_http::server::Request::Respond(response)
            }
            request @ (skein_http::server::Request::Discard
            | skein_http::server::Request::Body(_)
            | skein_http::server::Request::Next
            | skein_http::server::Request::Reply(_)
            | skein_http::server::Request::Close) => request,
        };
        self.server.answer(call, request, &mut self.server_out);
        self.server_queued = true;
        self.pending = true;
    }
    fn server_requests(&mut self, forges: &crate::forges::Forges) {
        for _ in 0..self.server_out.len() {
            match self.server_out.pop().expect("server requests") {
                crate::server::Routed::Io(request) => self.io.push(tag(request)),
                crate::server::Routed::Call { call, head, peer } => {
                    // Claims depend on the prefix alone; the mounted mapping checks the Host.
                    let claimed = http::claims(&http_settings(None), &head);
                    if claimed && !head.target.starts_with(b"/jig/v1/public/") && self.stopping.is_none() {
                        // The existing connection and stall bounds hold this head;
                        // its body is not asked for until the mapping has room.
                        self.waiting.insert(call, (head, peer)).expect("one waiting head per server connection");
                    } else if claimed && self.mount.room_for(&head) > 0 {
                        self.mount.down(&self.mount_env, http::Event::Call { call, head, peer });
                    } else if !claimed && provider::claims(&head.target) {
                        self.provider_call(call, head);
                    } else if !claimed && google::claims(&head.target) {
                        self.google_call(call, head);
                    } else if !claimed && person_link::claims(&head.target) {
                        self.link_call(call, &head, forges);
                    } else if !claimed && github::claims(&head.target) {
                        self.github_call(call, head);
                    } else {
                        self.serve_call(call, &head, claimed);
                    }
                }
                crate::server::Routed::Http { call, event } => {
                    if self.waiting.contains_key(&call) {
                        match event {
                            skein_http::server::Event::Closed
                            | skein_http::server::Event::Ended
                            | skein_http::server::Event::Done(_)
                            | skein_http::server::Event::Failed(_)
                            | skein_http::server::Event::Refused(_) => {
                                self.waiting.remove(&call).expect("waiting head");
                                self.server.done(call, &mut self.server_out);
                            }
                            skein_http::server::Event::Body(_)
                            | skein_http::server::Event::Reply(_)
                            | skein_http::server::Event::Call(_) => {
                                unreachable!("waiting heads ask for no body or reply")
                            }
                        }
                    } else if self.provider_replies.contains_key(&call) {
                        self.provider_event(call, event);
                    } else if self.google_replies.contains_key(&call) {
                        self.google_event(call, event);
                    } else if self.forge_pages.contains_key(&call) {
                        self.forge_page_event(call, event);
                    } else if self.replies.get(&call).is_some() {
                        self.serve_event(call, event);
                    } else {
                        self.mount.down(&self.mount_env, http::Event::Http { call, event });
                    }
                }
            }
        }
    }
    fn admit_waiting(&mut self) -> bool {
        let mut ready = None;
        for (call, (head, _)) in &self.waiting {
            if self.stopping.is_some() || self.mount.room_for(head) > 0 {
                ready = Some(*call);
                break;
            }
        }
        let Some(call) = ready else { return false };
        let (head, peer) = self.waiting.remove(&call).expect("ready head");
        if self.stopping.is_some() {
            self.serve_call(call, &head, true);
        } else {
            self.mount.down(&self.mount_env, http::Event::Call { call, head, peer });
        }
        true
    }
    fn root(&mut self, value: root::Event, events: &mut Queue<root::Event>) {
        // A close can cancel a held opening even in the pass that opens the gate.
        if let root::Event::Party(root::PartyInput::Unwatch { watcher }) = &value
            && self.cancel_held_me(*watcher)
        {
            return;
        }
        // New client inputs follow any still staged or held.
        if self.starting.is_some() || !self.early.is_empty() || !self.held_me.is_empty() {
            self.early.push(value);
        } else {
            events.push(value);
        }
    }
    #[expect(clippy::too_many_lines, reason = "exhaustive client routing includes the printed-link sign-in notice")]
    pub fn advance(
        &mut self,
        events: &mut Queue<root::Event>,
        forges: &crate::forges::Forges,
        demo: Option<&crate::settings::Demo>,
        accounts: &mut Option<crate::accounts::Accounts>,
    ) {
        for _ in 0..self.playground_ready.len() {
            if events.room() == 0 {
                break;
            }
            let value = self.playground_ready.pop().expect("ready demo start");
            self.root(value, events);
        }
        for _ in 0..self.out.len() {
            if self.playground_preparing || (self.starting.is_none() && events.room() == 0) {
                break;
            }
            match self.out.pop().expect("client requests") {
                kit::Request::Transport(message) => {
                    self.mount.down(&self.mount_env, http::Event::Component(message));
                }
                kit::Request::StreamFailed { sign_in, why } => {
                    self.notes.push(crate::Note::ClientStreamFailed { sign_in, why });
                }
                kit::Request::WatchFailed { sign_in, why } => {
                    self.notes.push(crate::Note::ClientWatchFailed { sign_in, why });
                }
                kit::Request::LinkSignedIn => {
                    if !self.linked {
                        self.linked = true;
                        self.linked_changed = true;
                    }
                }
                kit::Request::LocalLink { secret } => {
                    self.local_secret = Some(secret);
                    self.print_link();
                }
                kit::Request::Link { secret } => {
                    self.secret = Some(secret);
                    self.print_link();
                }
                kit::Request::TakeMoved { exchange, source } => {
                    let record = match accounts {
                        Some(accounts) => accounts.take_moved(source),
                        None => None,
                    };
                    self.down(kit::Event::MovedTaken { exchange, record });
                }
                kit::Request::Secrets(value) => self.secrets.push(value),
                kit::Request::Party(value) => match translation::to_root(*value) {
                    Ok(value) => self.root(root::Event::Party(value), events),
                    Err(value) => self.down(*value),
                },
                kit::Request::Application(value) => {
                    if let kit::ToApplication::ProviderClientChanged { result, .. } = value {
                        if result.is_err() {
                            self.notes.push(crate::Note::StartupWarning {
                                line: Box::from(b"forge provider client change refused".as_slice()),
                            });
                        }
                        continue;
                    }
                    let carried = match &value {
                        kit::ToApplication::Request { carried, .. } => *carried,
                        kit::ToApplication::Read { .. }
                        | kit::ToApplication::Watch { .. }
                        | kit::ToApplication::ProviderClientChanged { .. } => None,
                    };
                    match crate::family::to_root(
                        &self.directories,
                        value,
                        forges,
                        demo,
                        &self.deployment,
                        self.playground.as_ref(),
                        &temper_client_protocol_wire::v1::CEILINGS,
                    ) {
                        Ok(mut value) => {
                            if let root::Event::Party(root::PartyInput::Application {
                                request: root::Application::Forge(temper_engine_domain_forge::Ask::StartPlayground),
                                ..
                            }) = &value
                                && let Some(demo) = demo
                                && self.playground.is_none()
                            {
                                if let root::Event::Party(root::PartyInput::Application { carried, .. }) = &mut value
                                    && let Some(carried) = carried.take()
                                {
                                    self.down(kit::Event::Application(kit::FromApplication::Unused {
                                        number: carried.number,
                                    }));
                                }
                                self.playground_preparing = true;
                                let run = Token::new((1_u64 << 63) | self.next_playground);
                                self.next_playground = self.next_playground.checked_add(1).expect("demo read sequence");
                                self.playground_starts.insert(run, value).expect("bounded parked starts");
                                self.playground_reads.push(crate::HandoverRead {
                                    forge: 0,
                                    run,
                                    path: demo.key_file.clone(),
                                    max: 4097,
                                });
                            } else {
                                self.root(value, events);
                            }
                        }
                        Err(value) => {
                            if let kit::Event::Application(kit::FromApplication::Answered { .. }) = &*value
                                && let Some(carried) = carried
                            {
                                self.down(kit::Event::Application(kit::FromApplication::Unused {
                                    number: carried.number,
                                }));
                            }
                            self.down(*value);
                        }
                    }
                }
                kit::Request::Minted { exchange, credential, expires } => {
                    self.google_minted(exchange, Ok((credential, expires)));
                }
                kit::Request::MintRefused { exchange, why } => self.google_minted(exchange, Err(why)),
                kit::Request::Redeemed { exchange, answer } | kit::Request::Claimed { exchange, answer } => {
                    self.provider_answer(exchange, answer);
                }
                kit::Request::Closed => self.component_closed = true,
            }
        }
    }
    pub fn clock(&mut self, now: Time, wall: Wall) {
        self.env.now = now;
        self.env.wall = wall;
        self.mount_env.now = now;
        self.mount_env.wall = wall;
        self.server.clock(now, wall);
    }
    pub fn iterate(
        &mut self,
        now: Time,
        wall: Wall,
        events: &mut Queue<root::Event>,
        forges: &crate::forges::Forges,
        demo: Option<&crate::settings::Demo>,
        accounts: &mut Option<crate::accounts::Accounts>,
    ) {
        self.clock(now, wall);
        if let Some(settings) = self.initial.take() {
            // Link lifetimes start on the supplied clock, which need not start at zero.
            self.out = Queue::uncapped();
            self.component =
                kit::Component::new(settings, &self.env, &mut self.out).expect("validated client settings");
        }
        if self.closed {
            return;
        }
        while let Some((reply, change)) = self.provider_changes.pop() {
            self.down(kit::Event::ProviderClient { reply, change });
        }
        self.server_queued = false;
        self.pushes.advance(now, wall, self.stopping.is_some(), events, &mut self.io);
        self.server.fire(&mut self.server_out);
        let server_pending = self.server.advance(&mut self.server_out);
        self.server_requests(forges);
        self.link_advance();
        let admitted = self.admit_waiting();
        self.google_advance(events);
        self.closed = self.pushes.closed()
            && self.component_closed
            && self.waiting.is_empty()
            && self.server.closed()
            && self.person_links.closed()
            && match &self.google {
                Some(google) => google.closed(),
                None => true,
            };
        self.endings_step(events, forges, demo, accounts);
        self.advance(events, forges, demo, accounts);
        if self.closed {
            return;
        }
        if !self.component_closed {
            self.component.fire(&self.env);
        }
        self.advance(events, forges, demo, accounts);
        // Keep server work queued after this pass's advance, without retaining
        // component hints this pass already consumed.
        self.pending = server_pending || admitted || self.server_queued || !self.server_out.is_empty();
        let mount_pending = self.mount.up(&self.mount_env, &mut self.mount_out);
        self.pending |= mount_pending;
        // Finishing can make a held call closable on the next pass. A close
        // already sent waits for its IO terminal, not another finish.
        if self.component_closed
            && !self.server.finished()
            && !mount_pending
            && self.mount_out.is_empty()
            && self.out.is_empty()
        {
            self.server.finish();
            self.pending = true;
        }
        if let Some(request) = self.mount_out.pop() {
            self.pending = true;
            match request {
                http::Request::Component(message) => self.down(kit::Event::Transport(message)),
                http::Request::Http { call, request } => self.server_answer(call, request),
            }
        }
        if !self.component_closed {
            self.pending |= self.component.up(&self.env, &mut self.out);
        }

        self.advance(events, forges, demo, accounts);
    }
}
#[must_use]
pub fn owns(token: Token) -> bool {
    token.raw() & (15_u64 << 60) == crate::tokens::SERVER
}
#[must_use]
pub fn tag(request: io::Request) -> io::Request {
    match request.owner() {
        Some(owner) => {
            assert!(owner.raw() < (1_u64 << 60_u32), "bounded client exchange names");
            request.with_owner(Token::new(owner.raw() | crate::tokens::SERVER))
        }
        None => request,
    }
}
#[must_use]
pub fn untag(mut event: io::Event) -> io::Event {
    match &mut event {
        io::Event::Listening { owner, .. }
        | io::Event::Accepted { owner, .. }
        | io::Event::Connecting { owner, .. }
        | io::Event::Connected { owner }
        | io::Event::Stream { owner, .. }
        | io::Event::Output { owner, .. }
        | io::Event::Spawned { owner, .. }
        | io::Event::Exited { owner, .. }
        | io::Event::ChildUsage { owner, .. }
        | io::Event::Usage { owner, .. }
        | io::Event::Window { owner, .. }
        | io::Event::Failed { owner, .. }
        | io::Event::Closed { owner } => {
            *owner = Token::new(owner.raw() & !(15_u64 << 60));
        }
        io::Event::Resized | io::Event::Shutdown { .. } => {}
    }
    event
}

impl Clients {
    pub fn commit(&mut self, number: u64, writes: &[root::Write]) {
        for write in writes {
            match write {
                root::Write::Erase(key) => {
                    if let Some(sign_in) = ended(key) {
                        self.endings.ended(number, sign_in);
                    }
                }
                root::Write::DropHistory { .. }
                | root::Write::Output { .. }
                | root::Write::DropTranscript { .. }
                | root::Write::Wires
                | root::Write::Opening(_)
                | root::Write::CopySettingsRevision(_)
                | root::Write::Save(_) => {}
            }
        }
    }
    pub fn committed(&mut self, number: u64) {
        self.endings.committed(number);
    }
    #[must_use]
    pub fn commit_room(&self) -> bool {
        self.endings.room()
    }
    fn endings_step(
        &mut self,
        events: &mut Queue<root::Event>,
        forges: &crate::forges::Forges,
        demo: Option<&crate::settings::Demo>,
        accounts: &mut Option<crate::accounts::Accounts>,
    ) {
        // Only the sign-ins retained when this stage starts can end here.
        for _ in 0..self.endings.waiting() {
            let Some(sign_in) = self.endings.next() else { return };
            self.down(kit::Event::SignInEnded { sign_in });
            self.advance(events, forges, demo, accounts);
        }
    }
}

fn ended(key: &root::Key) -> Option<u64> {
    match key {
        root::Key::Core(key) => kit::host::ending(key),
        root::Key::Wires | root::Key::Opening(_) | root::Key::Forge(_) => None,
    }
}

impl Clients {
    pub(crate) fn cancel_held_me(&mut self, watcher: Token) -> bool {
        let mut cancelled = false;
        for _ in 0..self.held_me.len() {
            let value = self.held_me.pop().expect("held watch");
            if let root::PartyInput::Watch { watcher: held, .. } = &value
                && *held == watcher
            {
                cancelled = true;
            } else {
                self.held_me.push(value);
            }
        }
        cancelled
    }

    pub fn not_ready(&mut self, value: root::PartyInput) {
        let mut unused = None;
        if let root::PartyInput::Act { carrying: Some(core::Carrying::Key(carried)), .. } = &value {
            unused = Some(carried);
        }
        if let root::PartyInput::Application { carried, .. } = &value {
            unused = carried.as_ref();
        }
        let carried = unused;
        if let Some(carried) = carried {
            self.down(kit::Event::Application(kit::FromApplication::Unused { number: carried.number }));
        }
        if let Some(event) = translation::not_ready(value) {
            self.down(event);
        }
    }
}

impl Clients {
    pub fn secrets_step(&mut self, store: &mut crate::store::Store) {
        for _ in 0..store.host.secrets.len() {
            let answer = store.host.secrets.pop().expect("secrets terminals");
            self.secret_answer(answer);
        }
        self.advance_secrets(store);
    }
    fn advance_secrets(&mut self, store: &mut crate::store::Store) {
        for _ in 0..self.playground_carries.len() {
            let request = self.playground_carries.pop().expect("pending demo carries");
            self.secrets.push(request);
        }
        for _ in 0..self.secrets.len() {
            let request = self.secrets.pop().expect("client secrets requests");
            let (token, request) = self.bridge.ask(request);
            if let Some(answer) = store.secrets(token, request) {
                self.secret_answer(answer);
            }
        }
    }
    fn secret_answer(&mut self, answer: jig_protocol_store::Event) {
        let answer = self.bridge.answer(answer);
        if let kit::SecretsAnswer::Carried { exchange, number } = &answer
            && self.owns_playground_read(*exchange)
        {
            self.playground_carried(*exchange, *number);
            return;
        }
        #[cfg(test)]
        if let Some(trace) = &mut self.secret_terminals {
            match &answer {
                kit::SecretsAnswer::Kept { owner }
                | kit::SecretsAnswer::Erased { owner }
                | kit::SecretsAnswer::Got { owner, .. } => trace.push(*owner),
                kit::SecretsAnswer::Carried { .. } | kit::SecretsAnswer::Failed => {}
            }
        }
        self.down(kit::Event::Secrets(answer));
    }
}

fn http_settings(public: Option<&crate::startup::application::Origin>) -> http::Settings {
    let public = match public {
        Some(origin) => Some(origin.name.clone()),
        None => None,
    };
    http::Settings {
        max_age: 0,
        prefix: Box::from(b"/jig".as_slice()),
        page: Some(Box::from(temper_client_protocol_wire::LINK_PAGE)),
        public,
    }
}

fn event_owner(event: &io::Event) -> Option<Token> {
    match event {
        io::Event::Listening { owner, .. }
        | io::Event::Accepted { owner, .. }
        | io::Event::Connecting { owner, .. }
        | io::Event::Connected { owner }
        | io::Event::Stream { owner, .. }
        | io::Event::Output { owner, .. }
        | io::Event::Spawned { owner, .. }
        | io::Event::Exited { owner, .. }
        | io::Event::ChildUsage { owner, .. }
        | io::Event::Usage { owner, .. }
        | io::Event::Window { owner, .. }
        | io::Event::Failed { owner, .. }
        | io::Event::Closed { owner } => Some(*owner),
        io::Event::Resized | io::Event::Shutdown { .. } => None,
    }
}

fn application(
    config: &config::Engine,
    link: Option<people::Identity>,
    served: List<kit::Served>,
) -> config::clients::Application {
    let mut public = List::with_capacity(3);
    for kind in forge_public_kinds() {
        public.push(kind).expect("three public kinds");
    }
    config::clients::Application { link, served, public, moved_bytes: moved_bytes(&config.limits) }
}

/// The public kinds use the same ceilings as `family::panel`'s generated codec
/// (temper/docs/design/client/forge/README.md, 9.4).
fn forge_public_kinds() -> [kit::public::PublicKind; 3] {
    use temper_client_protocol_wire::{self as wire, v1};
    let bounds = wire::Bounds {
        segments: v1::CEILINGS.landing_pattern_segments,
        segment_bytes: v1::CEILINGS.landing_pattern_segments_item,
        gates: v1::CEILINGS.landing_rule_gates,
        approvals: v1::CEILINGS.landing_rule_approvals,
        field_bytes: v1::CEILINGS.adoption_owner,
        checks: v1::CEILINGS.adopt_checks,
        refusal_bytes: v1::CEILINGS.core_refused_refusal,
    };
    let [change, landings, landing] = wire::public_bounds(&bounds);
    let owner = wire::number(wire::Owner::Forge).checked_add(1).expect("family owner");
    [
        kit::public::PublicKind {
            owner,
            kind: wire::PUBLIC_CHANGE,
            version: wire::PUBLIC_VERSION,
            layout: wire::PUBLIC_LAYOUT,
            task: true,
            bound: change,
        },
        kit::public::PublicKind {
            owner,
            kind: wire::PUBLIC_LANDINGS,
            version: wire::PUBLIC_VERSION,
            layout: wire::PUBLIC_LAYOUT,
            task: false,
            bound: landings,
        },
        kit::public::PublicKind {
            owner,
            kind: wire::PUBLIC_LANDING,
            version: wire::PUBLIC_VERSION,
            layout: wire::PUBLIC_LAYOUT,
            task: true,
            bound: landing,
        },
    ]
}
#[cfg(test)]
#[path = "tests/public.rs"]
mod public_tests;
