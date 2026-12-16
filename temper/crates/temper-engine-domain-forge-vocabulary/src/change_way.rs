//! The rule and share a change keeps from its work (temper/docs/design/domain/ways/README.md, 7;
//! temper/docs/design/domain/landing-share.md, 2).
use alloc::boxed::Box;
use jig_domain_core_vocabulary::tasks::{CharterRef, CharterScope, Executor, LlmChoice};
use temper_engine_domain_forge_change as change;

use crate::{Touched, settings::RuleApproval};
pub use temper_engine_domain_forge_landing::Combine as LandingCombine;

/// Bytes parameter carrying the resolved change text.
pub const WAY_CHANGE: u32 = 21;

/// A change's gates occupy a range disjoint from the floor's u32 numbers
/// and from the follow check. An index names the gate within the recorded
/// text, so a way gate and a defaults gate of one name are distinct.
pub const WAY_GATE_FIRST: u64 = 1 << 32;

/// The panel's synthetic scope for the rule of this change alone.
pub const WAY_RULE_SCOPE: u32 = u32::MAX;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ChangeWay {
    pub producer: Option<WayCharter>,
    pub producer_recipe: Option<Box<[u8]>>,
    pub producer_doing: Option<Box<[u8]>>,
    pub landing: WayRequirements,
    pub gates: Box<[WayGate]>,
    pub rules: Box<[WayPathRule]>,
    pub way: Option<Box<[u8]>>,
    pub priority: Option<u32>,
    pub share: Option<ChangeShare>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ChangeShare {
    pub alone: bool,
    pub with: Option<Box<[Box<[u8]>]>>,
    pub at_most: Option<u16>,
    pub combine: Option<LandingCombine>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct WayRequirements {
    pub ci: bool,
    pub up_to_date: bool,
    pub approvals: Box<[RuleApproval]>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct WayGate {
    pub name: Box<[u8]>,
    pub defaults: bool,
    pub charter: WayCharter,
    pub path_only: bool,
    pub llm: Option<LlmChoice>,
    pub blocking: bool,
    pub freshness: change::Freshness,
    pub lens: Option<Box<[u8]>>,
    pub max_verdicts: Option<u32>,
    pub doing: Option<Box<[u8]>>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct WayPathRule {
    pub patterns: Box<[Box<[u8]>]>,
    pub landing: WayRequirements,
    pub gates: Box<[Box<[u8]>]>,
    pub unless_only: bool,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum WayCharter {
    Deployment(u32),
    Project(Box<[u8]>),
    Composed { way: Box<[u8]>, recipe: Box<[u8]> },
}

impl WayCharter {
    /// Explicit project references are bound by jig to the task's charter set.
    #[must_use]
    pub fn delegate(&self, fallback: u32) -> (Executor, CharterScope, Option<CharterRef>) {
        let (number, scope, reference) = match self {
            Self::Deployment(number) => (*number, CharterScope::Deployment, None),
            Self::Project(name) => (fallback, CharterScope::Project, Some(CharterRef::Project(name.clone()))),
            Self::Composed { way, recipe } => (
                fallback,
                CharterScope::Project,
                Some(CharterRef::Composed { way: way.clone(), recipe: recipe.clone() }),
            ),
        };
        (Executor::Agent { charter: number }, scope, reference)
    }
}

impl ChangeWay {
    #[must_use]
    pub fn gate(&self, number: u64) -> Option<&WayGate> {
        let index = usize::try_from(number.checked_sub(WAY_GATE_FIRST)?).ok()?;
        self.gates.get(index)
    }

    /// Add the defaults' coverage to a comparison's floor set coverage.
    pub fn touch(&self, paths: &[Box<[u8]>], touched: &mut Touched) {
        if !touched.whole {
            return;
        }
        for (index, rule) in self.rules.iter().enumerate() {
            if rule.touches(paths) {
                touched.way_rules |= way_rule_bit(index);
            }
        }
    }

    /// The base rule is first; a defaults rule adds only at a covered comparison.
    #[must_use]
    pub fn requirements_at(&self, index: usize, touched: Touched) -> Option<&WayRequirements> {
        let Some(path) = index.checked_sub(1) else { return Some(&self.landing) };
        if !touched.covers_way_rule(path) {
            return None;
        }
        Some(&self.rules.get(path)?.landing)
    }

    /// A gate naming the floor's deployment judge may share its report if it has
    /// neither a lens nor its own model choice.
    /// The choice is stable across path selection; no two way gates share one ID.
    #[must_use]
    pub fn shared_gate(&self, reviewer: u32) -> Option<usize> {
        for (index, gate) in self.gates.iter().enumerate() {
            if gate.lens.is_none() && gate.llm.is_none() && gate.charter == WayCharter::Deployment(reviewer) {
                return Some(index);
            }
        }
        None
    }

    #[must_use]
    pub fn covers_gate(&self, gate: &WayGate, touched: Touched) -> bool {
        if !gate.path_only {
            return true;
        }
        if gate.defaults {
            for (index, rule) in self.rules.iter().enumerate() {
                if touched.covers_way_rule(index) && rule.gates.contains(&gate.name) {
                    return true;
                }
            }
        }
        false
    }
}

/// The scheduled way alias of the first covering floor agent gate. Use the same
/// alias for the review brief and the admitted child's display name.
#[must_use]
pub(crate) fn shared_review(row: &crate::ChangeRow, number: u64, touched: Touched) -> Option<&WayGate> {
    let way = row.way_policy.as_deref()?;
    let shared = way.gates.get(way.shared_gate(row.review_charter)?)?;
    if shared.max_verdicts.is_some() || !way.covers_gate(shared, touched) {
        return None;
    }
    for gate in &row.change.gates {
        if gate.number < WAY_GATE_FIRST && gate.kind == change::GateKind::Agent {
            return (gate.number == number).then_some(shared);
        }
    }
    None
}

/// The recipe of a scheduled gate, including one shared with the floor.
#[must_use]
pub fn delegate_gate(row: &crate::ChangeRow, number: u64, touched: Touched) -> Option<&WayGate> {
    match row.way_policy.as_deref()?.gate(number) {
        Some(gate) => Some(gate),
        None => shared_review(row, number, touched),
    }
}

/// Display facts held until the offered procedure child is admitted
/// (temper/docs/design/domain/ways/doing.md, 4).
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct DelegateRecipe {
    pub name: Box<[u8]>,
    pub doing: Option<Box<[u8]>>,
}

/// The recipe selected for the offered procedure child, not a Jig recipe edge.
#[must_use]
pub fn delegate_recipe(row: &crate::ChangeRow, kind: &change::Delegate, touched: Touched) -> Option<DelegateRecipe> {
    let way = row.way_policy.as_deref()?;
    match kind {
        change::Delegate::Produce => {
            Some(DelegateRecipe { name: way.producer_recipe.clone()?, doing: way.producer_doing.clone() })
        }
        change::Delegate::Repair(change::Repair::Gate(number)) if row.final_review_head(*number).is_some() => {
            Some(DelegateRecipe { name: way.producer_recipe.clone()?, doing: None })
        }
        change::Delegate::Gate { number, .. } => {
            let gate = delegate_gate(row, *number, touched)?;
            Some(DelegateRecipe { name: gate.name.clone(), doing: gate.doing.clone() })
        }
        change::Delegate::Close
        | change::Delegate::Head { .. }
        | change::Delegate::Land { .. }
        | change::Delegate::Finish
        | change::Delegate::Repair(_)
        | change::Delegate::Resolve { .. }
        | change::Delegate::Merge { .. } => None,
    }
}

/// Bytes owned below the optional cold-row policy, including its box.
pub(crate) fn owned_bytes(way: Option<&ChangeWay>) -> Option<u64> {
    let Some(way) = way else { return Some(0) };
    let mut size = u64::try_from(size_of_val(way))
        .ok()?
        .checked_add(u64::try_from(size_of_val(way.landing.approvals.as_ref())).ok()?)?
        .checked_add(u64::try_from(size_of_val(way.gates.as_ref())).ok()?)?
        .checked_add(u64::try_from(size_of_val(way.rules.as_ref())).ok()?)?;
    if let Some(name) = &way.way {
        size = size.checked_add(skein_lib::len_u64(name.len()))?;
    }
    if let Some(share) = &way.share
        && let Some(names) = &share.with
    {
        size = size.checked_add(u64::try_from(size_of_val(names.as_ref())).ok()?)?;
        for name in names {
            size = size.checked_add(skein_lib::len_u64(name.len()))?;
        }
    }
    if let Some(recipe) = &way.producer_recipe {
        size = size.checked_add(skein_lib::len_u64(recipe.len()))?;
    }
    if let Some(word) = &way.producer_doing {
        size = size.checked_add(skein_lib::len_u64(word.len()))?;
    }
    if let Some(producer) = &way.producer {
        size = size.checked_add(charter_bytes(producer)?)?;
    }
    for gate in &way.gates {
        size = size
            .checked_add(skein_lib::len_u64(gate.name.len()))?
            .checked_add(charter_bytes(&gate.charter)?)?
            .checked_add(crate::llm_bytes(gate.llm.as_ref())?)?;
        if let Some(lens) = &gate.lens {
            size = size.checked_add(skein_lib::len_u64(lens.len()))?;
        }
        if let Some(word) = &gate.doing {
            size = size.checked_add(skein_lib::len_u64(word.len()))?;
        }
    }
    for rule in &way.rules {
        size = size.checked_add(u64::try_from(size_of_val(rule.landing.approvals.as_ref())).ok()?)?;
        for names in [&rule.patterns, &rule.gates] {
            size = size.checked_add(u64::try_from(size_of_val(names.as_ref())).ok()?)?;
            for name in names {
                size = size.checked_add(skein_lib::len_u64(name.len()))?;
            }
        }
    }
    Some(size)
}

fn charter_bytes(charter: &WayCharter) -> Option<u64> {
    match charter {
        WayCharter::Deployment(_) => Some(0),
        WayCharter::Project(name) => Some(skein_lib::len_u64(name.len())),
        WayCharter::Composed { way, recipe } => {
            skein_lib::len_u64(way.len()).checked_add(skein_lib::len_u64(recipe.len()))
        }
    }
}

impl WayPathRule {
    fn touches(&self, paths: &[Box<[u8]>]) -> bool {
        for path in paths {
            let mut matched = false;
            for pattern in &self.patterns {
                if temper_protocol_reaches::matches(pattern, path) {
                    matched = true;
                    break;
                }
            }
            if matched != self.unless_only {
                return true;
            }
        }
        false
    }
}

impl Touched {
    #[must_use]
    pub fn covers_way_rule(self, index: usize) -> bool {
        !self.whole || self.way_rules & way_rule_bit(index) != 0
    }
}

fn way_rule_bit(index: usize) -> u8 {
    let shift = u32::try_from(index).expect("the change text bounds defaults' rules");
    1_u8.checked_shl(shift).expect("the change text holds at most eight defaults' rules")
}

#[must_use]
pub fn way_gate_number(index: usize) -> u64 {
    WAY_GATE_FIRST.checked_add(skein_lib::len_u64(index)).expect("bounded way gates")
}

#[must_use]
pub fn way_gate(number: u64, gate: &WayGate) -> change::Gate {
    change::Gate {
        number,
        kind: change::GateKind::Agent,
        blocking: gate.blocking,
        freshness: gate.freshness,
        eager: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_defaults_path_bit_covers_only_the_paths_its_rule_names() {
        let landing = WayRequirements { ci: true, up_to_date: false, approvals: Box::new([]) };
        let rule = WayPathRule {
            patterns: Box::new([b"docs/**".as_slice().into()]),
            landing: landing.clone(),
            gates: Box::new([]),
            unless_only: false,
        };
        let way = ChangeWay {
            producer: None,
            producer_recipe: None,
            producer_doing: None,
            landing,
            gates: Box::new([]),
            rules: Box::new([rule.clone(), WayPathRule { unless_only: true, ..rule }]),
            way: None,
            priority: None,
            share: None,
        };
        let known = Touched { sets: 0, way_rules: 0, whole: true };
        let docs: Box<[u8]> = b"docs/a.md".as_slice().into();
        let source: Box<[u8]> = b"src/lib.rs".as_slice().into();
        for (paths, mut touched, expected) in [
            ([docs.clone()].as_slice(), known, [true, false]),
            ([docs, source.clone()].as_slice(), known, [true, true]),
            ([source].as_slice(), known, [false, true]),
            ([].as_slice(), known, [false, false]),
            ([].as_slice(), Touched::UNKNOWN, [true, true]),
        ] {
            way.touch(paths, &mut touched);
            assert_eq!([touched.covers_way_rule(0), touched.covers_way_rule(1)], expected, "{paths:?}");
        }
    }
}
