//! Choice of models at a creation (temper/docs/design/domain/ways/README.md, 3).
#![cfg(test)]
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "ordinary tests build and inspect named choices"
)]

use jig_domain_core_vocabulary::{Charter, Model, Speed};
use jig_domain_tasks::{CharterModels, DeclaredSpeed, Domain, Kept, LlmChoice, LlmLater, ModelEffort, Models};
use skein_lib::Name;
use temper_engine_domain_ways::work::models::recipe_choice;
use temper_protocol_temper_dir::{WayLlm, read_llm};

const CHARTER: u32 = 1;
const FIRST: u8 = 0;
const ALT: u8 = 2;
const OTHER: u8 = 3;
const HIGH: Option<u8> = Some(1);
const LOW: Option<u8> = Some(0);
const BOTH: Models = Models::Named(0b0101);
const ONLY_FIRST: Models = Models::Named(0b0001);
const ONLY_ALT: Models = Models::Named(0b0100);

struct Fixture {
    tasks: Domain,
    catalogue: [Model; 4],
    charter: Charter,
}

impl Fixture {
    fn new(resumes: bool, primary: u8, extra: Option<u8>) -> Self {
        Self::with_catalogue(catalogue(), resumes, primary, extra)
    }

    fn with_catalogue(catalogue: [Model; 4], resumes: bool, primary: u8, extra: Option<u8>) -> Self {
        let configured: Box<[_]> = [Some(primary), extra].into_iter().flatten().collect();
        let mut charter = jig_test_profile::config(1).core.defaults.charters[0].clone();
        charter.name = Some(b"builder".as_slice().into());
        charter.policy.resume = resumes;
        charter.policy.model = catalogue[usize::from(primary)].clone();
        if primary == FIRST {
            charter.policy.model.effort = Some(b"high".as_slice().into());
        }
        charter.policy.alternatives = extra.into_iter().map(|i| catalogue[usize::from(i)].clone()).collect();
        let version = CharterModels {
            number: CHARTER,
            revision: 2,
            resumes,
            speeds: configured
                .iter()
                .flat_map(|i| {
                    catalogue[usize::from(*i)]
                        .speeds
                        .iter()
                        .map(|speed| DeclaredSpeed { model: *i, name: Name::from_checked(&speed.name).unwrap() })
                })
                .collect(),
            models: Some(configured),
        };
        let limits = jig_test_profile::limits();
        let kept = Kept { revisions: limits.core.settings.revisions, versions: limits.core.settings.versions };
        let tasks = Domain::new(
            &limits.core.tasks,
            kept,
            1,
            2,
            Box::new([version]),
            Box::new(catalogue.each_ref().map(|model| u8::try_from(model.efforts.len()).unwrap())),
        );
        Self { tasks, catalogue, charter }
    }

    fn choice(&self, source: &str, models: Models) -> (Option<LlmChoice>, Vec<String>) {
        let named = read_llm(source.as_bytes()).unwrap();
        let (kept, ignored) = recipe_choice(&self.tasks, &self.catalogue, &self.charter, models, &named);
        if let Some(choice) = &kept {
            assert_eq!(self.tasks.check_llm(CHARTER, models, choice), Ok(()));
        }
        (kept, ignored.into_iter().map(|words| String::from_utf8(words.into_vec()).unwrap()).collect())
    }
}

fn catalogue() -> [Model; 4] {
    let mut first = jig_test_profile::scripted_model();
    first.name = b"first".as_slice().into();
    let mut alt = first.clone();
    alt.name = b"alt".as_slice().into();
    alt.effort = Some(b"high".as_slice().into());
    alt.speeds = Box::new([Speed {
        name: b"fast".as_slice().into(),
        also: Box::new([b"swift".as_slice().into()]),
        input_price: 2,
        cached_price: 2,
        cache_write_price: None,
        output_price: 2,
    }]);
    let mut other = first.clone();
    other.name = b"other".as_slice().into();
    other.efforts = Box::new([]);
    [first, Model::hole(), alt, other]
}

fn pick(model: u8, effort: Option<u8>, speed: Option<&[u8]>) -> ModelEffort {
    ModelEffort { model, effort, speed: speed.map(|s| Name::from_checked(s).unwrap()) }
}

fn main_choice(main: ModelEffort) -> LlmChoice {
    LlmChoice { account: None, main, subagents: Box::new([]), later: None }
}

#[test]
fn choice_keeps_main_and_sub_agents_by_catalogue_index_and_later_by_its_own_names() {
    let fixture = Fixture::new(false, FIRST, Some(ALT));
    let (kept, ignored) = fixture.choice("model = 'alt'\neffort = 'low'\nspeed = 'fast'\nsub_agents = [{model = 'first', effort = 'low', speed = 'standard'}]\n[later]\nmodel = 'first'\nsub_agents = [{model = 'alt', speed = 'standard'}]\n", BOTH);
    assert!(ignored.is_empty(), "every named part is available");
    assert_eq!(
        kept,
        Some(LlmChoice {
            account: None,
            main: pick(ALT, LOW, Some(b"fast")),
            subagents: Box::new([pick(FIRST, LOW, Some(b"standard"))]),
            later: Some(LlmLater {
                main: pick(FIRST, HIGH, None),
                subagents: Box::new([pick(ALT, HIGH, Some(b"standard"))])
            }),
        })
    );
}

#[test]
fn choice_drops_just_the_unavailable_parts_in_recipe_order() {
    let fixture = Fixture::new(false, FIRST, Some(ALT));
    let first = pick(FIRST, HIGH, None);
    let alt = pick(ALT, HIGH, None);
    for (source, models, expected, words) in [
        (
            "model = 'unknown'\neffort = 'low'",
            Models::All,
            None,
            &["model unknown: the deployment holds no such model"][..],
        ),
        ("model = 'other'", Models::All, None, &["model other: charter builder's settings offer no such model"]),
        ("model = 'alt'", ONLY_FIRST, None, &["model alt: the authority allows no such model"]),
        ("model = 'alt'", Models::All, Some(main_choice(alt)), &[]),
        ("effort = 'low'", Models::All, Some(main_choice(pick(FIRST, LOW, None))), &[]),
        ("effort = 'low'", ONLY_ALT, None, &[]),
        (
            "model = 'alt'\neffort = 'no'\nspeed = 'swift'",
            BOTH,
            Some(main_choice(alt)),
            &["effort no: model alt declares no such effort", "speed swift: model alt declares no such speed"],
        ),
        (
            "model = 'first'\nsub_agents = [{model = 'unknown'}]\n[later]\nmodel = 'other'",
            Models::All,
            Some(main_choice(first)),
            &[
                "sub-agent model unknown: the deployment holds no such model",
                "later model other: charter builder's settings offer no such model",
            ],
        ),
        (
            "model = 'unknown'\nsub_agents = [{model = 'alt'}]",
            BOTH,
            Some(LlmChoice { subagents: Box::new([alt]), ..main_choice(first) }),
            &["model unknown: the deployment holds no such model"],
        ),
        (
            "model = 'unknown'\nsub_agents = [{model = 'alt'}]",
            ONLY_ALT,
            None,
            &["model unknown: the deployment holds no such model"],
        ),
        (
            "sub_agents = [{model = 'alt'}]",
            BOTH,
            Some(LlmChoice { subagents: Box::new([alt]), ..main_choice(first) }),
            &[],
        ),
        (
            "[later]\nmodel = 'alt'",
            BOTH,
            Some(LlmChoice { later: Some(LlmLater { main: alt, subagents: Box::new([]) }), ..main_choice(first) }),
            &[],
        ),
        ("[later]\nmodel = 'alt'", ONLY_ALT, None, &[]),
        (
            "model = 'first'\nsub_agents = [{model = 'alt', effort = 'none', speed = 'warp'}]\n[later]\nmodel = 'unknown'\nsub_agents = [{model = 'alt', speed = 'swift'}, {model = 'other'}]",
            BOTH,
            Some(LlmChoice {
                subagents: Box::new([alt]),
                later: Some(LlmLater { main: first, subagents: Box::new([alt]) }),
                ..main_choice(first)
            }),
            &[
                "sub-agent effort none: model alt declares no such effort",
                "sub-agent speed warp: model alt declares no such speed",
                "later model unknown: the deployment holds no such model",
                "later sub-agent speed swift: model alt declares no such speed",
                "later sub-agent model other: charter builder's settings offer no such model",
            ],
        ),
    ] {
        let (kept, ignored) = fixture.choice(source, models);
        assert_eq!(kept, expected, "{source}, {models:?}");
        assert_eq!(ignored, words, "{source}, {models:?}");
    }
}

#[test]
fn resuming_charter_drops_later_whole() {
    let fixture = Fixture::new(true, FIRST, Some(ALT));
    let (kept, ignored) =
        fixture.choice("model = 'first'\n[later]\nmodel = 'unknown'\nsub_agents = [{model = 'other'}]\n", Models::All);
    assert_eq!(kept, Some(main_choice(pick(FIRST, HIGH, None))));
    assert_eq!(ignored, ["later: charter builder resumes, so its runs take one choice"]);
}

mod fuzzy {
    use super::*;
    use skein_lib::Rng;
    use temper_protocol_temper_dir::WayModel;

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
            sub_agents: NAMES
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
                .collect(),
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
            let (kept, _) = recipe_choice(&fixture.tasks, &fixture.catalogue, &fixture.charter, models, &named);
            if let Some(kept) = &kept {
                assert_eq!(fixture.tasks.check_llm(CHARTER, models, kept), Ok(()), "seed {seed}");
                some = true;
            } else {
                none = true;
            }
        }
        assert!(some && none, "seeds cover both keeping and dropping a choice");
    }
}
