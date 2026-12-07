//! The shared Deployment head's read (temper/docs/design/client/pages/settings.md, 1).
use super::{Pages, Request, accounts, handle, limit_settings};
use crate::{Address, Limits, forge};
use jig_client::{Client, Handle, Link, Readout, Told};
use skein_lib::Queue;
use temper_client_protocol_wire::{self as wire, v1 as w};

#[derive(Debug)]
pub(super) struct Restart {
    read: Option<Handle>,
    visit: Option<Visit>,
}

#[derive(Debug)]
struct Visit {
    reader: Option<u64>,
    answer: Option<w::RestartAnswer>,
}

impl Restart {
    pub(super) const fn new() -> Self {
        Self { read: None, visit: None }
    }

    pub(super) fn went(&mut self, address: &Address, changing: bool) {
        if !changing && self.visit.is_some() {
            return;
        }
        self.visit = if let Address::Accounts
        | Address::Forges
        | Address::Models { .. }
        | Address::Builders { .. }
        | Address::Members
        | Address::Limits = address
        {
            Some(Visit { reader: None, answer: None })
        } else {
            None
        };
    }

    pub(super) fn leave(&mut self) {
        self.visit = None;
    }

    pub(super) fn told(&mut self, told: &Told, limits: &Limits) -> bool {
        let Told::Page { handle, page } = told else { return false };
        let Some(visit) = &mut self.visit else { return false };
        if visit.reader.is_none() || self.read != Some(*handle) {
            return false;
        }
        visit.answer = if let Readout::Family { family: wire::FORGE, record: Some(record) } = page
            && let Some(bounds) = forge::wire_limits(&limits.forge)
        {
            wire::decode_restart_answer(record, &bounds)
        } else {
            None
        };
        true
    }
}

pub(super) fn configure(
    pages: &mut Pages,
    client: &Client,
    link: Link,
    live_again: bool,
    limits: &Limits,
    out: &mut Queue<Request>,
) {
    let state = &mut pages.restart;
    let Some(visit) = &mut state.visit else { return };
    let me = accounts::current_me(client);
    let reader = if let Some(me) = me
        && pages.watching
        && limit_settings::owner(Some(me))
    {
        Some(me.party.number)
    } else {
        None
    };
    if visit.reader != reader {
        visit.reader = None;
        visit.answer = None;
    }
    if reader.is_none() || link != Link::Live || (visit.reader.is_some() && !live_again) {
        return;
    }
    let Some(bounds) = forge::wire_limits(&limits.forge) else { return };
    // A new visit or reconnect replaces a pending read instead of using another read slot.
    let read = match state.read {
        Some(read) => read,
        None => handle(&mut pages.next),
    };
    state.read = Some(read);
    visit.reader = reader;
    limit_settings::read(read, w::Read::Restart, &bounds, out);
}

impl Pages {
    #[must_use]
    pub fn restart(&self, client: &Client) -> Option<&w::RestartAnswer> {
        let visit = self.restart.visit.as_ref()?;
        let me = accounts::current_me(client)?;
        if limit_settings::owner(Some(me)) && visit.reader == Some(me.party.number) {
            visit.answer.as_ref()
        } else {
            None
        }
    }
}
