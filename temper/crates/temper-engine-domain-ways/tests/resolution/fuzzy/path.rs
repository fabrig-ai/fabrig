//! Replay the resolution generator's recorded policies over changing floor inputs.
use super::*;
use temper_engine_domain_forge_change::Way as LandingWay;
use temper_engine_domain_forge_vocabulary::{Follows, GateLast, JudgeFreshness, settings::RuleApproval};
use temper_engine_domain_ways::{Inputs, Opens, Step, Tier};

#[test]
fn recorded_path_replays_and_includes_work_gates_and_approvals() {
    let room = Room::new();
    let charter_names = project_charters();
    let composed_keys = composed();
    for seed in 0..SEEDS {
        let case = generated_way(seed);
        let work = resolve(&case.input(&room, &charter_names, &composed_keys), &case.way).expect("judged way resolves");
        let role = case.held.rules[0].approvals[0].role;
        let inputs = seeded_floor(seed, role);
        let path = derivation::drawn(&work, inputs.clone());
        assert_eq!(path, derivation::drawn(&work, inputs.clone()), "seed {seed}: replay");
        let bar = path.stops.iter().position(|stop| stop.step == Step::Branch).unwrap();
        assert_eq!(path.stops[bar].words.as_ref(), b"goal branch", "seed {seed}: held segment");
        let (held, base) = path.stops.split_at(bar);
        for (segment, change) in [(held, &case.held), (base, &case.base)] {
            for gate in &change.gates {
                // The generator's gates use project charters, so none shares a floor gate.
                if !gate.advisory {
                    assert!(
                        segment
                            .iter()
                            .any(|stop| stop.step == Step::Review && stop.opens == Opens::Recipe(gate.name.clone())),
                        "seed {seed}: blocking gate {:?}, {:?}",
                        gate.name,
                        change.into
                    );
                }
            }
            for approval in change.landing.approvals.iter().chain(change.rules.iter().flat_map(|rule| &rule.approvals))
            {
                let role = inputs.roles.iter().find(|role| role.number == approval.role).unwrap();
                assert_eq!(
                    segment.iter().filter(|stop| stop.step == Step::Approve && stop.card.name == role.name).count(),
                    1,
                    "seed {seed}: role {}, {:?}",
                    approval.role,
                    change.into
                );
            }
        }
    }
}

fn seeded_floor(seed: u64, number: u32) -> Inputs {
    let mut rng = Rng::new(seed ^ 0xb573);
    let mut inputs = derivation::floor();
    let rule = &mut inputs.rules[0].rule;
    rule.enforce = rng.chance(500);
    rule.ci = rng.chance(500);
    rule.up_to_date = rng.chance(500);
    if rng.chance(500) {
        rule.pattern.last = GateLast::Exact(inputs.branch.clone());
    }
    rule.gates[0].blocking = rng.chance(500);
    if rng.chance(500) {
        rule.approvals = Box::new([RuleApproval {
            role: number,
            people: u32::try_from(rng.below(4)).unwrap().saturating_add(1),
            freshness: JudgeFreshness::Clean,
        }]);
    }
    inputs.roles[0].number = number;
    inputs.by = if rng.chance(500) { LandingWay::Queue } else { LandingWay::Turn };
    inputs.merge_job = rng.chance(500);
    let repository = inputs.repository.as_mut().unwrap();
    repository.ci = rng.chance(500);
    if inputs.by == LandingWay::Turn {
        repository.gates = Box::new([name(b"unit")]);
    }
    // One tier per fixture leaves room for both segments' gate and sign-off stops.
    repository.tiers = Box::new([Tier {
        name: name(b"focused"),
        follows: if rng.chance(500) { Follows::Goals } else { Follows::Landing },
        description: Box::default(),
    }]);
    inputs
}
