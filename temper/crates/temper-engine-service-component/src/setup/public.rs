//! Public Check, Paste and Install; carried bytes stay beside the host (protocol/forge/engine.md, 6).
use crate::engine::Engine;
use alloc::boxed::Box;
use core::num::NonZeroU64;
use jig_domain_core::Carried;
use jig_protocol_store::{CarriedKind, Event, SecretOwner, SecretValue, Secrets};
use skein_forge_setup::host;
use skein_lib::{Secret, Time, Token};
use temper_engine_domain as root;
use temper_engine_domain_forge as domain;

#[derive(Debug)]
pub(super) enum Caller {
    Manifest { forge: u16, request: Token, back: Option<Box<[u8]>> },
    Redirect { forge: u16, call: Token, back: Option<Box<[u8]>>, held: Option<Box<[u8]>> },
    // Admin runs start with Other for local failures; skein failures replace it.
    Connect { forge: u16, request: Token, number: u64, pasted: Option<Pasted>, stop: Option<domain::AdminStop> },
    Install { forge: u16, request: Token, back: Option<Box<[u8]>> },
    AcceptAsked { forge: u16, request: Token, installation: u64, stop: domain::AdoptionRefusal },
    Accept { forge: u16, call: Token, back: Option<Box<[u8]>>, held: Option<Box<[u8]>> },
    Access { forge: u16, request: Token },
    Reachable { forge: u16, request: Token, welcome: Option<u64> },
}
#[derive(Debug)]
pub(super) enum Pasted {
    App(Secret),
    Admin(Secret),
    Tokens(Box<[(u16, Secret)]>),
}
pub(super) struct ReturnTo {
    pub(super) forge: u16,
    pub(super) state: Box<[u8]>,
    pub(super) back: Option<Box<[u8]>>,
    pub(super) until: Time,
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
    let run = super::lifecycle::next_run(&mut engine.setup.lifecycle);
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
        .runs
        .insert(
            run,
            super::lifecycle::Run {
                making: None,
                words: None,
                forge,
                first,
                kind: super::lifecycle::Kind::AdminReconcile,
                internal: false,
                previous: engine.domain.forge_connection(forge),
            },
        )
        .expect("public run room checked");
    if let Some(reason) = failure {
        super::lifecycle::refused(engine, run, forge, Box::from(reason));
    } else {
        super::run_plan(engine, run, host::Plan::Reconcile { forge, adopted: Box::new([]) });
    }
}
pub(crate) fn connect(engine: &mut Engine, forge: u16, request: Token, app: NonZeroU64, carried: Carried) {
    if let Some(why) = refusal(engine, super::lifecycle::busy(engine, forge)) {
        event(engine, domain::Event::ConnectAnswered { forge, request, answer: domain::ConnectAnswer::Refused(why) });
        return;
    }
    let run = super::lifecycle::next_run(&mut engine.setup.lifecycle);
    event(engine, domain::Event::ConnectAnswered { forge, request, answer: domain::ConnectAnswer::Connecting });
    let value = engine.store.secrets(run, Secrets::Get { owner: SecretOwner::Application, number: carried.number });
    let parsed = match value {
        Some(Event::Secret { value: Some(SecretValue::Carried { kind: CarriedKind::Value, value }), .. }) => {
            if skein_lib::sha256::digest(value.expose()) == carried.digest {
                pasted(value.expose(), 11, b"the pasted value is not a key")
            } else {
                Err(b"the pasted value changed".as_slice())
            }
        }
        Some(_) | None => Err(b"the pasted value changed".as_slice()),
    };
    let (pasted, failure) = match parsed {
        Ok(pem) => (Some(Pasted::App(pem)), None),
        Err(reason) => (None, Some(reason)),
    };
    engine
        .setup
        .public
        .insert(run, Caller::Connect { forge, request, number: carried.number, pasted, stop: None })
        .expect("public room checked");
    if let Some(reason) = failure {
        super::ended(engine, run, root::SetupEnd::Stopped { forge, reason: Box::from(reason) });
    } else {
        stage(engine, run, host::Plan::Paste { forge, app });
    }
}
/// A connected Forgejo checks the carried tokens before keeping any of them.
pub(crate) fn tokens_connect(engine: &mut Engine, forge: u16, request: Token, carried: Carried) {
    if let Some(why) = refusal(engine, super::lifecycle::busy(engine, forge)) {
        event(engine, domain::Event::ConnectAnswered { forge, request, answer: domain::ConnectAnswer::Refused(why) });
        return;
    }
    let run = super::lifecycle::next_run(&mut engine.setup.lifecycle);
    event(engine, domain::Event::ConnectAnswered { forge, request, answer: domain::ConnectAnswer::Connecting });
    let value = engine.store.secrets(run, Secrets::Get { owner: SecretOwner::Application, number: carried.number });
    let parsed = match value {
        Some(Event::Secret { value: Some(SecretValue::Carried { kind: CarriedKind::Value, value }), .. })
            if skein_lib::sha256::digest(value.expose()) == carried.digest =>
        {
            tokens(value.expose(), false)
        }
        Some(_) | None => Err(b"the pasted value changed".as_slice()),
    };
    let (pasted, failure) = match parsed {
        Ok(items) => (Some(Pasted::Tokens(items)), None),
        Err(reason) => (None, Some(reason)),
    };
    engine
        .setup
        .public
        .insert(run, Caller::Connect { forge, request, number: carried.number, pasted, stop: None })
        .expect("public room checked");
    if let Some(reason) = failure {
        super::ended(engine, run, root::SetupEnd::Stopped { forge, reason: Box::from(reason) });
    } else {
        stage(engine, run, host::Plan::Check { forge });
    }
}
/// Replace checks the new values against the forge's kept identity (protocol/forge/engine.md, 2).
pub(crate) fn replace(engine: &mut Engine, forge: u16, request: Token, carried: Carried) {
    if let Some(why) = refusal(engine, super::lifecycle::busy(engine, forge)) {
        event(engine, domain::Event::ConnectAnswered { forge, request, answer: domain::ConnectAnswer::Refused(why) });
        return;
    }
    let run = super::lifecycle::next_run(&mut engine.setup.lifecycle);
    event(engine, domain::Event::ConnectAnswered { forge, request, answer: domain::ConnectAnswer::Connecting });
    let value = engine.store.secrets(run, Secrets::Get { owner: SecretOwner::Application, number: carried.number });
    let parsed = match value {
        Some(Event::Secret { value: Some(SecretValue::Carried { kind: CarriedKind::Value, value }), .. })
            if skein_lib::sha256::digest(value.expose()) == carried.digest =>
        {
            replacement(engine, forge, value.expose())
        }
        Some(_) | None => Err(b"the pasted value changed".as_slice()),
    };
    let (pasted, plan, failure) = match parsed {
        Ok((pasted, plan)) => (Some(pasted), Some(plan), None),
        Err(reason) => (None, None, Some(reason)),
    };
    engine
        .setup
        .public
        .insert(run, Caller::Connect { forge, request, number: carried.number, pasted, stop: None })
        .expect("public room checked");
    if let Some(reason) = failure {
        super::ended(engine, run, root::SetupEnd::Stopped { forge, reason: Box::from(reason) });
    } else if let Some(plan) = plan {
        stage(engine, run, plan);
    }
}
fn replacement(engine: &Engine, forge: u16, bytes: &[u8]) -> Result<(Pasted, host::Plan), &'static [u8]> {
    let config = engine.workers.forges.get(forge).expect("admitted replacement has a forge");
    match config.kind {
        crate::settings::Kind::Forgejo => Ok((Pasted::Tokens(tokens(bytes, true)?), host::Plan::Check { forge })),
        crate::settings::Kind::GitHub => {
            let key = pasted(bytes, 11, b"the pasted value is not a key")?;
            let unreadable = b"its records are unreadable".as_slice();
            let rows = engine.forge_records.rows.forge(forge).ok_or(unreadable)?;
            let bytes = rows.get(temper_protocol_records::Item::AppId).or(Err(unreadable))?;
            let app = skein_forge_setup::item::app_id(bytes).ok_or(unreadable)?;
            Ok((Pasted::App(key), host::Plan::Paste { forge, app }))
        }
    }
}
#[expect(clippy::type_complexity, reason = "the bundle keeps the codec item list and the refusal words")]
fn tokens(bytes: &[u8], replacing: bool) -> Result<Box<[(u16, Secret)]>, &'static [u8]> {
    let invalid = b"the pasted values are not a Forgejo's tokens".as_slice();
    let items = match temper_protocol_records::decode_pasted(bytes) {
        Ok(items) => items,
        Err(temper_protocol_records::PastedError::Version) => {
            return Err(temper_protocol_records::PastedError::Version.message());
        }
        Err(temper_protocol_records::PastedError::Unreadable) => return Err(invalid),
    };
    let (mut api, mut git) = (false, false);
    for (code, value) in &items {
        if value.expose().is_empty() {
            return Err(invalid);
        }
        match code {
            2 => api = true,
            3 => git = true,
            5 => {}
            _ => return Err(invalid),
        }
    }
    if (api && git) || (replacing && (api || git)) { Ok(items) } else { Err(invalid) }
}
/// Check's token failures use the connected Forgejo's words (protocol/forge/engine.md, 2).
pub(super) fn tokens_failure(
    engine: &Engine,
    run: Token,
    failure: &skein_forge_setup::reconcile::Failure,
) -> Option<Box<[u8]>> {
    use skein_forge_setup::reconcile::Why;
    let Some(Caller::Connect { forge, pasted: Some(Pasted::Tokens(_)), .. }) = engine.setup.public.get(&run) else {
        return None;
    };
    let words = match (failure.subject.as_ref(), failure.why) {
        (b"git", Why::OtherUser) => b"the git token answers as another user than the API token".as_slice(),
        (b"api", Why::OtherUser) => {
            let bot = engine.workers.forges.bot_login(*forge)?;
            let prefix = b"the tokens answer as another user than ";
            let suffix = b", this forge's: connect that user as a new forge";
            let fixed = prefix.len().checked_add(suffix.len()).expect("stop framing");
            let room = 256_usize.checked_sub(fixed).expect("stop login room");
            let login = skein_lib::bytes::utf8_prefix(bot, room);
            let mut writer = skein_lib::Writer::new(fixed.checked_add(login.len()).expect("bounded stop"));
            writer.put(prefix).expect("measured stop");
            writer.put(login).expect("measured stop");
            writer.put(suffix).expect("measured stop");
            return Some(writer.finish());
        }
        (b"api", Why::BotIsAdmin) => b"the API token is a site admin's: give the tokens of a user that is not one",
        (b"api", Why::Refused(_)) => b"Forgejo refused the API token",
        (b"git", Why::Refused(_)) => b"Forgejo refused the git token",
        _ => return None,
    };
    Some(Box::from(words))
}
pub(crate) fn manifest(engine: &mut Engine, forge: u16, request: Token, back: Option<Box<[u8]>>) {
    if let Some(why) = refusal(engine, super::lifecycle::busy(engine, forge)) {
        event(engine, domain::Event::ConnectAnswered { forge, request, answer: domain::ConnectAnswer::Refused(why) });
        return;
    }
    let run = super::lifecycle::next_run(&mut engine.setup.lifecycle);
    engine.setup.public.insert(run, Caller::Manifest { forge, request, back }).expect("public room checked");
    stage(engine, run, host::Plan::Manifest { forge, target: skein_forge_setup::github::manifest::Target::Personal });
}
fn manifest_link(engine: &Engine, forge: u16, state: &[u8], page: bool) -> Box<[u8]> {
    let number = skein_lib::Decimal::of(u64::from(forge));
    let prefix = if page { b"/".as_slice() } else { engine.setup.listener.as_ref() };
    let parts = [prefix, b"forges/", number.as_bytes(), b"/github/manifest?state=", state];
    let mut size = 0_usize;
    for part in parts {
        size = size.checked_add(part.len()).expect("bounded manifest link");
    }
    let mut writer = skein_lib::Writer::new(size);
    for part in parts {
        writer.put(part).expect("measured manifest link");
    }
    writer.finish()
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
pub(crate) fn install(engine: &mut Engine, forge: u16, request: Token, back: Option<Box<[u8]>>) {
    // The engine's own run on the forge holds an Install rather than refusing it (protocol/setup/reconcile.md, 1).
    let held = engine.setup.busy_internally(forge) && engine.setup.public.len() < engine.setup.public.capacity();
    if !held && let Some(why) = refusal(engine, super::lifecycle::busy(engine, forge)) {
        event(
            engine,
            domain::Event::InstallAnswered {
                forge,
                request,
                answer: domain::InstallAnswer::Refused(why),
                stopped: None,
            },
        );
        return;
    }
    let run = super::lifecycle::next_run(&mut engine.setup.lifecycle);
    engine.setup.public.insert(run, Caller::Install { forge, request, back }).expect("public room checked");
    stage(engine, run, host::Plan::Install { forge });
}
pub(crate) fn accept(engine: &mut Engine, forge: u16, request: Token, installation: NonZeroU64) {
    if let Some(why) = refusal(engine, super::lifecycle::busy(engine, forge)) {
        event(
            engine,
            domain::Event::AcceptAnswered { forge, request, answer: domain::AcceptAnswer::Refused(why), stopped: None },
        );
        return;
    }
    let run = super::lifecycle::next_run(&mut engine.setup.lifecycle);
    engine
        .setup
        .public
        .insert(
            run,
            Caller::AcceptAsked {
                forge,
                request,
                installation: installation.get(),
                stop: domain::AdoptionRefusal::InvalidAnswer,
            },
        )
        .expect("public room checked");
    stage(engine, run, host::Plan::Accept { forge, installation, state: None });
}
fn matches_app(pasted: Option<&Pasted>) -> bool {
    match pasted {
        Some(Pasted::App(_) | Pasted::Tokens(_)) => true,
        Some(Pasted::Admin(_)) | None => false,
    }
}
fn done(end: &root::SetupEnd) -> bool {
    match end {
        root::SetupEnd::Done { .. } => true,
        root::SetupEnd::Stopped { .. } => false,
    }
}
fn accept_answer(end: &root::SetupEnd, installation: u64, stop: domain::AdoptionRefusal) -> domain::AcceptAnswer {
    if done(end) {
        domain::AcceptAnswer::Accepted { installation }
    } else if let root::SetupEnd::Stopped { reason, .. } = end
        && reason.as_ref() == b"setup host: busy"
    {
        domain::AcceptAnswer::Refused(domain::ForgeRefusal::Busy)
    } else {
        domain::AcceptAnswer::ForgeRefused(stop)
    }
}
#[expect(clippy::too_many_lines, reason = "each public caller keeps its terminal answer beside the other callers")]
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
        Caller::Manifest { forge, request, back } => {
            let answer = match end {
                root::SetupEnd::Stopped { .. } if let Some(full) = full => {
                    domain::ConnectAnswer::Refused(domain::ForgeRefusal::Full(full))
                }
                root::SetupEnd::Done { outcome: root::SetupOutcome::Manifest { state }, .. } => {
                    let page = back.is_some();
                    hold(engine, forge, state.clone(), back);
                    domain::ConnectAnswer::Link(manifest_link(engine, forge, state, page))
                }
                root::SetupEnd::Done { .. } | root::SetupEnd::Stopped { .. } => {
                    event(
                        engine,
                        domain::Event::ConnectEnded { forge, request, connected: false, why: stopped, stop: None },
                    );
                    domain::ConnectAnswer::Connecting
                }
            };
            event(engine, domain::Event::ConnectAnswered { forge, request, answer });
        }
        Caller::Redirect { forge, call, back, held } => match end {
            root::SetupEnd::Done { outcome: root::SetupOutcome::Install { state, url }, .. } => {
                hold(engine, forge, state.clone(), back);
                engine.clients.github_answer(call, 302, Some(url), b"");
            }
            root::SetupEnd::Done { .. } => {
                way_ended(engine, forge, held.as_deref(), b"the setup host answered no install link");
                super::routes::ended(engine, call);
            }
            root::SetupEnd::Stopped { reason, .. } => {
                way_ended(engine, forge, held.as_deref(), reason);
                super::routes::ended_with_reason(engine, call, if full.is_some() { Some(reason) } else { None });
            }
        },
        Caller::Connect { forge, request, number, pasted, stop } => {
            if done(end) && matches_app(pasted.as_ref()) {
                engine.setup.pastes.insert(number, forge).expect("one pending connect per forge");
            }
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
        Caller::Install { forge, request, back } => {
            let answer = match end {
                root::SetupEnd::Stopped { .. } if let Some(full) = full => {
                    domain::InstallAnswer::Refused(domain::ForgeRefusal::Full(full))
                }
                root::SetupEnd::Done { outcome: root::SetupOutcome::Install { state, url }, .. } => {
                    hold(engine, forge, state.clone(), back);
                    domain::InstallAnswer::Link(url.clone())
                }
                root::SetupEnd::Done { .. } | root::SetupEnd::Stopped { .. } => domain::InstallAnswer::Connecting,
            };
            let stopped = if full.is_some() { None } else { stopped };
            event(engine, domain::Event::InstallAnswered { forge, request, answer, stopped });
        }
        Caller::AcceptAsked { forge, request, installation, stop } => {
            let answer = match full {
                Some(full) => domain::AcceptAnswer::Refused(domain::ForgeRefusal::Full(full)),
                None => accept_answer(end, installation, stop),
            };
            let stopped = if full.is_some() { None } else { stopped };
            event(engine, domain::Event::AcceptAnswered { forge, request, answer, stopped });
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
        Caller::Accept { forge, call, back, held } => match end {
            root::SetupEnd::Done { .. } => {
                if let Some(back) = back {
                    engine.clients.github_answer(
                        call,
                        303,
                        Some(&back),
                        b"temper has the installation; you may close this tab.",
                    );
                } else {
                    super::routes::connected(&mut engine.clients, call);
                }
            }
            root::SetupEnd::Stopped { reason, .. } => {
                way_ended(engine, forge, held.as_deref(), reason);
                super::routes::ended_with_reason(engine, call, if full.is_some() { Some(reason) } else { None });
            }
        },
    }
    true
}
pub(crate) fn erase(engine: &mut Engine, number: u64) {
    assert!(number >= temper_protocol_records::CARRIED, "only carried rows erased");
    let owner = if engine.forge_records.erasing(number) {
        crate::forge::records::LOAD
    } else {
        super::lifecycle::next_run(&mut engine.setup.lifecycle)
    };
    if let Some(forge) = engine.setup.pastes.remove(&number) {
        engine.setup.erases.insert(owner, forge).expect("one pending erase per forge");
    }
    if let Some(event) = engine.store.secrets(owner, Secrets::Erase { owner: SecretOwner::Application, number }) {
        super::answer(engine, event);
    }
}
pub(super) fn hold(engine: &mut Engine, forge: u16, state: Box<[u8]>, back: Option<Box<[u8]>>) {
    if engine.setup.backs.room() == 0 {
        let _oldest = engine.setup.backs.pop();
    }
    let until = engine.env.now.saturating_add(engine.setup.life);
    engine.setup.latest.insert(forge, state.clone()).expect("configured forge's latest way");
    engine.setup.backs.push(ReturnTo { forge, state, back, until });
}
pub(super) const EXPIRED_WHY: &[u8] = b"the link to GitHub expired before it was finished";
pub(super) const REQUEST_WHY: &[u8] = b"GitHub sent an organization member's request, not an installation";
pub(super) const BUSY_WHY: &[u8] = b"temper was busy, and the link to GitHub ended";

/// A consumed later state still supersedes an older one (client/forge/served.md, 1).
pub(super) fn way_ended(engine: &mut Engine, forge: u16, held: Option<&[u8]>, why: &[u8]) {
    if let Some(state) = held
        && let Some(latest) = engine.setup.latest.get(&forge)
        && latest.as_ref() == state
    {
        event(engine, domain::Event::WayEnded { forge, why: Box::from(why) });
    }
}
pub(super) fn expire(engine: &mut Engine) {
    for _ in 0..engine.setup.backs.len() {
        if engine.events.room() == 0 {
            break;
        }
        let back = engine.setup.backs.pop().expect("back count");
        if back.until <= engine.env.now {
            way_ended(engine, back.forge, Some(&back.state), EXPIRED_WHY);
        } else {
            engine.setup.backs.push(back);
        }
    }
}
pub(super) fn take_back(engine: &mut Engine, forge: u16, state: &[u8]) -> Option<ReturnTo> {
    let mut found = None;
    for _ in 0..engine.setup.backs.len() {
        let back = engine.setup.backs.pop().expect("back count");
        if back.until > engine.env.now && back.forge == forge && back.state.as_ref() == state {
            found = Some(back);
        } else {
            engine.setup.backs.push(back);
        }
    }
    found
}

pub(crate) fn reachable(engine: &mut Engine, forge: u16, request: Token, installation: Option<u64>, page: u32) {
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
    let run = super::lifecycle::next_run(&mut engine.setup.lifecycle);
    engine.setup.public.insert(run, Caller::Reachable { forge, request, welcome }).expect("public room checked");
    stage(engine, run, plan);
}
pub(super) fn welcome_reached(engine: &mut Engine, run: Token, row: Option<domain::Reached>) {
    let Some(Caller::Reachable { forge, welcome: Some(installation), .. }) = engine.setup.public.get(&run) else {
        unreachable!("Welcome discovery has its public caller")
    };
    reached(
        engine,
        run,
        domain::ReachableAnswer::WelcomeRepository { forge: *forge, installation: *installation, row },
    );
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
    if let Some(Caller::AcceptAsked { forge, installation, .. }) = engine.setup.public.get(&run) {
        let reason = accept_failure(engine, *forge, *installation, failure);
        if let Some(Caller::AcceptAsked { stop, .. }) = engine.setup.public.get_mut(&run) {
            *stop = reason;
        }
    }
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

// client/forge/records.md: classify the structured stop, never its diagnostic text.
fn accept_failure(
    engine: &Engine,
    forge: u16,
    installation: u64,
    failure: &skein_forge_setup::reconcile::Failure,
) -> domain::AdoptionRefusal {
    use skein_forge_setup::reconcile::{Stage, Why};
    match failure.why {
        Why::Missing => domain::AdoptionRefusal::NotFound,
        Why::Refused(_) | Why::KeyForm => domain::AdoptionRefusal::NoAccess,
        Why::Down => domain::AdoptionRefusal::Unreachable,
        Why::Unexpected if failure.step == Stage::Installation => {
            let ids = super::lifecycle::accepted(engine, forge);
            if ids.len() == usize::try_from(engine.forge_records.bounds.installations).expect("installation bound")
                && !ids.contains(&installation)
            {
                domain::AdoptionRefusal::TooLarge
            } else {
                domain::AdoptionRefusal::InvalidAnswer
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
        | Why::Crowded => domain::AdoptionRefusal::InvalidAnswer,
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
    let run = super::lifecycle::next_run(&mut engine.setup.lifecycle);
    engine.setup.public.insert(run, Caller::Access { forge, request }).expect("public room checked");
    stage(engine, run, host::Plan::Adopt { forge, repository: host::Repository::Path { owner, name, expected } });
}
pub(super) fn accessed(engine: &mut Engine, run: Token, answer: Result<(), domain::AdoptionRefusal>) {
    let Some(Caller::Access { forge, request }) = engine.setup.public.remove(&run) else {
        unreachable!("Adopt access has its public caller")
    };
    event(engine, domain::Event::AccessAnswered { forge, request, answer });
}
