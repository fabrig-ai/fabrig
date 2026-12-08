//! The picker's one fresh page (client/ctl/areas.md).
use super::{Forges, REPOSITORIES, domain, finish};
use crate::jig::render::suggestion::Suggestion;
use crate::jig::render::{Parts, ShellCall};
use crate::{Context, DIRECTORY_PREFIX};
use crate::{
    Limits,
    jig::{
        self,
        call::number,
        render::{self, Text},
        runner::{Called, Out},
    },
};
use alloc::boxed::Box;
use jig_client::{Answered, Ask, Event, Family, Key, Outcome, Told, contract as c};
use skein_json::writer::Encoder;
use skein_lib::{Env, Queue};
use temper_client_domain_forge::{
    forge::family::{self, Page},
    owner::Owner,
};
use temper_client_protocol_wire::v1::Record;
use temper_client_protocol_wire::{self as wire, v1 as w};

#[derive(Debug)]
pub(super) struct Pending {
    forge: u16,
    installation: Option<u64>,
    page: u32,
    called: Option<Called>,
}
pub(super) fn owns(call: &jig::call::Call, context: &Context) -> bool {
    context.tools.get(usize::from(call.tool)).expect("parsed tool").name == REPOSITORIES.name
}
fn request(forge: u16, installation: Option<u64>, page: u32, limits: &Limits) -> Option<Ask> {
    let bounds = temper_client_domain_forge::forge::wire_limits(&limits.domain.forge)?;
    let request = w::Request::Reachable(w::Reachable { forge, installation, page });
    let request = w::Requesting { request };
    Some(Ask::Family {
        scope: c::Scope::Deployment,
        record: Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes: request.encode(&bounds).ok()? },
    })
}
pub(super) fn send(state: &mut Forges, env: &Env<Limits>, called: Called, out: &mut Queue<Out>, context: &Context) {
    if called.value.is_some() || jig::argv::check(context.tools, &called.call, &env.limits.tools).is_err() {
        let printed = render::failure(b"invalid repositories call", called.json, 1);
        finish(called, printed, out);
        return;
    }
    let forge = u16::try_from(number(&called.call, 0).expect("checked forge")).expect("checked forge");
    let installation = number(&called.call, 1);
    let page = u32::try_from(number(&called.call, 2).unwrap_or(1)).expect("checked page");
    let Some(request) = request(forge, installation, page, &env.limits) else {
        let printed = render::failure(b"repositories encoding failed", called.json, 1);
        finish(called, printed, out);
        return;
    };
    let key = Key { asker: Owner::Forge.asker(), number: (u64::from(called.call_number) << 32u32) | 6 };
    state.pages.insert(key, Pending { forge, installation, page, called: Some(called) });
    out.push(Out::Client { event: Event::Send { key, name: None, request } });
}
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
            let w::Request::Reachable(request) = request.request else { return false };

            state.pages.insert(
                *key,
                Pending { forge: request.forge, installation: request.installation, page: request.page, called: None },
            );
            true
        }
        Told::Answered { key, outcome } => {
            let Some(pending) = state.pages.remove(key) else { return false };
            let json = match &pending.called {
                Some(called) => called.json,
                None => state.json,
            };
            let printed = print(&pending, outcome, json, &env.limits, parts, context);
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
fn text(pending: &Pending, page: &Page, out: &mut Text, parts: &dyn Parts, context: &Context) {
    for row in &page.rows {
        out.put(&row.owner.login);
        out.put(b"/");
        out.put(&row.name);
        if row.private {
            out.put(b" private");
        }
        out.put(b" ");
        out.number(row.id);
        out.put(b"/");
        out.number(row.owner.id);
        out.put(b"\n");
    }
    if page.more {
        if let Some(next) = pending.page.checked_add(1) {
            out.put(&repositories_call(pending.forge, pending.installation, Some(next), parts, context));
            out.put(b"\n");
        } else {
            out.put(b"More follow; the page number limit was reached.\n");
        }
    } else {
        out.put(b"No more repositories follow.\n");
    }
}
pub(super) fn repositories_call(
    forge: u16,
    installation: Option<u64>,
    page: Option<u32>,
    parts: &dyn Parts,
    context: &Context,
) -> Box<[u8]> {
    let mut next = Suggestion::new(context.tools, REPOSITORIES.name);
    next.number(b"forge", u64::from(forge));
    if let Some(installation) = installation {
        next.number(b"installation", installation);
    }
    if let Some(page) = page {
        next.number(b"page", u64::from(page));
    }
    next.print(parts, DIRECTORY_PREFIX, ShellCall::Text)
}

fn json(page: &Page, out: &mut Encoder) {
    out.object_start();
    out.key(b"rows");
    out.array_start();
    for row in &page.rows {
        out.object_start();
        out.key(b"id");
        out.number(skein_lib::Decimal::of(row.id).as_bytes());
        out.key(b"owner");
        out.object_start();
        out.key(b"id");
        out.number(skein_lib::Decimal::of(row.owner.id).as_bytes());
        out.key(b"login");
        out.string(&row.owner.login);
        out.object_end();
        out.key(b"name");
        out.string(&row.name);
        out.key(b"private");
        out.boolean(row.private);
        out.object_end();
    }
    out.array_end();
    out.key(b"more");
    out.boolean(page.more);
    out.object_end();
}
#[expect(clippy::too_many_lines, reason = "the wire outcome match rejects every unrelated operation")]
fn print(
    pending: &Pending,
    outcome: &Outcome,
    structured: bool,
    limits: &Limits,
    parts: &dyn Parts,
    context: &Context,
) -> jig::Printed {
    let value = match outcome {
        Outcome::Full { held, room_at } => {
            return render::answers_full(crate::DIAGNOSTIC_PREFIX, *held, *room_at);
        }
        Outcome::Answered(Answered::Family(record))
            if record.family == wire::FORGE && record.version == wire::CLIENT_VERSION =>
        {
            let Some(bounds) = temper_client_domain_forge::forge::wire_limits(&limits.domain.forge) else {
                return render::failure(b"repositories decoding failed", structured, 1);
            };
            let mut reader = skein_lib::Reader::new(&record.bytes);
            let Ok(value) = w::Answer::decode(&bounds, &mut reader) else {
                return render::failure(b"repositories decoding failed", structured, 1);
            };
            if !reader.is_empty() {
                return render::failure(b"repositories decoding failed", structured, 1);
            }
            value.outcome
        }
        Outcome::Answered(Answered::Jig(c::Answer::Refused { refusal, .. })) => {
            let mut measure = Text::measure();
            let phrases = render::document::phrasebook(limits.tools.text);
            render::acts::refusal(refusal, &phrases, &mut measure);
            let mut out = Text::writing_exact(measure);
            render::acts::refusal(refusal, &phrases, &mut out);
            return render::failure(&out.finish(), structured, 2);
        }
        Outcome::Unknown => w::Outcome::Unknown,
        Outcome::Answered(_) => return render::failure(b"repositories decoding failed", structured, 1),
        Outcome::Held | Outcome::Limit | Outcome::Unconfirmed | Outcome::NotKept | Outcome::Unsent | Outcome::Lost => {
            let mut operation = render::outcome::Operation::of(
                &request(pending.forge, pending.installation, pending.page, limits).expect("checked bounds"),
            );
            operation.word = b"repositories";
            return render::outcome::print(&operation, outcome, structured, None, &limits.tools, parts);
        }
    };
    let page = match value {
        w::Outcome::Page(page) => family::page(page),
        w::Outcome::ConnectRefused(why) => return render::failure(&domain::connect_refusal(&why.why).1, structured, 2),
        w::Outcome::ForgeRefused(why) => {
            let why = match why.reason {
                w::ForgeReason::NoSuchForge => b"no such forge".as_slice(),
                w::ForgeReason::NotFound => b"not found",
                w::ForgeReason::NoAccess => b"no access",
                w::ForgeReason::Refused => b"refused",
                w::ForgeReason::InFlight => b"in flight",
                w::ForgeReason::TooLarge => b"too large",
                w::ForgeReason::Unreachable => b"unreachable",
                w::ForgeReason::AnotherProject
                | w::ForgeReason::HomeHeld
                | w::ForgeReason::PrefixOccupied
                | w::ForgeReason::InvalidAnswer => b"invalid answer",
            };
            return render::failure(why, structured, 2);
        }
        w::Outcome::Unknown => return render::failure(b"unknown", structured, 1),
        w::Outcome::WelcomeRepository(_)
        | w::Outcome::Accepted(_)
        | w::Outcome::MakeKept
        | w::Outcome::MakeRefused(_)
        | w::Outcome::Adopted(_)
        | w::Outcome::CoreRefused(_)
        | w::Outcome::Connecting
        | w::Outcome::Link(_)
        | w::Outcome::SettingUp
        | w::Outcome::SetUpRefused(_)
        | w::Outcome::Running
        | w::Outcome::StartRefused(_)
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
        | w::Outcome::EndRefused(_)
        | w::Outcome::StartFailed(_) => return render::failure(b"repositories decoding failed", structured, 1),
    };
    let bytes = if structured {
        let bounds = skein_json::writer::Limits { depth: 8, length: limits.tools.text };
        let mut measure = Encoder::measure(&bounds);
        json(&page, &mut measure);
        let Ok(size) = measure.measured() else { return render::failure(b"result limit", true, 1) };
        let mut out = Encoder::write(size, &bounds);
        json(&page, &mut out);
        out.finish()
    } else {
        let mut measure = Text::measure();
        text(pending, &page, &mut measure, parts, context);
        if measure.structural() > usize::try_from(limits.tools.text).expect("text bound") {
            return render::failure(b"result limit", false, 1);
        }
        let mut out = Text::writing_exact(measure);
        text(pending, &page, &mut out, parts, context);
        out.finish()
    };
    jig::Printed { file: jig::FileEnd::Keep, status: 0, stdout: bytes, stderr: Box::default() }
}
