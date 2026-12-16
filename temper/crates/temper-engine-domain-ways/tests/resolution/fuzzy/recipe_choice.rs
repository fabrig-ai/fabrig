use crate::recipe_choice::{ALT, CHARTER, FIRST, Fixture, OTHER, catalogue};
use jig_domain_tasks::Models;
use skein_lib::Rng;
use temper_engine_domain_ways::work::models::recipe_choice;
use temper_protocol_temper_dir::{WayLlm, WayModel};

const SEEDS: u64 = 128;
const NAMES: &[&[u8]] = &[b"first", b"alt", b"other", b"missing"];
const EFFORTS: &[&[u8]] = &[b"low", b"high", b"undeclared"];
const SPEEDS: &[&[u8]] = &[b"standard", b"fast", b"swift", b"warp"];

fn option(rng: &mut Rng, names: &[&[u8]]) -> Option<Box<[u8]>> {
    let at = usize::try_from(rng.below(u64::try_from(names.len().saturating_add(1)).unwrap())).unwrap();
    names.get(at).map(|name| Box::from(*name))
}

fn choice(rng: &mut Rng) -> WayLlm {
    WayLlm {
        model: option(rng, NAMES),
        effort: option(rng, EFFORTS),
        speed: option(rng, SPEEDS),
        sub_agents: rng.chance(750).then(|| {
            NAMES
                .iter()
                .filter_map(|name| {
                    if rng.chance(500) {
                        Some(WayModel {
                            model: (*name).into(),
                            effort: option(rng, EFFORTS),
                            speed: option(rng, SPEEDS),
                        })
                    } else {
                        None
                    }
                })
                .collect()
        }),
        later: None,
    }
}

#[test]
fn kept_parts_pass_the_tasks_check_for_every_seed() {
    let mut some = false;
    let mut none = false;
    for seed in 0..SEEDS {
        let mut rng = Rng::new(seed);
        let primary = [FIRST, ALT, OTHER][usize::try_from(rng.below(3)).unwrap()];
        let extra = [FIRST, ALT, OTHER].into_iter().find(|i| *i != primary && rng.chance(500));
        let mut catalogue = catalogue();
        if rng.chance(500) {
            catalogue[usize::from(ALT)].efforts.reverse();
        }
        if rng.chance(500) {
            catalogue.swap(usize::from(FIRST), usize::from(ALT));
        }
        let fixture = Fixture::with_catalogue(catalogue, rng.chance(500), primary, extra);
        let models = if rng.chance(500) { Models::All } else { Models::Named(rng.below(16)) };
        let mut named = choice(&mut rng);
        named.later = rng.chance(500).then(|| Box::new(choice(&mut rng)));
        let (kept, _) =
            recipe_choice(&fixture.catalogue, fixture.charters.view().get(CHARTER).unwrap(), models, &named);
        if let Some(kept) = &kept {
            assert_eq!(fixture.tasks.check_llm(CHARTER, Models::All, kept), Ok(()), "seed {seed}");
            for group in kept.groups().into_iter().flatten() {
                for named in group.selections() {
                    assert_ne!(models.bits() & (1_u64 << named.model), 0, "seed {seed}: {named:?}");
                }
            }
            // Jig can still refuse a choice whose left main has no model in its phase within authority.
            assert_eq!(
                fixture.tasks.check_llm(CHARTER, models, kept),
                fixture.tasks.check_left_main(CHARTER, 2, models, Some(kept)),
                "seed {seed}",
            );
            some = true;
        } else {
            none = true;
        }
    }
    assert!(some && none, "seeds cover both keeping and dropping a choice");
}
