//! Standing landing requirements over held rules
//! (temper/docs/design/protocol/configuration/settings.md, 3;
//! temper/docs/design/domain/forge/change/gates.md, 2).
use alloc::boxed::Box;
use skein_lib::List;
use temper_engine_domain_forge_change as change;

use crate::{
    ChangeEvidence, ChangeRow, Criterion, Domain, GateCandidate, JudgeFreshness, JudgeVerdict, Limits, Repository,
    Requires, Reviewer, TemperDirEvidence, Touched,
    change_way::{ChangeWay, WAY_RULE_SCOPE, WayRequirements, way_gate, way_gate_number},
    domain::branch_resource_name,
    gates, judge, landing, settings,
};

impl Domain {
    /// Read the procedure's waits from the deployment's and project's held rules.
    #[must_use]
    pub fn held_requires(&self, repository: &Repository, branch: &[u8], touched: Touched) -> Requires {
        let held = self.landing_rules(repository.project);
        let Some(_) = branch_resource_name(repository, branch) else {
            return Requires { ci: true, up_to_date: true };
        };
        settings::requires(&held, repository, branch, touched)
    }

    pub(crate) fn change_requires(&self, row: &ChangeRow, repository: &Repository, touched: Touched) -> Requires {
        let mut requires = self.held_requires(repository, &row.base, touched);
        if let Some(way) = &row.way_policy {
            for index in 0..=way.rules.len() {
                if let Some(rule) = way.requirements_at(index, touched) {
                    requires.ci |= rule.ci;
                    requires.up_to_date |= rule.up_to_date;
                }
            }
        }
        requires
    }

    /// Whether landing rules need a base-to-head comparison on this change.
    pub(crate) fn compares_paths(&self, row: &ChangeRow, repository: &Repository) -> bool {
        if let Some(way) = &row.way_policy
            && !way.rules.is_empty()
        {
            return true;
        }
        for held in self.landing_rules(repository.project) {
            if !held.rule.sets.is_empty() && crate::covers_branch(&held.rule.pattern, repository, &row.base) {
                return true;
            }
        }
        false
    }

    pub(crate) fn touched_paths(&self, row: &ChangeRow, paths: &[Box<[u8]>], whole: bool) -> Touched {
        if !whole {
            return Touched::UNKNOWN;
        }
        let Some(repository) = self.repositories.get(&row.repository) else { return Touched::UNKNOWN };
        let mut touched = gates::touched(&self.project_classes(repository.project), paths, whole);
        if let Some(way) = &row.way_policy {
            way.touch(paths, &mut touched);
        }
        touched
    }

    /// Select every covering rule's gates, with advisory rules holding nothing.
    #[must_use]
    pub fn held_gates(
        &self,
        limits: &Limits,
        repository: &Repository,
        branch: &[u8],
        touched: Touched,
    ) -> Option<Box<[change::Gate]>> {
        branch_resource_name(repository, branch)?;
        let held = self.landing_rules(repository.project);
        let capacity = limits.landing_rules.checked_mul(limits.change_policy.gates)?.checked_mul(2)?;
        let mut candidates = List::with_capacity(capacity);
        let mut required = List::with_capacity(capacity);
        for held in &held {
            let rule = &held.rule;
            if !gates::covers(rule, repository, branch, touched) {
                continue;
            }
            for gate in &rule.gates {
                candidates
                    .push(GateCandidate {
                        number: gate.number,
                        parameters: 0,
                        blocking: rule.enforce && gate.blocking,
                        project_scope: held.scope != 0,
                        freshness: match gate.freshness {
                            JudgeFreshness::Exact => change::Freshness::Exact,
                            JudgeFreshness::Clean => change::Freshness::Clean,
                        },
                    })
                    .ok()?;
                required.push(rule.enforce).ok()?;
            }
        }
        let mut selected = gates::selected(limits, repository, candidates.as_slice(), required.as_slice())?;
        // Selection keeps the first occurrence; later enforcing rules still add their requirements.
        for gate in &mut selected {
            for candidate in candidates.as_slice() {
                if gate.number == u64::from(candidate.number) && candidate.blocking {
                    gate.blocking = true;
                    if candidate.freshness == change::Freshness::Exact {
                        gate.freshness = change::Freshness::Exact;
                    }
                }
            }
        }
        Some(selected)
    }

    /// Select the floor's reviews and the gates of the recorded change rule.
    #[must_use]
    pub fn configured_change_gates(
        &self,
        limits: &Limits,
        repository: &Repository,
        branch: &[u8],
        touched: Touched,
        way: Option<(&ChangeWay, u32)>,
    ) -> Option<Box<[change::Gate]>> {
        let floor = self.held_gates(limits, repository, branch, touched)?;
        let Some((way, reviewer)) = way else { return Some(floor) };
        let mut all = List::with_capacity(limits.change_policy.gates);
        for gate in floor {
            all.push(gate).ok()?;
        }
        let held = self.landing_rules(repository.project);
        let shared = shared_review(way, reviewer, &held, repository, branch, touched);
        for (index, gate) in way.gates.iter().enumerate() {
            if !way.covers_gate(gate, touched) {
                continue;
            }
            if let Some(alias) = shared
                && index == alias.index
            {
                for prior in all.iter_mut() {
                    if prior.number != alias.number {
                        continue;
                    }
                    prior.blocking |= gate.blocking;
                    if prior.blocking {
                        prior.freshness =
                            if alias.floor_exact || (gate.blocking && gate.freshness == change::Freshness::Exact) {
                                change::Freshness::Exact
                            } else {
                                change::Freshness::Clean
                            };
                    }
                }
            } else {
                all.push(way_gate(way_gate_number(index), gate)).ok()?;
            }
        }
        Some(all.into_boxed())
    }

    /// Keep the change's own gates beside the rules selected at this head.
    pub(crate) fn step_gates(
        &self,
        limits: &Limits,
        row: &ChangeRow,
        repository: &Repository,
        touched: Touched,
    ) -> Result<Box<[change::Gate]>, crate::RefusalCause> {
        let cause = crate::RefusalCause::Limit {
            member: "forge.change_policy.gates",
            configured: u64::from(limits.change_policy.gates),
            needed: u64::from(limits.change_policy.gates).saturating_add(1),
        };
        if branch_resource_name(repository, &row.base).is_none() {
            return Err(crate::RefusalCause::InvalidName);
        }
        if let Some(way) = &row.way_policy {
            // Everything here is configured afresh. In particular, a path-only gate
            // may leave the set, including one that had shared a floor review.
            return self
                .configured_change_gates(limits, repository, &row.base, touched, Some((way, row.review_charter)))
                .ok_or(cause);
        }
        let selected = self.held_gates(limits, repository, &row.base, touched).ok_or(cause)?;
        let rules = self.landing_rules(repository.project);
        let mut gates: List<change::Gate> = List::with_capacity(limits.change_policy.gates);
        for gate in &row.change.gates {
            let mut by_path = false;
            for held in &rules {
                if held.rule.sets.is_empty() || !gates::covers(&held.rule, repository, &row.base, Touched::UNKNOWN) {
                    continue;
                }
                for named in &held.rule.gates {
                    let check = !repository.ci && repository.checks.contains(&named.number);
                    let configured = change::Gate {
                        number: u64::from(named.number),
                        kind: if check { change::GateKind::Check } else { change::GateKind::Agent },
                        blocking: check || (held.rule.enforce && named.blocking),
                        freshness: if check {
                            change::Freshness::Exact
                        } else {
                            match named.freshness {
                                JudgeFreshness::Exact => change::Freshness::Exact,
                                JudgeFreshness::Clean => change::Freshness::Clean,
                            }
                        },
                        eager: false,
                    };
                    by_path |= *gate == configured;
                }
            }
            if !by_path && gates.push(*gate).is_err() {
                return Err(cause);
            }
        }
        for gate in selected {
            let mut present = false;
            for own in gates.iter_mut() {
                if own.number == gate.number {
                    present = true;
                    own.blocking |= gate.blocking;
                    if gate.freshness == change::Freshness::Exact {
                        own.freshness = change::Freshness::Exact;
                    }
                    if gate.kind == change::GateKind::Check {
                        own.kind = change::GateKind::Check;
                    }
                }
            }
            if !present && gates.push(gate).is_err() {
                return Err(cause);
            }
        }
        Ok(gates.into_boxed())
    }

    pub(crate) fn judge_held_landing(
        &self,
        up_to_date: bool,
        task: u64,
        head: skein_forge::api::Commit,
        evidence: &ChangeEvidence,
        reviewers: &[Reviewer],
    ) -> Option<JudgeVerdict> {
        if !crate::domain::repository_reads::change_fresh(self, task) {
            return Some(JudgeVerdict::Wait);
        }
        match self.held_landing_verdict(up_to_date, task, head, evidence, reviewers) {
            Some((verdict, _criterion)) => Some(verdict),
            None => None,
        }
    }

    /// Name the counted request only when requirement 5 first refuses on an approval
    /// of a change, never a goal landing (temper/docs/design/domain/forge/change/gates.md, 1).
    #[must_use]
    pub fn review_request(
        &self,
        task: u64,
        head: skein_forge::api::Commit,
        evidence: &ChangeEvidence,
        reviewers: &[Reviewer],
    ) -> Option<skein_forge::api::Commit> {
        if self.landing.rows.contains_key(&task) {
            return None;
        }
        let (JudgeVerdict::Refuse, Some(Criterion::Approval { role, freshness, .. })) =
            self.held_landing_verdict(false, task, head, evidence, reviewers)?
        else {
            return None;
        };
        let row = self.changes.get(&task)?;
        let (_, requested) = judge::approval_count(role, freshness, head, &row.change.clean, reviewers);
        requested
    }

    fn landing_change(&self, task: u64, head: skein_forge::api::Commit) -> Option<&ChangeRow> {
        let landing = self.landing.rows.get(&task);
        let mut change_task = task;
        if let Some(row) = landing {
            let mut found = false;
            for member in &row.landing.members {
                if member.candidate == Some(head) {
                    change_task = member.change;
                    found = true;
                    break;
                }
            }
            if !found {
                return None;
            }
        }
        self.changes.get(&change_task)
    }

    /// The enforcing approvals covering the exact merge evidence, including a turn member's.
    #[must_use]
    pub fn landing_sign_offs(
        &self,
        task: u64,
        head: skein_forge::api::Commit,
        evidence: &ChangeEvidence,
        reviewers: &[Reviewer],
    ) -> Box<[crate::SignOff]> {
        let Some(row) = self.landing_change(task, head) else { return Box::new([]) };
        let Some(criteria) = self.landing_criteria(row, head, evidence, false) else { return Box::new([]) };
        let mut approvals = List::uncapped();
        for criterion in criteria {
            match criterion {
                Criterion::Approval { role, freshness, .. } => {
                    approvals.push((role, freshness)).expect("admitted criteria");
                }
                Criterion::Ci | Criterion::UpToDate | Criterion::Gate { .. } | Criterion::WayGate { .. } => {}
            }
        }
        let mut clean = List::uncapped();
        for commit in &row.change.clean {
            clean.push(*commit).expect("admitted clean history");
        }
        if let Some(landing) = self.landing.rows.get(&task) {
            for member in &landing.landing.members {
                if member.candidate == Some(head) {
                    if let Some(commit) = member.head {
                        clean.push(commit).expect("admitted landing member");
                    }
                    break;
                }
            }
        }
        judge::sign_offs(&approvals.into_boxed(), head, clean.as_slice(), reviewers)
    }

    /// A project's one clean owner approval for a change covered by the check.
    pub(crate) fn temper_dir_sign_off(
        &self,
        repository: &Repository,
        evidence: TemperDirEvidence,
    ) -> Option<Criterion> {
        let (temper, ci) = match evidence {
            TemperDirEvidence::Uncovered => (false, false),
            TemperDirEvidence::Pending => (true, false),
            TemperDirEvidence::Passed { ci, .. } => (true, ci.touched),
            TemperDirEvidence::GoalPassed { temper, ci, .. } => (temper, ci.touched),
        };
        let needs_owner = if ci {
            self.signers(repository.project, repository.provider.forge) == &crate::Signers::Owners
        } else {
            temper && self.landing_settings(repository.project)?.temper_dir_sign_off
        };
        if needs_owner {
            Some(Criterion::Approval {
                role: jig_domain_people::Role::Owner.number(),
                people: 1,
                freshness: JudgeFreshness::Clean,
            })
        } else {
            None
        }
    }

    fn landing_criteria(
        &self,
        row: &ChangeRow,
        head: skein_forge::api::Commit,
        evidence: &ChangeEvidence,
        up_to_date: bool,
    ) -> Option<Box<[Criterion]>> {
        let repository = self.repositories.get(&row.repository)?;
        branch_resource_name(repository, &row.base)?;
        let rules = self.landing_rules(repository.project);
        let touched = if evidence.head == Some(head) { evidence.touched } else { Touched::UNKNOWN };
        let mut criteria = List::uncapped();
        for held in &rules {
            let rule = &held.rule;
            if !rule.enforce || !gates::covers(rule, repository, &row.base, touched) {
                continue;
            }
            if up_to_date {
                if rule.up_to_date {
                    criteria.push(Criterion::UpToDate).ok()?;
                    break;
                }
                continue;
            }
            if rule.ci {
                criteria.push(Criterion::Ci).ok()?;
            }
            for gate in &rule.gates {
                if gate.blocking {
                    criteria.push(Criterion::Gate { number: gate.number, freshness: gate.freshness }).ok()?;
                }
            }
            for approval in &rule.approvals {
                criteria
                    .push(Criterion::Approval {
                        role: approval.role,
                        people: approval.people,
                        freshness: approval.freshness,
                    })
                    .ok()?;
            }
        }
        if let Some(way) = &row.way_policy {
            for index in 0..=way.rules.len() {
                if let Some(rule) = way.requirements_at(index, touched) {
                    way_landing_criteria(rule, up_to_date, &mut criteria);
                }
            }
            if !up_to_date {
                let shared = shared_review(way, row.review_charter, &rules, repository, &row.base, touched);
                for (index, gate) in way.gates.iter().enumerate() {
                    if gate.blocking && way.covers_gate(gate, touched) {
                        let number = match shared {
                            Some(alias) if index == alias.index => alias.number,
                            Some(_) | None => way_gate_number(index),
                        };
                        let freshness = match gate.freshness {
                            change::Freshness::Exact => JudgeFreshness::Exact,
                            change::Freshness::Clean => JudgeFreshness::Clean,
                        };
                        criteria.push(Criterion::WayGate { number, freshness }).expect("bounded way gates");
                    }
                }
            }
        }
        if !up_to_date && let Some(criterion) = self.temper_dir_sign_off(repository, evidence.temper_dir) {
            criteria.push(criterion).ok()?;
        }
        Some(criteria.into_boxed())
    }

    fn held_landing_verdict(
        &self,
        up_to_date: bool,
        task: u64,
        head: skein_forge::api::Commit,
        evidence: &ChangeEvidence,
        reviewers: &[Reviewer],
    ) -> Option<(JudgeVerdict, Option<Criterion>)> {
        let landing = self.landing.rows.get(&task);
        let row = self.landing_change(task, head)?;
        let repository = self.repositories.get(&row.repository)?;
        let criteria = self.landing_criteria(row, head, evidence, up_to_date)?;
        let goal = landing.is_none() && crate::domain::temper_dir::covers_goal(self, row, repository);
        let owners = self.signers(repository.project, repository.provider.forge) == &crate::Signers::Owners;
        let checked = match evidence.temper_dir {
            TemperDirEvidence::Uncovered => !goal,
            TemperDirEvidence::Pending => false,
            TemperDirEvidence::Passed { ci, tree } => {
                (owners || !ci.present)
                    && match landing {
                        Some(landing) => landing::temper_dir_tree(landing, head, evidence.base_tip) == Some(tree),
                        None => !goal && tree == head,
                    }
            }
            TemperDirEvidence::GoalPassed { ci, head: judged, base, tree, .. } => {
                (owners || !ci.present)
                    && landing.is_none()
                    && judged == head
                    && evidence.head == Some(head)
                    && base == evidence.base_tip
                    && tree == head
            }
        };
        if !up_to_date && !checked {
            return Some((JudgeVerdict::Wait, None));
        }
        let mut result = JudgeVerdict::Met;
        // An effect's evidence can predate an amendment, including a member of
        // a landing whose own task did not change. No stale blocking review
        // authorizes that merge (gates.md, 1, Valid at a spec revision).
        if !up_to_date {
            for gate in &row.change.gates {
                if gate.kind != change::GateKind::Agent || !gate.blocking {
                    continue;
                }
                let mut stale = false;
                for report in &evidence.gates {
                    if report.number == gate.number && !report.at_revision(gate.kind, row.spec_revision) {
                        stale = true;
                    }
                }
                if stale
                    && change::prefix_verdict(
                        &row.change,
                        *gate,
                        &evidence.gates,
                        row.change.last_head.unwrap_or(head),
                        head,
                        row.spec_revision,
                    ) == change::Status::Unknown
                {
                    result = JudgeVerdict::Wait;
                }
            }
        }
        for criterion in criteria {
            let verdict = match landing {
                Some(landing) => landing::judge(self, landing, criterion, head, evidence, reviewers)?,
                None => judge::judge(
                    criterion,
                    repository,
                    head,
                    &row.change.clean,
                    evidence,
                    reviewers,
                    (&row.change.gates, row.spec_revision),
                ),
            };
            match verdict {
                JudgeVerdict::Refuse => return Some((JudgeVerdict::Refuse, Some(criterion))),
                JudgeVerdict::Wait => result = JudgeVerdict::Wait,
                JudgeVerdict::Met => {}
            }
        }
        Some((result, None))
    }
}

impl Domain {
    pub(crate) fn panel_approvals(&self, row: &ChangeRow) -> Box<[crate::PanelApproval]> {
        let mut approvals = List::uncapped();
        let Some(repository) = self.repositories.get(&row.repository) else { return approvals.into_boxed() };
        let Some(_) = branch_resource_name(repository, &row.base) else { return approvals.into_boxed() };
        let held = self.landing_rules(repository.project);
        for held in &held {
            if !held.rule.enforce || !gates::covers(&held.rule, repository, &row.base, self.touched_at(row)) {
                continue;
            }
            for approval in &held.rule.approvals {
                let mut line = self.panel_approval(row, *approval);
                line.scope = held.scope;
                line.rule = held.number;
                approvals.push(line).expect("admitted rules");
            }
        }
        if let Some(way) = &row.way_policy {
            let touched = self.touched_at(row);
            for index in 0..=way.rules.len() {
                if let Some(rule) = way.requirements_at(index, touched) {
                    for approval in &rule.approvals {
                        let mut line = self.panel_approval(row, *approval);
                        line.scope = WAY_RULE_SCOPE;
                        line.rule =
                            u32::try_from(index).expect("bounded defaults' rules").checked_add(1).expect("rule number");
                        approvals.push(line).expect("bounded way approvals");
                    }
                }
            }
        }
        approvals.into_boxed()
    }

    fn panel_approval(&self, row: &ChangeRow, rule: settings::RuleApproval) -> crate::PanelApproval {
        let mut line = crate::PanelApproval {
            scope: 0,
            rule: 0,
            role: rule.role,
            freshness: rule.freshness,
            required: rule.people,
            read: crate::ReviewRead::Unread,
            counted: Box::new([]),
            remaining: None,
            refused: false,
        };
        if row.terminal() {
            return line;
        }
        let Some(facts) = self.review_facts.get(&row.task) else { return line };
        let Some(head) = row.change.last_head else { return line };
        if facts.head != Some(head) {
            return line;
        }
        line.read = if facts.reviews_complete { crate::ReviewRead::Complete } else { crate::ReviewRead::Incomplete };
        let (counted, refused) =
            judge::approval_count(rule.role, rule.freshness, head, &row.change.clean, &facts.reviewers);
        let have = u32::try_from(counted.len()).expect("admitted reviewers");
        line.remaining = Some(rule.people.saturating_sub(have));
        line.counted = counted;
        line.refused = refused.is_some();
        line
    }

    pub(crate) fn panel_unmapped(&self, row: &ChangeRow) -> Box<[crate::UnmappedReview]> {
        if let Some(facts) = self.review_facts.get(&row.task)
            && facts.head == row.change.last_head
            && !row.terminal()
        {
            return facts.unmapped.clone();
        }
        Box::new([])
    }
}

#[derive(Clone, Copy)]
struct SharedReview {
    index: usize,
    number: u64,
    floor_exact: bool,
}

// Pick the first scheduled floor agent gate, not a check. Only an enforcing,
// blocking floor count makes a shared blocking review exact.
fn shared_review(
    way: &ChangeWay,
    reviewer: u32,
    held: &[settings::Held],
    repository: &Repository,
    branch: &[u8],
    touched: Touched,
) -> Option<SharedReview> {
    let index = way.shared_gate(reviewer)?;
    let mut shared: Option<SharedReview> = None;
    for held in held {
        if !gates::covers(&held.rule, repository, branch, touched) {
            continue;
        }
        for gate in &held.rule.gates {
            if !repository.ci && repository.checks.contains(&gate.number) {
                continue;
            }
            let number = u64::from(gate.number);
            let exact = held.rule.enforce && gate.blocking && gate.freshness == JudgeFreshness::Exact;
            match &mut shared {
                Some(alias) if alias.number == number => alias.floor_exact |= exact,
                Some(_) => {}
                None => shared = Some(SharedReview { index, number, floor_exact: exact }),
            }
        }
    }
    shared
}

fn way_landing_criteria(rule: &WayRequirements, up_to_date: bool, criteria: &mut List<Criterion>) {
    if up_to_date {
        if rule.up_to_date {
            criteria.push(Criterion::UpToDate).expect("bounded way rule");
        }
        return;
    }
    if rule.ci {
        criteria.push(Criterion::Ci).expect("bounded way rule");
    }
    for approval in &rule.approvals {
        criteria
            .push(Criterion::Approval { role: approval.role, people: approval.people, freshness: approval.freshness })
            .expect("bounded way approvals");
    }
}
