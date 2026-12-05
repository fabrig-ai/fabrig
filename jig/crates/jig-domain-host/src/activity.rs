//! Content-free best-effort activity (domain/hosts/hub.md, section 5).
use crate::{AgentActivity, Hub, LinkUp, Phase, Request};
use alloc::boxed::Box;
use skein_lib::{Duration, Queue, Token};

pub(crate) fn reported(domain: &mut Hub, owner: Token, activity: AgentActivity) {
    if let Some(hosting) = live(domain, owner) {
        domain.facts.activity(LinkUp::Activity { run: hosting.run, attempt: hosting.attempt, activity });
    }
}

pub(crate) fn background(domain: &mut Hub, owner: Token, change: jig_domain_link::BackgroundChange) {
    if let Some(hosting) = live(domain, owner) {
        domain.facts.activity(LinkUp::Background { run: hosting.run, attempt: hosting.attempt, change });
    }
}

pub(crate) fn live(domain: &Hub, owner: Token) -> Option<crate::Hosting> {
    let hosting = domain.hosting(owner)?;
    match hosting.phase {
        Phase::Active | Phase::Waiting => Some(hosting),
        Phase::Preparing | Phase::Starting | Phase::Ending | Phase::Answered => None,
    }
}

pub(crate) fn unauthorized(domain: &Hub, owner: Token, account: u32, generation: u64, out: &mut Queue<Request>) {
    if let Some(hosting) = live(domain, owner) {
        out.push(Request::Up(LinkUp::Unauthorized { run: hosting.run, attempt: hosting.attempt, account, generation }));
    }
}

pub(crate) fn limited(domain: &Hub, owner: Token, account: u32, reset: Option<Duration>, out: &mut Queue<Request>) {
    if let Some(hosting) = live(domain, owner) {
        out.push(Request::Up(LinkUp::Limited { run: hosting.run, attempt: hosting.attempt, account, reset }));
    }
}

pub(crate) fn account_refused(
    domain: &Hub,
    owner: Token,
    account: u32,
    code: Box<[u8]>,
    reason: Box<[u8]>,
    out: &mut Queue<Request>,
) {
    if let Some(hosting) = live(domain, owner) {
        out.push(Request::Up(LinkUp::AccountRefused {
            run: hosting.run,
            attempt: hosting.attempt,
            account,
            code,
            reason,
        }));
    }
}

pub(crate) fn usage(
    domain: &Hub,
    owner: Token,
    account: u32,
    window: jig_domain_link::UsageWindow,
    out: &mut Queue<Request>,
) {
    if let Some(hosting) = live(domain, owner) {
        out.push(Request::Up(LinkUp::Usage { run: hosting.run, attempt: hosting.attempt, account, window }));
    }
}
