//! A train keeps the checks in force when it formed (temper/docs/design/domain/landing-turn.md, 2).
use super::{Check, Domain, LandingRow, ReceiptKey, api, policy, repository};
use crate::{ChecksRevision, FormedGate, LandingFormed};
use alloc::boxed::Box;
use skein_lib::{Duration, List};

pub(super) fn at_formation(d: &Domain, row: &LandingRow) -> LandingFormed {
    let repo = repository(row.landing.members.first().expect("preflighted members"));
    if !d.is_main_train(row, repo) {
        return LandingFormed { checks: None, gates: Box::new([]) };
    }
    let project = row.landing.project;
    let gates = d.in_force_train_gates(row, repo);
    let mut formed = List::with_capacity(u32::try_from(gates.len()).expect("configured gates"));
    let policy = d.in_force_gate_policy(project);
    let retries = u8::try_from(policy.gate_retries).expect("kind 4 stores retries in a u8");
    for (index, gate) in gates.iter().enumerate() {
        let (override_retries, timeout) = d.in_force_gate_tries(project, repo, index);
        formed
            .push(FormedGate {
                gate: gate.clone(),
                retries: override_retries.unwrap_or(retries),
                timeout_ms: timeout.as_millis(),
            })
            .expect("one per configured gate");
    }
    LandingFormed { checks: d.checks_revision(repo), gates: formed.into_boxed() }
}

impl Domain {
    fn is_main_train(&self, row: &LandingRow, repo: api::Repository) -> bool {
        if let Some(adopted) = self.repository(repo) { adopted.landing == row.landing.branch } else { true }
    }

    pub(super) fn in_force_train_gates(&self, row: &LandingRow, repo: api::Repository) -> &[policy::Gate] {
        if self.is_main_train(row, repo) { self.landing.gates(row.landing.project, repo) } else { &[] }
    }

    fn in_force_gate_policy(&self, project: u32) -> policy::Project {
        match self.landing.projects.get(&project) {
            Some((_, _, _, settings, _)) => *settings,
            None => policy::Project::DEFAULT,
        }
    }

    pub(crate) fn in_force_gate_tries(
        &self,
        project: u32,
        repo: api::Repository,
        index: usize,
    ) -> (Option<u8>, Duration) {
        let timeout = self.in_force_gate_policy(project).gate_timeout;
        match self.gate_tries(project, repo, index) {
            Some(tries) => {
                (tries.retries, if let Some(ms) = tries.timeout_ms { Duration::from_millis(ms) } else { timeout })
            }
            None => (None, timeout),
        }
    }

    pub(super) fn train_gate_count(&self, row: &LandingRow, repo: api::Repository) -> usize {
        match &row.formed {
            Some(formed) => formed.gates.len(),
            None => self.in_force_train_gates(row, repo).len(),
        }
    }

    pub(crate) fn train_gate<'a>(
        &'a self,
        row: &'a LandingRow,
        repo: api::Repository,
        index: usize,
    ) -> Option<&'a policy::Gate> {
        Some(self.train_gate_at(row, repo, index)?.0)
    }

    pub(super) fn train_gate_at<'a>(
        &'a self,
        row: &'a LandingRow,
        repo: api::Repository,
        index: usize,
    ) -> Option<(&'a policy::Gate, Option<u8>, Duration)> {
        match &row.formed {
            Some(formed) => {
                let gate = formed.gates.get(index)?;
                Some((&gate.gate, Some(gate.retries), Duration::from_millis(gate.timeout_ms)))
            }
            None => {
                let gate = self.in_force_train_gates(row, repo).get(index)?;
                let (retries, timeout) = self.in_force_gate_tries(row.landing.project, repo, index);
                Some((gate, retries, timeout))
            }
        }
    }

    /// Both pass and failure reports belong to the landing that dispatched the run.
    pub(super) fn flight_gate_report(&self, key: &ReceiptKey) -> Option<&policy::GateReport> {
        let name = match &key.check {
            Check::Gate(name) => name,
            Check::Tier(_) => return None,
        };
        let flight = self.landing.flights.get(key)?;
        let row = self.landing.rows.get(&flight.task)?;
        for index in 0..self.train_gate_count(row, key.repository) {
            let gate = self.train_gate(row, key.repository, index).expect("configured gate");
            if gate.name == *name {
                return gate.report.as_ref();
            }
        }
        None
    }

    // Only legacy rows can leave a retry limit up to the project policy.
    pub(super) fn train_policy(&self, row: &LandingRow) -> policy::Project {
        if row.formed.is_some() { policy::Project::DEFAULT } else { self.in_force_gate_policy(row.landing.project) }
    }

    pub(super) fn train_checks(&self, row: &LandingRow, repo: api::Repository) -> Option<ChecksRevision> {
        match &row.formed {
            Some(formed) => formed.checks,
            None => self.checks_revision(repo),
        }
    }
}
