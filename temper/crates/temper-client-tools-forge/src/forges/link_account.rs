//! A person's Forgejo account from ctl (temper/docs/design/client/ctl/areas-forges.md, 1).
use super::{Forges, LINK, LINK_CLIENT, finish};
use crate::Context;
use crate::{
    Limits,
    jig::{
        self,
        call::Value,
        render::{self, Text},
        runner::{Called, Out},
    },
};
use alloc::boxed::Box;
use jig_client::{Answered, Event, Family, Key, Outcome, Told};
use skein_json::writer::Encoder;
use skein_lib::{Env, Queue, Reader};
use temper_client_domain_forge::{forge, owner::Owner};
use temper_client_protocol_wire::{self as wire, v1 as w, v1::Record};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Keep,
    Clear,
    Start,
    Finish,
}

#[derive(Debug)]
pub(super) struct Pending {
    forge: u16,
    step: Step,
    operation: render::outcome::Operation,
    number: u32,
    structured: bool,
}

pub(super) fn owns(tool: &[u8]) -> bool {
    tool == LINK.name || tool == LINK_CLIENT.name
}

pub(super) fn send(
    state: &mut Forges,
    env: &Env<Limits>,
    called: Called,
    tool: &[u8],
    out: &mut Queue<Out>,
    context: &Context,
) {
    if called.value.is_some() || jig::argv::check(context.tools, &called.call, &env.limits.tools).is_err() {
        let printed = render::failure(b"invalid forge call", called.json, 1);
        finish(called, printed, out);
        return;
    }
    let forge = u16::try_from(super::number_arg(&called.call)).expect("checked forge");
    let argument =
        if let Some(Value::Text(value)) = super::value(&called.call, 1) { Some(value.clone()) } else { None };
    let (step, request, scope, word) = if tool == LINK_CLIENT.name {
        let step = if argument.is_some() { Step::Keep } else { Step::Clear };
        (
            step,
            w::Request::LinkClient(w::LinkClient { forge, client: argument }),
            jig_client::contract::Scope::Deployment,
            LINK_CLIENT.result,
        )
    } else {
        let step = if argument.is_some() { Step::Finish } else { Step::Start };
        (
            step,
            w::Request::LinkAccount(w::LinkAccount { forge, code: argument }),
            jig_client::contract::Scope::Own,
            LINK.result,
        )
    };
    let bounds = forge::wire_limits(&env.limits.domain.forge).expect("checked limits");
    let Ok(bytes) = (w::Requesting { request }).encode(&bounds) else {
        let printed = render::failure(b"forge request encoding failed", called.json, 1);
        finish(called, printed, out);
        return;
    };
    let request =
        jig_client::Ask::Family { scope, record: Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes } };
    let mut operation = render::outcome::Operation::of(&request);
    operation.word = word;
    let key = Key { asker: Owner::Forge.asker(), number: (u64::from(called.call_number) << 32u32) | 0x29 };
    state.links.insert(key, Pending { forge, step, operation, number: called.number, structured: called.json });
    out.push(Out::Client { event: Event::Send { key, name: None, request } });
}

pub(super) fn told(
    state: &mut Forges,
    env: &Env<Limits>,
    told: &Told,
    out: &mut Queue<Out>,
    shell: &dyn render::Parts,
) -> bool {
    let Told::Answered { key, outcome } = told else { return false };
    let Some(pending) = state.links.remove(key) else { return false };
    let printed = print(&pending, outcome, &env.limits, shell);
    out.push(Out::Printed { number: pending.number, printed });
    true
}

fn print(pending: &Pending, outcome: &Outcome, limits: &Limits, shell: &dyn render::Parts) -> jig::Printed {
    let structured = pending.structured;
    let family = match outcome {
        Outcome::Answered(Answered::Family(family)) => family,
        Outcome::Full { held, room_at } => {
            return render::answers_full(crate::DIAGNOSTIC_PREFIX, *held, *room_at);
        }
        Outcome::Answered(Answered::Jig(_))
        | Outcome::Unknown
        | Outcome::Held
        | Outcome::Limit
        | Outcome::Unconfirmed
        | Outcome::NotKept
        | Outcome::Unsent
        | Outcome::Lost => {
            return render::outcome::print(&pending.operation, outcome, structured, None, &limits.tools, shell);
        }
    };
    let Some(answer) = decode(family, pending, limits) else {
        return render::failure(b"forge link answer did not match the request", structured, 1);
    };
    let status = if let Answer::Refused { .. } = answer { 2 } else { 0 };
    let bytes = if structured {
        let bounds = skein_json::writer::Limits { depth: 4, length: limits.tools.text };
        let mut measure = Encoder::measure(&bounds);
        json(pending.forge, &answer, &mut measure);
        let Ok(size) = measure.measured() else { return render::failure(b"result limit", true, 1) };
        let mut out = Encoder::write(size, &bounds);
        json(pending.forge, &answer, &mut out);
        out.finish()
    } else {
        let mut measure = Text::measure();
        text(pending.forge, &answer, &mut measure);
        let mut out = Text::writing_exact(measure);
        text(pending.forge, &answer, &mut out);
        out.finish()
    };
    if bytes.len() > skein_lib::usize_of(limits.tools.text) {
        return render::failure(b"result limit", structured, 1);
    }
    if status == 0 {
        jig::Printed { file: jig::FileEnd::Keep, status, stdout: bytes, stderr: Box::default() }
    } else {
        jig::Printed { file: jig::FileEnd::Keep, status, stdout: Box::default(), stderr: bytes }
    }
}

#[derive(Debug)]
enum Answer {
    Kept { redirect: Box<[u8]> },
    Cleared,
    Start(w::Link),
    Linked(w::Linked),
    Refused { why: &'static [u8], words: Box<[u8]> },
}

fn decode(family: &Family, pending: &Pending, limits: &Limits) -> Option<Answer> {
    if family.family != wire::FORGE || family.version != wire::CLIENT_VERSION {
        return None;
    }
    let bounds = forge::wire_limits(&limits.domain.forge)?;
    let mut reader = Reader::new(&family.bytes);
    let answer = w::Answer::decode(&bounds, &mut reader).ok()?;
    if !reader.is_empty() {
        return None;
    }
    match answer.outcome {
        w::Outcome::LinkClientKept => match pending.step {
            Step::Keep => Some(Answer::Kept { redirect: redirect(pending.forge) }),
            Step::Clear => Some(Answer::Cleared),
            Step::Start | Step::Finish => None,
        },
        w::Outcome::Link(value) => {
            if pending.step == Step::Start {
                Some(Answer::Start(value))
            } else {
                None
            }
        }
        w::Outcome::Linked(value) => {
            if pending.step == Step::Finish && pending.forge == value.forge {
                Some(Answer::Linked(value))
            } else {
                None
            }
        }
        w::Outcome::ConnectRefused(value) => {
            let (why, words) = forge::forges::connect_refusal(&value.why);
            Some(Answer::Refused { why, words })
        }
        w::Outcome::LinkRefused(value) => {
            let (why, words) = refusal(value.why);
            Some(Answer::Refused { why, words: Box::from(words) })
        }
        w::Outcome::Adopted(_)
        | w::Outcome::CoreRefused(_)
        | w::Outcome::ForgeRefused(_)
        | w::Outcome::Unknown
        | w::Outcome::SettingUp
        | w::Outcome::SetUpRefused(_)
        | w::Outcome::Running
        | w::Outcome::StartRefused(_)
        | w::Outcome::StartFailed(_)
        | w::Outcome::Connecting
        | w::Outcome::WelcomeRepository(_)
        | w::Outcome::Page(_)
        | w::Outcome::Accepted(_)
        | w::Outcome::Removed
        | w::Outcome::RemoveRefused(_)
        | w::Outcome::Reset
        | w::Outcome::EndRefused(_)
        | w::Outcome::Dismissed
        | w::Outcome::MakeKept
        | w::Outcome::MakeRefused(_)
        | w::Outcome::Looked
        | w::Outcome::Dial
        | w::Outcome::Overturned
        | w::Outcome::OverturnRefused(_)
        | w::Outcome::Tried
        | w::Outcome::NotTheirs
        | w::Outcome::Follow(_)
        | w::Outcome::DeviceAdded(_)
        | w::Outcome::DeviceRemoved
        | w::Outcome::DeviceRefused(_)
        | w::Outcome::Filed(_)
        | w::Outcome::Handed
        | w::Outcome::Triaged(_)
        | w::Outcome::FindingRefused(_)
        | w::Outcome::Tier(_)
        | w::Outcome::Opened(_)
        | w::Outcome::OpenRefused(_)
        | w::Outcome::WaysRefused(_)
        | w::Outcome::WaysPushed(_)
        | w::Outcome::TourStarted
        | w::Outcome::FileSent(_)
        | w::Outcome::FileRefused(_)
        | w::Outcome::TourRefused
        | w::Outcome::Checkpointed(_)
        | w::Outcome::CheckpointRefused(_)
        | w::Outcome::Started(_)
        | w::Outcome::WorkRefused(_)
        | w::Outcome::Unread
        | w::Outcome::WorkMoved(_)
        | w::Outcome::OfferLanding(_)
        | w::Outcome::LandRefused(_)
        | w::Outcome::OfferStarted(_)
        | w::Outcome::Attended => None,
    }
}

fn refusal(why: w::LinkRefusal) -> (&'static [u8], &'static [u8]) {
    match why {
        w::LinkRefusal::NotAPerson => (b"not_a_person", b"not a person"),
        w::LinkRefusal::NotOffered => {
            (b"not_offered", b"not offered on this forge yet: a person links their own account on a connected Forgejo")
        }
        w::LinkRefusal::InvalidClient => {
            (b"invalid_client", b"client ID must be 1 to 255 printable ASCII bytes without spaces")
        }
        w::LinkRefusal::NoClient => (b"no_client", b"no client ID: an owner sets it with forge link-client"),
        w::LinkRefusal::NoWeb => (b"no_web", b"no web address"),
        w::LinkRefusal::Busy => (b"busy", b"busy"),
        w::LinkRefusal::UnknownCode => (b"unknown_code", b"unknown code"),
        w::LinkRefusal::Writer => (b"writer", b"temper's writer"),
        w::LinkRefusal::Full => (b"full", b"full"),
    }
}

fn redirect(forge: u16) -> Box<[u8]> {
    let digits = skein_lib::Decimal::of(u64::from(forge));
    let parts = [b"PUBLIC/forges/".as_slice(), digits.as_bytes(), b"/link"];
    let mut length = 0_usize;
    for part in parts {
        length = length.checked_add(part.len()).expect("bounded redirect");
    }
    let mut out = skein_lib::Writer::new(length);
    for part in parts {
        out.put(part).expect("measured redirect");
    }
    out.finish()
}

fn host(address: &[u8]) -> &[u8] {
    let Some(rest) = address.strip_prefix(b"https://").or(address.strip_prefix(b"http://")) else { return address };
    let end = skein_lib::bytes::find(rest, b"/").unwrap_or(rest.len());
    rest.get(..end).expect("host precedes the path")
}

fn text(forge: u16, answer: &Answer, out: &mut Text) {
    match answer {
        Answer::Kept { redirect } => {
            out.put(b"link client kept on forge ");
            out.number(u64::from(forge));
            out.put(b"; its redirect address: ");
            out.put(redirect);
            out.put(
                b"\nPUBLIC is temper's public address, or its listener address if no public address is configured.\n",
            );
        }
        Answer::Cleared => out.put(b"cleared\n"),
        Answer::Start(link) => {
            out.put(b"Open this address in a browser signed in to ");
            out.put(host(&link.address));
            out.put(b" as yourself:\n");
            out.put(&link.address);
            out.put(b"\nforge link ");
            out.number(u64::from(forge));
            out.put(b" CODE\n");
        }
        Answer::Linked(link) => {
            out.put(b"linked: ");
            out.put(&link.login);
            out.put(b" (user ");
            out.number(link.user);
            out.put(b") on ");
            out.put(&link.host);
            out.put(b"\n");
            if let Some(was) = link.was {
                out.put(b"replaced user ");
                out.number(was);
                out.put(b"\n");
            }
            if let Some(from) = link.from {
                out.put(b"taken from party ");
                out.number(from);
                out.put(b"\n");
            }
        }
        Answer::Refused { words, .. } => {
            out.put(b"refused: ");
            out.put(words);
            out.put(b"\n");
        }
    }
}

fn json(forge: u16, answer: &Answer, out: &mut Encoder) {
    out.object_start();
    match answer {
        Answer::Kept { redirect } => {
            out.key(b"kept");
            out.object_start();
            out.key(b"forge");
            out.unsigned(u64::from(forge));
            out.key(b"redirect");
            out.string(redirect);
            out.object_end();
        }
        Answer::Cleared => {
            out.key(b"cleared");
            out.object_start();
            out.object_end();
        }
        Answer::Start(link) => {
            out.key(b"link");
            out.object_start();
            out.key(b"address");
            out.string(&link.address);
            out.object_end();
        }
        Answer::Linked(link) => {
            out.key(b"linked");
            out.object_start();
            out.key(b"forge");
            out.unsigned(u64::from(link.forge));
            out.key(b"user");
            out.unsigned(link.user);
            out.key(b"login");
            out.string(&link.login);
            out.key(b"host");
            out.string(&link.host);
            if let Some(was) = link.was {
                out.key(b"was");
                out.unsigned(was);
            }
            if let Some(from) = link.from {
                out.key(b"from");
                out.unsigned(from);
            }
            out.object_end();
        }
        Answer::Refused { why, words } => {
            out.key(b"refused");
            out.object_start();
            out.key(b"why");
            out.string(why);
            out.key(b"words");
            out.string(words);
            out.object_end();
        }
    }
    out.object_end();
}
