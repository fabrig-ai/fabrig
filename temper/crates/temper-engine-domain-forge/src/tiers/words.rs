//! Task execution facts.
use super::{Box, Domain, TierRow, candidate, joined, part_branch};
use crate::{TierAttempt, TierAttemptPart, TierJobOutcome, TierProjection};
use skein_lib::{Decimal, List};

fn identity(row: &TierRow, run: Option<&skein_forge::api::Run>) -> Box<[u8]> {
    let Some(part) = &row.record.run else { return Box::new([]) };
    let label = label(super::attempts::part(&part.part));
    part_identity(label, candidate(part).0, &part_branch(row), run)
}

fn label(part: TierAttemptPart) -> &'static [u8] {
    match part {
        TierAttemptPart::Whole => b"Judged run",
        TierAttemptPart::Rerun => b"Failed-test rerun",
        TierAttemptPart::Probe => b"Bisection probe",
    }
}

/// The largest batch (16 lines with 256-byte names) fits in its own 8192 bytes.
pub(super) fn jobs(row: &mut TierRow, attempts: &[TierAttempt]) {
    for attempt in attempts {
        let mut name = skein_lib::bytes::utf8_replaced(&attempt.job.name);
        for byte in &mut name {
            if skein_lib::bytes::is_line_end(*byte) {
                *byte = b'?';
            }
        }
        let outcome: &[u8] = match attempt.outcome {
            TierJobOutcome::Passed => b"passed",
            TierJobOutcome::Failed => b"failed",
            TierJobOutcome::Cancelled => b"cancelled",
            TierJobOutcome::Skipped => b"skipped",
            TierJobOutcome::Unfinished => b"unfinished",
        };
        let number = Decimal::of(u64::from(attempt.job.attempt));
        let line = joined(&[
            label(attempt.part),
            b" job ",
            &name,
            b": attempt ",
            number.as_bytes(),
            b" ",
            outcome,
            b"; read_ci what=job commit=",
            &crate::commit_text(&attempt.execution.commit),
            b" run=",
            Decimal::of(attempt.execution.run.id).as_bytes(),
            b" job=",
            Decimal::of(attempt.job.job).as_bytes(),
            b" attempt=",
            number.as_bytes(),
            b"\n",
        ]);
        row.job_observations = joined(&[&row.job_observations, &line]);
    }
}

fn part_identity(
    label: &[u8],
    commit: skein_forge::api::Commit,
    branch: &[u8],
    run: Option<&skein_forge::api::Run>,
) -> Box<[u8]> {
    let hex = crate::commit_text(&commit);
    let base = joined(&[label, b": commit ", &hex, b", branch ", branch]);
    match run {
        Some(run) if run.number != 0 && !run.url.is_empty() => {
            joined(&[&base, b", forge run ", Decimal::of(run.number).as_bytes(), b" ", &run.url, b"\n"])
        }
        Some(run) => joined(&[&base, b", forge run id ", Decimal::of(run.id).as_bytes(), b"\n"]),
        None => joined(&[&base, b"\n"]),
    }
}

pub(super) fn observe(row: &mut TierRow, follow: &crate::runs::Follow) {
    let Some(run) = &follow.run else { return };
    if run.number == 0 || run.url.is_empty() {
        return;
    }
    let line = identity(row, Some(run));
    if skein_lib::bytes::find(&row.observations, &line).is_none() {
        row.observations = joined(&[&row.observations, &line]);
    }
}

/// Keeps the part, forge run and reason before a runner fault resets its follower.
pub(super) fn fault(row: &mut TierRow, follow: &crate::runs::Follow, reason: &[u8]) {
    let part = identity(row, follow.run.as_ref());
    row.observations = joined(&[
        &row.observations,
        b"Runner fault: ",
        part.strip_suffix(b"\n").unwrap_or(&part),
        b"; ",
        reason,
        b"\n",
    ]);
}

impl Domain {
    /// Initial tier task words name its repository and judged execution before dispatch.
    #[must_use]
    pub fn tier_specification(
        &self,
        repository: skein_forge::api::Repository,
        tier: &[u8],
        number: u64,
        tip: skein_forge::api::Commit,
    ) -> Option<Box<[u8]>> {
        let adopted = self.repository(repository)?;
        let mut goal_branch = Box::from(b"".as_slice());
        if let Some(row) = self.tiers.get(&(repository, Box::from(tier)))
            && let Some(goal) = row.goal
            && let Some(run) = &row.record.run
            && run.number == number
        {
            for entry in &row.goals {
                if entry.goal == goal {
                    goal_branch = joined(&[b"Goal branch: ", &entry.branch, b"\n"]);
                }
            }
        }
        Some(joined(&[
            b"Tier ",
            tier,
            b" run ",
            Decimal::of(number).as_bytes(),
            b"\nRepository: ",
            &adopted.owner,
            b"/",
            &adopted.name,
            b"\n",
            &goal_branch,
            &part_identity(b"Judged run", tip, &super::branch(tier, number), None),
        ]))
    }

    /// Execution facts for this live tier task, including its current part before dispatch.
    #[must_use]
    pub fn tier_projection(&self, task: u64) -> Option<TierProjection> {
        Some(projection(self, self.tier_task(task)?, true))
    }

    /// The unbounded projection of a tier's pending execution facts.
    #[cfg(test)]
    pub(crate) fn tier_execution_words(&self, task: u64) -> Option<Box<[u8]>> {
        let projection = self.tier_projection(task)?;
        Some(joined(&[&projection.parts, &projection.jobs]))
    }
}

pub(super) fn projection(d: &Domain, row: &TierRow, live: bool) -> TierProjection {
    let parts = if live { joined(&[&row.observations, &identity(row, None)]) } else { row.observations.clone() };
    TierProjection { parts, jobs: row.job_observations.clone(), landing_tip: landing_tip(d, row) }
}

fn landing_tip(d: &Domain, row: &TierRow) -> Option<skein_forge::api::Commit> {
    let run = row.record.run.as_ref()?;
    let tier = super::configured(d, row)?;
    let branch = super::followed(d, row.repository, &tier)?;
    if branch == d.repository(row.repository)?.landing { Some(run.tip) } else { None }
}

pub(crate) fn projected(
    d: &mut Domain,
    task: u64,
    words: &[u8],
    jobs: &[u8],
    out: &mut skein_lib::Queue<crate::Request>,
) {
    let Some(key) = super::task_key(d, task) else { return };
    let row = d.tiers.get_mut(&key).expect("tier task");
    let observations = remaining(&row.observations, words);
    // The accepted step considered this batch even if no job line could fit.
    // Do not acknowledge any later lines appended while routing the notice.
    let rest = row.job_observations.strip_prefix(jobs).unwrap_or(&row.job_observations);
    if observations.len() != row.observations.len() || rest.len() != row.job_observations.len() {
        row.observations = observations;
        row.job_observations = Box::from(rest);
        super::save(row, out);
    }
}

fn remaining(observations: &[u8], words: &[u8]) -> Box<[u8]> {
    let mut remaining = List::with_capacity(u32::try_from(observations.len()).expect("bounded observations"));
    let mut from = 0;
    for at in 0..observations.len() {
        if observations.get(at) != Some(&b'\n') {
            continue;
        }
        let line = observations.get(from..=at).expect("bounded observation line");
        from = at.checked_add(1).expect("bounded observation cursor");
        if skein_lib::bytes::find(words, line).is_none() {
            for byte in line {
                remaining.push(*byte).expect("existing observations");
            }
        }
    }
    remaining.into_boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use skein_forge::api::{Event, Run, RunState};

    #[test]
    fn execution_part_words_name_the_commit_branch_and_observed_run() {
        const TIP: [u8; 32] = [7; 32];
        const PROBED: [u8; 32] = [6; 32];
        for (part, commit, branch, expected) in [
            (
                TierAttemptPart::Whole,
                TIP,
                b"temper/tier/slow.2".as_slice(),
                b"Judged run: commit 0707070707070707070707070707070707070707070707070707070707070707, branch temper/tier/slow.2".as_slice(),
            ),
            (
                TierAttemptPart::Rerun,
                TIP,
                b"temper/tier/slow.2".as_slice(),
                b"Failed-test rerun: commit 0707070707070707070707070707070707070707070707070707070707070707, branch temper/tier/slow.2".as_slice(),
            ),
            (
                TierAttemptPart::Probe,
                PROBED,
                b"temper/tier/slow.2.1".as_slice(),
                b"Bisection probe: commit 0606060606060606060606060606060606060606060606060606060606060606, branch temper/tier/slow.2.1".as_slice(),
            ),
        ] {
            let run = Run {
                id: 71,
                number: 3,
                workflow: b"slow.yml".as_slice().into(),
                commit,
                event: Event::Dispatch,
                actor: 7,
                state: RunState::Running,
                conclusion: None,
                url: b"https://forge.example/run/3".as_slice().into(),
                created: skein_lib::Time::ZERO,
                jobs: Box::new([]),
            };
            let planned = part_identity(label(part), commit, branch, None);
            let observed = part_identity(label(part), commit, branch, Some(&run));
            assert_eq!(planned.strip_prefix(expected), Some(b"\n".as_slice()));
            assert_eq!(observed.strip_prefix(expected), Some(b", forge run 3 https://forge.example/run/3\n".as_slice()));
        }
    }
}
