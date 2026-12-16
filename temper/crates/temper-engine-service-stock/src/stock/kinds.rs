//! temper's kind declarations
//! (temper/docs/design/protocol/configuration/settings-kinds.md, 1 and temper/docs/design/protocol/configuration/stock.md and temper/docs/design/protocol/configuration/settings.md, 5).
use alloc::boxed::Box;
use jig_domain_core::settings::{Kind, KindScope};
use skein_lib::{List, bytes};
use temper_client_protocol_wire::v1::Record;
use temper_engine_domain::Limits;
use temper_engine_domain_forge::{self as forge, settings};
use temper_engine_smith::kinds::size;

/// Declare the forge's kinds at the same bounds as its settings judge.
#[must_use]
#[expect(clippy::too_many_lines, reason = "each setting kind is declared with its admission bounds")]
pub fn kinds(limits: &Limits, connector: u16) -> Box<[Kind]> {
    let segment_bytes = limits.authority.segment_bytes.min(limits.forge.name_bytes);
    let mut segments = List::with_capacity(limits.authority.segments);
    if limits.authority.segments > 0 {
        segments.push(bytes::copy_of(b"forge")).expect("first pattern segment");
    }
    for _ in 1..limits.authority.segments {
        segments.push(word(segment_bytes)).expect("bounded pattern segments");
    }
    let mut gates = List::with_capacity(limits.forge.change_policy.gates);
    for number in 0..limits.forge.change_policy.gates {
        gates
            .push(settings::RuleGate { number, blocking: true, freshness: forge::JudgeFreshness::Clean })
            .expect("bounded gates");
    }
    let mut approvals = List::with_capacity(limits.forge.roles);
    for role in 0..limits.forge.roles {
        approvals
            .push(settings::RuleApproval { role, people: 1, freshness: forge::JudgeFreshness::Clean })
            .expect("bounded approvals");
    }
    let value_bytes = size(&settings::Value::Rule(settings::LandingRule {
        sets: Box::new([1, 2, 3, 4, 5, 6]),
        pattern: forge::GatePattern {
            segments: segments.into_boxed(),
            last: forge::GateLast::Exact(word(segment_bytes)),
        },
        enforce: true,
        ci: true,
        up_to_date: true,
        pull_request: true,
        gates: gates.into_boxed(),
        approvals: approvals.into_boxed(),
    }));
    let mut paths = List::with_capacity(limits.forge.follow_paths);
    for _ in 0..limits.forge.follow_paths {
        paths.push(word(256)).expect("bounded follow paths");
    }
    let follow_bytes = size(&settings::Value::Follow(settings::Follow {
        source: settings::FollowSource {
            repository: skein_forge::api::Repository { forge: 1, repository: 1 },
            branch: word(limits.forge.name_bytes),
            paths: paths.into_boxed(),
        },
        target: settings::FollowTarget {
            repository: skein_forge::api::Repository { forge: 1, repository: 2 },
            branch: word(limits.forge.name_bytes),
        },
        owner: settings::FollowOwner::Person(1),
        start: settings::FollowStart::Code,
        way: Some(word(32)),
        check: settings::FollowCheck {
            workflow: word(256),
            artifact: word(256),
            format: temper_engine_domain_forge_tiers::Format::Lines,
        },
    }));
    let mut areas = List::with_capacity(16);
    for _ in 0_u32..16 {
        areas
            .push(settings::Area {
                name: word(32),
                words: word(480),
                owner: settings::AreaOwner::CharterNamed(word(jig_domain_core::people::settings::NAME_BYTES)),
            })
            .expect("bounded areas");
    }
    let mut overrides = List::with_capacity(jig_domain_core::settings::OVERRIDES);
    for _ in 0..jig_domain_core::settings::OVERRIDES {
        overrides
            .push(jig_domain_core::settings::Override {
                name: word(jig_domain_core::settings::OVERRIDE_NAME_BYTES),
                value: u64::MAX,
                reason: word(jig_domain_core::settings::OVERRIDE_REASON_BYTES),
            })
            .expect("bounded override count");
    }
    let limits_bytes = size(&settings::Value::Limits(overrides.into_boxed()));
    let agents_bytes =
        largest_agents().measure(&temper_client_protocol_wire::v1::CEILINGS).expect("stock settings within ceilings");
    Box::new([
        Kind {
            number: 1,
            scope: KindScope::Deployment,
            connector,
            value_bytes,
            per_scope: limits.forge.landing_rules,
            charters: 0,
        },
        Kind {
            number: 2,
            scope: KindScope::Project,
            connector,
            value_bytes,
            per_scope: limits.forge.landing_rules,
            charters: 0,
        },
        Kind {
            number: 3,
            scope: KindScope::Deployment,
            connector,
            value_bytes: size(&settings::Value::Charter(1)),
            per_scope: 2,
            charters: 1,
        },
        Kind {
            number: 4,
            scope: KindScope::Project,
            connector,
            // Retired; keep the bound of its former encoding.
            value_bytes: 53,
            per_scope: 1,
            charters: 0,
        },
        Kind {
            number: 5,
            scope: KindScope::Project,
            connector,
            value_bytes: settings::CARRIER,
            per_scope: 1,
            charters: 0,
        },
        Kind {
            number: 6,
            scope: KindScope::Project,
            connector,
            // Retired; keep the bound of its former encoding.
            value_bytes: 1,
            per_scope: 1,
            charters: 0,
        },
        Kind {
            number: 7,
            scope: KindScope::Project,
            connector,
            // Retired; keep the bound of its former encoding.
            value_bytes: 7,
            per_scope: 1,
            charters: 0,
        },
        Kind {
            number: 8,
            scope: KindScope::Project,
            connector,
            // Retired; keep the bound of its former encoding.
            value_bytes: size(&settings::Value::Classes(temper_protocol_reaches::largest())),
            per_scope: 1,
            charters: 0,
        },
        Kind {
            number: 9,
            scope: KindScope::Deployment,
            connector,
            value_bytes: size(&settings::Value::CharterWords(word(settings::LINE_BYTES))),
            per_scope: limits.tasks.charters,
            charters: 0,
        },
        Kind {
            number: 10,
            scope: KindScope::Project,
            connector,
            // Retired; keep the bound of its former encoding.
            value_bytes: 608,
            per_scope: 1,
            charters: 0,
        },
        Kind {
            number: 11,
            scope: KindScope::Deployment,
            connector,
            value_bytes: size(&settings::Value::Goal(settings::TemplateGoal { design: true, close_out: true })),
            per_scope: limits.templates,
            charters: 0,
        },
        Kind {
            number: 12,
            scope: KindScope::Project,
            connector,
            value_bytes: follow_bytes,
            per_scope: limits.forge.follows,
            charters: 1,
        },
        Kind {
            number: 13,
            scope: KindScope::Project,
            connector,
            value_bytes: size(&settings::Value::Dependency(settings::Dependency { project: 1 })),
            per_scope: limits.forge.dependencies,
            charters: 0,
        },
        Kind {
            number: 14,
            scope: KindScope::Project,
            connector,
            value_bytes: size(&settings::Value::ProjectAreas(settings::ProjectAreas { areas: areas.into_boxed() })),
            per_scope: 1,
            charters: 0,
        },
        Kind {
            number: 15,
            scope: KindScope::Project,
            connector,
            value_bytes: size(&settings::Value::ProjectTriager(settings::ProjectTriager {
                owner: settings::AreaOwner::CharterNamed(word(jig_domain_core::people::settings::NAME_BYTES)),
            })),
            per_scope: 1,
            charters: 0,
        },
        Kind {
            number: 20,
            scope: KindScope::Deployment,
            connector,
            value_bytes: size(&settings::Value::Welcome(settings::Welcome { shown: true })),
            per_scope: 1,
            charters: 0,
        },
        Kind {
            number: 21,
            scope: KindScope::Deployment,
            connector,
            value_bytes: agents_bytes,
            per_scope: 1,
            charters: 0,
        },
        Kind {
            number: 22,
            scope: KindScope::Deployment,
            connector,
            value_bytes: limits_bytes,
            per_scope: 1,
            charters: 0,
        },
        Kind {
            number: 23,
            scope: KindScope::Project,
            connector,
            value_bytes: size(&settings::Value::StatusAgent(settings::StatusAgent { on: true })),
            per_scope: 1,
            charters: 0,
        },
        Kind {
            number: settings::Kind::RunConfinement.number(),
            scope: KindScope::Deployment,
            connector,
            value_bytes: size(&settings::Value::RunConfinement([u32::MAX; settings::RUN_CONFINEMENT_PROJECTS].into())),
            per_scope: 1,
            charters: 0,
        },
    ])
}

#[expect(clippy::disallowed_macros, reason = "allocate the bounded worst-case word at its final length")]
fn word(len: u32) -> Box<[u8]> {
    alloc::vec![b'x'; skein_lib::usize_of(len)].into_boxed_slice()
}

fn largest_agents() -> temper_client_protocol_wire::v1::AgentFigures {
    use temper_client_protocol_wire::v1 as w;
    let limits = w::AgentLimits {
        window: u32::MAX,
        output: u32::MAX,
        reasoning_item: u32::MAX,
        head_ms: u64::MAX,
        idle_ms: u64::MAX,
        oversized: w::Oversized::Drop,
    };
    let mut profile = List::with_capacity(w::CEILINGS.agent_figures_profile);
    for _ in 0..w::CEILINGS.agent_figures_profile {
        profile
            .push(w::AgentFigure { name: word(w::CEILINGS.agent_figure_name), value: u64::MAX })
            .expect("full profile");
    }
    let mut endpoints = List::with_capacity(w::CEILINGS.agent_figures_endpoints);
    for _ in 0..w::CEILINGS.agent_figures_endpoints {
        endpoints
            .push(w::AgentEndpointLimits {
                endpoint: word(w::CEILINGS.agent_endpoint_limits_endpoint),
                limits: limits.clone(),
            })
            .expect("full endpoints");
    }
    w::AgentFigures { profile, endpoints, fallback: limits }
}
