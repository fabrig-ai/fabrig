//! Drain before closing children, close the store last (protocol/service-routing.md, 1, protocol/service-process.md, 1).
use crate::{End, Stop, engine::Engine};
use jig_protocol_config::{Path, Problems, What};
use temper_engine_domain as root;

#[expect(
    clippy::struct_excessive_bools,
    reason = "the drain retains the independent start-mark gate alongside its close progress"
)]
pub(crate) struct Drain {
    pub(crate) closing: bool,
    pub(crate) requested: bool,
    before_mark: bool,
    pub(crate) agents_ended: bool,
    stopped: Option<Stop>,
    pub(crate) laying: Option<crate::lay_stop::Laying>,
    pub(crate) unsettled: skein_lib::List<root::Unsettled>,
}
/// A second call aborts, ending at once with the reason a failure's drain
/// carries (protocol/binaries.md).
pub(crate) fn shutdown(engine: &mut Engine) {
    begin(engine, None);
}

pub(crate) fn begin(engine: &mut Engine, laying: Option<crate::lay_stop::Laying>) {
    if let Some(drain) = &mut engine.drain {
        engine.end = Some(match drain.stopped.take() {
            Some(why) => End::Stopped(why),
            None => End::Aborted,
        });
        engine.abort_if_ended();
        return;
    }
    engine.drain = Some(Drain {
        closing: false,
        requested: false,
        before_mark: !engine.start_runtime(),
        // The standalone owner supplies its worker's state each pass.
        agents_ended: true,
        stopped: None,
        laying,
        unsettled: skein_lib::List::with_capacity(engine.env.limits.forge.entries),
    });
    crate::forge::github::reject_asks(engine);
    engine.workers.down(engine.env.now, jig_protocol_engine_workers::Event::Stop, &mut engine.worker_inputs);
    engine.receive_workers();
    engine.clients.down(jig_protocol_engine_clients::Event::Stop);
    advance(engine);
}
pub(crate) fn drained(engine: &mut Engine) {
    let Some(drain) = &mut engine.drain else {
        return;
    };
    if drain.closing {
        return;
    }
    drain.closing = true;
    let laying = drain.laying.is_some();
    engine.setup.close();
    engine.forge.down(skein_forge_connection::Request::Close);
    if before_mark(engine) {
        engine.clients.close_before_mark();
    } else {
        if laying {
            // A start's answer needs the next engine. It cannot hold this engine's drain.
            engine.clients.down(jig_protocol_engine_clients::Event::Application(
                jig_protocol_engine_clients::FromApplication::Drained,
            ));
        }
        engine.clients.down(jig_protocol_engine_clients::Event::Close);
    }
    engine.workers.close(engine.env.now, &mut engine.worker_inputs);
    engine.receive_workers();
    if before_mark(engine) {
        if let Some(accounts) = &mut engine.accounts {
            accounts.abort();
        }
    } else if engine.accounts.is_some() {
        engine.step(root::Event::Account(jig_domain_core::accounts::Event::Close));
    }
}
pub(crate) fn advance(engine: &mut Engine) {
    if engine.end.is_some() {
        return;
    }
    let unstarted = engine.domain.start_phase().is_none() && !engine.start_runtime();
    let Some(drain) = &mut engine.drain else {
        return;
    };
    if !drain.requested {
        // Before the root starts there is no domain work to drain.
        if unstarted {
            drain.requested = true;
            drained(engine);
            return;
        }
        // A refused stop is retried before another root input or continuation.
        if root::try_step(&mut engine.domain, &engine.env, root::Event::Stop).is_ok() {
            drain.requested = true;
            engine.drain_notes();
        }
        return;
    }
    if !drain.closing {
        return;
    }
    engine.setup.close();
    let closed = match &engine.accounts {
        Some(accounts) => accounts.idle(),
        None => true,
    };
    if drain.agents_ended
        && closed
        && engine.setup.closed
        && engine.setup.io.is_empty()
        && engine.forge.closed
        && engine.forge.io.is_empty()
        && engine.workers.host.closed()
        && engine.clients.closed
        && engine.clients.io.is_empty()
        && (engine.store.idle() || unstarted)
        && engine.events.is_empty()
        && engine.requests.is_empty()
    {
        if !crate::lay_stop::settled(engine) {
            return;
        }
        engine.store.close_settled();
        if engine.store.closed() {
            engine.end = Some(match engine.drain.as_mut().expect("draining").stopped.take() {
                Some(why) => End::Stopped(why),
                None if crate::lay_stop::finished(engine) => End::Laid,
                None => End::Drained,
            });
        }
    }
}
pub(crate) fn frame_too_large(engine: &mut Engine, number: u64, task: u64, bytes: u32, limit: u32) {
    engine.step(root::Event::Store(root::StoreInput::Uncommitted { number }));
    engine.end = Some(End::Stopped(Stop::FrameTooLarge { number, task, bytes, limit }));
}
pub(crate) fn failed(engine: &mut Engine, number: u64, why: crate::CommitStop) {
    engine.step(root::Event::Store(root::StoreInput::Uncommitted { number }));
    engine.end = Some(End::Stopped(Stop::CommitFailed { number, why }));
}
pub(crate) fn open(engine: &mut Engine, why: &jig_protocol_store::OpenRefusal) {
    engine.end = Some(End::Stopped(Stop::StoreOpen { why: why.clone() }));
}
pub(crate) fn unavailable(engine: &mut Engine, member: &[u8]) {
    let mut problems = Problems::empty();
    problems.push(Path::root().member(member), What::Refers);
    engine.end = Some(End::Stopped(Stop::Start(problems)));
}

/// Losing the webhook listener drains the engine (protocol/forge/engine.md, 3).
pub(crate) fn hooks(engine: &mut Engine) {
    if engine.drain.is_none() {
        shutdown(engine);
    }
    if let Some(drain) = &mut engine.drain
        && drain.stopped.is_none()
    {
        drain.stopped = Some(Stop::Hooks);
    }
}

/// Keep the application's page cause beside the root's named start stop.
pub(crate) fn root(engine: &mut Engine) {
    let stopped = match engine.domain.start_stop() {
        Some(root::StartStop::Core { phase, failure }) => Stop::StartRefused { phase, failure },
        Some(root::StartStop::Room(refusal)) => Stop::Room(refusal),
        Some(root::StartStop::Load(failure)) => match engine.store.routes.row_failure() {
            Some(row) => Stop::StoreRow { row: row.clone() },
            None => Stop::RestorePage { range: failure.range, failure: engine.store.routes.page_failure().cloned() },
        },
        Some(root::StartStop::ForgeRow(key)) => Stop::StoreRow {
            row: crate::UnreadableRow {
                key: temper_protocol_store::keys::encode(&key, u32::MAX).expect("change part key"),
                lowered: None,
            },
        },
        Some(root::StartStop::ForgeFit { phase, failure }) => Stop::ForgeFit { phase, failure },
        Some(root::StartStop::BranchWrites(name, count)) => Stop::BranchWrites(name, count),
        Some(root::StartStop::ForgeLink { phase, link }) => Stop::ForgeLink { phase, link },
        Some(root::StartStop::Binding) => Stop::Binding,
        Some(root::StartStop::Setting(key)) => Stop::Setting(key),
        None => match engine.domain.journal_stop() {
            Some(why) => Stop::Journal { why },
            None => Stop::Binding,
        },
    };
    let stopped = match crate::limit_settings::restore_refusal(engine.limits_in_force.as_deref(), &stopped) {
        Some(named) => named,
        None => stopped,
    };
    engine.end = Some(End::Stopped(stopped));
}

pub(crate) fn closing(engine: &Engine) -> bool {
    match &engine.drain {
        Some(drain) => drain.closing,
        None => false,
    }
}

pub(crate) fn before_mark(engine: &Engine) -> bool {
    match &engine.drain {
        Some(drain) => drain.before_mark,
        None => false,
    }
}

/// The root's stopped start wins over a store mark answered in the same pass.
pub(crate) fn marked(engine: &Engine) -> bool {
    engine.store.host.mark_durable() && !before_mark(engine)
}

pub(crate) fn requested(engine: &Engine) -> bool {
    match &engine.drain {
        Some(drain) => drain.requested,
        None => false,
    }
}
