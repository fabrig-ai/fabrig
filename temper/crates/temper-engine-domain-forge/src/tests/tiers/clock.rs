//! The runner wait across an outage (temper/docs/design/domain/after-landing-runs.md, 2).
use super::*;

// Both stories spend one answered minute of the fixture's four-minute runner wait.
const ANSWERED: Duration = Duration::from_secs(60);
const OUTAGE: Duration = Duration::from_secs(5 * 60);

fn waiting_tier() -> (Domain, Env<Limits>, api::Run) {
    let mut d = dispatched();
    let clock = fixtures::gather_clock();
    d.tier_ops.follows.get_mut(&(REPO, TIER.into())).unwrap().wall = Some(clock.wall);
    let mut run = workflow(&d, api::Conclusion::Success, Some(1));
    run.state = api::RunState::Waiting;
    run.conclusion = None;
    run.jobs[0].state = api::RunState::Waiting;
    (d, clock, run)
}

fn listing(run: &api::Run) -> api::Answer {
    api::Answer::Runs { runs: Box::new([api::Run { jobs: Box::new([]), ..run.clone() }]), more: false }
}

#[test]
fn a_tier_waits_for_a_runner_without_counting_the_outage() {
    let (mut d, mut clock, run) = waiting_tier();
    answer_at(&mut d, &clock, listing(&run));
    fixtures::advance(&mut d, &mut clock, ANSWERED);
    fixtures::away_and_back(&mut d, &mut clock, OUTAGE);

    answer_at(&mut d, &clock, api::Answer::Run(run.clone()));
    assert_eq!(row(&d).held, None);
    assert_eq!(row(&d).flight.as_ref().unwrap().clock.unwrap().waited, ANSWERED);
    let remaining = Duration::from_nanos(clock.limits.change_policy.runner_wait.as_nanos() - ANSWERED.as_nanos());
    fixtures::advance(&mut d, &mut clock, remaining);
    answer_at(&mut d, &clock, api::Answer::Run(run));
    assert_eq!(row(&d).held, Some(TierHeld::RunnerWait));
}

#[test]
fn a_tiers_wait_before_its_first_listing_skips_the_outage() {
    let (mut d, mut clock, run) = waiting_tier();
    fixtures::advance(&mut d, &mut clock, ANSWERED);
    fixtures::away_and_back(&mut d, &mut clock, OUTAGE);

    answer_at(&mut d, &clock, listing(&run));
    assert_eq!(row(&d).held, None);
    assert_eq!(row(&d).flight.as_ref().unwrap().clock.unwrap().waited, ANSWERED);
}
