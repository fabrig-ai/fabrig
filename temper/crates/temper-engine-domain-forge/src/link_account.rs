//! The applications that configure and claim a person's Forgejo link (temper/docs/design/domain/forge/adoption-person.md, 4).
use crate::{
    Answered, Domain, ForgeRecord, ForgeRefusal, ForgeState, Kind, LinkAccount, LinkAccountAnswer, LinkEvidence,
    LinkNote, LinkRefusal, LinkStart, LinkStartAddress, Linking, Mode, Request,
};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::people::Role;
use skein_lib::{Queue, Token, Wall};

#[derive(Clone, Copy, Hash, Debug)]
pub(crate) struct Pending {
    token: Token,
    forge: u16,
    /// Some only for a finish: the party that must agree with the evidence.
    finishing: Option<u64>,
}

fn record(d: &Domain, forge: u16) -> Result<&ForgeRecord, LinkAccountAnswer> {
    let Some(record) = d.record(forge) else {
        return Err(LinkAccountAnswer::ForgeRefused(ForgeRefusal::NoSuchForge));
    };
    if record.state != ForgeState::Kept {
        return Err(LinkAccountAnswer::ForgeRefused(ForgeRefusal::NoSuchForge));
    }
    if record.kind != Kind::Forgejo || record.mode == Mode::Fake {
        return Err(LinkAccountAnswer::Refused(LinkRefusal::NotOffered));
    }
    Ok(record)
}

fn valid_client(client: &[u8]) -> bool {
    if client.is_empty() || client.len() > 255 {
        return false;
    }
    for byte in client {
        if !byte.is_ascii_graphic() {
            return false;
        }
    }
    true
}

pub(crate) fn keep(
    d: &mut Domain,
    request: Token,
    token: Token,
    role: Option<Role>,
    forge: u16,
    client: Option<Box<[u8]>>,
    out: &mut Queue<Request>,
) {
    let answer = if role == Some(Role::Owner) {
        match record(d, forge) {
            Err(why) => why,
            Ok(_)
                if let Some(client) = &client
                    && !valid_client(client) =>
            {
                LinkAccountAnswer::Refused(LinkRefusal::InvalidClient)
            }
            Ok(record) => {
                if record.link_client != client {
                    let mut record = record.clone();
                    record.link_client = client;
                    crate::forges::save(d, record, out);
                }
                LinkAccountAnswer::ClientKept
            }
        }
    } else {
        LinkAccountAnswer::ForgeRefused(ForgeRefusal::Role)
    };
    answer_to(d, request, token, answer, out);
}

pub(crate) fn asked(
    d: &mut Domain,
    request: Token,
    token: Token,
    person: Option<u64>,
    call: LinkAccount,
    out: &mut Queue<Request>,
) {
    let held = Pending { token, forge: call.forge, finishing: if call.code.is_some() { person } else { None } };
    let service = match exchange(d, request, person, call) {
        Ok(service) => service,
        Err(why) => {
            answer_to(d, request, token, why, out);
            return;
        }
    };
    d.connect.links.insert(request, held).expect("admitted link exchange");
    out.push(service);
}

fn exchange(d: &Domain, request: Token, person: Option<u64>, call: LinkAccount) -> Result<Request, LinkAccountAnswer> {
    let Some(person) = person else { return Err(LinkAccountAnswer::Refused(LinkRefusal::NotAPerson)) };
    let LinkAccount { forge, code } = call;
    let record = record(d, forge)?;
    let Some(client) = &record.link_client else { return Err(LinkAccountAnswer::Refused(LinkRefusal::NoClient)) };
    if d.connect.links.len() == d.connect.links.capacity() {
        return Err(LinkAccountAnswer::Refused(LinkRefusal::Busy));
    }
    Ok(match code {
        Some(code) => Request::LinkFinish { forge, person, request, code },
        None => Request::LinkStart { forge, person, request, client: client.clone(), place: record.place.clone() },
    })
}

pub(crate) fn started(d: &mut Domain, forge: u16, request: Token, answer: LinkStart, out: &mut Queue<Request>) {
    let Some(held) = take(d, forge, request, false) else {
        out.push(Request::LinkNoted { forge, note: LinkNote::StartUnclaimed });
        return;
    };
    let answer = match record(d, forge) {
        Err(why) => why,
        Ok(_) => match answer {
            LinkStart::Address(address) => LinkAccountAnswer::Link(LinkStartAddress(address)),
            LinkStart::Busy => LinkAccountAnswer::Refused(LinkRefusal::Busy),
            LinkStart::NoWeb => LinkAccountAnswer::Refused(LinkRefusal::NoWeb),
        },
    };
    answer_to(d, request, held.token, answer, out);
}

pub(crate) fn finished(
    d: &mut Domain,
    wall: Wall,
    forge: u16,
    request: Token,
    evidence: LinkEvidence,
    out: &mut Queue<Request>,
) {
    let Some(held) = take(d, forge, request, true) else {
        out.push(Request::LinkNoted { forge, note: LinkNote::FinishUnclaimed });
        return;
    };
    let answer = match evidence {
        LinkEvidence::User { person, user, login } if held.finishing == Some(person) => {
            link(d, wall, forge, person, user, login, out)
        }
        LinkEvidence::User { .. } | LinkEvidence::Unknown => LinkAccountAnswer::Refused(LinkRefusal::UnknownCode),
    };
    answer_to(d, request, held.token, answer, out);
}

fn take(d: &mut Domain, forge: u16, request: Token, finishing: bool) -> Option<Pending> {
    let held = d.connect.links.get(&request)?;
    if held.forge != forge || held.finishing.is_some() != finishing {
        return None;
    }
    d.connect.links.remove(&request)
}

fn link(
    d: &mut Domain,
    wall: Wall,
    forge: u16,
    person: u64,
    user: u64,
    login: Box<[u8]>,
    out: &mut Queue<Request>,
) -> LinkAccountAnswer {
    let record = match record(d, forge) {
        Ok(record) => record,
        Err(why) => return why,
    };
    let Some(web) = &record.place.web else { return LinkAccountAnswer::Refused(LinkRefusal::NoWeb) };
    let host = crate::host(web);
    let at = wall.as_nanos().div_euclid(1_000_000);
    let (was, from) = match crate::link::person_link(d, forge, person, user, at, out) {
        Linking::Linked { was, from } => (was, from),
        Linking::Same => (None, None),
        Linking::Writer => return LinkAccountAnswer::Refused(LinkRefusal::Writer),
        Linking::Full => return LinkAccountAnswer::Refused(LinkRefusal::Full),
        Linking::Ended => return LinkAccountAnswer::ForgeRefused(ForgeRefusal::NoSuchForge),
    };
    LinkAccountAnswer::Linked { forge, user, login, host, was, from }
}

fn answer_to(d: &mut Domain, request: Token, token: Token, answer: LinkAccountAnswer, out: &mut Queue<Request>) {
    d.connect.answer(request, token, Answered::LinkAccount(answer), out);
}
