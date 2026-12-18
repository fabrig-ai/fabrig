//! Public Check, Paste and Install; carried bytes stay beside the host (protocol/forge/engine.md, 6).
use crate::engine::Engine;
use alloc::boxed::Box;
use core::num::NonZeroU64;
use jig_domain_core::Carried;
use jig_protocol_store::{CarriedKind, Event, SecretOwner, SecretValue, Secrets};
use skein_forge_setup::host;
use skein_lib::{Queue, Secret, Token};
use temper_engine_domain as root;
use temper_engine_domain_forge as domain;
use temper_engine_domain_forge_setup::forgejo;
use temper_engine_domain_forge_setup::setup::Event as CoreEvent;

#[derive(Debug)]
pub(super) enum Caller {
    // Admin runs start with Other for local failures; skein failures replace it.
    Connect { forge: u16, request: Token, number: u64, pasted: Option<Pasted>, stop: Option<domain::AdminStop> },
    Access { forge: u16, request: Token },
    Reachable { forge: u16, request: Token, welcome: Option<u64> },
}
/// What a paste carries beside the coordinator: where its row is, its key or tokens, and its run once named.
#[derive(Debug)]
pub(super) struct Carry {
    pub(super) forge: u16,
    pub(super) number: u64,
    pub(super) key: Option<Secret>,
    pub(super) run: Option<Token>,
    /// A Forgejo's pasted tokens, by item code.
    pub(super) tokens: Box<[(u16, Secret)]>,
}
#[derive(Debug)]
pub(super) enum Pasted {
    Admin(Secret),
}
fn event(engine: &mut Engine, event: domain::Event) {
    engine.events.push(root::Event::Forge(Box::new(event)));
}
fn refusal(engine: &Engine, busy: bool) -> Option<domain::ForgeRefusal> {
    if busy {
        Some(domain::ForgeRefusal::Busy)
    } else if let Some(full) = engine.setup.run_full() {
        Some(domain::ForgeRefusal::Full(full))
    } else if engine.setup.public.len() == engine.setup.public.capacity() {
        Some(domain::ForgeRefusal::Busy)
    } else {
        None
    }
}
fn stage(engine: &mut Engine, run: Token, plan: host::Plan) {
    engine.setup.staged.insert(run, plan).expect("public run room checked");
    super::request(engine, run);
}
pub(crate) fn admin_connect(
    engine: &mut Engine,
    forge: u16,
    request: Token,
    first: Option<domain::FirstAsk>,
    carried: Carried,
) {
    if let Some(why) = refusal(engine, super::lifecycle::busy(engine, forge)) {
        erase(engine, carried.number);
        event(engine, domain::Event::ConnectAnswered { forge, request, answer: domain::ConnectAnswer::Refused(why) });
        return;
    }
    let run = engine.setup.core.name();
    event(engine, domain::Event::ConnectAnswered { forge, request, answer: domain::ConnectAnswer::Connecting });
    let value = engine.store.secrets(run, Secrets::Get { owner: SecretOwner::Application, number: carried.number });
    let parsed = match value {
        Some(Event::Secret { value: Some(SecretValue::Carried { kind: CarriedKind::Value, value }), .. })
            if skein_lib::sha256::digest(value.expose()) == carried.digest =>
        {
            pasted(value.expose(), 1, b"the pasted value is not a token")
        }
        Some(_) | None => Err(b"the pasted value changed".as_slice()),
    };
    let (pasted, failure) = match parsed {
        Ok(value) => (Some(Pasted::Admin(value)), None),
        Err(reason) => (None, Some(reason)),
    };
    engine
        .setup
        .public
        .insert(
            run,
            Caller::Connect { forge, request, number: carried.number, pasted, stop: Some(domain::AdminStop::Other) },
        )
        .expect("public room checked");
    let first = match first {
        Some(first) => Some(super::lifecycle::Intent {
            playground: false,
            sample: false,
            org: first.org,
            repository: first.repository,
            label: first.label,
        }),
        None => None,
    };
    engine
        .setup
        .core
        .runs_mut()
        .insert(
            run,
            super::lifecycle::Run {
                forge,
                kind: super::lifecycle::Kind::AdminReconcile,
                internal: false,
                extra: super::lifecycle::RunExtra {
                    making: None,
                    words: None,
                    first,
                    previous: engine.domain.forge_connection(forge),
                },
            },
        )
        .expect("public run room checked");
    if let Some(reason) = failure {
        super::lifecycle::refused(engine, run, forge, Box::from(reason));
    } else {
        super::run_plan(engine, run, host::Plan::Reconcile { forge, adopted: Box::new([]) });
    }
}
/// A person asks for the manifest page of a new App: the coordinator's.
pub(crate) fn manifest(engine: &mut Engine, forge: u16, request: Token, back: Option<Box<[u8]>>) {
    super::coordinator::step(engine, CoreEvent::Manifest { forge, request, back });
}
/// A person asks for the link to install the App: the coordinator's.
pub(crate) fn install(engine: &mut Engine, forge: u16, request: Token, back: Option<Box<[u8]>>) {
    super::coordinator::step(engine, CoreEvent::Install { forge, request, back });
}
/// The owner accepts an installation: the coordinator's.
pub(crate) fn accept(engine: &mut Engine, forge: u16, request: Token, installation: NonZeroU64) {
    super::coordinator::step(engine, CoreEvent::Accept { forge, request, installation });
}
pub(crate) fn connect(engine: &mut Engine, forge: u16, request: Token, app: NonZeroU64, carried: Carried) {
    paste(engine, forge, request, carried, Some(app));
}
/// The carried value of a paste, read once the coordinator would take the paste: nothing is read for a refusal.
fn read_carried(engine: &mut Engine, carried: &Carried) -> Result<Secret, &'static [u8]> {
    let owner = engine.setup.core.name();
    let value = engine.store.secrets(owner, Secrets::Get { owner: SecretOwner::Application, number: carried.number });
    match value {
        Some(Event::Secret { value: Some(SecretValue::Carried { kind: CarriedKind::Value, value }), .. })
            if skein_lib::sha256::digest(value.expose()) == carried.digest =>
        {
            Ok(value)
        }
        Some(_) | None => Err(b"the pasted value changed".as_slice()),
    }
}
/// A GitHub App's key, pasted to connect (`app` is the root's) or to replace (`app` is read off the records).
fn paste(engine: &mut Engine, forge: u16, request: Token, carried: Carried, app: Option<NonZeroU64>) {
    let facts = super::coordinator::facts(engine);
    let (key, app) = if engine.setup.core.refusal(&facts, forge).is_some() {
        // The coordinator refuses before it reads anything of the paste.
        (None, Err(b"".as_slice()))
    } else {
        let key = match read_carried(engine, &carried) {
            Ok(bundle) => pasted(bundle.expose(), 11, b"the pasted value is not a key"),
            Err(reason) => Err(reason),
        };
        match key {
            Ok(key) => {
                let app = match app {
                    Some(app) => Ok(app),
                    None => recorded_app(engine, forge),
                };
                (Some(key), app)
            }
            Err(reason) => (None, Err(reason)),
        }
    };
    if engine.setup.core.refusal(&facts, forge).is_none() {
        let carry = Carry { forge, number: carried.number, key, run: None, tokens: Box::new([]) };
        engine.setup.carries.insert(request, carry).expect("one carry per request");
        engine.setup.stashed = Some(request);
    }
    super::coordinator::step_on(engine, &facts, CoreEvent::Paste { forge, request, app }, Queue::uncapped());
    engine.setup.stashed = None;
}
fn recorded_app(engine: &Engine, forge: u16) -> Result<NonZeroU64, &'static [u8]> {
    let unreadable = b"its records are unreadable".as_slice();
    let rows = engine.forge_records.rows.forge(forge).ok_or(unreadable)?;
    let bytes = rows.get(temper_protocol_records::Item::AppId).or(Err(unreadable))?;
    skein_forge_setup::item::app_id(bytes).ok_or(unreadable)
}
/// A connected Forgejo checks the carried tokens before keeping any of them.
pub(crate) fn tokens_connect(engine: &mut Engine, forge: u16, request: Token, carried: Carried) {
    tokens(engine, forge, request, carried, false);
}
/// Replace checks the new values against the forge's kept identity.
pub(crate) fn replace(engine: &mut Engine, forge: u16, request: Token, carried: Carried) {
    if github(engine, forge) {
        paste(engine, forge, request, carried, None);
    } else {
        tokens(engine, forge, request, carried, true);
    }
}
/// A Forgejo's tokens, pasted to connect or to replace: the coordinator decides, the values stay in the carry.
fn tokens(engine: &mut Engine, forge: u16, request: Token, carried: Carried, replacing: bool) {
    let facts = super::coordinator::facts(engine);
    let refused = engine.setup.core.refusal(&facts, forge).is_some();
    let (values, items) = if refused {
        // The coordinator refuses before it reads anything of the paste.
        (Box::default(), Err(b"".as_slice()))
    } else {
        let values = match read_carried(engine, &carried) {
            Ok(bundle) => forgejo::pasted_tokens(bundle.expose(), replacing),
            Err(reason) => Err(reason),
        };
        match values {
            Ok(values) => {
                let items = forgejo::pasted_items(&values);
                (values, Ok(items))
            }
            Err(reason) => (Box::default(), Err(reason)),
        }
    };
    if !refused {
        let carry = Carry { forge, number: carried.number, key: None, run: None, tokens: values };
        engine.setup.carries.insert(request, carry).expect("one carry per request");
        engine.setup.stashed = Some(request);
    }
    super::coordinator::step_on(engine, &facts, CoreEvent::Tokens { forge, request, items }, Queue::uncapped());
    engine.setup.stashed = None;
}
fn github(engine: &Engine, forge: u16) -> bool {
    match engine.workers.forges.get(forge) {
        Some(config) => config.kind == crate::settings::Kind::GitHub,
        None => false,
    }
}
fn pasted(bytes: &[u8], item: u16, invalid: &'static [u8]) -> Result<Secret, &'static [u8]> {
    let values = match temper_protocol_records::decode_pasted(bytes) {
        Ok(value) => value,
        Err(temper_protocol_records::PastedError::Version) => {
            return Err(temper_protocol_records::PastedError::Version.message());
        }
        Err(temper_protocol_records::PastedError::Unreadable) => return Err(invalid),
    };
    let mut values = values.into_iter();
    match (values.next(), values.next()) {
        (Some((found, value)), None) if found == item && !value.expose().is_empty() => Ok(value),
        _ => Err(invalid),
    }
}
fn done(end: &root::SetupEnd) -> bool {
    match end {
        root::SetupEnd::Done { .. } => true,
        root::SetupEnd::Stopped { .. } => false,
    }
}
pub(super) fn ended(engine: &mut Engine, run: Token, end: &root::SetupEnd, full: Option<domain::ForgeFull>) -> bool {
    let Some(caller) = engine.setup.public.remove(&run) else { return false };
    if let root::SetupEnd::Stopped { reason, .. } = end {
        engine.notes.push(crate::Note::BoxLink { line: reason.clone() });
    }
    let stopped = match end {
        root::SetupEnd::Stopped { reason, .. } => Some(reason.clone()),
        root::SetupEnd::Done { .. } => None,
    };
    match caller {
        Caller::Connect { forge, request, stop, .. } => {
            event(
                engine,
                domain::Event::ConnectEnded {
                    forge,
                    request,
                    connected: done(end),
                    why: stopped,
                    stop: if done(end) { None } else { stop },
                },
            );
        }
        Caller::Access { forge, request } => {
            let why = match end {
                root::SetupEnd::Stopped { reason, .. } if full.is_some() || reason.as_ref() == b"setup host: busy" => {
                    domain::AdoptionRefusal::InFlight
                }
                root::SetupEnd::Done { .. } | root::SetupEnd::Stopped { .. } => domain::AdoptionRefusal::Unreachable,
            };
            event(engine, domain::Event::AccessAnswered { forge, request, answer: Err(why) });
        }
        Caller::Reachable { forge, request, .. } => {
            let answer = match end {
                root::SetupEnd::Stopped { .. } if let Some(full) = full => {
                    domain::ReachableAnswer::Refused(domain::ForgeRefusal::Full(full))
                }
                root::SetupEnd::Stopped { reason, .. } if reason.as_ref() == b"setup host: busy" => {
                    domain::ReachableAnswer::Refused(domain::ForgeRefusal::Busy)
                }
                root::SetupEnd::Done { .. } | root::SetupEnd::Stopped { .. } => {
                    domain::ReachableAnswer::ForgeRefused(domain::AdoptionRefusal::Unreachable)
                }
            };
            event(engine, domain::Event::ReachableAnswered { forge, request, answer });
        }
    }
    true
}
pub(crate) fn erase(engine: &mut Engine, number: u64) {
    assert!(number >= temper_protocol_records::CARRIED, "only carried rows erased");
    let owner =
        if engine.forge_records.erasing(number) { crate::forge::records::LOAD } else { engine.setup.core.name() };
    if let Some(forge) = engine.setup.pastes.remove(&number) {
        engine.setup.erases.insert(owner, forge).expect("one pending erase per forge");
    }
    if let Some(event) = engine.store.secrets(owner, Secrets::Erase { owner: SecretOwner::Application, number }) {
        super::answer(engine, event);
    }
}
pub(crate) fn reachable(engine: &mut Engine, forge: u16, request: Token, installation: Option<u64>, page: u32) {
    if github(engine, forge) {
        super::coordinator::step(engine, CoreEvent::Reachable { forge, request, installation, page });
        return;
    }
    let plan = host::Plan::Reachable {
        forge,
        installation,
        page: core::num::NonZeroU32::new(page).expect("admitted nonzero page"),
    };
    read_repositories(engine, forge, request, None, plan);
}
pub(crate) fn welcome_repository(
    engine: &mut Engine,
    forge: u16,
    request: Token,
    installation: u64,
    account: u64,
    login: Box<[u8]>,
) {
    if github(engine, forge) {
        let event = CoreEvent::Welcome { forge, request, installation, account, login };
        super::coordinator::step(engine, event);
        return;
    }
    read_repositories(
        engine,
        forge,
        request,
        Some(installation),
        host::Plan::WelcomeRepository { forge, installation, account, login },
    );
}
fn read_repositories(engine: &mut Engine, forge: u16, request: Token, welcome: Option<u64>, plan: host::Plan) {
    if let Some(why) = refusal(engine, engine.setup.reading(forge)) {
        event(
            engine,
            domain::Event::ReachableAnswered { forge, request, answer: domain::ReachableAnswer::Refused(why) },
        );
        return;
    }
    let run = engine.setup.core.name();
    engine.setup.public.insert(run, Caller::Reachable { forge, request, welcome }).expect("public room checked");
    stage(engine, run, plan);
}
/// Which read the public caller of a picker run waits on.
pub(super) fn reading(engine: &Engine, run: Token) -> (u16, temper_engine_domain_forge_setup::reading::Read) {
    use temper_engine_domain_forge_setup::reading::Read;
    let Some(Caller::Reachable { forge, welcome, .. }) = engine.setup.public.get(&run) else {
        unreachable!("Reachable has its public caller")
    };
    let read = match welcome {
        Some(installation) => Read::Welcome { installation: *installation },
        None => Read::Page,
    };
    (*forge, read)
}
pub(super) fn reached(engine: &mut Engine, run: Token, answer: domain::ReachableAnswer) {
    let Some(Caller::Reachable { forge, request, .. }) = engine.setup.public.remove(&run) else {
        unreachable!("Reachable has its public caller")
    };
    event(engine, domain::Event::ReachableAnswered { forge, request, answer });
}

/// Preserve structured failures before the diagnostic is formatted or bounded.
pub(super) fn stopped(engine: &mut Engine, run: Token, failure: &skein_forge_setup::reconcile::Failure) {
    use skein_forge_setup::reconcile::{Stage, Why};
    if let Some(Caller::Connect { stop: Some(stop), .. }) = engine.setup.public.get_mut(&run) {
        *stop = match failure.why {
            Why::NotAdmin => domain::AdminStop::NotAdmin,
            Why::Refused(status) => domain::AdminStop::Refused {
                status,
                stage: match failure.step {
                    Stage::Admin | Stage::Person => domain::SetupStage::Admin,
                    Stage::Bot => domain::SetupStage::Bot,
                    Stage::Token => domain::SetupStage::Token,
                    Stage::Org => domain::SetupStage::Org,
                    Stage::Repository => domain::SetupStage::Repository,
                    Stage::File => domain::SetupStage::File,
                    Stage::App => domain::SetupStage::App,
                    Stage::Installation => domain::SetupStage::Installation,
                    Stage::State => domain::SetupStage::State,
                },
            },
            Why::Unmarked => domain::AdminStop::Unmarked,
            Why::Missing
            | Why::BotIsAdmin
            | Why::OtherUser
            | Why::OtherApp
            | Why::Unknown
            | Why::Busy
            | Why::Crowded
            | Why::Down
            | Why::Unexpected
            | Why::Taken
            | Why::Empty
            | Why::TimedOut
            | Why::KeyForm => domain::AdminStop::Other,
        };
    }
}

/// A person's adoption asks on its path before the bot can locate it (protocol/setup/reconcile.md, 4).
pub(crate) fn adopt_access(
    engine: &mut Engine,
    forge: u16,
    request: Token,
    owner: Box<[u8]>,
    name: Box<[u8]>,
    expected: Option<NonZeroU64>,
) {
    if refusal(engine, super::lifecycle::busy(engine, forge)).is_some() {
        event(engine, domain::Event::AccessAnswered { forge, request, answer: Err(domain::AdoptionRefusal::InFlight) });
        return;
    }
    let run = engine.setup.core.name();
    engine.setup.public.insert(run, Caller::Access { forge, request }).expect("public room checked");
    stage(engine, run, host::Plan::Adopt { forge, repository: host::Repository::Path { owner, name, expected } });
}
pub(super) fn accessed(engine: &mut Engine, run: Token, answer: Result<(), domain::AdoptionRefusal>) {
    let Some(Caller::Access { forge, request }) = engine.setup.public.remove(&run) else {
        unreachable!("Adopt access has its public caller")
    };
    event(engine, domain::Event::AccessAnswered { forge, request, answer });
}
