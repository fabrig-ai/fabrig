//! Forge connections (temper/docs/design/client/ctl/areas.md).
use super::{ACCEPT, CONNECT, Forges, INSTALL, REPLACE, domain, finish};
use crate::jig::render::suggestion::Suggestion;
use crate::jig::render::{Parts, ShellCall};
use crate::{Context, DIRECTORY_PREFIX};
use crate::{
    Limits,
    jig::{
        self,
        call::{Project, Value},
        render::{self, Text},
        runner::{Called, Out},
    },
};
use alloc::boxed::Box;
use jig_client::{Answered, Ask, Family, contract as c};
use jig_client::{Event, Key, Outcome, Told};
use skein_json::writer::Encoder;
use skein_lib::{Env, Queue};
use temper_client_domain_forge::owner::Owner;
use temper_client_protocol_wire::v1::Record;
use temper_client_protocol_wire::{self as wire, v1 as w};

#[derive(Debug)]
pub(super) struct Pending {
    forge: u16,
    request: Ask,
    install: bool,
    installation: Option<u64>,
    manifest: bool,
    replace: bool,
    first: Option<super::Intent>,
    called: Option<Called>,
}
pub(super) fn owns(call: &jig::call::Call, context: &Context) -> bool {
    let name = context.tools.get(usize::from(call.tool)).expect("parsed tool").name;
    name == CONNECT.name || name == INSTALL.name || name == ACCEPT.name || name == REPLACE.name
}
#[expect(clippy::too_many_arguments, reason = "the connection forms share one request encoder")]
fn request(
    forge: u16,
    app: Option<(u64, bool)>,
    installation: Option<u64>,
    manifest: bool,
    tokens: bool,
    admin: Option<w::ForgejoAdmin>,
    limits: &Limits,
    new: Option<w::ForgeAsk>,
) -> Option<Ask> {
    let bounds = temper_client_domain_forge::forge::wire_limits(&limits.domain.forge)?;
    let making = match new {
        Some(forge) => w::Making::New(w::NewForge { forge }),
        None => w::Making::Kept(w::Kept { forge }),
    };
    let request = if let Some(installation) = installation {
        w::Request::Accept(w::Accept { forge, installation })
    } else if tokens {
        w::Request::Connect(w::Connect { forge: making, how: w::How::ForgejoTokens(w::ForgejoTokens {}) })
    } else if let Some(admin) = admin {
        w::Request::Connect(w::Connect { forge: making, how: w::How::ForgejoAdmin(admin) })
    } else if manifest {
        w::Request::Connect(w::Connect { forge: making, how: w::How::GithubManifest(w::GitHubManifest { back: None }) })
    } else {
        match app {
            Some((id, read_only)) => w::Request::Connect(w::Connect {
                forge: making,
                how: w::How::GithubApp(w::GitHubApp { id, read_only: Some(read_only) }),
            }),
            None => w::Request::Install(w::Install { forge, back: None }),
        }
    };
    let record = w::Requesting { request };
    Some(Ask::Family {
        scope: c::Scope::Deployment,
        record: Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes: record.encode(&bounds).ok()? },
    })
}
fn pasted_app(call: &jig::call::Call, context: &Context) -> Option<(u64, bool)> {
    Some((number(call, 2, context)?, value(call, 4, context).is_some()))
}
// The bundle's item is AdminToken (1), not AppKey (11). Preserve every byte.
fn admin_token(token: &[u8]) -> Option<skein_lib::Secret> {
    temper_client_domain_forge::forge::forges::pasted_admin_token(token)
}
fn admin_how(call: &jig::call::Call, limits: &Limits, context: &Context) -> Result<w::ForgejoAdmin, &'static [u8]> {
    let invalid = b"invalid first repository, project or runner label".as_slice();
    let bounds = temper_client_domain_forge::forge::wire_limits(&limits.domain.forge).ok_or(invalid)?;
    let first = match value(call, 3, context) {
        None => {
            if value(call, 4, context).is_some() || value(call, 5, context).is_some() {
                return Err(b"--project and --label require --first");
            }
            None
        }
        Some(Value::Text(name)) => {
            let mut split = None;
            for (at, byte) in name.iter().enumerate() {
                if *byte == b'/' {
                    split = Some(at);
                    break;
                }
            }
            let split = split.ok_or(invalid)?;
            let org = name.get(..split).ok_or(invalid)?;
            let repository = name.get(split..).ok_or(invalid)?.strip_prefix(b"/").ok_or(invalid)?;
            if org.is_empty() || repository.is_empty() || repository.contains(&b'/') {
                return Err(invalid);
            }
            let label = match value(call, 5, context) {
                Some(Value::Text(label)) => label.as_ref(),
                _ => b"docker",
            };
            if label.is_empty() || label.len() > 64 {
                return Err(invalid);
            }
            for byte in label {
                if !byte.is_ascii_alphanumeric() && !b"._-".contains(byte) {
                    return Err(invalid);
                }
            }
            Some(
                {
                    let value = w::FirstAsk { org: org.into(), repository: repository.into(), label: label.into() };
                    match value.encode(&bounds) {
                        Ok(_) => Ok(value),
                        Err(problem) => Err(problem),
                    }
                }
                .ok()
                .ok_or(invalid)?,
            )
        }
        _ => return Err(invalid),
    };
    {
        let value = w::ForgejoAdmin { first };
        match value.encode(&bounds) {
            Ok(_) => Ok(value),
            Err(problem) => Err(problem),
        }
    }
    .ok()
    .ok_or(invalid)
}
const MANAGED_FAILURE: &[u8] = b"invalid --api, --tls, --git, --web or --git-program";

#[expect(clippy::too_many_lines, reason = "the connection forms share admission and sending")]
pub(super) fn send(
    state: &mut Forges,
    client: &jig_client::Client,
    env: &Env<Limits>,
    mut called: Called,
    out: &mut Queue<Out>,
    context: &Context,
) {
    if jig::argv::check(context.tools, &called.call, &env.limits.tools).is_err() {
        let printed = render::failure(b"invalid forge call", called.json, 1);
        finish(called, printed, out);
        return;
    }
    let tool = context.tools.get(usize::from(called.call.tool)).expect("parsed tool").name;
    if tool == REPLACE.name {
        replace(state, env, called, out, context);
        return;
    }
    let tokens = tool == CONNECT.name && (called.call.form == 2 || called.call.form == 7);
    let installation = if tool == ACCEPT.name { number(&called.call, 1, context) } else { None };
    let install = tool == INSTALL.name || installation.is_some();
    let manifest = !install && (called.call.form == 1 || called.call.form == 5);
    let forge = u16::try_from(number(&called.call, 0, context).unwrap_or(0)).expect("checked forge number");
    let app = if install || tokens { None } else { pasted_app(&called.call, context) };
    let admin = !install && (called.call.form == 3 || called.call.form == 6);
    let first = admin && value(&called.call, 3, context).is_some();
    let admin_how = if admin {
        match admin_how(&called.call, &env.limits, context) {
            Ok(how) => Some(how),
            Err(why) => {
                let printed = render::failure(why, called.json, 1);
                finish(called, printed, out);
                return;
            }
        }
    } else {
        None
    };
    let first = if first {
        let first = admin_how.as_ref().expect("admin request").first.as_ref().expect("first repository");
        let project = super::selected_project(value(&called.call, 4, context), &first.repository, client);
        if let Project::Name(name) = &project
            && (name.is_empty()
                || name.len() > usize::try_from(env.limits.domain.forge.field_bytes).expect("field bound fits"))
        {
            let printed = render::failure(b"invalid first repository, project or runner label", called.json, 1);
            finish(called, printed, out);
            return;
        }
        Some(super::Intent {
            playground: false,
            forge,
            org: first.org.clone(),
            repository: first.repository.clone(),
            project,
        })
    } else {
        None
    };
    let value = called.value.take();
    if value.is_some() != (!install && !manifest) {
        let printed = render::failure(
            b"forge connect requires a private credential file; forge install takes no value",
            called.json,
            1,
        );
        finish(called, printed, out);
        return;
    }
    let new = if called.call.form >= 4 && tool == CONNECT.name {
        if admin || tokens {
            match managed(&called.call, &env.limits, context) {
                Some(forge) => Some(if tokens { w::ForgeAsk::Connected(forge) } else { w::ForgeAsk::Managed(forge) }),
                None => {
                    let printed = render::failure(MANAGED_FAILURE, called.json, 1);
                    finish(called, printed, out);
                    return;
                }
            }
        } else {
            Some(w::ForgeAsk::Github)
        }
    } else {
        None
    };
    let Some(request) = request(forge, app, installation, manifest, tokens, admin_how, &env.limits, new) else {
        let printed = render::failure(b"forge request encoding failed", called.json, 1);
        finish(called, printed, out);
        return;
    };
    let key = Key { asker: Owner::Forge.asker(), number: (u64::from(called.call_number) << 32u32) | 5 };
    let name = match &called.call.key {
        Some(name) => Some(crate::key::engine(name)),
        None => None,
    };
    let kept_request = request.clone();
    let event = match value {
        Some(pem) => {
            let bundled = if tokens {
                match super::tokens::Tokens::read(pem.expose(), true) {
                    Ok(bundle) => Some(bundle),
                    Err(error) => {
                        let printed = render::failure(&error.words(), called.json, 1);
                        finish(called, printed, out);
                        return;
                    }
                }
            } else if admin {
                admin_token(pem.expose())
            } else {
                domain::pasted_app_key(pem.expose())
            };
            let Some(value) = bundled else {
                let printed = render::failure(b"credential file must contain 1 to 4085 bytes", called.json, 1);
                finish(called, printed, out);
                return;
            };
            Event::Carry { key, name: name.expect("connect requires a key"), request, value: Some(value) }
        }
        None => Event::Send { key, name, request },
    };
    state.connections.insert(
        key,
        Pending {
            forge,
            request: kept_request,
            install,
            installation,
            manifest,
            replace: false,
            first,
            called: Some(called),
        },
    );
    out.push(Out::Client { event });
}
fn replace(state: &mut Forges, env: &Env<Limits>, mut called: Called, out: &mut Queue<Out>, context: &Context) {
    let Some(file) = called.value.take() else {
        let printed = render::failure(b"forge replace requires a private credential file", called.json, 1);
        finish(called, printed, out);
        return;
    };
    let end = skein_lib::bytes::find(file.expose(), b"\n").unwrap_or(file.expose().len());
    let value = if file.expose().get(..end) == Some(b"-----BEGIN RSA PRIVATE KEY-----".as_slice()) {
        domain::pasted_app_key(file.expose())
    } else {
        match super::tokens::Tokens::read(file.expose(), false) {
            Ok(bundle) => Some(bundle),
            Err(error) => {
                let printed = render::failure(&error.words(), called.json, 1);
                finish(called, printed, out);
                return;
            }
        }
    };
    let Some(value) = value else {
        let printed = render::failure(b"credential file must contain 1 to 4085 bytes", called.json, 1);
        finish(called, printed, out);
        return;
    };
    let forge = u16::try_from(number(&called.call, 0, context).expect("forge argument")).expect("checked forge");
    let request = w::Request::Replace(w::Replace { forge });
    let Some(request) = super::lifecycle::ask(request, &env.limits) else {
        let printed = render::failure(b"forge request encoding failed", called.json, 1);
        finish(called, printed, out);
        return;
    };
    let key = Key { asker: Owner::Forge.asker(), number: (u64::from(called.call_number) << 32u32) | 5 };
    let name = crate::key::engine(called.call.key.as_ref().expect("replace requires a key"));
    state.connections.insert(
        key,
        Pending {
            forge,
            request: request.clone(),
            install: false,
            installation: None,
            manifest: false,
            replace: true,
            first: None,
            called: Some(called),
        },
    );
    out.push(Out::Client { event: Event::Carry { key, name, request, value: Some(value) } });
}
#[expect(clippy::too_many_lines, reason = "the connection tool distinguishes all unrelated request variants")]
pub(super) fn told(
    state: &mut Forges,
    env: &Env<Limits>,
    told: &Told,
    out: &mut Queue<Out>,
    parts: &dyn Parts,
    context: &Context,
) -> bool {
    match told {
        Told::Kept { key, request: Ask::Family { scope: c::Scope::Deployment, record } }
            if record.family == wire::FORGE && record.version == wire::CLIENT_VERSION =>
        {
            let Some(bounds) = temper_client_domain_forge::forge::wire_limits(&env.limits.domain.forge) else {
                return false;
            };
            let Some(request) = wire::decode_requesting(&record.bytes, &bounds) else { return false };
            let (forge, install, installation, manifest) = match request.request {
                w::Request::Replace(_) => return false,
                w::Request::Accept(value) => (value.forge, true, Some(value.installation), false),
                w::Request::Install(value) => (value.forge, true, None, false),
                w::Request::Connect(value) => match &value.how {
                    w::How::GithubManifest(_) => (super::making_number(&value.forge), false, None, true),
                    w::How::GithubApp(_) | w::How::ForgejoAdmin(_) | w::How::ForgejoTokens(_) => return false,
                },
                w::Request::DismissMaking(_)
                | w::Request::MakeRepository(_)
                | w::Request::LinkClient(_)
                | w::Request::LinkAccount(_)
                | w::Request::RemoveForge(_)
                | w::Request::EndPlayground
                | w::Request::StartPlayground
                | w::Request::WelcomeRepository(_)
                | w::Request::Reachable(_)
                | w::Request::AddDevice(_)
                | w::Request::RemoveDevice(_)
                | w::Request::SetDial(_)
                | w::Request::Overturn(_)
                | w::Request::Looked(_)
                | w::Request::FileFinding(_)
                | w::Request::AnswerFinding(_)
                | w::Request::HandFinding(_)
                | w::Request::TriageFinding(_)
                | w::Request::Checkpoint
                | w::Request::StartWork(_)
                | w::Request::StartChat(_)
                | w::Request::SendFile(_)
                | w::Request::FilePiece(_)
                | w::Request::StartTour(_)
                | w::Request::MoveWork(_)
                | w::Request::TryAccount(_)
                | w::Request::Dismiss(_)
                | w::Request::Reserved24
                | w::Request::WriteWays(_)
                | w::Request::Attend(_)
                | w::Request::AcceptOffer(_)
                | w::Request::TierAct(_)
                | w::Request::FollowAct(_)
                | w::Request::Adopt(_)
                | w::Request::AdoptFirst(_)
                | w::Request::SetUp(_) => {
                    return false;
                }
            };
            state.connections.insert(
                *key,
                Pending {
                    forge,
                    request: Ask::Family { scope: c::Scope::Deployment, record: record.clone() },
                    install,
                    installation,
                    manifest,
                    replace: false,
                    first: None,
                    called: None,
                },
            );
            true
        }
        Told::Answered { key, outcome } => {
            let Some(mut pending) = state.connections.remove(key) else { return false };
            let json = match &pending.called {
                Some(called) => called.json,
                None => state.json,
            };
            let printed = print(&pending, outcome, json, &env.limits, parts, context);
            if printed.status == 0
                && let Some(intent) = pending.first.take()
            {
                let called = pending.called.take().expect("one-shot connection");
                out.push(Out::Progress {
                    line: if called.json { render::outcome::newline(&printed.stdout) } else { printed.stdout },
                });
                super::watch_first(state, env, *key, called, intent, out);
                return true;
            }
            match pending.called {
                Some(called) => finish(called, printed, out),
                None => out.push(Out::Kept { line: if printed.status == 0 { printed.stdout } else { printed.stderr } }),
            }
            true
        }
        Told::Kept { .. }
        | Told::Link { .. }
        | Told::Dropped { .. }
        | Told::Pending { .. }
        | Told::Changed { .. }
        | Told::Ended { .. }
        | Told::Text { .. }
        | Told::Page { .. } => false,
    }
}
#[derive(Debug)]
enum Answer {
    Connecting,
    Accepted(u64),
    ForgeRefused(w::ForgeReason),
    Link(Box<[u8]>),
    Refused(w::ForgeRefusal),
    Entrance(c::EntranceRefusal),
    Unknown,
}
fn answer(value: &Answered, limits: &Limits) -> Option<Answer> {
    let record = match value {
        Answered::Family(record) => record,
        Answered::Jig(c::Answer::Refused { refusal, .. }) => {
            return Some(Answer::Entrance(c::EntranceRefusal::new(refusal.clone()).ok()?));
        }
        Answered::Jig(c::Answer::Done(_)) => return None,
    };
    if record.family != wire::FORGE || record.version != wire::CLIENT_VERSION {
        return None;
    }
    let bounds = temper_client_domain_forge::forge::wire_limits(&limits.domain.forge)?;
    let mut reader = skein_lib::Reader::new(&record.bytes);
    let value = w::Answer::decode(&bounds, &mut reader).ok()?;
    if !reader.is_empty() {
        return None;
    }
    match value.outcome {
        w::Outcome::Accepted(value) => Some(Answer::Accepted(value.installation)),
        w::Outcome::ForgeRefused(value) => Some(Answer::ForgeRefused(value.reason)),
        w::Outcome::Connecting => Some(Answer::Connecting),
        w::Outcome::Link(value) => Some(Answer::Link(value.address)),
        w::Outcome::ConnectRefused(value) => Some(Answer::Refused(value.why)),
        w::Outcome::Unknown => Some(Answer::Unknown),
        w::Outcome::WelcomeRepository(_)
        | w::Outcome::Page(_)
        | w::Outcome::MakeKept
        | w::Outcome::MakeRefused(_)
        | w::Outcome::Adopted(_)
        | w::Outcome::CoreRefused(_)
        | w::Outcome::SettingUp
        | w::Outcome::SetUpRefused(_)
        | w::Outcome::Running
        | w::Outcome::StartRefused(_)
        | w::Outcome::StartFailed(_)
        | w::Outcome::Removed
        | w::Outcome::RemoveRefused(_)
        | w::Outcome::Reset
        | w::Outcome::DeviceAdded(_)
        | w::Outcome::DeviceRemoved
        | w::Outcome::DeviceRefused(_)
        | w::Outcome::Dial
        | w::Outcome::Tried
        | w::Outcome::Filed(_)
        | w::Outcome::Handed
        | w::Outcome::Triaged(_)
        | w::Outcome::FindingRefused(_)
        | w::Outcome::Follow(_)
        | w::Outcome::Opened(_)
        | w::Outcome::OpenRefused(_)
        | w::Outcome::WaysRefused(_)
        | w::Outcome::WaysPushed(_)
        | w::Outcome::TourStarted
        | w::Outcome::FileSent(_)
        | w::Outcome::FileRefused(_)
        | w::Outcome::TourRefused
        | w::Outcome::OfferLanding(_)
        | w::Outcome::Attended
        | w::Outcome::OfferStarted(_)
        | w::Outcome::LandRefused(_)
        | w::Outcome::Tier(_)
        | w::Outcome::NotTheirs
        | w::Outcome::Overturned
        | w::Outcome::OverturnRefused(_)
        | w::Outcome::Looked
        | w::Outcome::Dismissed
        | w::Outcome::Checkpointed(_)
        | w::Outcome::CheckpointRefused(_)
        | w::Outcome::Started(_)
        | w::Outcome::WorkRefused(_)
        | w::Outcome::Unread
        | w::Outcome::LinkClientKept
        | w::Outcome::Linked(_)
        | w::Outcome::LinkRefused(_)
        | w::Outcome::WorkMoved(_)
        | w::Outcome::EndRefused(_) => None,
    }
}
fn text(
    pending: &Pending,
    answer: &Answer,
    kept: bool,
    limits: &Limits,
    out: &mut Text,
    parts: &dyn Parts,
    context: &Context,
) {
    let forge = pending.forge;
    let install = pending.install;
    let manifest = pending.manifest;
    if kept {
        out.put(if pending.installation.is_some() {
            b"kept: forge-accept "
        } else if pending.replace {
            b"kept: forge-replace "
        } else if install {
            b"kept: forge-install "
        } else {
            b"kept: forge-connect "
        });
    }
    match answer {
        Answer::Accepted(installation) => {
            out.put(b"accepted: installation ");
            out.number(*installation);
            out.put(b" on forge ");
            out.number(u64::from(forge));
            out.put(b"\n");
            out.put(&super::repositories::repositories_call(forge, Some(*installation), None, parts, context));
            out.put(b"\n");
        }
        Answer::ForgeRefused(why) => accept_refusal(pending, why, out),
        Answer::Connecting => {
            out.put(b"connecting\n");
            if let Ask::Family { record, .. } = &pending.request
                && let Some(bounds) = temper_client_domain_forge::forge::wire_limits(&limits.domain.forge)
                && let Some(request) = wire::decode_requesting(&record.bytes, &bounds)
                && let w::Request::Connect(connect) = &request.request
                && let w::How::GithubApp(app) = &connect.how
                && !app.read_only.unwrap_or(false)
            {
                out.put(
                    b"temper points the App's webhook at https://SLUG.invalid/; connect with --read-only to leave it\n",
                );
            }
            if !install && !manifest && pending.first.is_none() && forge != 0 {
                let forge = skein_lib::Decimal::of(u64::from(forge));
                let until = skein_lib::bytes::concat(&[b"connected:", forge.as_bytes()]);
                out.put(&list_call(&until, parts, context));
                out.put(b"\n");
            }
        }
        Answer::Link(address) => {
            out.put(b"Open this address in a browser on the engine's machine:\n");
            out.put(address);
            out.put(b"\n");
            out.put(&list_call(b"settled", parts, context));
            out.put(b"\n");
        }
        Answer::Refused(why) => {
            out.put(&domain::connect_refusal(why).1);
            out.put(b"\n");
        }
        Answer::Entrance(why) => {
            render::acts::refusal(why.refusal(), &render::document::phrasebook(limits.tools.text), out);
            out.put(b"\n");
        }
        Answer::Unknown => out.put(b"unknown\n"),
    }
}
fn list_call(until: &[u8], parts: &dyn Parts, context: &Context) -> Box<[u8]> {
    let mut next = Suggestion::new(context.tools, super::READ.name);
    next.text(b"until", until);
    next.print(parts, DIRECTORY_PREFIX, ShellCall::Text)
}

fn json(answer: &Answer, kept: bool, pending: &Pending, out: &mut Encoder) {
    if kept {
        out.object_start();
        out.key(b"operation");
        out.string(if pending.installation.is_some() {
            b"forge-accept"
        } else if pending.replace {
            b"forge-replace"
        } else if pending.install {
            b"forge-install"
        } else {
            b"forge-connect"
        });
        out.key(b"outcome");
    }
    out.object_start();
    match answer {
        Answer::Accepted(installation) => {
            out.key(b"forge");
            out.unsigned(u64::from(pending.forge));
            out.key(b"accepted");
            out.unsigned(*installation);
        }
        Answer::ForgeRefused(why) => {
            out.key(b"forge_refused");
            out.object_start();
            out.key(b"reason");
            out.string(forge_reason_name(why));
            out.object_end();
        }
        Answer::Connecting => {
            out.key(b"connecting");
            out.object_start();
            out.object_end();
        }
        Answer::Link(address) => {
            out.key(b"link");
            out.object_start();
            out.key(b"address");
            out.string(address);
            out.object_end();
        }
        Answer::Refused(why) => {
            out.key(b"refused");
            out.object_start();
            out.key(b"why");
            out.string(domain::connect_refusal(why).0);
            if let w::ForgeRefusal::Full(full) = why {
                super::full_json(domain::wire_full(full), out);
            }
            out.object_end();
        }
        Answer::Entrance(why) => {
            out.key(b"entrance_refused");
            out.object_start();
            out.key(b"refusal");
            render::document::refusal_json(why.refusal(), out);
            out.object_end();
        }
        Answer::Unknown => {
            out.key(b"unknown");
            out.object_start();
            out.object_end();
        }
    }
    out.object_end();
    if kept {
        out.object_end();
    }
}
fn print(
    pending: &Pending,
    outcome: &Outcome,
    structured: bool,
    limits: &Limits,
    parts: &dyn Parts,
    context: &Context,
) -> jig::Printed {
    let install = pending.install;
    let kept = pending.called.is_none();
    let answer = match outcome {
        Outcome::Full { held, room_at } => {
            return render::answers_full(crate::DIAGNOSTIC_PREFIX, *held, *room_at);
        }
        Outcome::Answered(value) => answer(value, limits),
        Outcome::Unknown => Some(Answer::Unknown),
        Outcome::Held | Outcome::Limit | Outcome::Unconfirmed | Outcome::NotKept | Outcome::Unsent | Outcome::Lost => {
            let mut operation = render::outcome::Operation::of(&pending.request);
            operation.word = if pending.installation.is_some() {
                b"forge-accept"
            } else if pending.replace {
                b"forge-replace"
            } else if install {
                b"forge-install"
            } else {
                b"forge-connect"
            };
            if !install
                && !pending.manifest
                && let Some(called) = &pending.called
            {
                operation.value_name.clone_from(&called.call.key);
            }
            if kept {
                return jig::Printed {
                    file: jig::FileEnd::Keep,
                    status: 1,
                    stdout: Box::default(),
                    stderr: render::outcome::kept(&operation, outcome, structured, None, &limits.tools, parts),
                };
            }
            return render::outcome::print(&operation, outcome, structured, None, &limits.tools, parts);
        }
    };
    let Some(answer) = answer else { return render::failure(b"forge answer decoding failed", structured, 1) };
    let status = match &answer {
        Answer::Accepted(installation) if pending.installation != Some(*installation) => {
            return render::failure(b"forge answer does not fit accept", structured, 1);
        }
        Answer::ForgeRefused(_) if pending.installation.is_none() => {
            return render::failure(b"forge answer does not fit accept", structured, 1);
        }
        Answer::Connecting => u8::from(install || pending.manifest),
        Answer::Link(_) if pending.installation.is_some() || !install && !pending.manifest => {
            return render::failure(b"forge answer does not fit connect", structured, 1);
        }
        Answer::Accepted(_) | Answer::Link(_) => 0,
        Answer::ForgeRefused(_) | Answer::Refused(_) | Answer::Entrance(_) => 2,
        Answer::Unknown => 1,
    };
    let bytes = if structured {
        let bounds = skein_json::writer::Limits { depth: 8, length: limits.tools.text };
        let mut measure = Encoder::measure(&bounds);
        json(&answer, kept, pending, &mut measure);
        let Ok(size) = measure.measured() else { return render::failure(b"result limit", true, 1) };
        let mut out = Encoder::write(size, &bounds);
        json(&answer, kept, pending, &mut out);
        let bytes = out.finish();
        if kept { render::outcome::newline(&bytes) } else { bytes }
    } else {
        let mut measure = Text::measure();
        text(pending, &answer, kept, limits, &mut measure, parts, context);
        let mut out = Text::writing_exact(measure);
        text(pending, &answer, kept, limits, &mut out, parts, context);
        out.finish()
    };
    if bytes.len() > usize::try_from(limits.tools.text).expect("text fits") {
        return render::failure(b"result limit", structured, 1);
    }
    if status == 0 {
        jig::Printed { file: jig::FileEnd::Keep, status, stdout: bytes, stderr: Box::default() }
    } else {
        jig::Printed { file: jig::FileEnd::Keep, status, stdout: Box::default(), stderr: bytes }
    }
}

fn accept_refusal(pending: &Pending, why: &w::ForgeReason, out: &mut Text) {
    match why {
        w::ForgeReason::NotFound | w::ForgeReason::NoAccess => {
            out.put(if *why == w::ForgeReason::NotFound {
                b"GitHub has no installation "
            } else {
                b"GitHub refused the App's read of installation "
            });
            out.number(pending.installation.expect("accept request"));
            out.put(if *why == w::ForgeReason::NotFound { b" of this App\n" } else { b"\n" });
        }
        w::ForgeReason::Unreachable => out.put(b"GitHub did not answer: try again\n"),
        // The refusal carries its reason alone, not the deployment's configured capacity.
        w::ForgeReason::TooLarge => out.put(b"temper's accepted installation set is full\n"),
        w::ForgeReason::AnotherProject
        | w::ForgeReason::HomeHeld
        | w::ForgeReason::PrefixOccupied
        | w::ForgeReason::InvalidAnswer => out.put(b"GitHub answered what temper did not expect\n"),
        w::ForgeReason::NoSuchForge => out.put(b"no such forge\n"),
        w::ForgeReason::Refused => out.put(b"refused\n"),
        w::ForgeReason::InFlight => out.put(b"in flight\n"),
    }
}

fn forge_reason_name(why: &w::ForgeReason) -> &'static [u8] {
    match why {
        w::ForgeReason::NoSuchForge => b"no_such_forge",
        w::ForgeReason::NotFound => b"not_found",
        w::ForgeReason::NoAccess => b"no_access",
        w::ForgeReason::Refused => b"refused",
        w::ForgeReason::InFlight => b"in_flight",
        w::ForgeReason::TooLarge => b"too_large",
        w::ForgeReason::Unreachable => b"unreachable",
        w::ForgeReason::InvalidAnswer => b"invalid_answer",
        w::ForgeReason::AnotherProject => b"another_project",
        w::ForgeReason::HomeHeld => b"home_held",
        w::ForgeReason::PrefixOccupied => b"prefix_occupied",
    }
}

fn value<'a>(call: &'a jig::call::Call, index: usize, context: &Context) -> Option<&'a Value> {
    let new = context.tools.get(usize::from(call.tool)).expect("parsed tool").name == CONNECT.name && call.form >= 4;
    let index = if new { index.checked_sub(1)? } else { index };
    jig::call::value(call, index)
}
fn number(call: &jig::call::Call, index: usize, context: &Context) -> Option<u64> {
    let new = context.tools.get(usize::from(call.tool)).expect("parsed tool").name == CONNECT.name && call.form >= 4;
    let index = if new { index.checked_sub(1)? } else { index };
    jig::call::number(call, index)
}
fn managed(call: &jig::call::Call, limits: &Limits, context: &Context) -> Option<w::ManagedForge> {
    let bounds = temper_client_domain_forge::forge::wire_limits(&limits.domain.forge)?;
    let (api_at, tls_at, git_at, web_at, program_at) = if call.form == 7 { (3, 4, 5, 6, 7) } else { (6, 7, 8, 9, 10) };
    let Some(Value::Text(api)) = value(call, api_at, context) else { return None };
    let mut split = None;
    for (index, byte) in api.iter().enumerate() {
        if *byte == b':' {
            split = Some(index);
        }
    }
    let split = split?;
    let host = api.get(..split)?;
    let digits = api.get(split.checked_add(1)?..)?;
    if digits.is_empty() {
        return None;
    }
    let mut port = 0_u16;
    for digit in digits {
        if !digit.is_ascii_digit() {
            return None;
        }
        port = port.checked_mul(10)?.checked_add(u16::from(digit.checked_sub(b'0')?))?;
    }
    if host.is_empty() || port == 0 {
        return None;
    }
    let host = match host.strip_prefix(b"[") {
        Some(host) => host.strip_suffix(b"]")?,
        None => host,
    };
    let Some(Value::Text(git)) = value(call, git_at, context) else { return None };
    if host.is_empty() || git.is_empty() {
        return None;
    }
    let tls = text_option(call, tls_at, context).ok()?;
    let web = text_option(call, web_at, context).ok()?;
    let git_program = text_option(call, program_at, context).ok()?;
    {
        let value = w::ManagedForge { host: host.into(), port, tls, git: git.clone(), web, git_program };
        value.measure(&bounds).ok()?;
        Some(value)
    }
}

fn text_option(call: &jig::call::Call, index: usize, context: &Context) -> Result<Option<Box<[u8]>>, ()> {
    let value = value(call, index, context);
    if value.is_none() {
        return Ok(None);
    }
    let Some(Value::Text(bytes)) = value else { return Err(()) };
    if bytes.is_empty() {
        return Err(());
    }
    Ok(Some(bytes.clone()))
}
