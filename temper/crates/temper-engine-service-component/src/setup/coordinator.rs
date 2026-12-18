//! The routing's side of the setup coordinator (temper/docs/design/protocol/forge/engine.md, 6): it reads the facts
//! off the engine before each step and does each request the coordinator answers.
use super::lifecycle::{self, Purpose};
use crate::engine::Engine;
use alloc::boxed::Box;
use skein_forge_connection as connection;
use skein_lib::{Map, Queue};
use temper_engine_domain as root;
use temper_engine_domain_forge_setup::setup::{Event, Facts, Forge, Note, Plan, Request};
use temper_protocol_records::Item;
use temper_protocol_records_forge as forge_records;

/// The configured forges' facts, as the engine has them now.
pub(super) fn facts(engine: &Engine) -> Facts {
    let numbers = engine.workers.forges.numbers();
    let mut forges = Map::with_capacity(numbers.len());
    for number in &numbers {
        let Some(config) = engine.workers.forges.get(*number) else { continue };
        if lifecycle::configured(engine, *number).is_none() {
            continue;
        }
        let fact = Forge {
            github: config.kind == crate::settings::Kind::GitHub,
            bot: match engine.workers.forges.bot_login(*number) {
                Some(login) => Some(Box::from(login)),
                None => None,
            },
            ended: engine.domain.forge_ended(*number),
            served: engine.setup.served.contains_key(number),
            unreachable: engine.forge.unreachable(*number).is_some(),
            waiting: engine.forge.github_waiting.contains_key(number),
            connected: lifecycle::connected_in_root(&engine.domain, *number),
            accepted: lifecycle::accepted(engine, *number),
            holds_app: lifecycle::has_app(engine, *number),
            mark: lifecycle::app_mark(engine, *number).kept,
        };
        forges.insert(*number, fact).expect("one fact per configured forge");
    }
    Facts {
        open: engine.drain.is_none() && !engine.setup.closing && engine.setup.component.is_some(),
        advancing: true,
        figure: engine.setup.env.limits.runs,
        forges,
    }
}

/// Step the coordinator on the engine's facts, then do what it answers.
pub(crate) fn step(engine: &mut Engine, event: Event) {
    let facts = facts(engine);
    step_on(engine, &facts, event, Queue::uncapped());
}

/// Step on facts the caller has read, with the room the caller gives for what it answers.
pub(super) fn step_on(engine: &mut Engine, facts: &Facts, event: Event, mut out: Queue<Request>) {
    engine.setup.core.step(engine.env.now, facts, event, &mut out);
    while let Some(request) = out.pop() {
        perform(engine, request);
    }
}

/// A step that reads no facts: the forge is gone.
pub(super) fn step_without_facts(engine: &mut Engine, event: Event) {
    let facts =
        Facts { open: false, advancing: false, figure: engine.setup.env.limits.runs, forges: Map::with_capacity(0) };
    step_on(engine, &facts, event, Queue::uncapped());
}

/// Time passes for the coordinator: links expire, and, when `advancing`, what the forges are due starts.
pub(super) fn tick(engine: &mut Engine, advancing: bool) {
    let now = engine.env.now;
    let due = match engine.setup.core.next_deadline() {
        Some(at) => at <= now,
        None => false,
    };
    let wanted = advancing && engine.end.is_none() && !engine.setup.core.installations().pending().is_empty();
    if !due && !wanted && !engine.setup.waiting_ready() {
        return;
    }
    let mut facts = facts(engine);
    facts.advancing = advancing && engine.end.is_none();
    let room = Queue::with_capacity(engine.events.room().min(engine.notes.room().saturating_mul(4)));
    step_on(engine, &facts, Event::Tick, room);
}

fn perform(engine: &mut Engine, request: Request) {
    match request {
        Request::Run { run, plan } => {
            link_paste(engine, run, &plan);
            if let skein_forge_setup::host::Plan::Convert { forge, .. } = &plan {
                converting(engine, run, *forge);
            }
            super::run_plan(engine, run, plan);
        }
        Request::Admit { run, plan } => {
            link_paste(engine, run, &plan);
            super::request_plan(engine, run, plan);
        }
        Request::Keep { keep, forge, item, bytes } => {
            let purpose = Purpose::Setup(keep);
            if item == Item::Origin {
                let Some(config) = lifecycle::configured(engine, forge) else { return };
                let kind = match config.kind {
                    crate::settings::Kind::Forgejo => connection::settings::Kind::Forgejo,
                    crate::settings::Kind::GitHub => connection::settings::Kind::GitHub,
                };
                let origin = forge_records::origin(kind, &config.api).encode();
                lifecycle::keep(engine, forge, item, &origin, purpose);
            } else {
                lifecycle::keep(engine, forge, item, bytes.expose(), purpose);
            }
        }
        Request::KeepPasted { keep, forge, run, item } => {
            // The values stay here: the coordinator only says which item comes next.
            let mut value = None;
            for (_, carry) in &engine.setup.carries {
                if carry.run != Some(run) {
                    continue;
                }
                for (code, token) in &carry.tokens {
                    if *code == item.code() {
                        value = Some(token.clone());
                    }
                }
            }
            if let Some(value) = value {
                lifecycle::keep(engine, forge, item, value.expose(), Purpose::Setup(keep));
            }
        }
        Request::Connect { forge } => lifecycle::connect(engine, forge),
        Request::ConnectLocal { forge } => lifecycle::connect_local(engine, forge),
        Request::Installations { forge, accepted } => {
            crate::forge::tokens::accepted(engine, forge, &accepted);
            engine.forge.down(connection::Request::Installations { forge, accepted });
        }
        Request::TokenRemoved { forge, installation } => crate::forge::tokens::removed(engine, forge, installation),
        Request::Forge(event) => {
            carried(engine, &event);
            engine.events.push(root::Event::Forge(event));
        }
        Request::Setup { run, end } => {
            if !super::public::ended(engine, run, &end, None) {
                engine.events.push(root::Event::Setup { run, end });
            }
        }
        Request::Note(Note::ForgeLacking { number, names }) => {
            engine.notes.push(crate::Note::ForgeLacking { number, names: super::diagnostics::names(&names) });
        }
        Request::Note(Note::BoxLink { line }) => engine.notes.push(crate::Note::BoxLink { line }),
        Request::Note(Note::ForgeSetupStopped { number, plan, stage, why }) => {
            let plan = match plan {
                Plan::Create => crate::SetupPlan::Create,
                Plan::Adopt => crate::SetupPlan::Adopt,
            };
            engine.notes.push(crate::Note::ForgeSetupStopped {
                number,
                why: crate::SetupStopped::Stopped { plan, step: crate::SetupStep { stage, why } },
            });
        }
        Request::Browser { call, answer } => super::routes::browser(engine, call, answer),
    }
}

/// A conversion keeps the connection it found to put back when it stops, and the forge is Connecting meanwhile.
fn converting(engine: &mut Engine, run: skein_lib::Token, forge: u16) {
    if let Some(active) = engine.setup.core.runs_mut().get_mut(&run) {
        active.extra.previous = engine.domain.forge_connection(forge);
    }
    lifecycle::state(engine, forge, temper_engine_domain_forge::Connection::Connecting);
}

/// The run of a paste, of a Check or of an admin's Reconcile is known once the coordinator names it: the carried
/// row and its values follow it.
fn link_paste(engine: &mut Engine, run: skein_lib::Token, plan: &skein_forge_setup::host::Plan) {
    use skein_forge_setup::host::Plan;
    if let Plan::Paste { .. } | Plan::Check { .. } | Plan::Reconcile { .. } = plan
        && let Some(request) = engine.setup.stashed.take()
        && let Some(carry) = engine.setup.carries.get_mut(&request)
    {
        carry.run = Some(run);
    }
}

/// A connect's end releases its key and, when it connected, leaves its carried row to be erased. An admin's row
/// is dropped: the admin connects through `ConnectLocal`, not after the erase.
#[expect(clippy::wildcard_enum_match_arm, reason = "only a connect's answers matter here, of the root's many events")]
fn carried(engine: &mut Engine, event: &temper_engine_domain_forge::Event) {
    use temper_engine_domain_forge::{ConnectAnswer, Event as Forge};
    match event {
        Forge::ConnectEnded { request, connected, .. } => {
            if let Some(carry) = engine.setup.carries.remove(request)
                && *connected
                && !carry.admin
            {
                engine.setup.pastes.insert(carry.number, carry.forge).expect("one pending connect per forge");
            }
        }
        Forge::ConnectAnswered { request, answer: ConnectAnswer::Refused(_), .. } => {
            engine.setup.carries.remove(request);
        }
        _ => {}
    }
}
