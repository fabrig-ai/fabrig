//! A change task takes its recorded policy from its recipe (temper/docs/design/domain/ways/contracts.md, 3).
use alloc::boxed::Box;
use skein_lib::List;
use temper_protocol_temper_dir as dir;

use super::{Domain, forge, forge_change, tasks};
use forge::change_way::{ChangeWay, WayCharter, WayGate, WayPathRule, WayRequirements};

pub(super) fn read(domain: &Domain, task: u64, text: &[u8]) -> Option<(Box<ChangeWay>, forge_change::Route)> {
    let raw = dir::read_change(text).ok()?;
    let route = match raw.questions {
        dir::Questions::None => forge_change::Route::None,
        dir::Questions::Up => forge_change::Route::Up,
    };
    let producer = match raw.producer {
        Some(producer) => Some(charter(domain, task, producer)?),
        None => None,
    };
    let mut gates = List::with_capacity(u32::try_from(raw.gates.len()).ok()?);
    for gate in raw.gates {
        gates
            .push(WayGate {
                name: gate.name,
                defaults: gate.from == dir::GateFrom::Defaults,
                charter: charter(domain, task, gate.charter)?,
                path_only: gate.path_only,
            })
            .ok()?;
    }
    let mut rules = List::with_capacity(u32::try_from(raw.rules.len()).ok()?);
    for rule in raw.rules {
        rules
            .push(WayPathRule {
                patterns: rule.patterns,
                landing: landing(rule.ci, rule.up_to_date, rule.approvals),
                gates: rule.gates,
            })
            .ok()?;
    }
    let way = ChangeWay {
        producer,
        landing: landing(raw.landing.ci, raw.landing.up_to_date, raw.landing.approvals),
        gates: gates.into_boxed(),
        rules: rules.into_boxed(),
    };
    Some((Box::new(way), route))
}

fn landing(ci: bool, up_to_date: bool, approvals: Box<[dir::Approval]>) -> WayRequirements {
    let mut rules = List::with_capacity(u32::try_from(approvals.len()).expect("bounded change text"));
    for approval in approvals {
        let freshness = match approval.freshness {
            dir::Freshness::Exact => forge::JudgeFreshness::Exact,
            dir::Freshness::Clean => forge::JudgeFreshness::Clean,
        };
        rules
            .push(forge::settings::RuleApproval { role: approval.role, people: approval.people, freshness })
            .expect("one rule per approval");
    }
    WayRequirements { ci, up_to_date, approvals: rules.into_boxed() }
}

pub(super) fn charter(domain: &Domain, task: u64, choice: dir::GateCharter) -> Option<WayCharter> {
    let core = domain.engine.core();
    match choice.scope {
        dir::CharterScope::Project => Some(WayCharter::Project(choice.name)),
        dir::CharterScope::Deployment => Some(WayCharter::Deployment(core.charter_named(&choice.name)?)),
        dir::CharterScope::Composed => {
            let way = core.work(task)?.name.clone();
            Some(WayCharter::Composed { way, recipe: choice.name })
        }
    }
}

/// The recipe supplies its own explicit charter, not a project override of the floor review.
pub(super) fn delegate(
    row: &forge::ChangeRow,
    kind: forge_change::Delegate,
) -> Option<(tasks::Executor, tasks::CharterScope, Option<tasks::CharterRef>)> {
    let way = row.way_policy.as_ref()?;
    match kind {
        forge_change::Delegate::Produce
        | forge_change::Delegate::Repair(_)
        | forge_change::Delegate::Resolve { .. } => Some(way.producer.as_ref()?.delegate(row.producing_charter)),
        forge_change::Delegate::Gate { number, .. } => {
            if let Some(gate) = way.gate(number) {
                Some(gate.charter.delegate(row.review_charter))
            } else {
                for gate in &row.change.gates {
                    if gate.number == number && gate.kind == forge_change::GateKind::Check {
                        return Some(way.producer.as_ref()?.delegate(row.producing_charter));
                    }
                }
                None
            }
        }
        forge_change::Delegate::Merge { .. } | forge_change::Delegate::Close => None,
    }
}
