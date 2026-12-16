//! Way rules follow their patterns; stored settings rules follow their branch (change/gates.md, 2).
use skein_lib::Rng;
use skein_world::sweep::cases;
use std::convert::Infallible;
use temper_engine_domain_forge::{
    self as forge,
    change_way::{ChangeWay, WayPathRule, WayRequirements},
    settings::LandingRule,
};
use temper_engine_forge_world::{REPO, World};
use temper_protocol_reaches::{PathSet, matches};

fn word(rng: &mut Rng, pattern: bool) -> Box<[u8]> {
    let mut bytes = Vec::new();
    for part in 0..rng.between(1, 3) {
        if part != 0 {
            bytes.push(b'/');
        }
        if pattern && rng.below(4) == 0 {
            bytes.extend_from_slice(b"**");
        } else {
            for _ in 0..rng.between(1, 3) {
                bytes.push(if pattern && rng.below(4) == 0 {
                    b'*'
                } else if rng.below(2) == 0 {
                    b'a'
                } else {
                    b'b'
                });
            }
        }
    }
    // Adjacent stars within a segment are not patterns; ** names a whole segment.
    if pattern && !temper_protocol_reaches::well_formed(&bytes) {
        return b"a*".as_slice().into();
    }
    bytes.into_boxed_slice()
}

#[test]
fn path_rules_agree_with_the_independent_pattern_statement() {
    let mut world = World::new(0);
    world.adopt();
    let Some(forge::Stored::Repository(repository)) = world.stored().get(&forge::Key::Repository(REPO)) else {
        panic!("adopted fixture")
    };
    cases(skein_world::this_test!("path_rules_agree_with_the_independent_pattern_statement"), 0..64, |seed| {
        let mut rng = Rng::new(seed);
        for _ in 0..64 {
            let mut sets = Vec::new();
            for number in 1..=6 {
                if rng.below(2) == 0 {
                    let patterns = (0..rng.between(1, 6)).map(|_| word(&mut rng, true)).collect();
                    sets.push(PathSet { number, name: b"set".as_slice().into(), patterns });
                }
            }
            let paths: Box<[_]> = (0..rng.below(7)).map(|_| word(&mut rng, false)).collect();
            let named: Box<[_]> = (1..=6).filter(|_| rng.below(2) == 0).collect();
            let whole = rng.below(2) != 0;
            let rule = LandingRule {
                sets: named,
                pattern: forge::GatePattern {
                    segments: Box::new([b"branch".as_slice().into()]),
                    last: forge::GateLast::Exact(b"main".as_slice().into()),
                },
                enforce: true,
                ci: true,
                up_to_date: true,
                pull_request: true,
                gates: Box::new([]),
                approvals: Box::new([]),
            };
            for set in sets {
                let expected = set.patterns.iter().any(|pattern| paths.iter().any(|path| matches(pattern, path)));
                let landing = WayRequirements { ci: true, up_to_date: true, approvals: Box::default() };
                let way = ChangeWay {
                    producer: None,
                    producer_recipe: None,
                    producer_doing: None,
                    way: None,
                    priority: None,
                    share: None,
                    landing: landing.clone(),
                    gates: Box::default(),
                    rules: Box::new([WayPathRule {
                        patterns: set.patterns,
                        gates: Box::default(),
                        unless_only: false,
                        landing,
                    }]),
                };
                let mut touched = forge::touched(true);
                way.touch(&paths, &mut touched);
                assert_eq!(touched.covers_way_rule(0), expected, "seed {seed}: {way:?}, {paths:?}");
            }
            for (branch, expected) in [(b"main".as_slice(), true), (b"other".as_slice(), false)] {
                assert_eq!(
                    forge::covers(&rule, repository, branch, forge::touched(whole)),
                    expected,
                    "seed {seed}: {rule:?}, {branch:?}, whole {whole}"
                );
            }
        }
        Ok::<(), Infallible>(())
    })
    .unwrap_or_else(|case| panic!("{case}"));
}
