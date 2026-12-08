//! Coverage and gate order (temper/docs/design/domain/forge/change/gates.md, 1 and 3 and temper/docs/design/domain/forge/change/branch-path.md).
use super::{Inputs, Opens, scopes::Coverage, way::Landing};
use alloc::boxed::Box;
use skein_lib::List;
use temper_engine_domain_forge_vocabulary::{GateLast, settings::Held};

#[derive(Debug)]
pub(super) struct Gate {
    pub number: u32,
    pub check: bool,
    pub blocking: bool,
    pub coverage: Coverage,
}

// The forge's branch_resource_name and covers use the same segment comparison.
// With no repository, four placeholders admit branch patterns alone (8.13).
pub(super) fn covering(inputs: &Inputs, branch: &[u8]) -> List<Held> {
    let mut name: List<Box<[u8]>> = List::uncapped();
    let parts: [&[u8]; 4] = match &inputs.repository {
        Some(repository) => [b"forge", &repository.host, &repository.owner, &repository.name],
        None => [b"forge", b"-", b"-", b"-"],
    };
    for part in parts {
        if part.is_empty() {
            return List::uncapped();
        }
        name.push(part.into()).expect("repository segments");
    }
    name.push(b"branch".as_slice().into()).expect("branch marker");
    let mut start = 0;
    for at in 0..=branch.len() {
        if at == branch.len() || branch.get(at) == Some(&b'/') {
            let part = branch.get(start..at).expect("branch segment within input");
            if part.is_empty() {
                return List::uncapped();
            }
            name.push(part.into()).expect("branch segments");
            start = at.saturating_add(1);
        }
    }
    let mut result = List::uncapped();
    for held in &inputs.rules {
        let pattern = &held.rule.pattern;
        let is_branch = match pattern.segments.first() {
            Some(first) => first.as_ref() == b"branch",
            None => false,
        };
        if inputs.repository.is_none() && !is_branch {
            continue;
        }
        let name =
            if is_branch { name.as_slice().get(4..).expect("four repository segments") } else { name.as_slice() };
        if name.get(..pattern.segments.len()) != Some(pattern.segments.as_ref()) {
            continue;
        }
        let covered = match &pattern.last {
            GateLast::Exact(last) => {
                name.len().checked_sub(1) == Some(pattern.segments.len())
                    && name.get(pattern.segments.len()) == Some(last)
            }
            GateLast::Open(last) => match name.get(pattern.segments.len()) {
                Some(segment) => segment.starts_with(last),
                None => false,
            },
        };
        if covered {
            result.push(held.clone()).expect("covering held rules");
        }
    }
    result
}

pub(super) fn opens_rule(held: &Held) -> Opens {
    Opens::Rule { kind: if held.scope == 0 { 1 } else { 2 }, scope: held.scope, number: held.number }
}

pub(super) struct Requirements {
    pub ci: Option<Opens>,
    pub conflict: Option<Opens>,
    pub coverage: Coverage,
}

impl Requirements {
    fn add_way(&mut self, landing: &Landing, ci: bool, up_to_date: bool, by_path: bool) {
        if ci {
            self.coverage.add_way(by_path);
            if self.ci.is_none() {
                self.ci = Some(landing.opens());
            }
        }
        if up_to_date && self.conflict.is_none() {
            self.conflict = Some(landing.opens());
        }
    }
}

pub(super) fn requirements(inputs: &Inputs, held: &[Held], landings: &[Landing]) -> Requirements {
    let mut requires = Requirements { ci: None, conflict: None, coverage: Coverage::new() };
    for held in held {
        if !held.rule.enforce {
            continue;
        }
        if held.rule.ci {
            requires.coverage.add(inputs, &held.rule);
            if requires.ci.is_none() {
                requires.ci = Some(opens_rule(held));
            }
        }
        if held.rule.up_to_date {
            requires.conflict = Some(Opens::Queue);
        }
    }
    for landing in landings {
        requires.add_way(landing, landing.change.landing.ci, landing.change.landing.up_to_date, false);
        for rule in &landing.change.rules {
            requires.add_way(landing, rule.ci, rule.up_to_date, true);
        }
    }
    requires
}

pub(super) fn gates(inputs: &Inputs, held: &[Held], share_implicit: bool) -> List<Gate> {
    let mut gates: List<Gate> = List::uncapped();
    for held in held {
        if share_implicit && held.implicit {
            continue;
        }
        for gate in &held.rule.gates {
            let mut present = false;
            for prior in gates.iter_mut() {
                if prior.number == gate.number {
                    prior.blocking |= held.rule.enforce && gate.blocking;
                    prior.coverage.add(inputs, &held.rule);
                    present = true;
                    break;
                }
            }
            if !present {
                let mut coverage = Coverage::new();
                coverage.add(inputs, &held.rule);
                gates
                    .push(Gate {
                        number: gate.number,
                        check: false,
                        blocking: held.rule.enforce && gate.blocking,
                        coverage,
                    })
                    .expect("held gates");
            }
        }
    }
    if let Some(repository) = &inputs.repository
        && !repository.ci
    {
        for &number in &repository.checks {
            let mut present = false;
            for gate in gates.iter_mut() {
                if gate.number == number {
                    gate.check = true;
                    gate.coverage.all = true;
                    gate.blocking = true;
                    present = true;
                    break;
                }
            }
            if !present {
                let mut coverage = Coverage::new();
                coverage.all = true;
                gates.push(Gate { number, check: true, blocking: true, coverage }).expect("repository check gates");
            }
        }
    }
    gates
}

pub(super) struct Reviews {
    pub floor: List<Gate>,
    pub uncapped_alias: bool,
    pub implicit_review: bool,
}

/// The stock review moves to a compatible capped recipe before gate numbers
/// coalesce. A segment shows its floor review if any landing still needs it.
pub(super) fn share_reviews(inputs: &Inputs, held: &[Held], landings: &[Landing]) -> Reviews {
    let mut implicit_review = false;
    for rule in held {
        if rule.implicit {
            for gate in &rule.rule.gates {
                let check = if let Some(repository) = &inputs.repository {
                    !repository.ci && repository.checks.contains(&gate.number)
                } else {
                    false
                };
                implicit_review |= !check;
            }
        }
    }
    let mut share_implicit = implicit_review && !landings.is_empty();
    for landing in landings {
        share_implicit &= landing.capped_alias().is_some();
    }
    let mut floor = gates(inputs, held, share_implicit);
    let mut uncapped_alias = false;
    for gate in floor.iter_mut() {
        if gate.check {
            continue;
        }
        for landing in landings {
            if let Some(index) = landing.shared_gate
                && let Some(shared) = landing.change.gates.get(index)
                && shared.max_verdicts.is_none()
            {
                gate.blocking |= !shared.advisory;
                gate.coverage.add_way(shared.path_only);
            }
        }
        uncapped_alias = true;
        break;
    }
    Reviews { floor, uncapped_alias, implicit_review }
}
