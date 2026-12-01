//! Root startup and connector declaration (temper/docs/design/domain/root-translation.md, 1).
use alloc::boxed::Box;
use temper_engine_domain_forge as forge;

/// Startup configuration, supplied once by the shell (domain/root-translation.md, 1):
/// the core's whole, as jig's applications hold it, and temper's own.
#[derive(Debug)]
pub struct Config {
    /// Measured charter costs, including without an agent (temper/docs/design/domain/agent/room.md, 4.4).
    pub host_part: temper_engine_domain_room::HostPart,
    /// Deployment funding span (domain/routing.md, 7).
    pub period_span: skein_lib::Duration,
    /// The core's rules, charters, owners and projects; its one connector is
    /// the forge's; whether the workers run in the engine's process is
    /// configuration too, set by an in-process hosts' listener: standalone,
    /// they do (domain/root.md, 2).
    pub core: jig_domain_core::Config,
    /// Operator hold taken once at start (domain/landing-settings.md, 1.3).
    pub landing_held: bool,
    /// The forge's kind defaults at this start (temper/docs/design/domain/routing.md, 6).
    pub kinds_stock: Box<[forge::settings::Stock]>,
    /// The stock ways, in their order (temper/docs/design/protocol/configuration/settings.md, 8).
    pub ways_stock: Box<[temper_engine_domain_ways::StockWay]>,
    /// Forge writer identities and this deployment's branch namespace.
    pub forge: temper_engine_domain_forge::Config,
    /// Each forge's git identity, an application credential (D10;
    /// protocol/credentials.md, "each repository to a git identity").
    pub identities: Box<[forge::GitIdentity]>,
    /// Machine places for new forge records (temper/docs/design/protocol/configuration/engine.md).
    pub machine: Option<forge::Machine>,
    pub forges: Box<[forge::Configured]>,
    pub under_box: bool,
    pub playground: Option<forge::PlaygroundConfig>,
}

/// The forge's connector capabilities, in the engine's vocabulary.
/// The engine root's declaration for the forge connector.
#[must_use]
pub fn forge_declaration(connector: u16, forge_tasks: u32) -> jig_domain_contract::Declaration {
    use jig_domain_contract::{
        Connector, Declaration,
        effects::{EffectForm, EffectKind, Recovery},
        resources::{ResourceKind, Rule, Taken},
    };
    let hold = match forge::resources::BRANCH_HOLD {
        forge::resources::HoldKind::Exclusive { wait } => {
            Rule::Exclusive { taken: if wait { Taken::Waits } else { Taken::Refuses } }
        }
        forge::resources::HoldKind::Shared => unreachable!("private branch kind takes exclusive holds"),
    };
    let count = u32::try_from(forge::EFFECT_KINDS.len()).expect("bounded forge kinds");
    let mut effects = skein_lib::List::with_capacity(count);
    for row in forge::EFFECT_KINDS {
        let form = match row.form {
            forge::EffectForm::Creation => EffectForm::Creation,
            forge::EffectForm::Transition => EffectForm::Transition,
            forge::EffectForm::Set => EffectForm::Set,
        };
        let recovery = match row.recovery {
            forge::Recovery::Keyed => Recovery::Keyed,
            forge::Recovery::Conditional => Recovery::Conditional,
            forge::Recovery::Idempotent => Recovery::Idempotent,
            forge::Recovery::Unrecoverable => Recovery::Unrecoverable,
        };
        effects
            .push(EffectKind { kind: row.kind, form, recovery, waits_for_dependencies: row.waits_for_dependencies })
            .expect("one declaration per forge write kind");
    }
    Declaration {
        connector: Connector(connector),
        resources: Box::new([ResourceKind { kind: 1, hold }]),
        effects: effects.into_boxed(),
        projects_goals: true,
        plans: true,
        settings_revisions: true,
        judges_entrances: true,
        held_keys: forge::milestone_key_capacity(forge_tasks),
    }
}
