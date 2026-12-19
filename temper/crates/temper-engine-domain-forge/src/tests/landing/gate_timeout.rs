//! A gate run past its timeout holds its landing, naming the run and what its jobs were doing.
use super::*;
use jig_domain_core_vocabulary::waits::{AtBound, ReportedBound};
use skein_forge::api::{self, Answer, JobAttempt, JobState, Op, Read, RunJob, RunState, Step};
use skein_lib::List;

fn job(id: u64, name: &[u8]) -> RunJob {
    RunJob {
        id,
        attempt: 1,
        name: name.into(),
        state: RunState::Running,
        conclusion: None,
        steps: 3,
        step: Some(Step { number: 1, name: name.into() }),
    }
}

/// The reads of one gate step, answered until the landing decides.
fn decide(d: &mut Domain, clock: &Env<Limits>, run: &api::Run, states: &mut List<Read>) -> policy::Decision {
    for _ in 0..24_u32 {
        let (call, op) = fixtures::next_at(d, clock);
        let answer = match op {
            Op::Read(Read::Branch { branch }) => {
                Answer::Commit(if branch.as_ref() == b"main" { fixtures::BASE } else { fixtures::HEAD })
            }
            Op::Read(Read::Commits { .. }) => Answer::Commits { commits: Box::new([]), more: false },
            Op::Read(Read::Pull { .. }) => Answer::Pull(fixtures::open_pull()),
            Op::Read(Read::Reviews { .. }) => Answer::Reviews { reviews: Box::new([]), more: false, cut: false },
            Op::Read(Read::Runs { .. }) => Answer::Runs { runs: Box::new([run.clone()]), more: false },
            Op::Read(Read::Run { .. }) => Answer::Run(run.clone()),
            Op::Read(Read::JobState { attempt: JobAttempt { job, attempt, .. } }) => {
                states
                    .push(Read::JobState { attempt: JobAttempt { job, attempt, head: run.commit, run: run.id } })
                    .expect("uncapped");
                let mut found = None;
                for candidate in &run.jobs {
                    if candidate.id == job {
                        found = Some(candidate);
                    }
                }
                let running = found.expect("a run job");
                let waiting = running.state == RunState::Waiting;
                Answer::JobState {
                    attempt: JobAttempt { head: run.commit, run: run.id, job, attempt },
                    state: if waiting { JobState::Waiting } else { JobState::Running },
                    labels: if waiting { Box::new([b"docker".as_slice().into()]) } else { Box::new([]) },
                    step: running.step.clone(),
                    cut: false,
                }
            }
            Op::Read(_) | Op::Write(_) => panic!("an unexpected gate call: {op:?}"),
        };
        for request in collected(fixtures::answer_at(d, clock, call, Ok(answer))) {
            if let Request::LandingDecision { decision, .. } = request {
                return decision;
            }
        }
    }
    panic!("the gate step decides");
}

#[test]
fn a_run_past_the_timeout_holds_naming_its_run_and_each_jobs_state() {
    for waiting in [false, true] {
        let (mut d, _, mut run) = clocked_gate();
        let mut clock = env();
        let mut states = List::uncapped();
        if waiting {
            run.state = RunState::Waiting;
            run.jobs = Box::new([RunJob { state: RunState::Waiting, step: None, ..job(9, b"test") }]);
        } else {
            run.state = RunState::Running;
            run.jobs = Box::new([job(9, b"test"), job(10, b"lint")]);
        }
        let (waited, report) = poll_clocked_gate_with_report(&mut d, &clock, &run);
        assert!(matches!(waited, policy::Decision::Wait { .. }));
        assert!(states.is_empty(), "no job-state read before the bound");
        let ReportedBound::At { at, then: AtBound::Hold } = report.expect("a wait report")[0].bound else {
            panic!("a gate waits for a hold at its bound")
        };
        let span = Duration::from_nanos(at.as_nanos() - clock.wall.as_nanos());
        fixtures::advance(&mut d, &mut clock, span);
        d.offered_landing(61);
        offer_clocked_gate(&mut d, &clock);
        let mut decision = decide(&mut d, &clock, &run, &mut states);
        while !matches!(decision, policy::Decision::Hold(_)) {
            offer_clocked_gate(&mut d, &clock);
            decision = decide(&mut d, &clock, &run, &mut states);
        }
        assert_eq!(decision, policy::Decision::Hold(policy::Hold::Timeout { member: 0, gate: 0, run: run.number }));
        assert_eq!(
            skein_lib::usize_of(states.len()),
            run.jobs.len(),
            "each unfinished job's state is read once: {states:?}"
        );
        let words: &[u8] = if waiting {
            b"gate gate of org/repo: run 8 waiting for a runner past its bound; test: waiting for a runner labelled docker"
        } else {
            b"gate gate of org/repo: run 8 running past its bound; test: running at step 1, test; lint: running at step 1, lint"
        };
        assert_eq!(d.landing_hold_words(61).as_deref(), Some(words), "waiting: {waiting}");
        assert_eq!(d.change(fixtures::CHANGE).expect("member").change.repairs, 0, "a timeout asks no repair");
    }
}
