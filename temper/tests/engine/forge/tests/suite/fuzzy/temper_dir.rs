//! Blame at a prepared turn, on skein's fake forge (domain/forge/temper-dir.md, 7).
use core::convert::Infallible;
use skein_fake_forge_domain::api as raw;
use skein_forge::api::{Commit, Op, Read};
use skein_lib::Rng;
use skein_world::sweep::cases;
use temper_engine_domain_forge as top;
use temper_engine_domain_forge_change as change;
use temper_engine_domain_forge_landing as landing;
use temper_engine_forge_world::{World, changes, landings, translate};

const MAIN: &[u8] = b"main";
const METHOD: &[u8] = b".temper/ways/x.toml";
const GOOD: &[u8] = b"headline = 'A way'\nstart = 'ask'\n[tasks.ask]\nexecutor = 'person'\n";
const BAD: &[u8] = b"format = 99\n";
const TOP: &[u8] = b"temper/1/l61";

fn fork(world: &mut World, branch: &[u8], commit: u64) {
    world.external(raw::Op::Git(raw::Git::Create { branch: branch.into(), commit }), 2);
}

fn prepared(seed: u64) -> (World, Commit, Vec<usize>, Option<usize>, bool) {
    let mut rng = Rng::new(seed);
    let mut world = World::batch_turn(seed, None);
    world.adopt();
    assert!(world.project_landing(landings::PROJECT, change::Way::Turn, Box::new([])));
    let count = 1 + rng.below(u64::from(world.domain().inspection_limits().landing_members));
    let base_faults = rng.below(2) == 0;
    world.push_file(MAIN, METHOD, if base_faults { BAD } else { GOOD });
    let base = world.branch(MAIN);
    let base_commit = translate::commit(base);
    let mut members = Vec::new();
    let mut suspects = Vec::new();
    let mut first_fault = None;
    let mut tip = base;
    for index in 0..count {
        let change = landings::CHANGE + index;
        let own = format!("temper/c{change}");
        let prefix = if index + 1 == count { TOP.to_vec() } else { format!("temper/1/l61-{}", index + 1).into_bytes() };
        let touches = rng.below(2) == 0;
        let adds_fault = rng.below(2) == 0;
        let path = if touches { format!(".temper/ways/u{index}.toml") } else { format!("src/u{index}") };
        fork(&mut world, own.as_bytes(), base);
        world.push_file(own.as_bytes(), path.as_bytes(), GOOD);
        let head = translate::commit(world.branch(own.as_bytes()));
        let pull = world.open_pull(own.as_bytes(), MAIN);
        let mut row = changes::change_row();
        row.task = change;
        row.branch = own.into_bytes().into_boxed_slice();
        row.pull = Some(pull);
        row.change.task = change;
        row.change.way = change::Way::Turn;
        row.change.state = change::State::Ready { head, ready_since: world.wall() };
        row.change.last_head = Some(head);
        world.event(top::Event::Change { row });
        fork(&mut world, &prefix, tip);
        world.push_file(&prefix, path.as_bytes(), GOOD);
        if touches {
            if adds_fault {
                world.push_file(&prefix, METHOD, BAD);
                first_fault.get_or_insert(members.len());
            }
            suspects.push(members.len());
        }
        tip = world.branch(&prefix);
        let mut member = landings::landing_row(world.change(change)).landing.members[0].clone();
        member.round = Some(1);
        member.unit = u16::try_from(index).expect("admitted member position");
        member.branch = prefix.into_boxed_slice();
        member.base = Some(base_commit);
        member.head = Some(head);
        member.candidate = Some(translate::commit(tip));
        member.combined = Some(landing::Combine::Merge);
        member.gates = Box::new([]);
        members.push(member);
    }
    let mut row = landings::landing_row(world.change(landings::CHANGE));
    row.landing.preparation = 1;
    row.landing.phase = landing::Phase::Turn { at: world.wall() };
    row.landing.round.pull = Some(world.open_pull(TOP, MAIN));
    row.landing.round.combined = Some(landing::Combine::Merge);
    row.landing.members = members.into_boxed_slice();
    landings::register(&mut world, row);
    (world, base_commit, suspects, first_fault, base_faults)
}

fn check(seed: u64) {
    let (mut world, base, suspects, first_fault, base_faults) = prepared(seed);
    world.take_calls();
    let decision = landings::step_landing_raw(&mut world, landings::LANDING, 10_000);
    let top = translate::commit(world.branch(TOP));
    let calls = world.take_calls();
    let row = &world.landing(landings::LANDING).landing;
    // Members' own heads are listed to decide coverage, not to search the stacked prefixes.
    let roots: Vec<_> = calls
        .iter()
        .filter_map(|op| match op {
            Op::Read(Read::File { head, path, .. })
                if path.as_ref() == b".temper" && !row.members.iter().any(|member| member.head == Some(*head)) =>
            {
                Some(*head)
            }
            _ => None,
        })
        .collect();
    let probes = roots.iter().filter(|commit| **commit != base && **commit != top).count();
    let bound = usize::BITS - suspects.len().saturating_sub(1).leading_zeros();
    assert!(
        probes <= usize::try_from(bound).expect("bit count fits"),
        "seed {seed}: {probes} probes for {} suspects",
        suspects.len()
    );
    let states: Vec<_> = row.members.iter().map(|m| &world.change(m.change).change.state).collect();
    if base_faults && !suspects.is_empty() {
        assert!(matches!(decision, landing::Decision::Leave { why: landing::Leave::Held, .. }), "seed {seed}");
        assert_eq!(roots, [base, top], "seed {seed}: inherited faults need no prefix probe");
        let judged: Vec<_> = calls
            .iter()
            .filter_map(|op| match op {
                Op::Read(Read::File { head, path, .. }) if path.as_ref() == METHOD => Some(*head),
                _ => None,
            })
            .collect();
        assert_eq!(judged, [top, base], "seed {seed}: the base's listing precedes its judgement");
        for (index, state) in states.iter().enumerate() {
            assert_eq!(matches!(state, change::State::Held { .. }), suspects.contains(&index), "seed {seed}");
        }
    } else if let Some(index) = first_fault {
        let rank = suspects.iter().position(|&suspect| suspect == index).expect("the red unit touched .temper/");
        let red = if rank + 1 == suspects.len() { top } else { row.members[index].candidate.expect("red prefix") };
        let green = if rank == 0 { base } else { row.members[suspects[rank - 1]].candidate.expect("green prefix") };
        assert_eq!(
            decision,
            landing::Decision::Leave {
                member: u16::try_from(index).expect("admitted member position"),
                why: landing::Leave::TemperDir { red, green },
            },
            "seed {seed}: repair only the red/green boundary"
        );
    } else {
        assert!(matches!(decision, landing::Decision::Merge { .. }), "seed {seed}: {decision:?}");
    }
    for (index, state) in states.iter().enumerate() {
        assert_eq!(
            matches!(state, change::State::Repairing { why: change::Repair::TemperDir { .. }, .. }),
            !base_faults && first_fault == Some(index),
            "seed {seed}: member {index} repair"
        );
    }
}

#[test]
fn seeded_temper_dir_blame_finds_a_transition_with_logarithmically_many_reads() {
    let test = skein_world::this_test!("seeded_temper_dir_blame_finds_a_transition_with_logarithmically_many_reads");
    cases(test, 1..65, |seed| {
        check(seed);
        Ok::<(), Infallible>(())
    })
    .unwrap_or_else(|case| panic!("{case}"));
}
