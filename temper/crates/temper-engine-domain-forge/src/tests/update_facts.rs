//! A change is told it may update only where a covering rule asks its head to be up to date.
use super::*;
use crate::tests::{adopted, domain, env, fixtures, standing};
use crate::{GateLast, GatePattern};
use temper_engine_domain_forge_change as change;

const TASK: u64 = fixtures::CHANGE;
const PROJECT: u32 = 5;

fn rule(up_to_date: bool) -> crate::settings::LandingRule {
    let repository = adopted();
    crate::settings::LandingRule {
        sets: Box::new([]),
        pattern: GatePattern {
            segments: Box::new([
                Box::from(b"forge".as_slice()),
                repository.host.clone(),
                repository.owner.clone(),
                repository.name.clone(),
                Box::from(b"branch".as_slice()),
            ]),
            last: GateLast::Exact(Box::from(b"main".as_slice())),
        },
        gates: Box::new([]),
        enforce: false,
        ci: false,
        up_to_date,
        pull_request: true,
        approvals: Box::new([]),
    }
}

fn facts(up_to_date: bool, direct: bool) -> change::Facts {
    let mut d = domain();
    d.repositories.insert(fixtures::opening_row().repository, Box::new(adopted())).unwrap();
    standing::without_standing_gate(&mut d, PROJECT);
    standing::keep(&mut d, PROJECT, 1, rule(up_to_date));
    let mut row = fixtures::opening_row();
    row.task = TASK;
    row.change.task = TASK;
    row.direct = direct;
    row.pull = Some(1);
    d.changes.insert(TASK, row).unwrap();
    let mut pending = queue_turn_tests::pending(TASK);
    // The forge says the head is behind the base, as the world's fake forge does once main moves.
    pending.contains_base = change::Status::Failed;
    change_facts(&d, &env(), d.changes.get(&TASK).unwrap(), &pending, fixtures::BASE)
}

#[test]
fn a_change_behind_its_base_is_told_so_only_under_a_rule_asking_it_up_to_date() {
    for (up_to_date, direct, updates, contains_base) in [
        (true, false, true, change::Status::Failed),
        (false, false, false, change::Status::Passed),
        (true, true, false, change::Status::Passed),
    ] {
        let facts = facts(up_to_date, direct);
        assert_eq!(
            (facts.updates, facts.contains_base),
            (updates, contains_base),
            "rule asking up to date {up_to_date}, direct {direct}"
        );
    }
}
