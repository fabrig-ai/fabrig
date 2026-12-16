//! A direct land uses prepare's tree and a branch lease (domain/worker/jobs.md, kind 10).
use temper_worker_domain_world::whole::prepare::land::{Case, run};

const SEED: u64 = 10;

#[test]
fn land_combines_one_member_onto_the_leased_tip() {
    for case in [Case::Squash, Case::Trailers, Case::Merge, Case::Upstream] {
        run(SEED, case).expect("member landed by its combination");
    }
}

#[test]
fn land_reports_conflicts_without_running_hooks_or_pushing() {
    run(SEED, Case::Conflict).expect("the conflict names its paths");
}

#[test]
fn land_reports_the_observed_tip_for_unavailable_leases() {
    for case in [Case::StaleCheckout, Case::Missing, Case::StalePush] {
        run(SEED, case).expect("the destination did not move for land");
    }
}

#[test]
fn land_pushes_only_a_proved_prefix_containing_the_tip() {
    for case in [Case::Prefix, Case::Unrelated] {
        run(SEED, case).expect("only a fast-forward may be admitted");
    }
}

#[test]
fn land_needs_the_items_lease_and_the_engines_admission() {
    for case in [Case::WrongItems, Case::Denied] {
        run(SEED, case).expect("no write without the assigned and admitted lease");
    }
}
