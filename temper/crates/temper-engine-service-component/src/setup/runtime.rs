//! Kept forges join the setup host and lifecycle (temper/docs/design/protocol/forge/engine.md, 6; temper/docs/design/protocol/setup/owned-repositories.md, 1).
use super::{lifecycle, settings};
use alloc::boxed::Box;
use skein_forge_setup::host;
use skein_lib::{List, Map, Secret};
use temper_engine_domain_forge::{self as domain, ForgeRecord, playground_story::Story};
use temper_engine_domain_forge_setup::local;
use temper_forge_setup::setup;

pub(super) struct Runtime {
    files: Map<u16, temper_forge_setup::setup_file::SetupFile>,
    directories: jig_protocol_config::Directories,
    limits: crate::limits::Limits,
    url: Option<Box<[u8]>>,
    webhooks: Option<core::net::SocketAddr>,
    endpoints: Map<u16, host::Forge>,
    resolved: Map<u16, Endpoint>,
    pub(super) initial: List<ForgeRecord>,
}
#[derive(Debug)]
struct Endpoint {
    address: skein_io::Addr,
    transport: host::Transport,
}
impl Runtime {
    pub(super) fn new(config: &crate::settings::Engine, settings: &host::Settings) -> Self {
        let mut endpoints = Map::with_capacity(config.limits.forge.forges);
        for forge in &settings.forges {
            endpoints.insert(forge.number(), forge.clone()).expect("document setup endpoints");
        }
        let initial = List::with_capacity(config.limits.forge.forges);
        let mut files = Map::with_capacity(config.limits.forge.forges);
        for (forge, file) in &config.setups {
            files.insert(*forge, file.clone()).expect("world setup files");
        }
        Self {
            files,
            directories: config.directories.clone(),
            limits: config.limits,
            url: match &config.clients.public {
                Some(origin) => Some(origin.base()),
                None => settings::listener(&config.clients.listener).ok(),
            },
            webhooks: match &config.webhooks {
                Some(hooks) => match hooks.listener {
                    skein_io::Addr::Ip(address) => Some(address),
                    skein_io::Addr::InProcess(_) => None,
                },
                None => None,
            },
            endpoints,
            resolved: Map::with_capacity(config.limits.forge.forges),
            initial,
        }
    }
    pub(super) fn making_limits(&self) -> skein_forge_setup::limits::Limits {
        let mut limits = self.limits.setup.plan();
        limits.repositories = self.limits.forge.client.repositories;
        limits
    }
    pub(super) fn git_program(&self, mode: domain::Mode) -> Option<Box<[u8]>> {
        match mode {
            domain::Mode::Fake => self.directories.join(jig_protocol_config::Directory::Data, b"demo/bin/git").ok(),
            domain::Mode::Connected | domain::Mode::Managed | domain::Mode::Owned => None,
        }
    }
    pub(super) fn resolved(&mut self, endpoint: crate::ForgeRuntime) {
        let transport = match endpoint.transport {
            skein_forge_connection::settings::Transport::Plaintext { name } => host::Transport::Plaintext { name },
            skein_forge_connection::settings::Transport::Tls { server_name, trust } => {
                host::Transport::Tls { server_name, trust }
            }
        };
        self.resolved
            .insert(endpoint.number, Endpoint { address: skein_io::Addr::Ip(endpoint.address), transport })
            .expect("admitted setup endpoint");
    }
    pub(super) fn link_endpoint(&self, forge: u16, api: &domain::Address) -> Option<crate::clients::fetch::Endpoint> {
        use crate::clients::{fetch, person_link};
        let endpoint = self.resolved.get(&forge)?;
        let address = endpoint.address.socket()?;
        if address == crate::forge::HELD_ADDRESS || address.port() != api.port {
            return None;
        }
        let transport = match &endpoint.transport {
            host::Transport::Plaintext { .. } if api.tls.is_none() && address.ip().is_loopback() => {
                fetch::Transport::Plaintext
            }
            host::Transport::Tls { server_name, trust } if api.tls.is_some() => {
                fetch::Transport::Tls { server_name: server_name.clone(), trust: trust.clone() }
            }
            host::Transport::Plaintext { .. } | host::Transport::Tls { .. } => return None,
        };
        Some(fetch::Endpoint { origin: person_link::api_origin(api)?, address, transport })
    }
    pub(super) fn listening(&mut self, address: core::net::SocketAddr) {
        self.webhooks = Some(address);
        let mut numbers = List::with_capacity(self.endpoints.len());
        for (number, _) in &self.endpoints {
            numbers.push(*number).expect("setup endpoint numbers");
        }
        for number in &numbers {
            let forge = self.endpoints.get_mut(number).expect("held setup endpoint");
            match &mut forge.kind {
                host::Kind::Forgejo(given) => {
                    if given.listener.is_some() {
                        given.listener = Some(address);
                    }
                }
                host::Kind::GitHub(_) => {}
            }
        }
    }
    pub(super) fn forget(&mut self, forge: u16) {
        self.endpoints.remove(&forge);
        self.resolved.remove(&forge);
        let capacity = self.initial.capacity();
        let initial = core::mem::replace(&mut self.initial, List::with_capacity(capacity));
        for record in initial.into_boxed() {
            if record.number != forge {
                self.initial.push(record).expect("remaining pending forges");
            }
        }
    }
    pub(super) fn entry(&self, record: &ForgeRecord, demo: Option<&crate::settings::Demo>) -> Option<setup::Entry> {
        let mut entry = match record.mode {
            domain::Mode::Owned => self.files.get(&record.number)?.entry(record.number, &self.directories, None)?,
            domain::Mode::Fake => {
                let file = self.files.get(&record.number)?;
                let widget;
                let story = match demo {
                    Some(demo) => &demo.story,
                    None => {
                        widget = Story::widget();
                        &widget
                    }
                };
                file.entry(record.number, &self.directories, Some(story.repository()))?
            }
            domain::Mode::Managed => setup::Entry {
                forge: record.number,
                directory: Box::new([]),
                bot: setup::Account { login: record.bot.login.clone(), email: record.bot.email.clone() },
                mode: setup::Mode::Managed { admin_token: None },
                asked: false,
            },
            domain::Mode::Connected => return None,
        };
        entry.bot = setup::Account { login: record.bot.login.clone(), email: record.bot.email.clone() };
        entry.asked = record.asked;
        Some(entry)
    }
    /// The listener a forge's plans are given: a managed forge's only with its API on loopback
    /// (temper/docs/design/protocol/setup/reconcile.md, 5).
    fn listener(&self, mode: domain::Mode, address: skein_io::Addr) -> Option<core::net::SocketAddr> {
        match mode {
            domain::Mode::Managed => match address {
                skein_io::Addr::Ip(api) if api.ip().is_loopback() => self.webhooks,
                skein_io::Addr::Ip(_) | skein_io::Addr::InProcess(_) => None,
            },
            domain::Mode::Owned | domain::Mode::Fake | domain::Mode::Connected => self.webhooks,
        }
    }
    fn forge(
        &self,
        record: &ForgeRecord,
        source: &crate::settings::Forge,
        entry: Option<&setup::Entry>,
    ) -> Option<host::Forge> {
        if let Some(forge) = self.endpoints.get(&record.number) {
            let mut forge = forge.clone();
            if let host::Kind::GitHub(given) = &mut forge.kind {
                given.repair_hook = !record.read_only;
                given.uninstall_strays = false;
            }
            return Some(forge);
        }
        let (address, transport) = match self.resolved.get(&record.number) {
            Some(endpoint) => (endpoint.address, endpoint.transport.clone()),
            None => (skein_io::Addr::Ip(direct(source)?), host::Transport::Plaintext { name: None }),
        };
        match &transport {
            host::Transport::Plaintext { .. } => match address {
                skein_io::Addr::Ip(address) if address.ip().is_loopback() => {}
                skein_io::Addr::Ip(_) | skein_io::Addr::InProcess(_) => return None,
            },
            host::Transport::Tls { .. } => {}
        }
        let kind = match record.kind {
            domain::Kind::GitHub => host::Kind::GitHub(
                settings::github(
                    record.number,
                    record.read_only,
                    record.place.web.as_deref(),
                    self.url.as_ref()?.clone(),
                    &self.limits,
                )
                .ok()?,
            ),
            domain::Kind::Forgejo => {
                let given = match entry {
                    Some(entry) => {
                        let mut limits = self.limits.setup.plan();
                        limits.repositories = self.limits.forge.client.repositories;
                        limits.reachable = self.limits.picker.page;
                        temper_forge_setup::given::values(entry, self.listener(record.mode, address), &limits)
                    }
                    None => settings::connected(record.number, &self.limits),
                };
                host::Kind::Forgejo(given)
            }
        };
        Some(host::Forge { kind, address, transport })
    }
    fn local(
        &self,
        record: &ForgeRecord,
        entry: &setup::Entry,
        address: skein_io::Addr,
        restored: bool,
        string_bytes: u32,
    ) -> (lifecycle::Local, local::Local) {
        let limits = {
            let mut limits = self.limits.setup.plan();
            limits.repositories = self.limits.forge.client.repositories;
            limits
        };
        let start = local::Local {
            source: if record.mode == domain::Mode::Managed { local::Source::Managed } else { local::Source::Prepared },
            // A newly asked owned group is prepared only at the box's started.
            // Initial restores and fake groups still read at their own start.
            pending: !restored || record.mode != domain::Mode::Owned,
            restored,
            read_again: if !restored
                && record.mode == domain::Mode::Owned
                && match self.files.get(&record.number) {
                    Some(temper_forge_setup::setup_file::SetupFile::Owned(owned)) => owned.sign_in.is_some(),
                    Some(temper_forge_setup::setup_file::SetupFile::Fake(_)) | None => false,
                } {
                local::ReadAgain::AfterReconcile
            } else {
                local::ReadAgain::No
            },
            handover: None,
            file: local::FileStep::Idle,
            first: first(record.number, record.first.as_ref(), &limits, string_bytes),
            repositories: match &entry.mode {
                setup::Mode::Fake(fake) => skein_lib::len_u64(fake.repositories.len()),
                setup::Mode::Owned(_) | setup::Mode::Managed { .. } => 0,
            },
            adopting: None,
            trigger: if record.mode == domain::Mode::Fake {
                local::Trigger::StartFake
            } else if record.asked {
                local::Trigger::StartAsked
            } else {
                local::Trigger::Start
            },
        };
        let config = lifecycle::Local {
            first_source: if record.first.is_some() {
                lifecycle::IntentSource::Record
            } else {
                lifecycle::IntentSource::Request
            },
            limits,
            webhooks: self.listener(record.mode, address).is_some(),
            bot_login: record.bot.login.clone(),
            identity: crate::settings::Identity {
                number: u32::from(record.number),
                forge: record.number,
                token: Secret::new(Box::new([])),
                login: record.bot.login.clone(),
                author: crate::settings::Author { name: record.bot.name.clone(), email: record.bot.email.clone() },
            },
            path: temper_forge_setup::place::Place { directory: entry.directory.clone(), user: Box::new([]) }
                .path(temper_forge_setup::place::File::AdminToken),
            reading: None,
            removing: None,
        };
        (config, start)
    }
}
#[expect(clippy::disallowed_methods, reason = "setup protocol interprets a checked numeric API host")]
fn direct(source: &crate::settings::Forge) -> Option<core::net::SocketAddr> {
    match &source.transport {
        crate::settings::Transport::Plaintext => {}
        crate::settings::Transport::Tls { .. } => return None,
    }
    match &source.api {
        jig_protocol_config::Address::Addr(skein_io::Addr::Ip(address)) => Some(*address),
        jig_protocol_config::Address::Addr(skein_io::Addr::InProcess(_)) => None,
        jig_protocol_config::Address::Host { name, port } => {
            let ip = core::str::from_utf8(name).ok()?.parse().ok()?;
            Some(core::net::SocketAddr::new(ip, *port))
        }
    }
}
/// The first repository a record's intent asks for, built and checked.
fn first(
    forge: u16,
    first: Option<&domain::FirstIntent>,
    limits: &skein_forge_setup::limits::Limits,
    string_bytes: u32,
) -> Option<local::First> {
    match first {
        Some(domain::FirstIntent::Empty(intent)) => Some(lifecycle::first_of(forge, intent, limits, string_bytes)),
        Some(domain::FirstIntent::Copies { .. } | domain::FirstIntent::Nothing) | None => None,
    }
}

/// The service table holds the forge; named and TLS APIs use `Layer::resolved`.
pub(crate) fn keep(engine: &mut crate::engine::Engine, record: &ForgeRecord) {
    if record.state != domain::ForgeState::Kept {
        super::forget(engine, record.number);
        return;
    }
    let Some(source) = engine.workers.forges.get(record.number) else { return };
    keep_layer(&mut engine.setup, source, record, engine.demo.as_ref());
}
pub(super) fn keep_layer(
    layer: &mut super::Layer,
    source: &crate::settings::Forge,
    record: &ForgeRecord,
    demo: Option<&crate::settings::Demo>,
) {
    if layer.closing || layer.closed {
        return;
    }
    let Some(runtime) = &layer.runtime else { return };
    let document = runtime.endpoints.contains_key(&record.number);
    let entry = runtime.entry(record, demo);
    let Some(forge) = runtime.forge(record, source, entry.as_ref()) else { return };
    match &forge.kind {
        host::Kind::GitHub(given) => layer.core.set_listener(&given.url),
        host::Kind::Forgejo(_) => {}
    }
    let local = match entry {
        Some(entry) if !document => Some(runtime.local(
            record,
            &entry,
            forge.address,
            layer.lifecycle.startup_restored(),
            layer.env.limits.string_bytes,
        )),
        Some(_) | None => None,
    };
    if let Some(served) = layer.served.get(&record.number)
        && let (host::Kind::GitHub(old), host::Kind::GitHub(new)) = (&served.kind, &forge.kind)
        && old.repair_hook != new.repair_hook
    {
        let served = forge.clone();
        if let Some((settings, _)) = &mut layer.pending {
            for index in 0..settings.forges.len() {
                let configured = settings.forges.get_mut(index).expect("pending setup forge");
                if configured.number() == record.number {
                    *configured = forge.clone();
                    break;
                }
            }
        } else {
            layer.down(host::Request::Remove { forge: record.number });
            layer.down(host::Request::Add(forge.clone()));
        }
        layer.served.insert(record.number, served).expect("held setup forge");
    }
    if !layer.served.contains_key(&record.number) {
        let served = forge.clone();
        if let Some((settings, _)) = &mut layer.pending {
            if let host::Kind::Forgejo(given) = &forge.kind
                && let Some(listener) = given.listener
                && listener.port() == 0
            {
                layer.waiting_for_webhooks = true;
            }
            settings.forges.push(forge).expect("admitted setup forge");
            if let Some(runtime) = &mut layer.runtime {
                runtime.initial.push(record.clone()).expect("pending kept forges");
            }
        } else if layer.component.is_some() {
            layer.down(host::Request::Add(forge));
        } else {
            return;
        }
        layer.served.insert(record.number, served).expect("admitted setup forge");
        layer.unserved.remove(&record.number);
    }
    if let Some(local) = layer.lifecycle.local_mut(record.number)
        && local.first_source == lifecycle::IntentSource::Request
        && record.first.is_some()
    {
        let made = first(record.number, record.first.as_ref(), &local.limits, layer.env.limits.string_bytes);
        local.first_source = lifecycle::IntentSource::Record;
        super::coordinator::local_first(layer, record.number, made);
    }
    if !layer.lifecycle.reconcile.contains_key(&record.number) {
        match local {
            Some((config, start)) => {
                layer.lifecycle.reconcile.insert(record.number, config).expect("one lifecycle per forge");
                super::coordinator::local_kept(layer, record.number, start);
            }
            None if record.kind == domain::Kind::GitHub && !document => {
                layer.core.installations_mut().connected(record.number);
            }
            None => {}
        }
    }
}

pub(super) fn set_file(layer: &mut super::Layer, forge: u16, file: temper_forge_setup::setup_file::SetupFile) {
    if let Some(runtime) = &mut layer.runtime {
        runtime.files.insert(forge, file).expect("kept forge setups");
    }
}
