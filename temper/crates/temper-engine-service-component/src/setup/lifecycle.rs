//! Connection sequencing and serialized installation rewrites (temper/docs/design/protocol/forge/engine.md, 1–6).
use super::{Write, answer, ended, failure_text};
use alloc::boxed::Box;
use core::num::NonZeroU64;
use jig_protocol_store::{SecretOwner, Secrets};
use skein_forge_connection as connection;
use skein_forge_setup::{host, reconcile};
use skein_lib::List;
use skein_lib::{Map, Secret, Token};
use temper_engine_domain as root;
use temper_engine_domain_forge as domain;
use temper_protocol_records::{self as records, Item};
use temper_protocol_records_forge as forge_records;
use temper_protocol_worker_wire::v1::Record;

use temper_engine_domain_forge_setup::github;
use temper_engine_domain_forge_setup::installations::Change;
use temper_engine_domain_forge_setup::local::Stop;
pub(crate) use temper_engine_domain_forge_setup::runs::Intent;
pub(super) use temper_engine_domain_forge_setup::runs::{Extra as RunExtra, Kind, kind};
use temper_engine_domain_forge_setup::setup::{Event, Plan, Setup};
pub(super) type Run = temper_engine_domain_forge_setup::runs::Run<RunExtra>;
pub(super) type Runs = temper_engine_domain_forge_setup::runs::Runs<RunExtra>;
#[derive(Debug)]
pub(super) struct Adoption {
    pub(super) next: NonZeroU64,
    pub(super) repositories: u64,
    pub(super) files: Option<AdoptionFiles>,
}
#[derive(Debug)]
pub(super) struct AdoptionFiles {
    pub(super) admin_token: Secret,
    pub(super) access: connection::Access,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum IntentSource {
    Request,
    Record,
}
/// A local forge's configuration: the coordinator keeps its start, the routing the rest.
#[derive(Debug)]
pub(super) struct Local {
    pub(crate) first: Option<Intent>,
    pub(super) first_source: IntentSource,
    pub(super) repositories: u64,
    pub(super) limits: skein_forge_setup::limits::Limits,
    pub(super) webhooks: bool,
    pub(super) bot_login: Box<[u8]>,
    pub(super) identity: crate::settings::Identity,
    pub(super) path: Box<[u8]>,
    /// The coordinator asked for the handover file to be read, and the shell has not taken it up.
    pub(super) reading: Option<Token>,
    /// The coordinator asked for the handover file to be removed, and the shell has not taken it up.
    pub(super) removing: Option<Token>,
}
pub(super) struct Lifecycle {
    pub(super) adoptions: Map<u16, Adoption>,
    pub(super) reconcile: Map<u16, Local>,
    restored: bool,
}
impl Lifecycle {
    pub(crate) const fn startup_restored(&self) -> bool {
        self.restored
    }
    pub(super) fn forget(&mut self, forge: u16) {
        self.adoptions.remove(&forge);
        self.reconcile.remove(&forge);
    }
    pub(super) fn local(&self, forge: u16) -> Option<&Local> {
        self.reconcile.get(&forge)
    }
    pub(super) fn local_mut(&mut self, forge: u16) -> Option<&mut Local> {
        self.reconcile.get_mut(&forge)
    }
    /// A start of the coordinator's has a step to take, on a forge that has not ended.
    pub(super) fn locals_due(&self, setup: &Setup, domain: &root::Domain) -> bool {
        for (forge, _) in &self.reconcile {
            if !domain.forge_ended(*forge) && setup.local_due(*forge) {
                return true;
            }
        }
        false
    }
    pub(super) fn ready(&self, setup: &Setup, limit: u32, domain: &root::Domain) -> bool {
        let runs = setup.runs();
        if self.locals_due(setup, domain) {
            return true;
        }
        for (forge, _) in &self.adoptions {
            if domain.forge_ended(*forge) {
                continue;
            }
            if runs.len() < limit && !running(runs, *forge) {
                return true;
            }
        }
        for forge in setup.installations().pending() {
            if domain.forge_ended(forge) {
                continue;
            }
            if setup.installations().wants(
                forge,
                connected_in_root(domain, forge),
                runs.len() < limit,
                running(runs, forge),
            ) {
                return true;
            }
        }
        false
    }
    pub(super) fn new(forges: u32) -> Self {
        Self { adoptions: Map::with_capacity(forges), reconcile: Map::with_capacity(forges), restored: false }
    }
}
pub(super) fn connected_in_root(root: &root::Domain, forge: u16) -> bool {
    match root.forge_connection(forge) {
        domain::Connection::Connected { .. } => true,
        domain::Connection::NotConnected
        | domain::Connection::NotSetUp
        | domain::Connection::SettingUp { .. }
        | domain::Connection::SetUpFailed { .. }
        | domain::Connection::Connecting
        | domain::Connection::Stopped { .. } => false,
    }
}
pub(crate) fn set_up_refused(
    engine: &mut crate::engine::Engine,
    forge: u16,
    request: Token,
    why: domain::SetUpRefusal,
) {
    // The link already named this fault. Ordinary refusals stay in the connector.
    engine.events.push(temper_engine_domain::Event::Forge(Box::new(domain::Event::SetUpAnswered {
        forge,
        request,
        answer: domain::SetUpAnswer::Refused(why),
    })));
}
pub(crate) fn stopped_connection(engine: &mut crate::engine::Engine, forge: u16) {
    if engine.setup.lifecycle.local(forge).is_none() {
        engine.setup.core.installations_mut().stopped(forge);
    }
}
pub(super) fn busy(engine: &crate::engine::Engine, forge: u16) -> bool {
    engine.setup.busy(forge)
}
fn running(runs: &Runs, forge: u16) -> bool {
    for (_, run) in runs {
        if run.forge == forge && run.kind != Kind::Reachable {
            return true;
        }
    }
    false
}

pub(super) fn has_app(engine: &crate::engine::Engine, forge: u16) -> bool {
    match engine.forge_records.rows.forge(forge) {
        Some(rows) => rows.has(Item::AppId) || rows.has(Item::AppSlug) || rows.has(Item::AppKey),
        None => false,
    }
}
/// Publish a checked start's initial connection state (protocol/services.md, 4.2).
pub fn state(engine: &mut crate::engine::Engine, forge: u16, state: domain::Connection) {
    if configured(engine, forge).is_none() || engine.domain.forge_ended(forge) {
        return;
    }
    engine.events.push(root::Event::Forge(Box::new(domain::Event::Connection { forge, state })));
}
pub(super) fn keep(engine: &mut crate::engine::Engine, forge: u16, item: Item, bytes: &[u8], purpose: Purpose) {
    let value = Secret::new(records::encode(item, bytes).expect("validated setup item").into_boxed_slice());
    let bound = usize::try_from(engine.setup.value_bytes).expect("record bound");
    assert!(value.expose().len() <= bound, "startup::checks::records proves every encoded setup write fits");
    assert!(engine.setup.next_write < (1_u64 << 60_u32), "setup write names fit prefix");
    let owner = Token::new(crate::tokens::SETUP | engine.setup.next_write);
    engine.setup.next_write = engine.setup.next_write.checked_add(1).expect("setup write names");
    let number = records::number(forge, item);
    engine
        .setup
        .writes
        .insert(owner, Write { forge, purpose, number, value: value.clone() })
        .ok()
        .expect("bounded setup writes");
    if let Some(terminal) = engine.store.secrets(
        owner,
        Secrets::Keep {
            owner: SecretOwner::Application,
            number,
            value: jig_protocol_store::SecretValue::Application(value),
        },
    ) {
        answer(engine, terminal);
    }
}
pub(super) enum Purpose {
    Host(Token),
    HostSecret(Token),
    /// A keep the coordinator asked for: it hears `Kept`.
    Setup(u64),
}
/// Whether the App's kept id and made mark are both valid and equal (temper/docs/design/protocol/setup/github.md, 2).
pub(super) fn app_mark(engine: &crate::engine::Engine, forge: u16) -> github::Mark {
    let Some(rows) = engine.forge_records.rows.forge(forge) else { return github::Mark { kept: false } };
    let (Ok(id), Ok(made)) = (rows.get(Item::AppId), rows.get(Item::AppMade)) else {
        return github::Mark { kept: false };
    };
    let kept = skein_forge_setup::item::app_id(id).is_some()
        && skein_forge_setup::item::app_made(made).is_some()
        && made == id;
    github::Mark { kept }
}
pub(super) fn done(engine: &mut crate::engine::Engine, token: Token, outcome: reconcile::Outcome) {
    let Some(run) = engine.setup.core.runs().get(&token) else { return };
    let (forge, kind) = (run.forge, run.kind);
    if configured(engine, forge).is_none() || engine.domain.forge_ended(forge) {
        refused(engine, token, forge, Box::from(b"forge ended".as_slice()));
        return;
    }
    if kind == Kind::Making {
        super::making::done(engine, token, outcome);
        return;
    }
    if engine.setup.core.owns(token)
        && (kind == Kind::Reachable || kind == Kind::Check || kind == Kind::LocalCreate || kind == Kind::Access)
    {
        super::coordinator::step(engine, Event::Done { run: token, outcome });
        return;
    }
    if kind == Kind::Reachable {
        reached(engine, token, outcome);
        return;
    }
    if kind == Kind::LocalTakeOver || kind == Kind::LocalReconcile {
        super::coordinator::step(engine, Event::Done { run: token, outcome });
        return;
    }
    if kind == Kind::LocalCreate {
        let reconcile::Outcome::Created { id, .. } = outcome else { unreachable!("Create returns its repository") };
        engine.setup.core.runs_mut().remove(&token).expect("created run");
        engine.events.push(root::Event::Forge(Box::new(domain::Event::FirstMade { forge, id: id.get() })));
        adopt_local(engine, forge);
        return;
    }
    if kind == Kind::Adopt {
        let adoption = engine.setup.lifecycle.adoptions.get_mut(&forge).expect("live start-time adoption");
        if adoption.next.get() < adoption.repositories {
            adoption.next = NonZeroU64::new(adoption.next.get().checked_add(1).expect("bounded repositories"))
                .expect("next repository");
        } else {
            let adoption = engine.setup.lifecycle.adoptions.remove(&forge).expect("last adoption");
            match adoption.files {
                Some(files) => crate::forge::connect(engine, forge, Ok(crate::forge::Start::Adopted(files.access))),
                None => connect_local(engine, forge),
            }
        }
    }
    if kind == Kind::Adopt {
        // An adoption ends in the routing's own tail: no coordinator caller waits on it.
        finish(engine, token, root::SetupEnd::Done { forge, outcome: root::SetupOutcome::Done });
        return;
    }
    // The page is temper's: it is held before the coordinator hears the run is done.
    if let reconcile::Outcome::Manifest { state, target, manifest } = &outcome {
        let limit = engine.setup.env.limits.body_bytes;
        let Some(page) = super::routes::form(target, manifest, limit) else {
            let failure = reconcile::Failure {
                forge,
                step: reconcile::Stage::App,
                subject: Box::from(b"manifest".as_slice()),
                why: reconcile::Why::Unexpected,
            };
            stopped(engine, token, failure);
            return;
        };
        let now = engine.setup.env.now;
        engine.setup.core.links_mut().hold_page(now, forge, state.clone(), page);
    }
    super::coordinator::step(engine, Event::Done { run: token, outcome });
}
pub(super) fn stopped(engine: &mut crate::engine::Engine, token: Token, failure: reconcile::Failure) {
    let github = match engine.setup.core.runs().get(&token) {
        Some(run) => github::is_github(run.kind) || engine.setup.core.owns(token),
        None => engine.setup.core.owns(token),
    };
    if github {
        super::coordinator::step(engine, Event::Stop { run: token, failure });
        return;
    }
    let Some(run) = engine.setup.core.runs().get(&token) else { return };
    if engine.domain.forge_ended(run.forge) {
        let forge = run.forge;
        refused(engine, token, forge, Box::from(b"forge ended".as_slice()));
        return;
    }
    if run.kind == Kind::Making {
        super::making::stopped(engine, token, failure);
        return;
    }
    if run.kind == Kind::Reachable {
        engine.setup.core.runs_mut().remove(&token);
        super::public::reached(engine, token, temper_engine_domain_forge_setup::reading::stopped(failure.why));
        return;
    }
    if run.kind == Kind::LocalCreate {
        create_stopped(engine, token, failure);
        return;
    }
    if run.kind == Kind::Adopt {
        engine.setup.lifecycle.adoptions.remove(&run.forge);
    }
    if run.kind == Kind::LocalReconcile || run.kind == Kind::LocalTakeOver {
        super::coordinator::step(engine, Event::Stop { run: token, failure });
        return;
    }
    if run.kind == Kind::Adopt && engine.setup.lifecycle.local(run.forge).is_some() {
        let forge = run.forge;
        engine.setup.core.runs_mut().remove(&token);
        let stop = Stop::Stopped { plan: Plan::Adopt, stage: failure.step, why: failure.why };
        super::coordinator::step(engine, Event::LocalStopped { forge, stop });
        return;
    }
    finish(engine, token, root::SetupEnd::Stopped { forge: failure.forge, reason: failure_text(&failure) });
}
fn finish(engine: &mut crate::engine::Engine, token: Token, end: root::SetupEnd) {
    let run = engine.setup.core.runs_mut().remove(&token).expect("terminal setup run");
    let stopped = match end {
        root::SetupEnd::Stopped { .. } => true,
        root::SetupEnd::Done { .. } => false,
    };
    if !run.internal || stopped {
        ended(engine, token, end);
    }
}
pub(super) fn kept(engine: &mut crate::engine::Engine, purpose: Purpose) {
    match &purpose {
        Purpose::Host(run) | Purpose::HostSecret(run) => {
            if !engine.setup.core.runs().contains_key(run) {
                return;
            }
        }
        Purpose::Setup(_) => {}
    }
    match purpose {
        Purpose::HostSecret(run) => {
            let forge = engine.setup.core.runs().get(&run).expect("a plan waits on its secret").forge;
            if connected_in_root(&engine.domain, forge) {
                hand_secret(engine, forge);
            }
            engine.setup.down(host::Request::Answer { run, answer: host::Answer::Written });
        }
        Purpose::Host(run) => engine.setup.down(host::Request::Answer { run, answer: host::Answer::Written }),
        Purpose::Setup(keep) => super::coordinator::step(engine, Event::Kept { keep }),
    }
}
pub(super) fn configured(engine: &crate::engine::Engine, number: u16) -> Option<&crate::settings::Forge> {
    if !engine.setup.served.contains_key(&number)
        && !engine.setup.unserved.contains_key(&number)
        && !engine.setup.core.installations().marked(number)
        && !engine.setup.lifecycle.reconcile.contains_key(&number)
        && !engine.setup.lifecycle.adoptions.contains_key(&number)
    {
        return None;
    }
    engine.workers.forges.get(number)
}
pub(super) fn connect(engine: &mut crate::engine::Engine, forge: u16) {
    let Some(config) = configured(engine, forge) else { return };
    let kind = match config.kind {
        crate::settings::Kind::Forgejo => connection::settings::Kind::Forgejo,
        crate::settings::Kind::GitHub => connection::settings::Kind::GitHub,
    };
    let expected = forge_records::origin(kind, &config.api);
    let access = match engine.forge_records.rows.forge(forge) {
        Some(rows) => forge_records::access(kind, &expected, rows, &engine.forge_records.bounds, engine.forge.webhooks),
        None => Err(forge_records::NotConnected::NoRecords),
    };
    let start = match access {
        Ok(start) => {
            if kind == connection::settings::Kind::Forgejo
                && let Some(rows) = engine.forge_records.rows.forge(forge)
                && let Ok(token) = rows.get(Item::GitToken)
            {
                crate::forge::tokens::identity(engine, forge, Secret::new(Box::from(token)));
            }
            Ok(crate::forge::Start::Restored(start))
        }
        Err(why) => Err(why),
    };
    crate::forge::connect(engine, forge, start);
}
pub(super) fn accepted(engine: &crate::engine::Engine, forge: u16) -> Box<[u64]> {
    if let Some(rows) = engine.forge_records.rows.forge(forge)
        && let Ok(bytes) = rows.get(Item::Accepted)
    {
        return skein_forge_setup::item::accepted(bytes, engine.forge_records.bounds.installations)
            .expect("kept accepted set");
    }
    Box::new([])
}
pub(crate) fn connected(engine: &mut crate::engine::Engine, forge: u16) {
    if configured(engine, forge).is_none() || engine.domain.forge_ended(forge) {
        return;
    }
    let Some(config) = configured(engine, forge) else { return };
    let github = config.kind == crate::settings::Kind::GitHub;
    let (id, login) = if github {
        let rows = engine.forge_records.rows.forge(forge).expect("Connected has records");
        let id =
            skein_forge_setup::item::user(rows.get(Item::User).expect("connected User")).expect("valid User").get();
        let slug = rows.get(Item::AppSlug).expect("connected slug");
        let mut login =
            skein_lib::Writer::new(slug.len().checked_add(domain::BOT_LOGIN_SUFFIX.len()).expect("bot login"));
        login.put(slug).expect("slug room");
        login.put(domain::BOT_LOGIN_SUFFIX).expect("suffix room");
        (id, login.finish())
    } else if let Some(local) = engine.setup.lifecycle.local(forge) {
        let rows = engine.forge_records.rows.forge(forge).expect("Connected has records");
        let id =
            skein_forge_setup::item::user(rows.get(Item::User).expect("connected User")).expect("valid User").get();
        (id, local.bot_login.clone())
    } else {
        // A connected Forgejo uses its record-backed identity.
        let mut login = Box::from([]);
        if let Some((_, value)) = engine.values.identities.newest(config.identity) {
            let mut reader = skein_lib::Reader::new(value.expose());
            let identity = temper_protocol_worker_wire::v1::Identity::decode(
                &temper_protocol_worker_wire::v1::CEILINGS,
                &mut reader,
            )
            .expect("configured identity");
            login = identity.login;
        }
        (config.user, login)
    };
    state(engine, forge, domain::Connection::Connected { id, login });
    if github {
        crate::forge::tokens::connected(engine, forge);
        super::coordinator::step(engine, Event::Connected { forge });
    }
}
/// A minted token fills the public account without changing suspension or acceptance.
pub(crate) fn installation_account(
    engine: &mut crate::engine::Engine,
    forge: u16,
    installation: u64,
    account: &connection::Account,
) {
    let account = (account.id, account.login.clone());
    super::coordinator::step(engine, Event::Account { forge, id: installation, account });
}
pub(crate) fn installation(
    engine: &mut crate::engine::Engine,
    forge: u16,
    installation: u64,
    account: Option<connection::Account>,
    change: connection::Change,
) {
    if configured(engine, forge).is_none() || !engine.setup.served.contains_key(&forge) {
        return;
    }
    let change = match change {
        connection::Change::Created => Change::Created,
        connection::Change::Deleted => Change::Deleted,
        connection::Change::Suspended => Change::Suspended,
        connection::Change::Unsuspended => Change::Unsuspended,
        connection::Change::Renamed => Change::Renamed,
        connection::Change::Repositories => Change::Repositories,
    };
    let account = match account {
        Some(account) => Some((account.id, account.login)),
        None => None,
    };
    super::coordinator::step(engine, Event::Installation { forge, id: installation, account, change });
}
pub(super) fn advance(engine: &mut crate::engine::Engine) {
    if engine.setup.closing || engine.drain.is_some() || engine.end.is_some() || engine.setup.component.is_none() {
        return;
    }
    let forges = engine.workers.forges.numbers();
    for forge in &forges {
        if engine.domain.forge_ended(*forge) {
            continue;
        }
        if engine.events.room() < 4 || engine.notes.room() == 0 {
            continue;
        }
        // A start's due step is the coordinator's, on its tick below.
        if super::making::retry(engine, *forge) || engine.setup.core.local_due(*forge) {
            continue;
        }
        if busy(engine, *forge) {
            continue;
        }
        if super::making::pull(engine, *forge) {
            continue;
        }
        if engine.setup.lifecycle.adoptions.contains_key(forge) {
            let Some(repository) = adoption_repository(engine, *forge) else {
                continue;
            };
            let run = engine.setup.core.name();
            if !engine.setup.served.contains_key(forge) {
                let reason = *engine.setup.unserved.get(forge).expect("configured setup exclusion");
                engine.setup.lifecycle.adoptions.remove(forge);
                ended(engine, run, root::SetupEnd::Stopped { forge: *forge, reason: Box::from(reason) });
                continue;
            }
            engine
                .setup
                .core
                .runs_mut()
                .insert(
                    run,
                    Run {
                        forge: *forge,
                        kind: Kind::Adopt,
                        internal: true,
                        extra: RunExtra {
                            making: None,
                            words: None,
                            first: None,
                            previous: domain::Connection::NotConnected,
                        },
                    },
                )
                .expect("admitted adoption");
            super::run_plan(
                engine,
                run,
                host::Plan::Adopt { forge: *forge, repository: host::Repository::Id(repository) },
            );
        }
    }
    // What the GitHub forges are due: the coordinator's.
    super::coordinator::tick(engine, true);
}

#[expect(clippy::disallowed_macros, reason = "Stopped has no credential; diagnostic boundary")]
pub(crate) fn stopped_text(why: connection::Stopped) -> Box<[u8]> {
    alloc::format!("{why:?}").into_bytes().into_boxed_slice()
}

pub(super) fn refused(engine: &mut crate::engine::Engine, run: Token, forge: u16, reason: Box<[u8]>) {
    if let Some(active) = engine.setup.core.runs().get(&run) {
        engine.setup.lifecycle.adoptions.remove(&forge);
        let end = root::SetupEnd::Stopped { forge, reason };
        if github::is_github(active.kind) || engine.setup.core.owns(run) {
            super::coordinator::step(engine, Event::Ended { run, end, full: None });
        } else {
            finish(engine, run, end);
        }
    } else {
        ended(engine, run, root::SetupEnd::Stopped { forge, reason });
    }
}

/// Called after the start mark and secret bootstrap, before fresh reads need their connections.
pub(crate) fn restored(engine: &mut crate::engine::Engine) {
    if engine.setup.lifecycle.restored {
        return;
    }
    engine.setup.lifecycle.restored = true;
    super::coordinator::step(engine, Event::Restored);
}
fn adoption_repository(engine: &mut crate::engine::Engine, forge: u16) -> Option<NonZeroU64> {
    if engine.setup.core.runs().len() == engine.setup.env.limits.runs {
        return None;
    }
    let adoption = engine.setup.lifecycle.adoptions.get(&forge).expect("pending adoption");
    if adoption.files.is_some() {
        return Some(adoption.next);
    }
    let adopted = engine.domain.adopted_ids(forge);
    for id in adoption.next.get()..=adoption.repositories {
        if !adopted.contains(&id) {
            let next = NonZeroU64::new(id).expect("seeded repository");
            engine.setup.lifecycle.adoptions.get_mut(&forge).expect("local adoption").next = next;
            return Some(next);
        }
    }
    engine.setup.lifecycle.adoptions.remove(&forge);
    connect_local(engine, forge);
    None
}
/// Reconcile's Origin is durable before the first repository can be made.
pub(super) fn create_local(engine: &mut crate::engine::Engine, forge: u16) -> bool {
    let local = engine.setup.lifecycle.local_mut(forge).expect("reconciled local");
    let Some(first) = local.first.take() else { return false };
    let starter = host::File {
        path: temper_forge_setup::STARTER_PATH.into(),
        content: temper_forge_setup::starter_workflow(&first.label).expect("admitted runner label"),
    };
    let files: Box<[host::File]> = if first.playground {
        Box::new([
            starter,
            host::File {
                path: temper_forge_setup::PLAYGROUND_PATH.into(),
                content: temper_forge_setup::PLAYGROUND_MAIN.into(),
            },
        ])
    } else if first.sample {
        Box::new([
            host::File {
                path: temper_forge_setup::SAMPLE_HELLO_PATH.into(),
                content: temper_forge_setup::SAMPLE_HELLO.into(),
            },
            host::File {
                path: temper_forge_setup::SAMPLE_TEST_PATH.into(),
                content: temper_forge_setup::SAMPLE_TEST.into(),
            },
            host::File {
                path: temper_forge_setup::STARTER_PATH.into(),
                content: temper_forge_setup::sample_workflow(&first.label).expect("admitted runner label"),
            },
        ])
    } else {
        Box::new([starter])
    };
    let plan = host::Plan::Create { forge, org: first.org.clone(), repository: first.repository.clone(), files };
    assert!(
        skein_forge_setup::given::check_create(&local.limits, engine.setup.env.limits.string_bytes, &plan).is_ok(),
        "SetUp admission and the starter profile prove Create's inputs"
    );
    let run = engine.setup.core.name();
    engine
        .setup
        .core
        .runs_mut()
        .insert(
            run,
            Run {
                forge,
                kind: Kind::LocalCreate,
                internal: true,
                extra: RunExtra {
                    making: None,
                    words: None,
                    first: Some(first),
                    previous: domain::Connection::NotConnected,
                },
            },
        )
        .expect("reconcile released its run slot");
    super::run_plan(engine, run, plan);
    true
}
#[expect(clippy::disallowed_macros, reason = "closed credential-free Create diagnostic")]
fn create_stopped(engine: &mut crate::engine::Engine, token: Token, failure: reconcile::Failure) {
    let run = engine.setup.core.runs_mut().get_mut(&token).expect("stopped Create");
    let forge = run.forge;
    let first = run.extra.first.take().expect("Create retains the admitted names");
    let step = match failure.step {
        reconcile::Stage::Admin => domain::CreateStep::Admin,
        reconcile::Stage::Org => domain::CreateStep::Org,
        reconcile::Stage::Repository => domain::CreateStep::Repository,
        reconcile::Stage::File => domain::CreateStep::File,
        reconcile::Stage::Bot
        | reconcile::Stage::Token
        | reconcile::Stage::App
        | reconcile::Stage::Installation
        | reconcile::Stage::Person
        | reconcile::Stage::State => unreachable!("host Create stopped outside its stages"),
    };
    let suffix = alloc::format!(": {:?} ({:?})", failure.step, failure.why);
    let length = first
        .org
        .len()
        .checked_add(first.repository.len())
        .expect("bounded Create names")
        .checked_add(8)
        .expect("bounded Create prefix")
        .checked_add(suffix.len())
        .expect("bounded Create diagnostic");
    let mut why = skein_lib::Writer::new(length);
    for part in [b"making ".as_slice(), &first.org, b"/", &first.repository, suffix.as_bytes()] {
        why.put(part).expect("measured Create diagnostic");
    }
    let why = bounded_reason(why.finish());
    engine.notes.push(crate::Note::ForgeSetupStopped {
        number: forge,
        why: crate::SetupStopped::Stopped {
            plan: crate::SetupPlan::Create,
            step: crate::SetupStep { stage: failure.step, why: failure.why },
        },
    });
    engine.events.push(root::Event::Forge(Box::new(domain::Event::FirstFailed { forge, step })));
    engine.setup.core.runs_mut().remove(&token).expect("stopped local Create");
    state(engine, forge, domain::Connection::SetUpFailed { why });
}
pub(super) fn adopt_local(engine: &mut crate::engine::Engine, forge: u16) {
    if configured(engine, forge).is_none() || engine.domain.forge_ended(forge) {
        return;
    }
    let repositories = engine.setup.lifecycle.local(forge).expect("reconciled local").repositories;
    if repositories == 0 {
        connect_local(engine, forge);
        return;
    }
    engine
        .setup
        .lifecycle
        .adoptions
        .insert(forge, Adoption { next: NonZeroU64::new(1).expect("first repository"), repositories, files: None })
        .expect("one adoption per local fake");
}
/// A kept secret reaches a connected forge before its plan makes the hook
/// (temper/docs/design/protocol/setup/reconcile.md, 4).
fn hand_secret(engine: &mut crate::engine::Engine, forge: u16) {
    let Some(config) = configured(engine, forge) else { return };
    let expected = forge_records::origin(connection::settings::Kind::Forgejo, &config.api);
    let rows = engine.forge_records.rows.forge(forge).expect("connected forge records");
    let local = engine.setup.lifecycle.local(forge).expect("local connection");
    let start = forge_records::access(
        connection::settings::Kind::Forgejo,
        &expected,
        rows,
        &engine.forge_records.bounds,
        local.webhooks,
    );
    let start = match start {
        Ok(start) => Ok(crate::forge::Start::Restored(start)),
        Err(why) => Err(why),
    };
    crate::forge::connect(engine, forge, start);
}

pub(super) fn connect_local(engine: &mut crate::engine::Engine, forge: u16) {
    if configured(engine, forge).is_none() || engine.domain.forge_ended(forge) {
        return;
    }
    let Some(config) = configured(engine, forge) else { return };
    let expected = forge_records::origin(connection::settings::Kind::Forgejo, &config.api);
    let rows = engine.forge_records.rows.forge(forge).expect("reconciled records");
    let local = engine.setup.lifecycle.local_mut(forge).expect("local connection");
    let start = forge_records::access(
        connection::settings::Kind::Forgejo,
        &expected,
        rows,
        &engine.forge_records.bounds,
        local.webhooks,
    );
    let start = match start {
        Ok(start) => start,
        Err(why) => {
            crate::forge::connect(engine, forge, Err(why));
            return;
        }
    };
    let token = rows.get(Item::GitToken).expect("reconciled GitToken");
    assert!(
        skein_forge_setup::item::fits(skein_forge_setup::item::Item::GitToken, token, &engine.forge_records.bounds),
        "kept GitToken validated"
    );
    {
        local.identity.token = Secret::new(Box::from(token));
        let value = crate::translate::identity(&local.identity, &engine.workers.encoding.limits)
            .expect("checked identity bounds");
        local.identity.token = Secret::new(Box::new([]));
        let number = local.identity.number;
        let generation = engine.values.identities.put(number, value);
        engine.events.push(root::Event::Credential {
            number,
            generation,
            valid: skein_lib::Duration::from_nanos(u64::MAX),
        });
    }
    crate::forge::connect(engine, forge, Ok(crate::forge::Start::Restored(start)));
}

/// The client's setup reason is at most 256 bytes, including UTF-8 boundaries.
#[expect(clippy::disallowed_methods, reason = "the diagnostic boundary cuts text at a UTF-8 character boundary")]
pub(super) fn bounded_reason(text: Box<[u8]>) -> Box<[u8]> {
    let text = core::str::from_utf8(&text).expect("diagnostic is UTF-8");
    let mut end = text.len().min(256);
    while !text.is_char_boundary(end) {
        end = end.checked_sub(1).expect("a character starts before the bound");
    }
    Box::from(text.as_bytes().get(..end).expect("bounded character boundary"))
}
/// The box's preparation may create a fresh token on every ask.
pub(crate) fn started(engine: &mut crate::engine::Engine, forge: u16) {
    if configured(engine, forge).is_none() || engine.domain.forge_ended(forge) {
        return;
    }
    if engine.setup.closing || engine.drain.is_some() || engine.end.is_some() {
        return;
    }
    super::coordinator::step(engine, Event::LocalStarted { forge });
}
pub(crate) fn take_read(engine: &mut crate::engine::Engine) -> Option<crate::HandoverRead> {
    if engine.setup.closing || engine.drain.is_some() || engine.end.is_some() {
        return None;
    }
    for entry in engine.workers.forges.iter() {
        let forge = entry.number;
        if configured(engine, forge).is_none() || engine.domain.forge_ended(forge) {
            continue;
        }
        if let Some(local) = engine.setup.lifecycle.local_mut(forge)
            && let Some(run) = local.reading.take()
        {
            return Some(crate::HandoverRead { forge, run, path: local.path.clone(), max: engine.setup.value_bytes });
        }
    }
    None
}
pub(crate) fn read(
    engine: &mut crate::engine::Engine,
    forge: u16,
    run: Token,
    answer: Result<Option<Secret>, crate::HandoverUnread>,
) {
    if configured(engine, forge).is_none() || engine.domain.forge_ended(forge) {
        return;
    }
    if engine.setup.closing || engine.drain.is_some() || engine.end.is_some() {
        return;
    }
    let result = match answer {
        Ok(value) => {
            // Shell inputs are bounded again at the service boundary before retention.
            if let Some(value) = &value
                && value.expose().len() > usize::try_from(engine.setup.value_bytes).expect("record bound")
            {
                Err(crate::HandoverUnread::TooLarge)
            } else {
                Ok(value)
            }
        }
        Err(why) => Err(why),
    };
    super::coordinator::step(engine, Event::HandoverRead { forge, run, result });
}
pub(crate) fn take_removal(engine: &mut crate::engine::Engine) -> Option<crate::HandoverRemoval> {
    if engine.setup.closing || engine.drain.is_some() || engine.end.is_some() {
        return None;
    }
    for entry in engine.workers.forges.iter() {
        let forge = entry.number;
        if configured(engine, forge).is_none() || engine.domain.forge_ended(forge) {
            continue;
        }
        if let Some(local) = engine.setup.lifecycle.local_mut(forge)
            && let Some(run) = local.removing.take()
        {
            return Some(crate::HandoverRemoval { forge, run, path: local.path.clone() });
        }
    }
    None
}
pub(crate) fn removed(engine: &mut crate::engine::Engine, forge: u16, run: Token, result: Result<(), i32>) {
    if configured(engine, forge).is_none() || engine.domain.forge_ended(forge) {
        return;
    }
    if engine.setup.closing || engine.drain.is_some() || engine.end.is_some() {
        return;
    }
    super::coordinator::step(engine, Event::HandoverRemoved { forge, run, result });
}

pub(crate) fn first(engine: &mut crate::engine::Engine, forge: u16, first: domain::SetUpFirst) {
    if configured(engine, forge).is_none() || engine.domain.forge_ended(forge) {
        return;
    }
    if let Some(local) = engine.setup.lifecycle.local_mut(forge) {
        local.first = match first {
            domain::SetUpFirst::Empty { org, repository, playground, sample } => {
                Some(Intent { playground, sample, label: b"temper-host".as_slice().into(), org, repository })
            }
            domain::SetUpFirst::Copies { .. } | domain::SetUpFirst::Nothing => None,
        };
    }
}

fn reached(engine: &mut crate::engine::Engine, token: Token, outcome: reconcile::Outcome) {
    engine.setup.core.runs_mut().remove(&token);
    let (forge, read) = super::public::reading(engine, token);
    let answer =
        temper_engine_domain_forge_setup::reading::done(forge, read, outcome, engine.env.limits.forge.name_bytes);
    super::public::reached(engine, token, answer);
}

/// A failed store completion ends held callers before the service stops.
pub(super) fn writes_failed(engine: &mut crate::engine::Engine) {
    let mut runs = List::with_capacity(engine.setup.core.runs().len());
    for (token, run) in engine.setup.core.runs() {
        let mut admin = false;
        for (_, carry) in &engine.setup.carries {
            admin = admin || carry.admin && carry.run == Some(*token);
        }
        if admin || run.kind == Kind::Check {
            runs.push(*token).expect("active admin runs");
        }
    }
    for token in runs.into_boxed() {
        let forge = engine.setup.core.runs().get(&token).expect("active run").forge;
        // A failed store stops iteration, so the root cannot route this end's erase.
        let mut number = None;
        for (_, carry) in &engine.setup.carries {
            if carry.run == Some(token) {
                number = Some(carry.number);
            }
        }
        if let Some(number) = number {
            super::public::erase(engine, number);
        }
        refused(engine, token, forge, Box::from(b"forge records could not be kept".as_slice()));
    }
    engine.setup.writes = Map::with_capacity(
        engine.setup.env.limits.runs.checked_add(engine.setup.env.limits.forges).expect("setup writes"),
    );
}
