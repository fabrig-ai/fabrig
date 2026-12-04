//! Policies in force, changed only by bounded events (domain/authority.md, 6).

use alloc::boxed::Box;
use jig_domain_contract::{ModelMoves, ops, settings::Budgets};
use skein_lib::{List, Map, Queue};

use crate::limits::{authority_fits, authority_within, requirements_within, within};
use crate::order::at_most_but_models;
use crate::{Limits, Models, Policy, Requirement, Role, Rules, stored_finding_limit};

/// Bounded live project-policy table and immutable deployment rules; contains no task ledger,
/// connector state or authentication. (domain/authority.md, sections 2 and 6).
#[derive(Hash, Debug)]
pub struct Domain {
    rules: Rules,
    budgets: Budgets,
    policies: Map<u32, Policy>,
    limits: Limits,
    start: Start,
    failure: Option<(u32, PolicyRefusal)>,
}

#[derive(Hash, Debug, PartialEq, Eq)]
enum Start {
    NotStarted,
    Loading,
    Linked,
}

/// Root-issued policy-table mutation (domain/authority.md, sections 2 and 6).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Event {
    /// Replace rules without revalidating existing projects (domain/engine/settings.md, 2).
    Rules(Box<Rules>),
    /// A returned stock model moves its number in every live project policy.
    ModelsMoved(Box<ModelMoves>),
    /// Restore an existing policy under its own ceiling, independently of new rules.
    Restore { project: u32, policy: Policy },
    /// Add or replace a policy after bounded validation; refusal leaves the prior entry intact.
    Policy {
        /** Project whose live policy is added or replaced. */
        project: u32,
        /** Owned candidate policy, checked against configured bounds and deployment ceilings before mutation. */
        policy: Policy,
    },
    /// Remove a policy; absence still yields a terminal dropped fact.
    Dropped {
        /** Project whose live policy should be removed, whether present or absent. */
        project: u32,
    },
}

/// Terminal policy admission reason; refused updates preserve the previous policy.
/// (domain/authority.md, sections 2 and 6).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PolicyRefusal {
    /// An owned candidate collection or byte field exceeds its configured bound.
    Oversized,
    /// Project authority or period spend exceeds deployment rules.
    AboveRules,
    /// Role authority, period spend, permission bits, uniqueness or escalation identity is invalid.
    InvalidRole,
    /// A new project cannot fit in the bounded table; existing entries are retained.
    Full,
}

/// One terminal in-memory policy lifecycle output per event; persistence and decision durability
/// belong to the root. (domain/authority.md, sections 2 and 6).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PolicyFact {
    /// A previously absent project was installed.
    Added {
        /** Project with a newly installed policy. */
        project: u32,
    },
    /// An existing project's policy was replaced.
    Changed {
        /** Project whose previous policy was replaced. */
        project: u32,
    },
    /// Drop completed, reporting whether the entry existed.
    Dropped {
        /** Project named by the drop event. */
        project: u32,
        /** Whether a live policy was actually removed. */
        existed: bool,
    },
    /// Update terminated without changing the policy table.
    Refused {
        /** Project named by the refused update. */
        project: u32,
        /** Admission reason; no replacement was made. */
        reason: PolicyRefusal,
    },
}

impl Domain {
    /// Begin loading before any restore or ordinary mutation (domain/engine/restart.md).
    pub fn start_restore(&mut self) {
        assert!(self.start == Start::NotStarted, "authority start begins once before input");
        self.start = Start::Loading;
    }

    /// Seal loading, preserving the first keyed fit failure (domain/engine/restart.md).
    pub fn start_link(&mut self) -> Result<(), (u32, PolicyRefusal)> {
        assert!(self.start == Start::Loading, "authority link follows loading once");
        self.start = Start::Linked;
        match self.failure {
            Some(failure) => Err(failure),
            None => Ok(()),
        }
    }

    /// Apply the deployment's committed enforcement mode without changing the rules.
    pub fn set_budgets(&mut self, budgets: Budgets) {
        self.budgets = budgets;
    }

    #[must_use]
    pub const fn budgets(&self) -> Budgets {
        self.budgets
    }

    /// Check a ceiling, rather than compare two grants of authority for a change.
    #[must_use]
    pub fn admits(&self, given: &crate::Authority, ceiling: &crate::Authority) -> bool {
        crate::order::differences(
            given,
            ceiling,
            ceiling.delegation.tasks,
            ceiling.delegation.depth,
            crate::numbers::spend_limit(self.budgets, ceiling.budget.spend),
            &self.rules.implies,
        )
        .is_empty()
    }

    /// Admit owned `rules` and `limits`, creating an empty bounded policy table; return `None` for
    /// unrepresentable bounds, oversized rules or inconsistent run ceilings. Allocates only
    /// configured retained capacity.
    #[must_use]
    pub fn new(rules: Rules, limits: Limits) -> Option<Domain> {
        stored_finding_limit(&limits)?;
        if !valid_rules(&rules, &limits) {
            return None;
        }
        Some(Domain {
            rules,
            budgets: Budgets::On,
            policies: Map::with_capacity(limits.projects),
            limits,
            start: Start::NotStarted,
            failure: None,
        })
    }

    /// Add bounded deployment requirements while assembling startup configuration.
    /// The application's root calls this before the first event it admits.
    pub fn add_configured_requirements(&mut self, additions: &[Requirement]) -> bool {
        let Some(count) = u32::try_from(self.rules.requirements.len().saturating_add(additions.len())).ok() else {
            return false;
        };
        if count > self.limits.requirements || !requirements_within(additions, &self.limits) {
            return false;
        }
        let mut combined = List::with_capacity(count);
        for requirement in &self.rules.requirements {
            if combined.push(requirement.clone()).is_err() {
                return false;
            }
        }
        for requirement in additions {
            if combined.push(requirement.clone()).is_err() {
                return false;
            }
        }
        self.rules.requirements = combined.into_boxed();
        true
    }

    /// Borrow immutable deployment rules; no output or state change.
    #[must_use]
    pub const fn rules(&self) -> &Rules {
        &self.rules
    }

    /// Borrow immutable admission limits; no output or state change.
    #[must_use]
    pub const fn limits(&self) -> &Limits {
        &self.limits
    }

    /// Borrow the live policy for `project`, or `None` when absent; no output or state change.
    #[must_use]
    pub fn policy(&self, project: u32) -> Option<&Policy> {
        self.policies.get(&project)
    }

    /// Borrow role `number` within live `project`, or `None`; scans at most the admitted role limit
    /// with no allocation or output.
    #[must_use]
    #[expect(clippy::manual_find, reason = "the foundation's step subset uses bounded loops without closures")]
    pub fn role(&self, project: u32, number: u32) -> Option<&Role> {
        for role in &self.policy(project)?.roles {
            if role.number == number {
                return Some(role);
            }
        }
        None
    }

    /// The models a party in role `number` of live `project` may use: the configured models the
    /// rules' ceiling names, narrowed by the policy's ceiling and the role's, in configuration's
    /// order; `None` when the project or the role is absent. Scans as `role` does.
    #[must_use]
    pub fn models(&self, project: u32, number: u32) -> Option<Models> {
        let policy = self.policy(project)?;
        let role = self.role(project, number)?;
        Some(self.rules.ceiling.models.and(policy.ceiling.models).and(role.authority.models))
    }
}

/// Apply one root-issued `event`. Individual project mutations append a terminal fact to `out`;
/// deployment-wide changes emit nothing. Refusal preserves the previous policy.
pub fn step(domain: &mut Domain, event: Event, out: &mut Queue<PolicyFact>) {
    // Rules are startup configuration as well as an ordinary replacement; neither loads a policy.
    match &event {
        Event::Rules(_) | Event::ModelsMoved(_) | Event::Restore { .. } => {}
        Event::Policy { .. } | Event::Dropped { .. } => {
            if domain.start == Start::NotStarted {
                domain.start = Start::Linked;
            }
        }
    }
    match &event {
        Event::Restore { project, policy } => {
            assert!(domain.start == Start::Loading, "authority restore after seal: project {project}");
            if let Some((_, reason)) = domain.failure {
                out.push(PolicyFact::Refused { project: *project, reason });
                return;
            }
            assert!(!domain.policies.contains_key(project), "duplicate policy key: project {project}");
            let reason = if !policy_fits(&domain.limits, policy) {
                Some(PolicyRefusal::Oversized)
            } else if domain.policies.len() == domain.policies.capacity() {
                Some(PolicyRefusal::Full)
            } else {
                None
            };
            if let Some(reason) = reason {
                domain.failure = Some((*project, reason));
                out.push(PolicyFact::Refused { project: *project, reason });
                return;
            }
        }
        Event::Rules(_) => {
            assert!(domain.failure.is_none(), "authority failed start cannot mutate configuration");
        }
        Event::ModelsMoved(_) => {
            assert!(domain.start == Start::Linked && domain.failure.is_none(), "models move after successful link");
        }
        Event::Policy { project, policy } => {
            assert!(
                domain.start == Start::Linked && domain.failure.is_none(),
                "authority mutation requires successful link"
            );
            if let Some(reason) = invalid(&domain.rules, &domain.limits, policy, domain.budgets) {
                out.push(PolicyFact::Refused { project: *project, reason });
                return;
            }
        }
        Event::Dropped { .. } => {
            assert!(
                domain.start == Start::Linked && domain.failure.is_none(),
                "authority mutation requires successful link"
            );
        }
    }
    match event {
        Event::Rules(rules) => {
            assert!(valid_rules(&rules, &domain.limits), "replacement rules validated at admission");
            domain.rules = *rules;
        }
        Event::ModelsMoved(moves) => models_moved(domain, &moves),
        Event::Policy { project, policy } | Event::Restore { project, policy } => {
            match domain.policies.insert(project, policy) {
                Ok(previous) => match previous {
                    Some(previous) => {
                        drop(previous);
                        out.push(PolicyFact::Changed { project });
                    }
                    None => out.push(PolicyFact::Added { project }),
                },
                Err(returned) => {
                    drop(returned);
                    out.push(PolicyFact::Refused { project, reason: PolicyRefusal::Full });
                }
            }
        }
        Event::Dropped { project } => {
            let previous = domain.policies.remove(&project);
            let existed = previous.is_some();
            drop(previous);
            out.push(PolicyFact::Dropped { project, existed });
        }
    }
}

fn models_moved(domain: &mut Domain, moves: &ModelMoves) {
    let mut projects = List::with_capacity(domain.policies.len());
    for (&project, _) in &domain.policies {
        projects.push(project).expect("bounded project policies");
    }
    for &project in &projects {
        let policy = domain.policies.get_mut(&project).expect("live project policy");
        policy.ceiling.models = moved_models(moves, policy.ceiling.models);
        for role in &mut policy.roles {
            role.authority.models = moved_models(moves, role.authority.models);
        }
    }
}

fn moved_models(moves: &ModelMoves, before: Models) -> Models {
    let after = moves.models(ops::Models::from_parts(before.bits(), before.is_all()));
    Models::from_parts(after.bits(), after.is_all())
}

/// Check a policy before a settings value is admitted; allocates nothing.
#[must_use]
pub fn policy_refusal(rules: &Rules, limits: &Limits, policy: &Policy) -> Option<PolicyRefusal> {
    policy_refusal_with_budgets(rules, limits, policy, Budgets::On)
}

/// Live policy admission uses the deployment's enforcement mode.
#[must_use]
pub fn policy_refusal_with_budgets(
    rules: &Rules,
    limits: &Limits,
    policy: &Policy,
    budgets: Budgets,
) -> Option<PolicyRefusal> {
    invalid(rules, limits, policy, budgets)
}
/// The rules' bounded shape and consistent run ceilings.
#[must_use]
pub fn valid_rules(rules: &Rules, limits: &Limits) -> bool {
    authority_within(&rules.ceiling, limits)
        && requirements_within(&rules.requirements, limits)
        && rules.implies.len() <= limits.implications
        && rules.minimum_run_spend < rules.maximum_run_spend
        && rules.maximum_run_spend <= rules.ceiling.budget.spend
}
fn invalid(rules: &Rules, limits: &Limits, policy: &Policy, budgets: Budgets) -> Option<PolicyRefusal> {
    if !within(policy.projections.len(), limits.grants)
        || !authority_within(&policy.ceiling, limits)
        || !within(policy.roles.len(), limits.roles)
        || !requirements_within(&policy.requirements, limits)
    {
        return Some(PolicyRefusal::Oversized);
    }
    if !at_most_but_models(&policy.ceiling, &rules.ceiling, &rules.implies, budgets)
        || (budgets == Budgets::On && policy.period_spend > rules.period_spend)
    {
        return Some(PolicyRefusal::AboveRules);
    }
    for grant in &policy.projections {
        if !crate::limits::pattern_within(&grant.pattern, limits) {
            return Some(PolicyRefusal::Oversized);
        }
        let mut covered = false;
        for ceiling in &policy.ceiling.grants {
            covered |= crate::grant_at_most(grant, ceiling, &rules.implies);
        }
        if !covered {
            return Some(PolicyRefusal::AboveRules);
        }
    }
    for (position, role) in policy.roles.iter().enumerate() {
        if !authority_within(&role.authority, limits) {
            return Some(PolicyRefusal::Oversized);
        }
        if !at_most_but_models(&role.authority, &policy.ceiling, &rules.implies, budgets)
            || role.period_spend > policy.period_spend
            || role.requests.0 & !crate::Requests::ALL.0 != 0
            || role.decides.0 & !crate::Proposals::ALL.0 != 0
        {
            return Some(PolicyRefusal::InvalidRole);
        }
        for earlier in policy.roles.get(..position).expect("enumerated position is in the roles") {
            if earlier.number == role.number {
                return Some(PolicyRefusal::InvalidRole);
            }
        }
    }
    if let Some(number) = policy.escalation_role {
        let mut valid = false;
        for role in &policy.roles {
            if role.number == number {
                valid = role.requests.allows(crate::RequestKind::Accept)
                    && role.decides.allows(crate::ProposalKind::Escalation);
            }
        }
        if !valid {
            return Some(PolicyRefusal::InvalidRole);
        }
    }
    None
}

// Bounded owned representation only; policy relationships belong to admission and its oracle.
fn policy_fits(limits: &Limits, policy: &Policy) -> bool {
    if !within(policy.projections.len(), limits.grants)
        || !authority_fits(&policy.ceiling, limits)
        || !within(policy.roles.len(), limits.roles)
        || !requirements_within(&policy.requirements, limits)
    {
        return false;
    }
    for grant in &policy.projections {
        if !crate::limits::pattern_within(&grant.pattern, limits) {
            return false;
        }
    }
    for role in &policy.roles {
        if !authority_fits(&role.authority, limits) {
            return false;
        }
    }
    true
}
