//! Native observation of the composition's laying (temper/docs/design/playground.md, 9).
use skein_fake_forge_domain::{Config, Domain};
use skein_lib::{Env, Time};
use std::cell::Cell;
use temper_engine_service_vocabulary::{Laid, Lay, LayRefusal};
use temper_fake::laid::{Layer, Playground};
use temper_service::{End, EngineEnd, Service};

#[derive(Clone, Copy, Debug)]
pub enum Mark {
    LayerStarted(Layer),
    LayerEnded(Layer),
    SubmittedRows,
    LaidEnd,
    Admitted,
    Open,
    Running,
    CloneStarted,
    CloneEnded,
}

type Observer = fn(Mark, Option<Time>);
thread_local! { static OBSERVE: Cell<Option<Observer>> = const { Cell::new(None) }; }

/// Observe the native world without giving its processes a host clock.
#[doc(hidden)]
pub fn observed<R>(observe: Observer, run: impl FnOnce() -> R) -> R {
    struct Restore(Option<Observer>);
    impl Drop for Restore {
        fn drop(&mut self) {
            OBSERVE.set(self.0);
        }
    }
    let _restore = Restore(OBSERVE.replace(Some(observe)));
    run()
}

pub(crate) fn enabled() -> bool {
    OBSERVE.get().is_some()
}

pub(crate) fn mark(mark: Mark, now: Option<Time>) {
    if let Some(observe) = OBSERVE.get() {
        observe(mark, now);
    }
}

pub(crate) fn lay(domain: &mut Domain, env: &Env<Config>, lay: Lay) -> Result<Laid, LayRefusal> {
    let mut laying = Playground::new(lay.deployment, *lay.site, lay.now);
    while let Some(layer) = laying.layer() {
        mark(Mark::LayerStarted(layer), Some(env.now));
        let answer = laying.advance(domain, env);
        mark(Mark::LayerEnded(layer), Some(env.now));
        if let Some(laid) = answer? {
            return Ok(laid);
        }
    }
    unreachable!("every layer advances the laying")
}

pub(crate) fn service(service: &Service, now: Time) {
    if service.is_empty() && service.end() == Some(&End::Engine(EngineEnd::Laid)) {
        mark(Mark::LaidEnd, Some(now));
        return;
    }
    if let Some(engine) = service.engine_domain()
        && engine.ready()
    {
        mark(Mark::Open, Some(now));
        if engine.playground().is_some_and(|row| row.state == temper_engine_domain_forge::PlaygroundState::Running) {
            mark(Mark::Running, Some(now));
        }
    }
}
