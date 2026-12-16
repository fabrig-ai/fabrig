//! Standing landing requirements over held rules
//! (temper/docs/design/protocol/configuration/settings.md, 3;
//! temper/docs/design/domain/forge/change/gates.md, 2).
use alloc::boxed::Box;
use skein_lib::{List, Map, Set, Token};
use temper_engine_domain_forge_change as change;

use crate::{
    ApprovalKey, ChangeEvidence, ChangeRow, Criterion, Domain, GateCandidate, JudgeFreshness, JudgeVerdict, Limits,
    Repository, Requires, Reviewer, SignOff, TemperDirCheck, TemperDirEvidence, Touched,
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
            return Requires { ci: true, up_to_date: true, pull_request: true };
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
                    requires.pull_request |= rule.ci || rule.up_to_date;
                }
            }
        }
        requires
    }

    /// Only way rules need a path walk. An `unless_only` rule also needs paths
    /// outside its patterns, so it prunes nothing.
    pub(crate) fn path_patterns(row: &ChangeRow, patterns: &mut Set<Box<[u8]>>) -> bool {
        let mut needed = false;
        if let Some(way) = &row.way_policy {
            for rule in &way.rules {
                needed = true;
                if rule.unless_only {
                    patterns.insert(b"**".as_slice().into()).expect("way patterns are bounded");
                }
                for pattern in &rule.patterns {
                    patterns.insert(pattern.clone()).expect("way patterns are bounded");
                }
            }
        }
        needed
    }

    pub(crate) fn walked_touched(&self, row: &ChangeRow, walked: Option<Token>) -> Touched {
        let Some(walked) = walked else { return Touched::UNKNOWN };
        let mut patterns = Set::with_capacity(u32::MAX);
        let needed = Self::path_patterns(row, &mut patterns);
        let Some(walked) = self.tree_walks.for_patterns(walked, &crate::tree_reads::patterns(patterns)) else {
            return Touched::UNKNOWN;
        };
        if !needed || !walked.whole {
            return Touched::UNKNOWN;
        }
        Self::touched_paths(row, &walked.paths(), true)
    }

    pub(crate) fn touched_paths(row: &ChangeRow, paths: &[Box<[u8]>], whole: bool) -> Touched {
        if !whole {
            return Touched::UNKNOWN;
        }
        let mut touched = gates::touched(whole);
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
        Self::floor_gates(limits, repository, branch, touched, &self.landing_rules(repository.project))
    }

    fn floor_gates(
        limits: &Limits,
        repository: &Repository,
        branch: &[u8],
        touched: Touched,
        held: &[settings::Held],
    ) -> Option<Box<[change::Gate]>> {
        branch_resource_name(repository, branch)?;
        let capacity = limits.landing_rules.checked_mul(limits.change_policy.gates)?.checked_mul(2)?;
        let mut candidates = List::with_capacity(capacity);
        let mut required = List::with_capacity(capacity);
        for held in held {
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
        let Some((way, reviewer)) = way else { return self.held_gates(limits, repository, branch, touched) };
        let held = self.landing_rules(repository.project);
        let shared = shared_review(way, reviewer, &held, repository, branch, touched);
        let mut all = List::from_boxed(Self::floor_gates(limits, repository, branch, touched, &held)?);
        all.raise(limits.change_policy.gates);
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

    /// Queue/turn selectors can see a ready row before its next gate step.
    /// A capped change must still satisfy the current selection at its own head.
    pub(crate) fn capped_change_ready(&self, row: &ChangeRow, head: skein_forge::api::Commit, limits: &Limits) -> bool {
        if row.change.capped_reviews.is_empty() {
            return true;
        }
        if row.frozen() || row.change.last_head != Some(head) {
            return false;
        }
        let Some(repository) = self.repositories.get(&row.repository) else { return false };
        let Ok(gates) = self.step_gates(limits, row, repository, self.touched_at(row)) else { return false };
        for gate in &gates {
            if gate.blocking
                && change::prefix_verdict(
                    &row.change,
                    *gate,
                    &row.verdicts,
                    (Some(head), true),
                    head,
                    row.spec_revision,
                ) != change::Status::Passed
            {
                return false;
            }
        }
        true
    }

    pub(crate) fn judge_held_landing(
        &self,
        up_to_date: bool,
        task: u64,
        head: skein_forge::api::Commit,
        evidence: &ChangeEvidence,
        reviews: (&[Reviewer], Option<SignOff>),
    ) -> Option<JudgeVerdict> {
        if !crate::domain::repository_reads::change_fresh(self, task) {
            return Some(JudgeVerdict::Wait);
        }
        match self.held_landing_verdict(up_to_date, task, head, evidence, reviews) {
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
        let row = self.changes.get(&task)?;
        if row.direct || self.landing.rows.contains_key(&task) {
            return None;
        }
        // Only forge verdicts can request a repair here; the temper answer has its own path.
        let (JudgeVerdict::Refuse, Some(criterion)) =
            self.held_landing_verdict(false, task, head, evidence, (reviewers, None))?
        else {
            return None;
        };
        match criterion {
            Criterion::Approval { key, freshness, .. } => {
                judge::approval_count(key.role, freshness, head, &row.change.clean, reviewers).1
            }
            Criterion::TemperDirOwner => {
                judge::temper_dir_approval(head, &row.change.clean, (reviewers, None), evidence.reviews_complete).1
            }
            Criterion::Ci | Criterion::UpToDate | Criterion::Gate { .. } | Criterion::WayGate { .. } => None,
        }
    }

    fn landing_change(
        &self,
        task: u64,
        change: u64,
        head: skein_forge::api::Commit,
    ) -> Option<(&ChangeRow, Option<skein_forge::api::Commit>)> {
        if let Some(row) = self.landing.rows.get(&task) {
            for member in &row.landing.members {
                if member.change == change && member.left.is_none() && member.candidate == Some(head) {
                    return Some((self.changes.get(&member.change)?, member.head));
                }
            }
            None
        } else {
            Some((self.changes.get(&task)?, Some(head)))
        }
    }

    /// The enforcing approvals covering the exact merge evidence, including a turn member's.
    #[must_use]
    pub fn landing_sign_offs(
        &self,
        task: u64,
        head: skein_forge::api::Commit,
        evidence: &ChangeEvidence,
        reviews: (&[Reviewer], Option<SignOff>),
    ) -> Box<[SignOff]> {
        let Some((row, own_head)) = self.landing_change(task, evidence.prior.task, head) else { return Box::new([]) };
        let Some(criteria) = self.landing_criteria(row, head, evidence, false) else { return Box::new([]) };
        if row.direct {
            if evidence.head != Some(head) || own_head != row.change.last_head {
                return Box::new([]);
            }
            return direct_sign_offs(row, &criteria, own_head, reviews.1);
        }
        let mut clean = List::uncapped();
        for commit in &row.change.clean {
            clean.push(*commit).expect("admitted clean history");
        }
        if self.landing.rows.contains_key(&task)
            && let Some(commit) = own_head
        {
            clean.push(commit).expect("admitted landing member");
        }
        let reviews = (reviews.0, owner_at(row, own_head, reviews.1));
        judge::sign_offs(&criteria, head, clean.as_slice(), reviews)
    }

    /// A project's one clean owner approval for a change touching `.temper/`.
    pub(crate) fn temper_dir_sign_off(
        &self,
        repository: &Repository,
        evidence: TemperDirEvidence,
    ) -> Option<Criterion> {
        let ci = crate::domain::temper_dir::covers_ci(evidence);
        let needs_owner = ci || (evidence.sign_off && self.temper_dir_sign_off_in_force(repository.project));
        if needs_owner { Some(Criterion::TemperDirOwner) } else { None }
    }

    pub(crate) fn landing_criteria(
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
        let shared = if !up_to_date && let Some(way) = &row.way_policy {
            shared_review(way, row.review_charter, &rules, repository, &row.base, touched)
        } else {
            None
        };
        let mut criteria = List::uncapped();
        for held in &rules {
            let rule = &held.rule;
            if !rule.enforce || !gates::covers(rule, repository, &row.base, touched) {
                continue;
            }
            if up_to_date {
                if !row.direct && rule.up_to_date {
                    criteria.push(Criterion::UpToDate).ok()?;
                    break;
                }
                continue;
            }
            if !row.direct && rule.ci {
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
                        key: ApprovalKey { scope: held.scope, rule: held.number, role: approval.role },
                        people: approval.people,
                        freshness: approval.freshness,
                    })
                    .ok()?;
            }
        }
        if let Some(way) = &row.way_policy {
            for index in 0..=way.rules.len() {
                if let Some(rule) = way.requirements_at(index, touched) {
                    way_landing_criteria(rule, way_rule_number(index), up_to_date, &mut criteria);
                }
            }
            if !up_to_date {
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
        reviews: (&[Reviewer], Option<SignOff>),
    ) -> Option<(JudgeVerdict, Option<Criterion>)> {
        let landing = self.landing.rows.get(&task);
        let (row, own_head) = self.landing_change(task, evidence.prior.task, head)?;
        let repository = self.repositories.get(&row.repository)?;
        let criteria = self.landing_criteria(row, head, evidence, up_to_date)?;
        let goal = landing.is_none() && crate::domain::temper_dir::covers_goal(self, row, repository);
        let checked = match evidence.temper_dir.check {
            TemperDirCheck::Uncovered => !goal,
            TemperDirCheck::Pending => false,
            TemperDirCheck::Passed { tree, .. } => match landing {
                Some(landing) => landing::temper_dir_tree(landing, head, evidence.base_tip) == Some(tree),
                None => !goal && tree == head,
            },
            TemperDirCheck::GoalPassed { head: judged, base, tree, .. } => {
                landing.is_none()
                    && judged == head
                    && evidence.head == Some(head)
                    && base == evidence.base_tip
                    && tree == head
            }
        };
        if !up_to_date && !checked {
            return Some((JudgeVerdict::Wait, None));
        }
        // A turn may judge a prepared prefix; acceptance belongs to the Land
        // change's own head, not to the turn's candidate.
        let mut result = if !up_to_date && self.acceptance_wait(row, own_head).is_some() {
            JudgeVerdict::Wait
        } else {
            JudgeVerdict::Met
        };
        // An effect's evidence can predate an amendment, including a member of
        // a landing whose own task did not change. No stale blocking review
        // authorizes that merge (gates.md, 1, Valid at a spec revision).
        if !up_to_date {
            for gate in &row.change.gates {
                if gate.kind != change::GateKind::Agent || !gate.blocking || row.change.review_capped(gate.number) {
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
                        (own_head, self.settled_prefix(row.task) != Some(head)),
                        head,
                        row.spec_revision,
                    ) == change::Status::Unknown
                {
                    result = JudgeVerdict::Wait;
                }
            }
        }
        let reviews = (reviews.0, owner_at(row, own_head, reviews.1));
        for criterion in criteria {
            let verdict = match landing {
                Some(landing) => landing::judge(self, landing, criterion, head, evidence, reviews)?,
                None if evidence.head != Some(head) => JudgeVerdict::Wait,
                None => match direct_approval_verdict(row, criterion, own_head, reviews.1).or(capped_verdict(
                    row,
                    criterion,
                    evidence,
                    head,
                    Some(head),
                )) {
                    Some(verdict) => verdict,
                    None => judge::judge(
                        criterion,
                        repository,
                        head,
                        &row.change.clean,
                        evidence,
                        reviews,
                        (&row.change.gates, row.spec_revision),
                    ),
                },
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

/// A named criterion (including the compatible fallback) can use completion,
/// never a report. Independent criteria still go to the ordinary judge.
pub(crate) fn capped_verdict(
    row: &ChangeRow,
    criterion: Criterion,
    evidence: &ChangeEvidence,
    head: skein_forge::api::Commit,
    source: Option<skein_forge::api::Commit>,
) -> Option<JudgeVerdict> {
    let Criterion::WayGate { number, .. } = criterion else { return None };
    if !row.change.review_capped(number) {
        return None;
    }
    Some(
        if evidence.prior.task == row.task
            && evidence.head == Some(head)
            && let Some(source) = source
            && evidence.prior.last_head == Some(source)
            && row.change.review_finished(number, row.spec_revision, source)
        {
            JudgeVerdict::Met
        } else {
            JudgeVerdict::Wait
        },
    )
}

/// A temper approval never follows the clean history, including under the turn.
pub(crate) fn owner_at(
    row: &ChangeRow,
    head: Option<skein_forge::api::Commit>,
    eligible: Option<SignOff>,
) -> Option<SignOff> {
    let signed = eligible?;
    if head == Some(signed.head) && row.owner_signed == Some(signed) { Some(signed) } else { None }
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
                approvals.push(self.panel_approval(row, held.scope, held.number, *approval)).expect("admitted rules");
            }
        }
        if let Some(way) = &row.way_policy {
            let touched = self.touched_at(row);
            for index in 0..=way.rules.len() {
                if let Some(rule) = way.requirements_at(index, touched) {
                    for approval in &rule.approvals {
                        approvals
                            .push(self.panel_approval(row, WAY_RULE_SCOPE, way_rule_number(index), *approval))
                            .expect("bounded way approvals");
                    }
                }
            }
        }
        approvals.into_boxed()
    }

    fn panel_approval(
        &self,
        row: &ChangeRow,
        scope: u32,
        number: u32,
        rule: settings::RuleApproval,
    ) -> crate::PanelApproval {
        let mut line = crate::PanelApproval {
            scope,
            rule: number,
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
        let Some(head) = row.change.last_head else { return line };
        if row.direct {
            line.read = crate::ReviewRead::Complete;
            let key = ApprovalKey { scope, rule: number, role: rule.role };
            line.counted = direct_reviewers(row, key, head);
            if let Some(approvals) = &row.direct_approvals {
                line.refused = approvals.refused(key, Some(head));
            }
            let have = u32::try_from(line.counted.len()).expect("bounded sign-offs");
            line.remaining = Some(rule.people.saturating_sub(have));
            return line;
        }
        let Some(facts) = self.review_facts.get(&row.task) else { return line };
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

// Only an uncapped review can alias the first covering floor agent gate.
fn shared_review(
    way: &ChangeWay,
    reviewer: u32,
    held: &[settings::Held],
    repository: &Repository,
    branch: &[u8],
    touched: Touched,
) -> Option<SharedReview> {
    let index = way.shared_gate(reviewer)?;
    let named = way.gates.get(index)?;
    if named.max_verdicts.is_some() || !way.covers_gate(named, touched) {
        return None;
    }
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
            let blocking = held.rule.enforce && gate.blocking;
            let exact = blocking && gate.freshness == JudgeFreshness::Exact;
            match &mut shared {
                Some(alias) if alias.number == number => {
                    alias.floor_exact |= exact;
                }
                Some(_) => {}
                None => {
                    shared = Some(SharedReview { index, number, floor_exact: exact });
                }
            }
        }
    }
    shared
}

fn way_rule_number(index: usize) -> u32 {
    u32::try_from(index).expect("bounded way rules").checked_add(1).expect("rule number")
}

fn way_landing_criteria(rule: &WayRequirements, number: u32, up_to_date: bool, criteria: &mut List<Criterion>) {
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
            .push(Criterion::Approval {
                key: ApprovalKey { scope: WAY_RULE_SCOPE, rule: number, role: approval.role },
                people: approval.people,
                freshness: approval.freshness,
            })
            .expect("bounded way approvals");
    }
}

// A direct approval is at the member's own head, never at the turn's candidate or a clean ancestor.
pub(crate) fn direct_approval_verdict(
    row: &ChangeRow,
    criterion: Criterion,
    head: Option<skein_forge::api::Commit>,
    owner: Option<SignOff>,
) -> Option<JudgeVerdict> {
    if !row.direct {
        return None;
    }
    match criterion {
        Criterion::Approval { key, people, .. } => {
            if head.is_none() || head != row.change.last_head {
                return Some(JudgeVerdict::Wait);
            }
            let mut have = 0_u32;
            if let Some(approvals) = &row.direct_approvals {
                if approvals.refused(key, head) {
                    return Some(JudgeVerdict::Refuse);
                }
                for entry in &approvals.signed {
                    if entry.key == key && Some(entry.signed.head) == head {
                        have = have.checked_add(1).expect("bounded sign-offs");
                    }
                }
            }
            Some(if have >= people { JudgeVerdict::Met } else { JudgeVerdict::Wait })
        }
        Criterion::TemperDirOwner => {
            Some(if owner.is_some() && head == row.change.last_head { JudgeVerdict::Met } else { JudgeVerdict::Wait })
        }
        Criterion::Ci | Criterion::UpToDate | Criterion::Gate { .. } | Criterion::WayGate { .. } => None,
    }
}

fn direct_reviewers(row: &ChangeRow, key: ApprovalKey, head: skein_forge::api::Commit) -> Box<[Reviewer]> {
    let mut counted = List::uncapped();
    if let Some(approvals) = &row.direct_approvals {
        for entry in &approvals.signed {
            if entry.key == key && entry.signed.head == head {
                counted
                    .push(Reviewer {
                        person: entry.signed.person,
                        role: key.role,
                        head,
                        at: entry.signed.at,
                        verdict: skein_forge::api::Verdict::Approve,
                    })
                    .expect("bounded sign-offs");
            }
        }
    }
    counted.into_boxed()
}

fn direct_sign_offs(
    row: &ChangeRow,
    criteria: &[Criterion],
    head: Option<skein_forge::api::Commit>,
    owner: Option<SignOff>,
) -> Box<[SignOff]> {
    let mut kept = Map::uncapped();
    for criterion in criteria {
        match *criterion {
            Criterion::Approval { key, .. } => {
                if let Some(approvals) = &row.direct_approvals {
                    for entry in &approvals.signed {
                        if entry.key == key
                            && Some(entry.signed.head) == head
                            && !kept.contains_key(&entry.signed.person)
                        {
                            kept.insert(entry.signed.person, entry.signed).expect("bounded sign-offs");
                        }
                    }
                }
            }
            Criterion::TemperDirOwner => {
                if let Some(signed) = owner_at(row, head, owner)
                    && !kept.contains_key(&signed.person)
                {
                    kept.insert(signed.person, signed).expect("owner sign-off");
                }
            }
            Criterion::Ci | Criterion::UpToDate | Criterion::Gate { .. } | Criterion::WayGate { .. } => {}
        }
    }
    judge::first_sign_offs(&kept)
}
