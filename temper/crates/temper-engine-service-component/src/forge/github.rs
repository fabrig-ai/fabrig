//! GitHub names resolved on demand while serving (protocol/forge/README.md, 2.6).
use crate::{engine::Engine, forges};
use alloc::boxed::Box;
use skein_forge::github::redirect::Origin;
use skein_forge_connection::{Request, settings::LogOrigin};
use skein_lib::{Queue, Token};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Api {
    Pending,
    Ready,
    Failed,
}

#[derive(Debug)]
pub(crate) struct Waiting {
    pub(crate) adopted: Option<skein_forge_connection::Access>,
    pub(crate) plans: Queue<Plan>,
}
#[derive(Debug)]
pub(crate) enum Plan {
    Requested { run: Token, plan: skein_forge_setup::host::Plan },
    Running { run: Token, plan: skein_forge_setup::host::Plan },
}
impl Waiting {
    pub(crate) fn new() -> Self {
        Self { adopted: None, plans: Queue::uncapped() }
    }
}

pub(crate) struct Ask {
    pub(crate) forge: u16,
    pub(crate) origin: Origin,
}

pub(crate) fn ask(engine: &mut Engine, forge: u16, origin: Origin) {
    if engine.workers.forges.get(forge).is_none() {
        return;
    }
    let mut count = 0_u32;
    for waiting in &engine.forge.github_asks {
        if waiting.forge == forge {
            count = count.checked_add(1).expect("bounded asks");
        }
    }
    if count >= engine.forge.env.limits.log_origins
        || engine.forge.github_asks.room() == 0
        || engine.drain.is_some()
        || engine.end.is_some()
    {
        engine.forge.down(Request::Unresolved { forge, origin });
    } else {
        engine.forge.github_asks.push(Ask { forge, origin });
    }
}

pub(crate) fn reject_asks(engine: &mut Engine) {
    for _ in 0..engine.forge.github_asks.len() {
        let Ask { forge, origin } = engine.forge.github_asks.pop().expect("queued ask");
        engine.forge.down(Request::Unresolved { forge, origin });
    }
}

fn api_name(engine: &Engine) -> Option<(&[u8], u16)> {
    let (number, _) = engine.forge.github_waiting.iter().next()?;
    let configured = engine.workers.forges.get(*number).expect("kept waiting forge");
    match &configured.api {
        jig_protocol_config::Address::Host { name, port } => Some((name, *port)),
        jig_protocol_config::Address::Addr(_) => unreachable!("waiting forge names GitHub's host"),
    }
}

pub(crate) fn pending(engine: &Engine, notes_room: u32) -> bool {
    if engine.forge.serving.is_none() || engine.end.is_some() || engine.drain.is_some() {
        return false;
    }
    // Make room for a lookup's failure notes before the shell takes the name.
    let waiting = engine.forge.github_waiting.len();
    if waiting > 0 {
        return notes_room >= waiting;
    }
    notes_room > 0 && !engine.forge.github_asks.is_empty()
}

pub(crate) fn unresolved(engine: &Engine) -> Option<(Box<[u8]>, u16)> {
    if !pending(engine, engine.notes.room()) {
        return None;
    }
    if let Some((name, port)) = api_name(engine) {
        return Some((Box::from(name), port));
    }
    let first = engine.forge.github_asks.iter().next()?;
    Some((first.origin.host.clone(), first.origin.port))
}

pub(crate) fn resolved(engine: &mut Engine, name: &[u8], address: Option<core::net::SocketAddr>) {
    let Some((wanted, port)) = unresolved(engine) else { return };
    if wanted.as_ref() != name {
        return;
    }
    if !engine.forge.github_waiting.is_empty() {
        api(engine, name, address);
        return;
    }
    // Share this answer without changing the order of the other hosts.
    for _ in 0..engine.forge.github_asks.len() {
        let Ask { forge, origin } = engine.forge.github_asks.pop().expect("queued ask");
        if !names(&origin, name, port) {
            engine.forge.github_asks.push(Ask { forge, origin });
            continue;
        }
        if let Some(address) = address {
            let address = skein_io::Addr::Ip(core::net::SocketAddr::new(address.ip(), origin.port));
            engine.forge.down(Request::LogOrigin { forge, origin: LogOrigin { origin, address } });
        } else {
            note_unresolved(engine, &origin);
            engine.forge.down(Request::Unresolved { forge, origin });
        }
    }
}

fn names(origin: &Origin, name: &[u8], port: u16) -> bool {
    origin.port == port && origin.host.eq_ignore_ascii_case(name)
}

fn note_unresolved(engine: &mut Engine, origin: &Origin) {
    let said = &mut engine.forge.github_unresolved;
    for held in &*said {
        if names(held, &origin.host, origin.port) {
            return;
        }
    }
    if said.room() == 0 {
        drop(said.pop());
    }
    said.push(origin.clone());
    engine.notes.push(crate::Note::GitHubLogOriginUnresolved { origin: origin.clone() });
}

fn api(engine: &mut Engine, name: &[u8], address: Option<core::net::SocketAddr>) {
    if let Some(address) = address {
        engine.forge.github_api = Api::Ready;
        engine.forge.github.as_mut().expect("GitHub API runtime").address = address;
        engine.forge.names.insert(Box::from(name), address.ip()).expect("kept host capacity");
    } else {
        engine.forge.github_api = Api::Failed;
    }
    for _ in 0..engine.forge.github_waiting.len() {
        let number = *engine.forge.github_waiting.iter().next().expect("waiting forge").0;
        let mut waiting = engine.forge.github_waiting.remove(&number).expect("waiting forge");
        if let Some(address) = address {
            let configured = engine.workers.forges.get(number).expect("kept waiting forge");
            let port = match &configured.api {
                jig_protocol_config::Address::Host { port, .. } => *port,
                jig_protocol_config::Address::Addr(_) => unreachable!("waiting forge names GitHub's host"),
            };
            forges::resolved(engine, number, core::net::SocketAddr::new(address.ip(), port), waiting.adopted);
        } else {
            engine.forge.held.insert(number, Box::from(name)).expect("kept forge capacity");
            engine.notes.push(crate::Note::ForgeNotConnected {
                number,
                why: crate::NotConnected::Unreachable { host: Box::from(name) },
            });
        }
        for _ in 0..waiting.plans.len() {
            let plan = waiting.plans.pop().expect("waiting plan count");
            match plan {
                Plan::Requested { run, plan } => crate::setup::request_plan(engine, run, plan),
                Plan::Running { run, plan } => crate::setup::run_plan(engine, run, plan),
            }
        }
    }
}
