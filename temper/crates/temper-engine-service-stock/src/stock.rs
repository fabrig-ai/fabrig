//! temper's stock settings, the binary's defaults (protocol/configuration/stock.md and protocol/configuration/settings.md, 5).
#![expect(
    clippy::disallowed_macros,
    reason = "stock instructions are held in the binary (protocol/configuration/stock.md)"
)]
mod kinds;
pub use kinds::kinds;
mod agents;
pub use agents::{AGENT_ENDPOINTS, AGENT_FALLBACK, AGENT_PROFILE, agents};
mod agent_kind_marks;
pub use agent_kind_marks::agent_kind_marks;
mod agent_run_names;
pub use agent_run_names::agent_run_names;
mod providers;
pub use providers::{providers, scripted};

use alloc::boxed::Box;
use jig_domain_core::authority;
use jig_domain_core::people::{TemplateBudget, TemplateDeadline, TemplateExecutor};
use jig_domain_core::tasks::{
    Cadence, Contract, EndedBy, Flags, Reasons, ResultsWake, Retention, STANDARD_SPEED, WakePolicy, WakeRule,
};
use jig_domain_core::{
    Charter, CharterPart, ConfiguredPolicy, Model, RunPolicy, Speed, Template, ToolFamilies,
    settings::{CatalogueModel, Defaults, ModelSource, Setting, charters::CharterLater},
};
use skein_lib::{Duration, List, Map, Wall, bytes};

/// Settings defaults supplied at a start (protocol/configuration/stock.md).
/// The binary uses Stock; an in-process test world may pass its own values.
#[derive(Debug)]
#[cfg_attr(
    not(target_arch = "wasm32"),
    expect(clippy::large_enum_variant, reason = "worlds supply jig and forge defaults together at startup")
)]
pub enum Given {
    Stock,
    /// Providers pinned before the start builds any component.
    Running {
        given: Box<Given>,
        providers: Box<[jig_protocol_config::ProviderSetting]>,
        fixed: Box<[jig_protocol_config::ProviderSetting]>,
    },
    Own {
        jig: Defaults,
        forge: Box<[temper_engine_domain_forge::settings::Stock]>,
    },
}
impl Given {
    /// Retain the defaults beside the non-setting startup facts.
    #[must_use]
    pub fn copied(&self) -> Self {
        match self {
            Self::Stock => Self::Stock,
            Self::Own { jig, forge } => Self::Own { jig: copy_defaults(jig), forge: forge.clone() },
            Self::Running { given, providers, fixed } => {
                Self::Running { given: Box::new(given.copied()), providers: providers.clone(), fixed: fixed.clone() }
            }
        }
    }
    #[must_use]
    pub fn with_providers(
        &self,
        providers: Box<[jig_protocol_config::ProviderSetting]>,
        fixed: Box<[jig_protocol_config::ProviderSetting]>,
    ) -> Self {
        let source = self.source();
        let given = match source {
            Self::Stock => Self::Stock,
            Self::Running { .. } => unreachable!("unwrapped source"),
            Self::Own { forge, .. } => Self::Own {
                jig: source
                    .defaults(
                        &jig_protocol_config::Llm {
                            models: Box::new([]),
                            providers: Box::new([]),
                            endpoints: Box::new([]),
                        },
                        0,
                    )
                    .expect("owned defaults copy"),
                forge: forge.clone(),
            },
        };
        Self::Running { given: Box::new(given), providers, fixed }
    }
    #[must_use]
    pub fn source(&self) -> &Self {
        let mut source = self;
        while let Self::Running { given, .. } = source {
            source = given;
        }
        source
    }
    #[must_use]
    pub fn running(&self) -> Box<[jig_protocol_config::ProviderSetting]> {
        match self {
            Self::Running { providers, .. } => providers.clone(),
            Self::Own { jig, .. } => jig.providers.clone(),
            Self::Stock => providers(),
        }
    }
    #[must_use]
    pub fn fixed(&self) -> Box<[jig_protocol_config::ProviderSetting]> {
        match self {
            Self::Running { fixed, .. } => fixed.clone(),
            Self::Own { .. } | Self::Stock => Box::new([]),
        }
    }
    /// Defaults passed by the binary or constructed from stock for startup.
    #[must_use]
    pub fn defaults(&self, llm: &jig_protocol_config::Llm, result_bytes: u32) -> Option<Defaults> {
        match self.source() {
            Self::Running { .. } => unreachable!("source unwraps the running providers"),
            Self::Stock => checked(llm, result_bytes),
            Self::Own { jig: own, .. } => {
                let mut policies = Map::with_capacity(own.policies.len());
                for (number, policy) in &own.policies {
                    policies.insert(*number, policy.clone()).expect("counted policies");
                }
                let mut configured = List::uncapped();
                let mut scripted_model = false;
                for model in &own.models {
                    scripted_model |= model.number == 8;
                    configured.push(model.clone()).expect("world models");
                }
                if !scripted_model {
                    for model in models(llm) {
                        if model.number == 8 {
                            configured.push(model).expect("the box's scripted model");
                        }
                    }
                }
                Some(Defaults {
                    brought: own.brought.clone(),
                    limits: own.limits.clone(),
                    providers: own.providers.clone(),
                    workers: Box::new([]),
                    models: configured.into_boxed(),
                    charters: own.charters.clone(),
                    templates: own.templates.clone(),
                    policies,
                    rules: own.rules.clone(),
                })
            }
        }
    }
}

fn copy_defaults(own: &Defaults) -> Defaults {
    let mut policies = Map::with_capacity(own.policies.len());
    for (number, policy) in &own.policies {
        policies.insert(*number, policy.clone()).expect("counted policies");
    }
    Defaults {
        brought: own.brought.clone(),
        providers: own.providers.clone(),
        limits: own.limits.clone(),
        workers: Box::new([]),
        models: own.models.clone(),
        charters: own.charters.clone(),
        templates: own.templates.clone(),
        policies,
        rules: own.rules.clone(),
    }
}

/// The numbered defaults (temper/docs/design/protocol/configuration/stock.md).
struct StockModel {
    number: u32,
    provider: u32,
    name: &'static [u8],
    shown: Option<&'static [u8]>,
    effort: Option<&'static [u8]>,
    efforts: &'static [&'static [u8]],
    input: u64,
    cached: u64,
    cache_write: Option<u64>,
    output: u64,
    unit: u32,
    speeds: &'static [StockSpeed],
}
struct StockSpeed {
    name: &'static [u8],
    also: &'static [&'static [u8]],
    input: u64,
    cached: u64,
    cache_write: u64,
    output: u64,
}
const MODELS: &[StockModel] = &[
    StockModel {
        number: 1,
        provider: 2,
        name: b"claude-opus-5-5",
        shown: Some(b"Opus 5.5"),
        effort: Some(b"high"),
        efforts: &[b"low", b"medium", b"high", b"xhigh", b"max"],
        input: 4_000,
        cached: 200,
        cache_write: Some(5_000),
        output: 20_000,
        unit: 1_000_000,
        speeds: &[StockSpeed {
            name: b"fast",
            also: &[],
            input: 8_000,
            cached: 400,
            cache_write: 10_000,
            output: 40_000,
        }],
    },
    StockModel {
        number: 2,
        provider: 2,
        name: b"claude-sonnet-5-5",
        shown: Some(b"Sonnet 5.5"),
        effort: Some(b"high"),
        efforts: &[b"low", b"medium", b"high", b"xhigh", b"max"],
        input: 2_000,
        cached: 200,
        cache_write: Some(2_500),
        output: 10_000,
        unit: 1_000_000,
        speeds: &[],
    },
    StockModel {
        number: 3,
        provider: 2,
        name: b"claude-fable-5-1",
        shown: Some(b"Fable 5.1"),
        effort: Some(b"high"),
        efforts: &[b"low", b"medium", b"high", b"xhigh", b"max"],
        input: 10_000,
        cached: 250,
        cache_write: Some(12_500),
        output: 50_000,
        unit: 1_000_000,
        speeds: &[],
    },
    StockModel {
        number: 4,
        provider: 1,
        name: b"gpt-6.1-sol",
        shown: Some(b"GPT-6.1 Sol"),
        effort: Some(b"high"),
        efforts: &[b"low", b"medium", b"high", b"xhigh", b"max"],
        input: 2_000,
        cached: 2_000,
        cache_write: None,
        output: 10_000,
        unit: 1_000_000,
        speeds: &[],
    },
    StockModel {
        number: 5,
        provider: 1,
        name: b"gpt-6-astra",
        shown: Some(b"GPT-6 Astra"),
        effort: Some(b"high"),
        efforts: &[b"low", b"medium", b"high", b"xhigh", b"max"],
        input: 10_000,
        cached: 10_000,
        cache_write: None,
        output: 50_000,
        unit: 1_000_000,
        speeds: &[],
    },
    StockModel {
        number: 6,
        provider: 1,
        name: b"gpt-6.1-terra",
        shown: Some(b"GPT-6.1 Terra"),
        effort: Some(b"medium"),
        efforts: &[b"none", b"low", b"medium", b"high", b"xhigh", b"max"],
        input: 1_000,
        cached: 1_000,
        cache_write: None,
        output: 5_000,
        unit: 1_000_000,
        speeds: &[],
    },
    StockModel {
        number: 7,
        provider: 1,
        name: b"gpt-6-luna",
        shown: Some(b"GPT-6 Luna"),
        effort: Some(b"medium"),
        efforts: &[b"none", b"low", b"medium", b"high", b"xhigh", b"max"],
        input: 100,
        cached: 100,
        cache_write: None,
        output: 500,
        unit: 1_000_000,
        speeds: &[],
    },
    StockModel {
        number: 8,
        provider: 3,
        name: b"demo",
        shown: None,
        effort: None,
        efforts: &[],
        input: 1,
        cached: 1,
        cache_write: None,
        output: 1,
        unit: 1_000,
        speeds: &[],
    },
    StockModel {
        number: 9,
        provider: 1,
        name: b"gpt-6.2-sol",
        shown: Some(b"GPT-6.2 Sol"),
        effort: Some(b"high"),
        efforts: &[b"low", b"medium", b"high", b"xhigh", b"max"],
        input: 2_000,
        cached: 100,
        cache_write: Some(2_500),
        output: 10_000,
        unit: 1_000_000,
        speeds: &[
            StockSpeed {
                name: b"fast",
                also: &[b"priority"],
                input: 4_000,
                cached: 200,
                cache_write: 5_000,
                output: 20_000,
            },
            StockSpeed {
                name: b"ultrafast",
                also: &[],
                input: 12_000,
                cached: 600,
                cache_write: 15_000,
                output: 60_000,
            },
        ],
    },
    StockModel {
        number: 10,
        provider: 2,
        name: b"claude-fable-5-2",
        shown: Some(b"Fable 5.2"),
        effort: Some(b"high"),
        efforts: &[b"low", b"medium", b"high", b"xhigh", b"max"],
        input: 8_000,
        cached: 200,
        cache_write: Some(10_000),
        output: 40_000,
        unit: 1_000_000,
        speeds: &[],
    },
    StockModel {
        number: 11,
        provider: 1,
        name: ASTRA,
        shown: Some(b"GPT-6.2 Astra"),
        effort: Some(b"high"),
        efforts: &[b"low", b"medium", b"high", b"xhigh", b"max"],
        input: 8_000,
        cached: 400,
        cache_write: Some(10_000),
        output: 40_000,
        unit: 1_000_000,
        speeds: &[],
    },
];

// Keep the numbers and names of retired defaults for stored references.
const RETIRED_MODELS: &[u32] = &[3, 4, 5, 7];

fn offers_effort(model: &Model, effort: &[u8]) -> bool {
    for offered in &model.efforts {
        if offered.as_ref() == effort {
            return true;
        }
    }
    false
}

fn boxed_names(names: &[&[u8]]) -> Box<[Box<[u8]>]> {
    let mut values = List::with_capacity(u32::try_from(names.len()).expect("stock names"));
    for name in names {
        values.push(bytes::copy_of(name)).expect("stock name count");
    }
    values.into_boxed()
}

fn speeds(rows: &[StockSpeed]) -> Box<[Speed]> {
    let mut values = List::with_capacity(u32::try_from(rows.len()).expect("stock speeds"));
    for row in rows {
        values
            .push(Speed {
                name: bytes::copy_of(row.name),
                also: boxed_names(row.also),
                input_price: row.input,
                cached_price: row.cached,
                cache_write_price: Some(row.cache_write),
                output_price: row.output,
            })
            .expect("stock speed count");
    }
    values.into_boxed()
}

/// The stock catalogue: six offered provider models, withdrawn rows for their old
/// numbers, and the scripted model where its provider runs.
#[must_use]
pub fn models(llm: &jig_protocol_config::Llm) -> Box<[CatalogueModel]> {
    let mut models = List::with_capacity(u32::try_from(MODELS.len()).expect("stock model count"));
    let stock = providers();
    let mut available = List::uncapped();
    let mut endpoints = List::uncapped();
    for value in stock {
        available.push(value.provider).expect("stock providers");
        for endpoint in value.endpoints {
            endpoints.push(endpoint).expect("stock endpoints");
        }
    }
    for provider in &llm.providers {
        if provider.number == 3 {
            available.push(provider.clone()).expect("scripted provider");
            for endpoint in &llm.endpoints {
                if endpoint.provider.as_ref() == b"demo" {
                    endpoints.push(endpoint.clone()).expect("scripted endpoint");
                }
            }
        }
    }
    for row in MODELS {
        for provider in &available {
            if provider.number != row.provider {
                continue;
            }
            for endpoint in &endpoints {
                if provider.endpoint.as_deref() != Some(endpoint.name.as_ref()) {
                    continue;
                }
                let withdrawn = RETIRED_MODELS.contains(&row.number);
                models
                    .push(CatalogueModel {
                        first_read: None,
                        number: row.number,
                        model: Model {
                            name: bytes::copy_of(row.name),
                            provider: row.provider,
                            endpoint: endpoint.number,
                            dialect: endpoint.dialect,
                            program: endpoint.program.clone(),
                            cache_life_ms: if row.number == 8 { 0 } else { 300_000 },
                            window: 1_048_576,
                            output: if row.number == 8 { 8192 } else { 128_000 },
                            input_price: row.input,
                            cached_price: row.cached,
                            cache_write_price: row.cache_write,
                            output_price: row.output,
                            price_unit: row.unit,
                            effort: match row.effort {
                                Some(effort) => Some(bytes::copy_of(effort)),
                                None => None,
                            },
                            efforts: boxed_names(row.efforts),
                            speeds: speeds(row.speeds),
                            speed: None,
                        },
                        shown: match row.shown {
                            Some(shown) => Some(bytes::copy_of(shown)),
                            None => None,
                        },
                        description: None,
                        picker: !withdrawn,
                        withdrawn,
                        source: ModelSource::Stock,
                        estimated: false,
                    })
                    .expect("stock model count");
            }
        }
    }
    models.into_boxed()
}

const FORGE: u16 = 1;
const OPUS: &[u8] = b"claude-opus-5-5";
const ASTRA: &[u8] = b"gpt-6.2-astra";
const XHIGH: &[u8] = b"xhigh";
// Each stock charter's first choices (temper/docs/design/protocol/configuration/stock.md, 8).
const AGENT_MODELS: &[&[u8]] = &[OPUS, b"gpt-6.2-sol"];
const ASTRA_MODELS: &[&[u8]] = &[OPUS, ASTRA, b"gpt-6.2-sol"];
const CODE_MODELS: &[&[u8]] = &[b"gpt-6.2-sol", b"claude-sonnet-5-5"];

/// Each project's funding span, from its first period (protocol/configuration/stock.md).
pub const PERIOD_SPAN: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// Delegate (`change` and `delegate`), Message (delegates' questions and answers)
/// Control (a goal's `change` names its plan's members; temper/docs/design/domain/agent/tools-change.md, 1),
/// Note and Recall (a chat keeps its document, a goal writes its report; temper/docs/design/domain/agent/agents.md, 3),
/// Read (the forge's reads), Settings (Ask temper proposes)
/// and Ask (Ask temper reads by address), jig's families (jig's `domain/authority.md`);
/// protocol/configuration/stock.md.
const CHAT_TOOLS: authority::Tools = authority::Tools(1 | 2 | 4 | 128 | 256 | 512 | 1024 | ToolFamilies::JIG.ask.0);

const AGENT_TOOLS: jig_domain_core::tasks::Tools = jig_domain_core::tasks::Tools(991);
const CODING_TOOLS: jig_domain_core::tasks::Tools = jig_domain_core::tasks::Tools(514);
const COPY_CHAT_TOOLS: jig_domain_core::tasks::Tools =
    jig_domain_core::tasks::Tools(CODING_TOOLS.0 | ToolFamilies::JIG.control.0 | ToolFamilies::JIG.propose.0);
const ASK_TOOLS: jig_domain_core::tasks::Tools =
    jig_domain_core::tasks::Tools(ToolFamilies::JIG.ask.0 | ToolFamilies::JIG.settings);
const REVIEWING_TOOLS: jig_domain_core::tasks::Tools = jig_domain_core::tasks::Tools(512);
const STATUS_TOOLS: jig_domain_core::tasks::Tools = jig_domain_core::tasks::Tools(ToolFamilies::JIG.ask.0);
const TRIAL_TOOLS: jig_domain_core::tasks::Tools = jig_domain_core::tasks::Tools(0);

/// One stock value past a limit the document set (protocol/configuration/stock.md).
/// `limit` is its override name under `engine.limits`; `setting` needs `needed`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Floor {
    pub limit: &'static [u8],
    pub configured: u64,
    pub needed: u64,
    pub setting: Setting,
}

fn floor(limit: &'static [u8], configured: u64, needed: u64, setting: Setting) -> Result<(), Floor> {
    if configured < needed { Err(Floor { limit, configured, needed, setting }) } else { Ok(()) }
}
fn count(value: usize) -> u64 {
    u64::try_from(value).expect("stock value fits u64")
}

/// Each floor the stock sets under `limits`, the first past it named.
/// # Errors
/// The first stock value past its limit. Byte prices are jig's own prices.
/// # Panics
/// If the stock's bounded byte prices overflow or its policy cannot be encoded.
pub fn floors(defaults: &Defaults, limits: &jig_protocol_config::Limits) -> Result<(), Floor> {
    let core = &limits.core;
    floor(b"tasks.charters", u64::from(core.tasks.charters), count(defaults.charters.len()), Setting::Charter(1))?;
    floor(b"core.templates", u64::from(core.templates), count(defaults.templates.len()), Setting::Template(1))?;
    floor(
        b"authority.projects",
        u64::from(core.authority.projects),
        u64::from(defaults.policies.len()),
        Setting::Policy(1),
    )?;
    let mut resolution = *core;
    // Measure the complete catalogue resolution before this byte bound can omit models.
    resolution.run_bytes = u32::MAX;
    for charter in &defaults.charters {
        let setting = Setting::Charter(charter.number);
        let resolved = jig_domain_core::settings::charters::resolved(charter, &defaults.models, &resolution)
            .expect("stock charter resolves against its catalogue");
        let needed = jig_domain_core::charter_owned_bytes(&resolved).expect("bounded resolved stock charter");
        floor(b"core.run_bytes", u64::from(core.run_bytes), needed, setting)?;
        floor(
            b"core.settings.alternatives",
            u64::from(core.settings.alternatives.min(jig_domain_core::tasks::MODELS)),
            count(charter.policy.alternatives.len()),
            setting,
        )?;
    }
    for template in &defaults.templates {
        let setting = Setting::Template(template.number);
        floor(b"documents.text_bytes", u64::from(core.documents.text_bytes), count(template.shown.len()), setting)?;
        if let Contract::Report { words } = template.contract {
            floor(b"tasks.result_bytes", u64::from(core.tasks.result_bytes), u64::from(words), setting)?;
        }
        if let Some(grace) = template.grace {
            floor(b"tasks.grace_ms", core.tasks.grace.as_nanos() / 1_000_000, grace.as_nanos() / 1_000_000, setting)?;
        }
    }
    authority_floors(&defaults.rules.ceiling, &core.authority, Setting::Rules)?;
    floor(
        b"tasks.executor_kinds",
        u64::from(core.tasks.executor_kinds),
        count(defaults.rules.ceiling.delegation.kinds.len()),
        Setting::Rules,
    )?;
    for (&number, policy) in &defaults.policies {
        let setting = Setting::Policy(number);
        let snapshot = jig_domain_core::policy_snapshot(&policy.policy, &policy.permissions, &policy.templates)
            .expect("stock policy snapshot");
        let needed = jig_domain_core::people::policy_bytes(&snapshot).expect("bounded stock policy encoding");
        floor(b"core.policy_bytes", core.policy_bytes, needed, setting)?;
        floor(
            b"core.settings.permissions",
            u64::from(core.settings.permissions),
            count(policy.permissions.len()),
            setting,
        )?;
        floor(b"authority.roles", u64::from(core.authority.roles), count(policy.policy.roles.len()), setting)?;
        authority_floors(&policy.policy.ceiling, &core.authority, setting)?;
        grant_floors(&policy.policy.projections, &core.authority, setting)?;
        for role in &policy.policy.roles {
            authority_floors(&role.authority, &core.authority, setting)?;
        }
    }
    Ok(())
}
fn authority_floors(value: &authority::Authority, limits: &authority::Limits, setting: Setting) -> Result<(), Floor> {
    grant_floors(&value.grants, limits, setting)?;
    floor(b"authority.executors", u64::from(limits.executors), count(value.delegation.kinds.len()), setting)
}
fn grant_floors(grants: &[authority::Grant], limits: &authority::Limits, setting: Setting) -> Result<(), Floor> {
    floor(b"authority.grants", u64::from(limits.grants), count(grants.len()), setting)?;
    for grant in grants {
        floor(b"authority.segments", u64::from(limits.segments), count(grant.pattern.segments.len()), setting)?;
        for segment in &grant.pattern.segments {
            floor(b"authority.segment_bytes", u64::from(limits.segment_bytes), count(segment.len()), setting)?;
        }
        let (authority::Last::Exact(last) | authority::Last::Open(last)) = &grant.pattern.last;
        floor(b"authority.segment_bytes", u64::from(limits.segment_bytes), count(last.len()), setting)?;
    }
    Ok(())
}

const CHARTER_COUNT: usize = 11;

/// The counts of stock charters and of executors in the stock delegation ceiling, respectively.
#[must_use]
pub fn counts() -> (u64, u64) {
    (count(CHARTER_COUNT), count(DELEGATED_EXECUTORS.len()))
}

/// The defaults temper passes jig's builder at each start. Each charter offers every
/// stock model, with the stock's first choices before the catalogue's rest.
/// # Panics
/// If `llm` offers no model or its budgets overflow; startup checks both before calling this.
#[must_use]
pub fn defaults(llm: &jig_protocol_config::Llm, result_bytes: u32) -> Defaults {
    checked(llm, result_bytes).expect("startup checked the default model and its stock budgets")
}

/// Stock charters and budgets over an explicitly supplied world's catalogue.
/// The caller passes these as `Given::Own` (protocol/configuration/stock.md).
/// # Panics
/// If the supplied catalogue is empty or its budgets overflow.
#[must_use]
pub fn with_models(models: Box<[CatalogueModel]>, result_bytes: u32) -> Defaults {
    checked_with(models, result_bytes).expect("world's catalogue and budgets")
}

/// Checked stock construction lets startup refuse unrepresentable model-based budgets.
pub(crate) fn checked(llm: &jig_protocol_config::Llm, result_bytes: u32) -> Option<Defaults> {
    let mut defaults = checked_with(models(llm), result_bytes)?;
    for row in &defaults.models {
        if row.number == 8 {
            for charter in &mut defaults.charters {
                prepend_model(&row.model, &mut charter.policy.model, &mut charter.policy.alternatives);
                if let Some(later) = &mut charter.policy.later {
                    prepend_model(&row.model, &mut later.model, &mut later.alternatives);
                }
            }
        }
    }
    Some(defaults)
}

fn prepend_model(first: &Model, main: &mut Model, alternatives: &mut Box<[Model]>) {
    let mut order = List::uncapped();
    order.push(core::mem::replace(main, first.clone())).expect("stock first choice");
    for alternative in core::mem::replace(alternatives, Box::new([])) {
        order.push(alternative).expect("stock alternatives");
    }
    *alternatives = order.into_boxed();
}

#[must_use]
pub fn checked_with(models: Box<[CatalogueModel]>, result_bytes: u32) -> Option<Defaults> {
    first_active_model(&models)?;
    let mut charters: Box<[Charter; CHARTER_COUNT]> = Box::new([
        charter(2, WORK_TURNS, WORK_TIME, &temper_charter_set::implementer(&charter_set()), &models, CODE_MODELS),
        reviewer(&models),
        coordinator(&models),
        standing_role(13, include_bytes!("stock/role.md"), &models),
        standing_role(14, TRIAGER_WORDS, &models),
        standing_role(15, include_bytes!("stock/prover.md"), &models),
        standing_role(16, include_bytes!("stock/porter.md"), &models),
        status(&models),
        trial(&models),
        ask_charter(&models),
        copy_chat(&models),
    ]);
    // jig prices the costliest completion; one reserve turn plus one is 2C.
    // Retired rows still size budgets for work and settings that kept them.
    let mut completion = 0;
    for model in &models {
        completion = completion.max(jig_domain_core::most_costly(&model.model)?);
    }
    let minimum_run = completion.checked_mul(2)?;
    // K is at least 4C and at least four units per stock agent turn.
    let run = minimum_run.checked_mul(2)?.max(u64::from(AGENT_TURNS).checked_mul(4)?);
    let chat_spend = run.checked_mul(24)?;
    // Eighty chats or goals funded at once from one pool.
    let pool_spend = chat_spend.checked_mul(80)?;
    // One chat's more in the period, which no pool reserves, for what the deployment
    // itself starts (protocol/configuration/stock.md).
    let period_spend = chat_spend.checked_mul(81)?;
    for charter in charters.as_mut_slice() {
        charter.spend = run;
    }
    let templates = Box::new([
        chat(result_bytes),
        goal(result_bytes),
        role(result_bytes),
        ask(result_bytes),
        milestone(result_bytes),
    ]);
    let mut policies = Map::with_capacity(1);
    policies.insert(1, project_policy(period_spend, pool_spend, chat_spend)).expect("one stock policy");
    Some(Defaults {
        brought: Box::from(BROUGHT),
        limits: Box::default(),
        providers: providers(),
        workers: Box::new([]),
        models,
        charters,
        templates,
        policies,
        rules: authority::Rules {
            ceiling: ceiling(pool_spend),
            period_spend,
            minimum_run_spend: minimum_run,
            maximum_run_spend: run,
            implies: authority::Implies::new(Box::default(), 0).expect("empty stock implications"),
            requirements: Box::default(),
        },
    })
}

fn project_policy(period_spend: u64, pool_spend: u64, task_spend: u64) -> ConfiguredPolicy {
    ConfiguredPolicy {
        name: Some(bytes::copy_of(b"stock")),
        policy: authority::Policy {
            escalation_role: Some(0),
            ceiling: ceiling(pool_spend),
            projections: grants(),
            period_spend,
            roles: Box::new([
                project_role(0, pool_spend, task_spend, 511, 31),
                project_role(1, pool_spend, task_spend, 255, 31),
                project_role(2, task_spend, task_spend, 185, 0),
                project_role(3, 0, 0, 128, 0),
            ]),
            requirements: Box::default(),
        },
        permissions: Box::new([
            jig_domain_core::people::PermissionRole { connector: FORGE, permission: 3, role: 1 },
            jig_domain_core::people::PermissionRole { connector: FORGE, permission: 2, role: 2 },
            jig_domain_core::people::PermissionRole { connector: FORGE, permission: 1, role: 3 },
        ]),
        templates: Box::default(),
    }
}

/// A role delegates to its own role alone (domain/agent/agents.md, 2).
fn project_role(number: u32, period_spend: u64, spend: u64, requests: u16, decides: u8) -> authority::Role {
    let mut authority = ceiling(spend);
    if spend == 0 {
        authority.tools = authority::Tools(0);
        authority.models = authority::Models::NONE;
        authority.grants = Box::default();
        authority.delegation = authority::Delegation { kinds: Box::default(), tasks: 0, depth: 0 };
        authority.notes = authority::Scopes(0);
    } else {
        let mut kinds = List::with_capacity(u32::try_from(authority.delegation.kinds.len()).expect("stock kinds fit"));
        for kind in &authority.delegation.kinds {
            let keep = match *kind {
                authority::Executor::Role(role) => role == number,
                authority::Executor::Job(_) | authority::Executor::Charter(_) | authority::Executor::Procedure(_) => {
                    true
                }
            };
            if keep {
                kinds.push(*kind).expect("narrowed stock kinds fit");
            }
        }
        authority.delegation.kinds = kinds.into_boxed();
    }
    authority::Role {
        number,
        authority,
        period_spend,
        requests: authority::Requests(requests),
        decides: authority::Proposals(decides),
    }
}

// The stock's agent values (temper/docs/design/protocol/configuration/stock-settings.md, 1).
const AGENT_TURNS: u32 = 64;
const AGENT_TIME: Duration = Duration::from_secs(3_600);
const AGENT_HOSTS: jig_domain_core::fleet::Kinds = jig_domain_core::fleet::Kinds::Workers;
const AGENT_WAITING: Duration = Duration::from_secs(10);
const AGENT_RESERVE_TURNS: u32 = 1;
const AGENT_RESERVE_TIME: Duration = Duration::from_millis(agents::CHECK_TIMEOUT_MS);
const AGENT_CALL_TIMEOUT: Duration = Duration::from_secs(10);
// Coding and reviewer rows (temper/docs/design/protocol/configuration/stock.md).
const WORK_TURNS: u32 = 800;
// Coding and reviewer rows: eight hours (temper/docs/design/protocol/configuration/stock.md).
const WORK_TIME: Duration = Duration::from_secs(28_800);

fn first_active_model(models: &[CatalogueModel]) -> Option<&CatalogueModel> {
    let mut first: Option<&CatalogueModel> = None;
    for model in models {
        if model.withdrawn {
            continue;
        }
        if let Some(kept) = first
            && model.number >= kept.number
        {
            continue;
        }
        first = Some(model);
    }
    first
}

fn charter(
    number: u32,
    turns: u32,
    time: Duration,
    instructions: &[u8],
    models: &[CatalogueModel],
    first_choices: &[&[u8]],
) -> Charter {
    let mut ordered = List::with_capacity(u32::try_from(models.len()).expect("model count"));
    for name in first_choices {
        for model in models {
            if !model.withdrawn && model.model.name.as_ref() == *name {
                let mut choice = model.model.clone();
                // The goal's agent takes Opus and Astra at `xhigh` where the model offers it.
                if number == 5 && (*name == OPUS || *name == ASTRA) && offers_effort(&choice, XHIGH) {
                    choice.effort = Some(bytes::copy_of(XHIGH));
                } else if number == 5 && *name == ASTRA {
                    choice.effort = Some(bytes::copy_of(b"high"));
                }
                if number == 5 && *name == ASTRA {
                    choice.speed = Some(bytes::copy_of(STANDARD_SPEED));
                }
                ordered.push(choice).expect("one per configured model");
            }
        }
    }
    if ordered.is_empty() {
        let first = first_active_model(models).expect("checked catalogue has an active model");
        ordered.push(first.model.clone()).expect("first model");
    }
    let mut ordered = ordered.into_boxed().into_iter();
    let model = ordered.next().expect("parsed llm offers at least one model");
    let mut alternatives = List::with_capacity(u32::try_from(ordered.len()).expect("model count"));
    for alternative in ordered {
        alternatives.push(alternative).expect("one per remaining configured model");
    }
    let name: &[u8] = match number {
        2 => b"implementer",
        4 => b"reviewer",
        5 => b"goal",
        9 => b"status",
        10 => b"trial",
        11 => b"ask-temper",
        13 => b"standing-role",
        14 => b"triager",
        15 => b"prover",
        16 => b"porter",
        17 => b"chat",
        _ => unreachable!("only stock charters"),
    };
    Charter {
        name: Some(bytes::copy_of(name)),
        parts: Box::new([]),
        rest: true,
        wake: WakePolicy::DEFAULT,
        documents: Box::new([]),
        number,
        hosts: AGENT_HOSTS,
        spend: 0,
        policy: RunPolicy {
            instructions: bytes::copy_of(instructions),
            model,
            alternatives: alternatives.into_boxed(),
            subagents: None,
            later: None,
            waiting: AGENT_WAITING,
            resume: true,
            turns,
            time,
            reserve_turns: AGENT_RESERVE_TURNS,
            // Stock charters reserve one check; status and trial only finish.
            reserve_time: if number == 9 || number == 10 { Duration::from_secs(60) } else { AGENT_RESERVE_TIME },
            inspect: true,
            modify: true,
            shell: number == 2,
            agents: true,
            call_timeout: AGENT_CALL_TIMEOUT,
            tools: match number {
                5 | 13..=16 => AGENT_TOOLS,
                2 => CODING_TOOLS,
                17 => COPY_CHAT_TOOLS,
                4 => REVIEWING_TOOLS,
                9 => STATUS_TOOLS,
                10 => TRIAL_TOOLS,
                11 => ASK_TOOLS,
                _ => unreachable!("stock charter number"),
            },
        },
    }
}
fn ask_charter(models: &[CatalogueModel]) -> Charter {
    let mut value = charter(11, AGENT_TURNS, AGENT_TIME, ASK_INSTRUCTIONS.as_bytes(), models, ASTRA_MODELS);
    value.policy.inspect = false;
    value.policy.modify = false;
    value.policy.shell = false;
    value.policy.agents = false;
    value
}
// The chat inherits the implementer's hosts and run tools at setting reads, keeping its own
// models, host families and run bounds (temper/docs/design/protocol/configuration/stock.md, 3).
fn copy_chat(models: &[CatalogueModel]) -> Charter {
    let mut value = charter(17, 0, Duration::ZERO, COPY_CHAT_INSTRUCTIONS, models, AGENT_MODELS);
    value.policy.waiting = Duration::from_millis(0);
    value
}

/// Instructions for the stock copy chat (charter 17).
pub const COPY_CHAT_INSTRUCTIONS: &[u8] = include_bytes!("../charters/chat.md");

/// Instructions for Ask temper (charter 11).
pub const ASK_INSTRUCTIONS: &str = include_str!("stock/ask.txt");

/// Instructions for the stock reviewer (charter 4).
pub const REVIEW_INSTRUCTIONS: &str = include_str!("stock/review.txt");

fn reviewer(models: &[CatalogueModel]) -> Charter {
    let mut value = charter(4, WORK_TURNS, WORK_TIME, REVIEW_INSTRUCTIONS.as_bytes(), models, CODE_MODELS);
    value.policy.modify = false;
    value.policy.agents = false;
    value
}
// temper/docs/design/protocol/configuration/stock.md; jig/docs/design/domain/tasks/messages.md, 6.
const COORDINATOR_WAKE: WakePolicy = WakePolicy {
    words: WakeRule::Immediate,
    notices: WakeRule::Immediate,
    news: WakeRule::Paced { span: Duration::from_secs(1_800) },
    results: ResultsWake::LastOrFailure,
    questions: true,
    answers: true,
    timers: true,
};

// temper/docs/design/domain/agent/charter.md, 1: the stock's files are code to every gate.
#[expect(clippy::disallowed_macros, reason = "the stock's set is compiled into the binary")]
#[must_use]
pub fn charter_set() -> temper_charter_set::Set<'static> {
    temper_charter_set::Set {
        common: Some(include_str!("../charters/common.md")),
        goal: Some(include_str!("../charters/goal.md")),
        design: Some(include_str!("../charters/design.md")),
        designer: Some(include_str!("../charters/designer.md")),
        coordinator: Some(include_str!("../charters/coordinator.md")),
        implementer: Some(include_str!("../charters/implementer.md")),
    }
}
fn coordinator(models: &[CatalogueModel]) -> Charter {
    let assembled = temper_charter_set::goal_agent(&charter_set(), |name| Reasons::named(name.as_bytes()))
        .expect("the stock set's focused test holds its assembly");
    let mut value = charter(5, WORK_TURNS, WORK_TIME, &assembled.instructions, models, ASTRA_MODELS);
    let mut parts = List::with_capacity(u32::try_from(assembled.parts.len()).expect("stock part count"));
    for part in assembled.parts {
        let mut on = Reasons::EMPTY;
        for reason in part.reasons {
            on = on.union(reason);
        }
        parts.push(CharterPart { on, instructions: part.text }).expect("assembled parts counted");
    }
    value.parts = parts.into_boxed();
    value.policy.waiting = Duration::ZERO;
    value.policy.resume = false;
    value.policy.later = coordinator_later(models);
    value.policy.shell = false;
    value.wake = COORDINATOR_WAKE;
    value
}

fn coordinator_later(models: &[CatalogueModel]) -> Option<Box<CharterLater>> {
    let opus = later_choice(models, OPUS);
    let astra = later_choice(models, ASTRA);
    let (model, alternatives): (Model, Box<[Model]>) = match (opus, astra) {
        (Some(opus), Some(astra)) => (opus, Box::new([astra])),
        (Some(model), None) | (None, Some(model)) => (model, Box::default()),
        (None, None) => return None,
    };
    Some(Box::new(CharterLater { model, alternatives, subagents: None }))
}

fn later_choice(models: &[CatalogueModel], name: &[u8]) -> Option<Model> {
    for row in models {
        if !row.withdrawn && row.model.name.as_ref() == name {
            let mut choice = row.model.clone();
            if offers_effort(&choice, b"high") {
                choice.effort = Some(bytes::copy_of(b"high"));
            }
            if name == ASTRA {
                choice.speed = Some(bytes::copy_of(STANDARD_SPEED));
            }
            return Some(choice);
        }
    }
    None
}

/// The Triager charter text shared with the playground's home tree.
pub const TRIAGER_WORDS: &[u8] = include_bytes!("stock/triager.md");

// temper/docs/design/domain/agent/standing.md, 2: every delegate's result concerns the role.
const ROLE_WAKE: WakePolicy = WakePolicy { results: ResultsWake::Each, ..COORDINATOR_WAKE };

fn standing_role(number: u32, instructions: &'static [u8], models: &[CatalogueModel]) -> Charter {
    let (shared, parts) = sections(instructions);
    let mut value = charter(number, WORK_TURNS, WORK_TIME, &shared, models, AGENT_MODELS);
    value.parts = parts;
    value.policy.waiting = Duration::ZERO;
    value.policy.inspect = false;
    value.policy.modify = false;
    value.policy.shell = false;
    value.policy.agents = false;
    value.wake = ROLE_WAKE;
    value
}

#[expect(clippy::disallowed_methods, reason = "compiled stock headings and UTF-8 are held by the parts test")]
fn sections(text: &'static [u8]) -> (Box<[u8]>, Box<[CharterPart]>) {
    let text = core::str::from_utf8(text).expect("stock charter is UTF-8");
    let mut sections = text.strip_prefix("## ").expect("stock section heading").split("\n## ");
    let (heading, shared) = sections.next().expect("stock shared section").split_once('\n').expect("heading line");
    assert_eq!(heading, "shared", "stock shared heading");
    let mut parts = List::with_capacity(4);
    for section in sections {
        let (heading, instructions) = section.split_once('\n').expect("stock part heading line");
        let names = heading.strip_prefix("part, on: ").expect("stock part heading");
        let mut on = Reasons::EMPTY;
        for name in names.split(", ") {
            on = on.union(Reasons::named(name.as_bytes()).expect("known stock part reason"));
        }
        parts
            .push(CharterPart { on, instructions: bytes::copy_of(instructions.trim_matches('\n').as_bytes()) })
            .expect("at most four stock charter parts");
    }
    (bytes::copy_of(shared.trim_matches('\n').as_bytes()), parts.into_boxed())
}

fn status(models: &[CatalogueModel]) -> Charter {
    let mut value = charter(9, 4, Duration::from_secs(300), include_bytes!("stock/status.txt"), models, AGENT_MODELS);
    value.policy.inspect = false;
    value.policy.modify = false;
    value.policy.agents = false;
    value
}
fn trial(models: &[CatalogueModel]) -> Charter {
    let mut value = charter(10, 2, Duration::from_secs(120), include_bytes!("stock/trial.txt"), models, AGENT_MODELS);
    value.policy.inspect = false;
    value.policy.modify = false;
    value.policy.agents = false;
    value.policy.resume = false;
    value
}

fn grants() -> Box<[authority::Grant]> {
    let mut grants = List::with_capacity(15);
    for kind in [1, 2, 3, 4, 6, 7, 8, 9, 10, 11, 12, 13, 15, 16, 17] {
        grants
            .push(authority::Grant {
                connector: FORGE,
                kind,
                pattern: authority::Pattern {
                    segments: Box::new([bytes::copy_of(b"forge")]),
                    last: authority::Last::Open(Box::default()),
                },
            })
            .expect("stock forge grants");
    }
    grants.into_boxed()
}
/// Delegation supplied to existing projects for copies, written changes, flake proofs and warm bases.
const BROUGHT: &[authority::Executor] = &[
    authority::Executor::Charter(17),
    authority::Executor::Job(temper_engine_domain_forge::FINISH_KIND),
    authority::Executor::Job(temper_engine_domain_forge::LAND_KIND),
    authority::Executor::Job(temper_engine_domain_forge::HEAD_KIND),
    authority::Executor::Job(temper_engine_domain_forge::WRITE_KIND),
    authority::Executor::Procedure(temper_engine_domain_forge::PUBLISH_WAYS_CODE),
    authority::Executor::Job(temper_engine_domain_forge::PUBLISH_WAYS_KIND),
    authority::Executor::Procedure(temper_engine_domain_forge::FLAKE_TRIALS_CODE),
    authority::Executor::Job(temper_engine_domain_forge::TRIAL_KIND),
    authority::Executor::Procedure(temper_engine_domain_forge::WARM_CODE),
    authority::Executor::Job(temper_engine_domain_forge::WARM_KIND),
];

/// The stock delegation ceiling's executors, in their settings order.
pub const DELEGATED_EXECUTORS: &[authority::Executor] = &[
    authority::Executor::Charter(2),
    authority::Executor::Charter(4),
    authority::Executor::Charter(5),
    authority::Executor::Charter(9),
    authority::Executor::Charter(11),
    authority::Executor::Charter(13),
    authority::Executor::Charter(14),
    authority::Executor::Charter(15),
    authority::Executor::Charter(16),
    authority::Executor::Charter(17),
    authority::Executor::Procedure(2),
    authority::Executor::Procedure(3),
    authority::Executor::Procedure(4),
    authority::Executor::Procedure(6),
    authority::Executor::Job(temper_engine_domain_forge::PREPARE_KIND),
    authority::Executor::Job(3),
    authority::Executor::Job(4),
    authority::Executor::Job(temper_engine_domain_forge::FINISH_KIND),
    authority::Executor::Job(temper_engine_domain_forge::LAND_KIND),
    authority::Executor::Job(temper_engine_domain_forge::HEAD_KIND),
    authority::Executor::Job(temper_engine_domain_forge::WRITE_KIND),
    authority::Executor::Procedure(temper_engine_domain_forge::PUBLISH_WAYS_CODE),
    authority::Executor::Job(temper_engine_domain_forge::PUBLISH_WAYS_KIND),
    authority::Executor::Procedure(temper_engine_domain_forge::FLAKE_TRIALS_CODE),
    authority::Executor::Job(temper_engine_domain_forge::TRIAL_KIND),
    authority::Executor::Procedure(temper_engine_domain_forge::WARM_CODE),
    authority::Executor::Job(temper_engine_domain_forge::WARM_KIND),
    authority::Executor::Role(0),
    authority::Executor::Role(1),
    authority::Executor::Role(2),
];

fn ceiling(ceiling_spend: u64) -> authority::Authority {
    authority::Authority {
        tools: CHAT_TOOLS,
        models: authority::Models::ALL,
        grants: grants(),
        delegation: authority::Delegation { kinds: Box::from(DELEGATED_EXECUTORS), tasks: 384, depth: 32 },
        budget: authority::Budget { spend: ceiling_spend, deadline: None },
        notes: authority::Scopes::GOAL,
        note_resources: Box::default(),
    }
}
fn chat(result_bytes: u32) -> Template {
    Template {
        cadence: None,
        resources: Box::new([]),
        number: 1,
        name: Some(bytes::copy_of(b"chat")),
        shown: bytes::copy_of(b"chat"),
        executor: TemplateExecutor::Charter(17),
        contract: Contract::Report { words: result_bytes },
        shallower: 1,
        budget: TemplateBudget::AsAllowed { cap: None },
        deadline: TemplateDeadline::None,
        tracked: None,
        flags: Flags { ended_by: EndedBy::Requester, conversation: true, listed: false, retention: Retention::Kept },
        label: 1,
        grace: Some(Duration::from_millis(5000)),
        llm: None,
    }
}
fn ask(result_bytes: u32) -> Template {
    Template {
        number: 5,
        name: Some(bytes::copy_of(b"ask-temper")),
        shown: bytes::copy_of(b"ask"),
        executor: TemplateExecutor::Charter(11),
        ..chat(result_bytes)
    }
}
fn role(result_bytes: u32) -> Template {
    Template {
        number: 7,
        name: Some(bytes::copy_of(b"standing-role")),
        shown: bytes::copy_of(b"standing role"),
        executor: TemplateExecutor::Charter(13),
        cadence: Some(Cadence {
            // Monday 2026-12-07 at 06:00 UTC (domain/agent/standing.md, 2).
            anchor: Wall::from_nanos(1_796_623_200_000_000_000),
            period: Duration::from_secs(7 * 24 * 60 * 60),
        }),
        deadline: TemplateDeadline::None,
        tracked: None,
        flags: Flags { ended_by: EndedBy::Standing, conversation: false, listed: true, retention: Retention::Kept },
        label: 3,
        ..goal(result_bytes)
    }
}
fn milestone(result_bytes: u32) -> Template {
    Template {
        number: 8,
        name: Some(bytes::copy_of(b"milestone")),
        shown: bytes::copy_of(b"milestone"),
        shallower: 1,
        deadline: TemplateDeadline::None,
        flags: Flags { ended_by: EndedBy::Requester, conversation: false, listed: true, retention: Retention::Kept },
        label: 4,
        ..goal(result_bytes)
    }
}
fn goal(result_bytes: u32) -> Template {
    Template {
        cadence: None,
        resources: Box::new([]),
        number: 2,
        name: Some(bytes::copy_of(b"goal")),
        shown: bytes::copy_of(b"goal"),
        executor: TemplateExecutor::Chosen,
        contract: Contract::Report { words: result_bytes },
        shallower: 1,
        budget: TemplateBudget::Given,
        deadline: TemplateDeadline::Given,
        tracked: Some(1),
        flags: Flags { ended_by: EndedBy::Result, conversation: false, listed: true, retention: Retention::Kept },
        label: 2,
        grace: None,
        llm: None,
    }
}

/// The forge's defaults at each start (temper/docs/design/protocol/configuration/stock.md).
#[must_use]
pub fn forge(_limits: &temper_engine_domain::Limits) -> Box<[temper_engine_domain_forge::settings::Stock]> {
    use temper_engine_domain_forge::settings;
    use temper_engine_smith::kinds::size;
    let values = [
        (3, 1, settings::Value::Charter(2)),
        (3, 2, settings::Value::Charter(4)),
        // Each stock charter's words (temper/docs/design/protocol/configuration/stock.md).
        (
            9,
            2,
            settings::Value::CharterWords(bytes::copy_of(b"makes each change, repairs it and resolves its conflicts")),
        ),
        (
            9,
            4,
            settings::Value::CharterWords(bytes::copy_of(
                b"reviews each change at its head, and holds it until it approves",
            )),
        ),
        (
            9,
            5,
            settings::Value::CharterWords(bytes::copy_of(
                b"designs a goal's draft, cuts it into changes, and answers what they ask",
            )),
        ),
        (
            9,
            9,
            settings::Value::CharterWords(bytes::copy_of(
                b"writes the few lines at the top of Home, from what landed and what waits",
            )),
        ),
        (
            9,
            10,
            settings::Value::CharterWords(bytes::copy_of(b"answers one word, so that a new model is known to run")),
        ),
        (
            9,
            11,
            settings::Value::CharterWords(bytes::copy_of(b"explains how work runs here, and proposes changes to it")),
        ),
        (
            9,
            13,
            settings::Value::CharterWords(bytes::copy_of(b"owns its work for the project's life and keeps its status")),
        ),
        (9, 14, settings::Value::CharterWords(bytes::copy_of(b"Routes what comes in to its area's owner, and triages what fits no area."))),
        (
            9,
            15,
            settings::Value::CharterWords(bytes::copy_of(
                b"Owns its area's tests: triages their reds and flakes and makes the repairs.",
            )),
        ),
        (9, 16, settings::Value::CharterWords(bytes::copy_of(b"Keeps its area's port in step with its source."))),
        (
            9,
            17,
            settings::Value::CharterWords(bytes::copy_of(
                b"works with you on the code in a copy of its own, and offers what you make through the project's exits",
            )),
        ),
        (21, 1, settings::Value::AgentFigures(agents())),
        (22, 1, settings::Value::Limits(Box::new([]))),
    ];
    let count = u32::try_from(values.len()).expect("stock default count");
    let mut stock = List::with_capacity(count.checked_add(1).expect("fixed confinement default"));
    for (kind, number, value) in values {
        stock
            .push(settings::Stock { kind, scope: 0, number, value: settings::SizedValue { size: size(&value), value } })
            .expect("counted stock settings");
    }
    stock.push(run_confinement_default()).expect("fixed confinement default");
    stock.into_boxed()
}

/// The deployment's confinement default is fixed, even with custom defaults.
#[must_use]
pub fn with_run_confinement(
    stock: &[temper_engine_domain_forge::settings::Stock],
) -> Box<[temper_engine_domain_forge::settings::Stock]> {
    use temper_engine_domain_forge::settings;
    let kind = settings::Kind::RunConfinement.number();
    let mut defaults = List::uncapped();
    for row in stock {
        if row.kind != kind {
            defaults.push(row.clone()).expect("stock defaults");
        }
    }
    defaults.push(run_confinement_default()).expect("fixed confinement default");
    defaults.into_boxed()
}

fn run_confinement_default() -> temper_engine_domain_forge::settings::Stock {
    use temper_engine_domain_forge::settings;
    let value = settings::Value::RunConfinement([].into());
    let size = temper_engine_smith::kinds::size(&value);
    settings::Stock {
        kind: settings::Kind::RunConfinement.number(),
        scope: 0,
        number: 1,
        value: settings::SizedValue { value, size },
    }
}

/// Supply the welcome's configured default at each start
/// (temper/docs/design/protocol/configuration/settings-kinds.md, 1).
#[must_use]
pub fn with_welcome(
    stock: Box<[temper_engine_domain_forge::settings::Stock]>,
    shown: bool,
) -> Box<[temper_engine_domain_forge::settings::Stock]> {
    use temper_engine_domain_forge::settings;
    let mut defaults = List::uncapped();
    for row in stock {
        defaults.push(row).expect("stock defaults");
    }
    let value = settings::Value::Welcome(settings::Welcome { shown });
    defaults
        .push(settings::Stock {
            kind: 20,
            scope: 0,
            number: 1,
            value: settings::SizedValue { size: temper_engine_smith::kinds::size(&value), value },
        })
        .expect("welcome default");
    defaults.into_boxed()
}
