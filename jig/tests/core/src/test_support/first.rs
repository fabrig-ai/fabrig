//! Direct Core starts shared by step inputs and domain fixtures (jig/docs/design/domain/testing.md, 9).
use jig_domain_contract::{
    Connector, Declaration,
    effects::{EffectForm, EffectKind, Recovery},
};
use jig_domain_core::test_access;
use jig_domain_core::{self as core, engine::Engine};
use skein_lib::Env;

#[must_use]
pub fn first(config: core::Config, env: &Env<core::Limits>) -> Engine {
    open_first(jig_test_profile::new_engine(config, &env.limits).expect("configured engine"), env)
}

#[must_use]
pub fn open_first(engine: Engine, env: &Env<core::Limits>) -> Engine {
    let mut start = jig_core_kit::fixtures::start::Start::new(
        engine,
        Env { now: env.now, wall: env.wall, limits: env.limits },
        false,
    );
    start.open();
    assert!(test_access::core(&start.engine).start_opened());
    start.engine
}

#[must_use]
pub const fn effect_kind(kind: u16, waits_for_dependencies: bool) -> EffectKind {
    EffectKind { kind, form: EffectForm::Set, recovery: Recovery::Keyed, waits_for_dependencies }
}

#[must_use]
pub fn with_effects(config: core::Config, limits: &core::Limits, effects: &[EffectKind]) -> core::engine::Engine {
    let declarations: Box<[_]> = config
        .connectors
        .iter()
        .copied()
        .map(|connector| {
            let mut declaration = Declaration::empty(Connector(connector));
            if connector == crate::fixtures::CONNECTOR {
                declaration.effects = Box::from(effects);
            }
            declaration
        })
        .collect();
    core::engine::Engine::new(config, &declarations, limits).expect("configured core and its effect kinds")
}
