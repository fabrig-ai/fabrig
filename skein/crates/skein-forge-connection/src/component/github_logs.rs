//! Listed and learned origins for a job log's one redirect (forge/connection-calls.md, 1.5).
use super::{Base, Common, Component, GitHubCall, GitHubForge, Side, Waiting, find};
use crate::{
    Event, Fact, Limits,
    settings::{Forge, LogOrigin, Transport},
};
use skein_forge::{
    api,
    github::{
        plans::plan::{Comparison, Exchange, Retention},
        redirect::{Origin, Redirect},
    },
};
use skein_lib::{Env, Id, List, Map, Queue, Token};

#[derive(Debug)]
pub(super) struct Origins {
    // Pool, route and conditional answer keys use these stable slots.
    slots: Map<u32, Slot>,
    named: u64,
}

#[derive(Debug)]
enum Slot {
    Listed(LogOrigin),
    Asked { origin: Origin, used: u64 },
    Learned { origin: LogOrigin, used: u64 },
}

impl Origins {
    pub(super) fn new(forge: &mut Forge, capacity: u32) -> Self {
        let mut origins = Self { slots: Map::with_capacity(capacity), named: 0 };
        let listed = core::mem::replace(&mut forge.log_origins, List::with_capacity(0));
        for (index, origin) in listed.into_boxed().into_iter().enumerate() {
            let index = u32::try_from(index).expect("listed origins fit the checked bound");
            origins.insert(index, Slot::Listed(origin));
        }
        origins
    }

    pub(super) fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    fn insert(&mut self, index: u32, slot: Slot) {
        let old = self.slots.insert(index, slot).expect("reserved origin slot");
        assert!(old.is_none(), "origin slot was vacant");
    }

    pub(super) fn len(&self) -> u32 {
        self.slots.len()
    }

    pub(super) fn capacity(&self) -> u32 {
        self.slots.capacity()
    }

    fn vacant(&self) -> Option<u32> {
        if self.len() == self.capacity() {
            return None;
        }
        let mut next = 0_u32;
        for (index, _) in &self.slots {
            if *index != next {
                break;
            }
            next = next.checked_add(1).expect("origin slots fit the configured bound");
        }
        Some(next)
    }

    fn find(&self, origin: &Origin) -> Option<u32> {
        for (index, slot) in &self.slots {
            if slot.origin().same(origin) {
                return Some(*index);
            }
        }
        None
    }

    fn next_use(&mut self) -> u64 {
        self.named = self.named.checked_add(1).expect("redirect sequence");
        self.named
    }

    fn touch(&mut self, index: u32) {
        let used = self.next_use();
        match self.slots.get_mut(&index).expect("matched slot") {
            Slot::Listed(_) => {}
            Slot::Asked { used: held, .. } | Slot::Learned { used: held, .. } => *held = used,
        }
    }

    pub(super) fn resolved(&self, index: u32) -> Option<&LogOrigin> {
        match self.slots.get(&index).expect("slot held by the call") {
            Slot::Listed(origin) | Slot::Learned { origin, .. } => Some(origin),
            Slot::Asked { .. } => None,
        }
    }
}

impl Slot {
    fn origin(&self) -> &Origin {
        match self {
            Self::Listed(log) | Self::Learned { origin: log, .. } => &log.origin,
            Self::Asked { origin, .. } => origin,
        }
    }
}

impl Component {
    pub(super) fn log_origin(
        &mut self,
        env: &Env<Limits>,
        number: u16,
        origin: LogOrigin,
        up: &mut Queue<Event>,
        io: &mut Queue<skein_io::Request>,
    ) {
        let Some(entry) = find(&mut self.forges, number) else { return };
        let base = &mut entry.base;
        let forge = &base.forge;
        let tls = match forge.transport {
            Transport::Plaintext { .. } => false,
            Transport::Tls { .. } => true,
        };
        let checked = crate::limits::check_origin(
            &env.limits,
            &self.common.shared,
            &self.common.owner.user_agent,
            forge,
            tls,
            &origin,
        );
        if let Some(index) = base.origins.find(&origin.origin) {
            let slot = base.origins.slots.get_mut(&index).expect("matched slot");
            let Slot::Asked { used, .. } = slot else { return };
            if checked.is_err() || !address_port(&origin) {
                self.unresolved(env, number, &origin.origin, up, io);
                return;
            }
            drop_resolve(up, number, &origin.origin);
            *slot = Slot::Learned { origin, used: *used };
        } else if checked.is_ok()
            && let Some(index) = base.origins.vacant()
        {
            base.origins.insert(index, Slot::Listed(origin));
        }
    }

    pub(super) fn unresolved(
        &mut self,
        env: &Env<Limits>,
        number: u16,
        origin: &Origin,
        up: &mut Queue<Event>,
        io: &mut Queue<skein_io::Request>,
    ) {
        let Some(entry) = find(&mut self.forges, number) else { return };
        let origins = &mut entry.base.origins;
        let Some(index) = origins.find(origin) else { return };
        let Some(Slot::Asked { .. }) = origins.slots.get(&index) else { return };
        drop_resolve(up, number, origin);
        let mut calls = List::with_capacity(self.common.calls.len());
        for (call, id) in &self.common.calls {
            let waiting = self.common.waiting.get(*id).expect("indexed call");
            if waiting.holds_origin(number, index) {
                calls.push((*call, *id)).expect("bounded calls");
            }
        }
        for (call, id) in calls.into_boxed() {
            if self.common.waiting.get(id).expect("indexed call").deadline <= env.now {
                self.common.expire(call, id, env, up, io);
            } else {
                self.common.finish(call, id, Err(api::Error::Refused), up);
            }
        }
        let _forgotten = origins.slots.remove(&index);
    }
}

fn address_port(log: &LogOrigin) -> bool {
    match log.address {
        skein_io::Addr::Ip(address) => address.port() == log.origin.port,
        skein_io::Addr::InProcess(_) => false,
    }
}

fn drop_resolve(up: &mut Queue<Event>, forge: u16, origin: &Origin) {
    for _ in 0..up.len() {
        let event = up.pop().expect("queued event");
        if let Event::Resolve { forge: source, origin: asked } = &event
            && *source == forge
            && asked.same(origin)
        {
            continue;
        }
        up.push(event);
    }
}

impl Waiting {
    fn holds_origin(&self, forge: u16, index: u32) -> bool {
        if self.repository.forge != forge {
            return false;
        }
        match &self.side {
            Side::GitHub(call) => call.origin() == Some(index),
            Side::Forgejo(_) | Side::Unbegun => false,
        }
    }
}

impl Common {
    fn evict_origin(
        &mut self,
        base: &mut Base,
        env: &Env<Limits>,
        up: &mut Queue<Event>,
        io: &mut Queue<skein_io::Request>,
    ) -> Option<u32> {
        let forge = base.forge.number;
        let mut oldest = None;
        for (index, slot) in &base.origins.slots {
            let used = match slot {
                Slot::Listed(_) => continue,
                Slot::Asked { used, .. } | Slot::Learned { used, .. } => *used,
            };
            if let Some((_, earlier)) = oldest
                && earlier <= used
            {
                continue;
            }
            let mut held = false;
            for (_, id) in &self.calls {
                if self.waiting.get(*id).expect("indexed call").holds_origin(forge, *index) {
                    held = true;
                    break;
                }
            }
            if !held {
                oldest = Some((*index, used));
            }
        }
        let (index, _) = oldest?;
        let slot = base.origins.slots.remove(&index).expect("evictable slot");
        match slot {
            Slot::Asked { origin, .. } => drop_resolve(up, forge, &origin),
            Slot::Learned { .. } => {
                for (_, id) in &self.connections {
                    let c = self.connection_slab.get_mut(*id).expect("indexed connection");
                    if c.forge == forge && c.origin == Some(index) {
                        c.forget_kept();
                        c.abort(env, io);
                    }
                }
                self.kept.forget_origin(forge, index);
            }
            Slot::Listed(_) => unreachable!("listed origins are not evictable"),
        }
        Some(index)
    }

    fn admit_origin(
        &mut self,
        base: &mut Base,
        gh: &mut GitHubForge,
        origin: &Origin,
        env: &Env<Limits>,
        up: &mut Queue<Event>,
        io: &mut Queue<skein_io::Request>,
    ) -> Option<u32> {
        if let Some(index) = base.origins.find(origin) {
            base.origins.touch(index);
            return Some(index);
        }
        if let Some(family) = base.forge.log_family
            && family.holds(origin)
        {
            let index = match base.origins.vacant() {
                Some(index) => index,
                None => self.evict_origin(base, env, up, io)?,
            };
            let used = base.origins.next_use();
            base.origins.insert(index, Slot::Asked { origin: origin.clone(), used });
            up.push(Event::Resolve { forge: base.forge.number, origin: origin.clone() });
            return Some(index);
        }
        let said = &mut gh.state.said_origins;
        for held in &*said {
            if held.same(origin) {
                return None;
            }
        }
        if said.room() == 0 {
            drop(said.pop());
        }
        said.push(origin.clone());
        up.push(Event::Fact { forge: base.forge.number, fact: Fact::Origin { origin: origin.clone() } });
        None
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "the redirect carries its split forge and retention through the call"
    )]
    pub(super) fn follow_github_log(
        &mut self,
        base: &mut Base,
        gh: &mut GitHubForge,
        holder: (Token, Id<Waiting>),
        github: &mut GitHubCall,
        redirect: Redirect,
        retention: Retention,
        env: &Env<Limits>,
        up: &mut Queue<Event>,
        io: &mut Queue<skein_io::Request>,
    ) {
        let (call, id) = holder;
        if let Some(token) = self.waiting.get(id).expect("call").connection {
            let c =
                self.connection_slab.get_mut(*self.connections.get(&token).expect("connection")).expect("connection");
            c.discard_redirect(env);
        }
        self.release_github_call(id, env, io);
        let Some(index) = self.admit_origin(base, gh, &redirect.origin, env, up, io) else {
            self.finish(call, id, Err(api::Error::Refused), up);
            return;
        };
        github.route.as_mut().expect("sent route").origin = Some(index);
        github.plan.as_mut().expect("begun plan").set_pending(Exchange {
            request: skein_forge::github::redirect::request(&redirect),
            retention: Some(retention),
            comparison: Comparison::Full,
        });
        if base.origins.resolved(index).is_some() {
            self.wake = Some(env.now);
        }
    }
}
