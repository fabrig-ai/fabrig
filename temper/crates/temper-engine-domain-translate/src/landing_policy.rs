//! Landing defaults at the root boundary (temper/docs/design/domain/root-translation.md, 1;
//! temper/docs/design/protocol/configuration/settings.md, 3).
use alloc::boxed::Box;
use forge::settings;
use jig_domain_core_vocabulary::authority::{self as authority, Pattern};
use skein_lib::{List, Map};
use temper_engine_domain_forge as forge;

/// Validity of a forge gate or review verdict at a later landing head.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Freshness {
    Exact,
    Clean,
}

/// One numbered required or advisory forge gate.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Gate {
    pub number: u32,
    pub blocking: bool,
    pub freshness: Freshness,
}

/// Required count of distinct reviewers with a project role.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Approval {
    pub role: u32,
    pub people: u32,
    pub freshness: Freshness,
}

/// Forge branch checks for test worlds' builders alone.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
#[expect(clippy::struct_excessive_bools, reason = "the fixture carries each landing rule boolean")]
pub struct LandingRule {
    pub connector: u16,
    pub kind: u16,
    pub pattern: Pattern,
    /// Whether this rule holds a merge through the standing requirements.
    pub enforce: bool,
    pub ci: bool,
    pub up_to_date: bool,
    pub gates: Box<[Gate]>,
    pub approvals: Box<[Approval]>,
    pub sets: Box<[u8]>,
    pub pull_request: bool,
}

/// Landing rules for test worlds' builders alone (domain/root-translation.md, 1).
#[derive(Debug)]
pub struct LandingRules {
    pub deployment: Box<[LandingRule]>,
    pub projects: Map<u32, Box<[LandingRule]>>,
}

/// Combine the configured and standing requirements within the core's room.
#[must_use]
pub fn combine_requirements(
    base: &[authority::Requirement],
    added: &[authority::Requirement],
    limit: u32,
) -> Option<Box<[authority::Requirement]>> {
    let mut result = List::with_capacity(limit);
    for requirement in base {
        result.push(requirement.clone()).ok()?;
    }
    for requirement in added {
        if !base.contains(requirement) {
            result.push(requirement.clone()).ok()?;
        }
    }
    Some(result.into_boxed())
}

/// The merge checks the forge's held rules, independently of their criteria.
#[must_use]
pub fn standing_requirements(connector: u16) -> [authority::Requirement; 2] {
    [standing(connector, 5, true), standing(connector, 6, false)]
}

fn standing(connector: u16, requirement: u16, guarded: bool) -> authority::Requirement {
    authority::Requirement {
        connector,
        kind: 4,
        pattern: Pattern {
            segments: Box::new([Box::from(b"forge".as_slice())]),
            last: authority::Last::Open(Box::new([])),
        },
        judge: authority::Judge { connector, requirement, parameters: 0 },
        guard: if guarded {
            authority::Guard::Guarded
        } else {
            authority::Guard::Observed { freshness: skein_lib::Duration::ZERO }
        },
        must_be_guarded: guarded,
    }
}

/// Translate test worlds' landing rules to forge stock.
#[must_use]
pub fn landing_stock(
    deployment: &[LandingRule],
    _projects: &Map<u32, Box<[LandingRule]>>,
    change: u32,
    review: u32,
) -> Box<[settings::Stock]> {
    let mut stock = List::uncapped();
    rules(&mut stock, 1, 0, deployment);
    for (number, charter) in [(1, change), (2, review)] {
        stock
            .push(settings::Stock {
                kind: 3,
                scope: 0,
                number,
                value: settings::SizedValue { size: 0, value: settings::Value::Charter(charter) },
            })
            .expect("uncapped stock");
    }
    stock.into_boxed()
}

fn rules(stock: &mut List<settings::Stock>, kind: u32, scope: u32, rules: &[LandingRule]) {
    for (index, rule) in rules.iter().enumerate() {
        let last = match &rule.pattern.last {
            authority::Last::Exact(value) => forge::GateLast::Exact(value.clone()),
            authority::Last::Open(value) => forge::GateLast::Open(value.clone()),
        };
        let mut gates = List::uncapped();
        for gate in &rule.gates {
            gates
                .push(settings::RuleGate {
                    number: gate.number,
                    blocking: gate.blocking,
                    freshness: freshness(gate.freshness),
                })
                .expect("uncapped gates");
        }
        let mut approvals = List::uncapped();
        for approval in &rule.approvals {
            approvals
                .push(settings::RuleApproval {
                    role: approval.role,
                    people: approval.people,
                    freshness: freshness(approval.freshness),
                })
                .expect("uncapped approvals");
        }
        let value = settings::Value::Rule(settings::LandingRule {
            sets: rule.sets.clone(),
            pattern: forge::GatePattern { segments: rule.pattern.segments.clone(), last },
            enforce: rule.enforce,
            ci: rule.ci,
            up_to_date: rule.up_to_date,
            gates: gates.into_boxed(),
            approvals: approvals.into_boxed(),
            pull_request: rule.pull_request,
        });
        stock
            .push(settings::Stock {
                kind,
                scope,
                number: u32::try_from(index).expect("bounded rules").checked_add(1).expect("bounded rule number"),
                value: settings::SizedValue { size: 0, value },
            })
            .expect("uncapped stock");
    }
}

fn freshness(value: Freshness) -> forge::JudgeFreshness {
    match value {
        Freshness::Exact => forge::JudgeFreshness::Exact,
        Freshness::Clean => forge::JudgeFreshness::Clean,
    }
}
