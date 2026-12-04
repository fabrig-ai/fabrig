//! Store and forge translations for jig's outside referee.
use jig_conformance::referee as r;
use std::collections::{BTreeMap, BTreeSet};
use temper_engine_domain as root;

pub use temper_engine_domain_world::store::{key, parts, repository, value};
#[must_use]
pub fn policy(config: &root::Config) -> r::Policy {
    let rules = &config.core.defaults.rules;
    let project = &config.core.seed_projects[0].policy.policy;
    r::Policy {
        deployment: jig_conformance::core::scope(&rules.ceiling),
        projects: BTreeMap::from([(1, jig_conformance::core::scope(&project.ceiling))]),
        projections: BTreeMap::from([(
            1,
            project
                .projections
                .iter()
                .map(|g| r::Grant { connector: g.connector, kind: g.kind, pattern: pattern(&g.pattern) })
                .collect(),
        )]),
        people: BTreeMap::from([((1, 1), jig_conformance::core::scope(&project.roles[0].authority))]),
        effect_accepters: BTreeSet::from([(1, 1)]),
        requirements: Vec::new(),
        // The stand checks the durable release of the task's own held branch
        // before any delete. Require its push grant on that branch as well.
        implications: BTreeSet::from([(0, 2, 15)]),
        kinds: BTreeMap::from(
            [
                (2, r::Recovery::Unrecoverable),
                (3, r::Recovery::Conditional),
                (4, r::Recovery::Conditional),
                (5, r::Recovery::Unrecoverable),
                (6, r::Recovery::Idempotent),
                (7, r::Recovery::Unrecoverable),
                (8, r::Recovery::Unrecoverable),
                (9, r::Recovery::Unrecoverable),
                (10, r::Recovery::Idempotent),
                (11, r::Recovery::Idempotent),
                (12, r::Recovery::Idempotent),
                (13, r::Recovery::Idempotent),
                (14, r::Recovery::Idempotent),
                (15, r::Recovery::Idempotent),
            ]
            .map(|(kind, recovery)| ((0, kind), r::Kind { recovery, price: 0 })),
        ),
        owned: vec![(0, r::Pattern { base: repository().path, terminal: Vec::new(), open: true })],
        participating: BTreeSet::from([repository()]),
        mechanics: BTreeSet::new(),
        delivery_bound: 60_000_000_000,
        uncertainty_bound: 60_000_000_000,
        story_steps: 1_000,
    }
}
#[must_use]
pub fn pattern(p: &jig_domain_authority::Pattern) -> r::Pattern {
    let (terminal, open) = match &p.last {
        jig_domain_authority::Last::Exact(x) => (x.to_vec(), false),
        jig_domain_authority::Last::Open(x) => (x.to_vec(), true),
    };
    r::Pattern { base: p.segments.iter().map(|x| x.to_vec()).collect(), terminal, open }
}
pub type Record = root::Record;
pub type Store = temper_engine_domain_world::store::Store;

/// Independent worker expenses, summarized by task and attempt.
#[derive(Default)]
pub(crate) struct Expenses {
    attempts: BTreeMap<(u64, u64), jig_fake_workers::Expense>,
    totals: BTreeMap<u64, (u64, u64)>,
    lost: BTreeMap<(u64, u64), (u32, u64)>,
}
impl Expenses {
    /// A sorted equality check avoids rebuilding the same totals on idle passes.
    pub(crate) fn refresh(&mut self, expenses: &BTreeMap<(u64, u64), jig_fake_workers::Expense>) -> bool {
        if &self.attempts == expenses {
            return false;
        }
        for (&key @ (task, _), &expense) in expenses {
            if self.attempts.get(&key) == Some(&expense) {
                continue;
            }
            let before = self.attempts.insert(key, expense).unwrap_or_default();
            let (spent, lost) = self.totals.entry(task).or_default();
            *spent = *spent - before.spent + expense.spent;
            *lost = *lost - before.lost + expense.lost;
            if expense.lost_turns > 0 {
                self.lost.insert(key, (expense.lost_turns, expense.lost));
            } else {
                self.lost.remove(&key);
            }
        }
        true
    }

    pub(crate) fn observe(&self, observations: &mut Vec<r::Observed>) {
        for (&(task, attempt), &(turns, spent)) in &self.lost {
            observations.push(r::Observed::LostTurns { task, attempt, turns, spent });
        }
        for (&task, &(spent, lost_bound)) in &self.totals {
            observations.push(r::Observed::Spend { task, spent, lost_bound });
        }
    }
}

/// Whole-map equivalent for the inspection comparisons in unit-test builds.
#[cfg(test)]
pub(crate) fn expenses(
    expenses: &BTreeMap<(u64, u64), jig_fake_workers::Expense>,
    observations: &mut Vec<r::Observed>,
) {
    for (&(task, attempt), expense) in expenses {
        if expense.lost_turns > 0 {
            observations.push(r::Observed::LostTurns { task, attempt, turns: expense.lost_turns, spent: expense.lost });
        }
    }
    let mut total = None;
    for (&(task, _), expense) in expenses {
        match &mut total {
            Some((prior, spent, lost)) if *prior == task => {
                *spent += expense.spent;
                *lost += expense.lost;
            }
            Some((prior, spent, lost)) => {
                observations.push(r::Observed::Spend { task: *prior, spent: *spent, lost_bound: *lost });
                *prior = task;
                *spent = expense.spent;
                *lost = expense.lost;
            }
            None => total = Some((task, expense.spent, expense.lost)),
        }
    }
    if let Some((task, spent, lost_bound)) = total {
        observations.push(r::Observed::Spend { task, spent, lost_bound });
    }
}

// Compare the kit's commit-fed core snapshot with a whole-row read in verifier tests.
#[cfg(test)]
pub(crate) fn verify_projection(store: &Store, observer: &jig_conformance::core::Observer) {
    use jig_conformance::Durable;
    use jig_conformance::core;
    let mut observer = observer.clone();
    let Some(r::Observed::Durable { snapshot, .. }) = observer
        .take()
        .into_iter()
        .find(|o| matches!(o, r::Observed::Durable { number, .. } if *number == store.applied))
    else {
        return;
    };
    let view = store.view(true);
    let whole = store
        .rows
        .iter()
        .filter_map(|(key, row)| match (key, row) {
            (temper_engine_domain::Key::Core(key), temper_engine_domain::Record::Core(row)) => Some((key.clone(), row)),
            _ => None,
        })
        .collect();
    let mut expected = core::snapshot(&whole);
    // The observer adds connector facts and live receipt/acceptance fences
    // to its raw projection; those are tested separately from the row feed.
    expected.naming.extend(view.effects.naming);
    expected.receipts.extend(view.effects.receipts);
    expected.attempts.extend(view.effects.attempts);
    expected.held_effects.extend(view.effects.held_effects);
    expected.settled_effects.extend(view.effects.settled_effects);
    expected.decisions = view.effects.decisions;
    for (decision, observed) in expected.decisions.iter_mut().zip(&snapshot.decisions) {
        decision.accepted_by = observed.accepted_by;
    }
    expected.acceptances.clone_from(&snapshot.acceptances);
    expected.retiring_reads.clone_from(&snapshot.retiring_reads);
    assert_eq!(snapshot, expected, "commit-fed projection at {}", store.applied);
}
