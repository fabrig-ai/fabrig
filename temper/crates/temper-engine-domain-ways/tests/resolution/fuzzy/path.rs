//! Replay the resolution generator's recorded policies over changing floor inputs.
use super::*;
use temper_engine_domain_forge_change::Way as LandingWay;
use temper_engine_domain_forge_vocabulary::{Follows, GateLast, JudgeFreshness, settings::RuleApproval};
use temper_engine_domain_ways::{Actor, Inputs, NESTED_STOPS, Opens, STOPS, Step, Stop, Tier};

#[test]
fn recorded_path_replays_and_includes_work_gates_and_approvals() {
    let room = Room::new();
    let charter_names = project_charters();
    let composed_keys = composed();
    for seed in 0..SEEDS {
        for (gathering, bound) in [(false, STOPS), (true, NESTED_STOPS)] {
            let case = generated_way(seed, gathering);
            let work =
                resolve(&case.input(&room, &charter_names, &composed_keys), &case.way).expect("judged way resolves");
            let role = case.held.rules[0].approvals[0].role;
            let inputs = seeded_floor(seed, role);
            let path = derivation::drawn_with_bound(&work, inputs.clone(), bound);
            assert_eq!(path, derivation::drawn_with_bound(&work, inputs.clone(), bound), "seed {seed}: replay");
            let start = case.way.tasks.iter().find(|task| task.name == case.way.start).unwrap();
            assert_eq!(
                path.gathered.is_some(),
                start.executor == temper_protocol_temper_dir::Executor::Gathering,
                "seed {seed}: gathering start"
            );
            if let Some(gathered) = &path.gathered {
                assert!(gathered.first < gathered.end, "seed {seed}: nonempty repeat range");
                assert!(
                    usize::try_from(gathered.end).unwrap() <= path.stops.len(),
                    "seed {seed}: range within the path"
                );
                assert!(
                    case.way.tasks.iter().any(|task| task.name == gathered.recipe),
                    "seed {seed}: gathered recipe exists"
                );
            }
            let goal_landing = case.parent.as_ref().unwrap_or(&case.base);
            let expected = [
                Some((b"goal branch".as_slice(), &case.held, Some(goal_landing.catch_up))),
                case.parent.as_ref().map(|change| (b"milestone branch".as_slice(), change, Some(case.base.catch_up))),
                Some((inputs.branch.as_ref(), &case.base, None)),
            ];
            let mut segments = path.stops.split_inclusive(|stop| stop.step == Step::Branch);
            for (bar, change, catch_up) in expected.into_iter().flatten() {
                let segment = segments.next().expect("one segment per branch");
                assert_eq!(segment.last().unwrap().words.as_ref(), bar, "seed {seed}: branch order");
                assert_policies(seed, segment, change, &inputs);
                let expected_catch_up = match catch_up {
                    Some(CatchUp::AfterEachLanding) => Some((Actor::Code, Opens::Nothing, false)),
                    Some(CatchUp::WhenNeeded) => Some((Actor::Code, Opens::Nothing, true)),
                    None => None,
                };
                let catches: Box<[_]> = segment
                    .iter()
                    .filter(|stop| stop.step == Step::CatchUp)
                    .map(|stop| (stop.actor.clone(), stop.opens.clone(), stop.needed))
                    .collect();
                assert_eq!(catches.as_ref(), expected_catch_up.as_slice(), "seed {seed}: catch-up on {bar:?}");
            }
            assert_eq!(segments.next(), None, "seed {seed}: no extra segment");
        }
    }
}

fn assert_policies(seed: u64, segment: &[Stop], change: &WayChange, inputs: &Inputs) {
    for gate in &change.gates {
        // The generator's gates use project charters, so none shares a floor gate.
        if !gate.advisory {
            assert!(
                segment.iter().any(|stop| stop.step == Step::Review && stop.opens == Opens::Recipe(gate.name.clone())),
                "seed {seed}: blocking gate {:?}, {:?}",
                gate.name,
                change.into
            );
        }
    }
    for approval in change.landing.approvals.iter().chain(change.rules.iter().flat_map(|rule| &rule.approvals)) {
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
    let repository = inputs.repository.as_mut().unwrap();
    repository.ci = rng.chance(500);
    if inputs.by == LandingWay::Turn {
        repository.gates = Box::new([name(b"unit")]);
    }
    // One tier per fixture leaves room for the segments' gate and sign-off stops.
    repository.tiers = Box::new([Tier {
        name: name(b"focused"),
        follows: if rng.chance(500) { Follows::Goals } else { Follows::Landing },
        description: Box::default(),
    }]);
    inputs
}
