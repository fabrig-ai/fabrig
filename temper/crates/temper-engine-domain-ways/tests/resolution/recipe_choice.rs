//! Choice of models at a creation.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "ordinary tests build and inspect named choices"
)]

use jig_domain_contract::settings::CharterLater;
use jig_domain_core_vocabulary::{Model, Speed};
use jig_domain_tasks::{
    CatalogueModel, CharterModels, DeclaredSpeed, Domain, EffortLevels, Kept, LlmChoice, LlmLater, ModelEffort, Models,
};
use skein_lib::Name;
use temper_engine_domain_ways::work::change::{Policy, read_for_models};
use temper_engine_domain_ways::work::models::{Offers, recipe_choice};
use temper_protocol_temper_dir::read_llm;

pub(super) const CHARTER: u32 = 1;
pub(super) const FIRST: u8 = 0;
pub(super) const ALT: u8 = 2;
pub(super) const OTHER: u8 = 3;
const HIGH: Option<u8> = Some(1);
const LOW: Option<u8> = Some(0);
const BOTH: Models = Models::Named(0b0101);
const ONLY_FIRST: Models = Models::Named(0b0001);
const ONLY_ALT: Models = Models::Named(0b0100);

pub(super) struct Fixture {
    pub(super) tasks: Domain,
    pub(super) catalogue: [Model; 4],
    pub(super) charters: Offers,
}

impl Fixture {
    fn new(resumes: bool, primary: u8, extra: Option<u8>) -> Self {
        Self::with_phases(catalogue(), resumes, primary, extra, None)
    }

    pub(super) fn with_catalogue(catalogue: [Model; 4], resumes: bool, primary: u8, extra: Option<u8>) -> Self {
        Self::with_phases(catalogue, resumes, primary, extra, None)
    }

    fn with_phases(catalogue: [Model; 4], resumes: bool, primary: u8, extra: Option<u8>, later: Option<u8>) -> Self {
        let configured: Box<[_]> = [Some(primary), extra].into_iter().flatten().collect();
        let mut charter = jig_test_profile::config(1).core.defaults.charters[0].clone();
        charter.name = Some(b"builder".as_slice().into());
        charter.policy.resume = resumes;
        charter.policy.model = catalogue[usize::from(primary)].clone();
        if primary == FIRST {
            charter.policy.model.effort = Some(b"high".as_slice().into());
        }
        charter.policy.alternatives = extra.into_iter().map(|i| catalogue[usize::from(i)].clone()).collect();
        charter.policy.later = later.map(|i| {
            Box::new(CharterLater {
                model: catalogue[usize::from(i)].clone(),
                alternatives: Box::default(),
                subagents: None,
            })
        });
        let extra_models: Box<[_]> = later.filter(|i| !configured.contains(i)).into_iter().collect();
        let levels = |model: &Model| EffortLevels::new(&model.efforts);
        let version = CharterModels {
            number: CHARTER,
            revision: 2,
            resumes,
            efforts: configured.iter().chain(&extra_models).map(|&i| levels(&catalogue[usize::from(i)])).collect(),
            speeds: configured
                .iter()
                .chain(&extra_models)
                .flat_map(|i| {
                    catalogue[usize::from(*i)]
                        .speeds
                        .iter()
                        .map(|speed| DeclaredSpeed { model: *i, name: Name::from_checked(&speed.name).unwrap() })
                })
                .collect(),
            models: Some(configured),
            later: later.map(|i| Box::from([i].as_slice())),
            extra: extra_models,
        };
        let limits = jig_test_profile::limits();
        let kept = Kept { revisions: limits.engine.settings.revisions, versions: limits.engine.settings.versions };
        let tasks = Domain::new(
            &limits.engine.tasks,
            kept,
            1,
            2,
            Box::new([version]),
            Box::new(
                catalogue.each_ref().map(|model| CatalogueModel { name: model.name.clone(), efforts: levels(model) }),
            ),
        );
        let mut charters = Offers::new();
        charters.push(&charter);
        Self { tasks, catalogue, charters }
    }

    fn choice(&self, source: &str, models: Models) -> (Option<LlmChoice>, Vec<String>) {
        let named = read_llm(source.as_bytes()).unwrap();
        let (kept, ignored) =
            recipe_choice(&self.catalogue, self.charters.view().get(CHARTER).unwrap(), models, &named);
        if let Some(choice) = &kept {
            assert_eq!(self.tasks.check_llm(CHARTER, models, choice), Ok(()));
        }
        (kept, ignored.into_iter().map(|words| String::from_utf8(words.into_vec()).unwrap()).collect())
    }
}

pub(super) fn catalogue() -> [Model; 4] {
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
    LlmChoice { account: None, main: Some(main), subagents: None, later: None }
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
            main: Some(pick(ALT, LOW, Some(b"fast"))),
            subagents: Some(Box::new([pick(FIRST, LOW, Some(b"standard"))])),
            later: Some(LlmLater {
                main: Some(pick(FIRST, HIGH, None)),
                subagents: Some(Box::new([pick(ALT, HIGH, Some(b"standard"))]))
            }),
        })
    );
}

#[test]
fn choice_drops_just_the_unavailable_parts_in_recipe_order() {
    let fixture = Fixture::new(false, FIRST, Some(ALT));
    let first = pick(FIRST, HIGH, None);
    let alt = pick(ALT, HIGH, None);
    let subs = LlmChoice { account: None, main: None, subagents: Some(Box::new([alt])), later: None };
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
            Some(subs.clone()),
            &["model unknown: the deployment holds no such model"],
        ),
        (
            "model = 'unknown'\nsub_agents = [{model = 'alt'}]",
            ONLY_ALT,
            Some(subs.clone()),
            &["model unknown: the deployment holds no such model"],
        ),
        ("sub_agents = [{model = 'alt'}]", BOTH, Some(subs.clone()), &[]),
        (
            "[later]\nmodel = 'alt'",
            BOTH,
            Some(LlmChoice {
                later: Some(LlmLater { main: Some(alt), subagents: None }),
                main: None,
                subagents: None,
                account: None,
            }),
            &[],
        ),
        (
            "[later]\nmodel = 'alt'",
            ONLY_ALT,
            Some(LlmChoice {
                account: None,
                main: None,
                subagents: None,
                later: Some(LlmLater { main: Some(alt), subagents: None }),
            }),
            &[],
        ),
        (
            "model = 'first'\nsub_agents = [{model = 'alt', effort = 'none', speed = 'warp'}]\n[later]\nmodel = 'unknown'\nsub_agents = [{model = 'alt', speed = 'swift'}, {model = 'other'}]",
            BOTH,
            Some(LlmChoice {
                subagents: Some(Box::new([alt])),
                later: Some(LlmLater { main: None, subagents: Some(Box::new([alt])) }),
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
fn empty_sub_agents_name_a_member_in_each_phase() {
    let fixture = Fixture::new(false, FIRST, Some(ALT));
    let first = pick(FIRST, HIGH, None);
    let (main_only, ignored) = fixture.choice("model = 'first'", BOTH);
    assert!(ignored.is_empty(), "{ignored:?}");
    let main_only = main_only.unwrap();
    assert_eq!(main_only, main_choice(first));
    for initial in [true, false] {
        assert_eq!(main_only.for_run(initial, false).main, Some(first));
        assert_eq!(main_only.for_run(initial, false).subagents, None);
    }

    let empty = LlmChoice { account: None, main: None, subagents: Some(Box::new([])), later: None };
    assert_eq!(fixture.choice("sub_agents = []", BOTH), (Some(empty), Vec::new()));
    let expected = LlmChoice { later: Some(LlmLater { main: None, subagents: Some(Box::new([])) }), ..main_only };
    assert_eq!(fixture.choice("model = 'first'\n[later]\nsub_agents = []", BOTH), (Some(expected), Vec::new()));
    assert_eq!(fixture.choice("[later]", BOTH), (None, Vec::new()));
}

#[test]
fn overrides_without_a_model_name_the_first_model_of_their_phase() {
    let fixture = Fixture::with_phases(catalogue(), false, FIRST, None, Some(ALT));
    let (kept, ignored) = fixture.choice("effort = 'low'\n[later]\nspeed = 'fast'", BOTH);
    assert!(ignored.is_empty(), "{ignored:?}");
    assert_eq!(
        kept,
        Some(LlmChoice {
            later: Some(LlmLater { main: Some(pick(ALT, HIGH, Some(b"fast"))), subagents: None }),
            ..main_choice(pick(FIRST, LOW, None))
        })
    );
    let fixture = Fixture::new(false, FIRST, Some(ALT));
    let (kept, ignored) = fixture.choice("[later]\neffort = 'low'", BOTH);
    assert!(ignored.is_empty(), "{ignored:?}");
    assert_eq!(
        kept,
        Some(LlmChoice {
            account: None,
            main: None,
            subagents: None,
            later: Some(LlmLater { main: Some(pick(FIRST, LOW, None)), subagents: None }),
        })
    );
}

#[test]
fn a_change_producer_with_only_sub_agents_gets_a_whole_choice() {
    let fixture = Fixture::new(false, FIRST, Some(ALT));
    let text = br"into = 'base'
questions = 'up'
rules = []
[producer]
charter = 'builder'
scope = 'deployment'
sub_agents = [{ model = 'alt' }]
[landing]
ci = false
up_to_date = false
approvals = []
[[gates]]
from = 'way'
name = 'review'
charter = 'builder'
scope = 'deployment'
model = 'alt'
";
    let policy = Policy {
        charters: fixture.charters.view(),
        reviewer: None,
        models: &fixture.catalogue,
        set: None,
        work: None,
        exit: None,
    };
    let change = read_for_models(policy, BOTH, None, text, None, CHARTER).unwrap();
    let producer = change.producing_llm.unwrap();
    assert!(producer.names_all_members());
    assert_eq!(
        producer,
        LlmChoice { subagents: Some(Box::new([pick(ALT, HIGH, None)])), ..main_choice(pick(FIRST, HIGH, None)) }
    );
    assert_eq!(
        change.way.gates[0].llm,
        Some(LlmChoice { subagents: Some(Box::new([])), ..main_choice(pick(ALT, HIGH, None)) })
    );
}

#[test]
fn a_changes_questions_setting_is_the_route_of_its_questions() {
    use temper_engine_domain_forge_change::Route;
    let fixture = Fixture::new(false, FIRST, None);
    for (questions, route) in [("up", Route::Up), ("none", Route::None)] {
        let text = format!(
            "into = 'base'\nquestions = '{questions}'\nrules = []\n[producer]\ncharter = 'builder'\nscope = 'deployment'\n\
             [landing]\nci = false\nup_to_date = false\napprovals = []\n\
             [[gates]]\nfrom = 'way'\nname = 'review'\ncharter = 'builder'\nscope = 'deployment'\n"
        );
        let policy = Policy {
            charters: fixture.charters.view(),
            reviewer: None,
            models: &fixture.catalogue,
            set: None,
            work: None,
            exit: None,
        };
        let change = read_for_models(policy, BOTH, None, text.as_bytes(), None, CHARTER).unwrap();
        assert_eq!(change.route, route, "questions = {questions}");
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

#[test]
fn a_goal_made_later_takes_the_models_its_recipe_recorded() {
    use super::{Room, recipe, resolve};
    use jig_domain_core_vocabulary::tasks::Models as Allowed;
    use temper_engine_domain_ways::WorkValues;
    use temper_engine_domain_ways::{
        Resolving,
        work::models::{recorded_models, start_recipe_choice},
    };
    use temper_protocol_temper_dir::read_way;

    let way = read_way(
        b"gather",
        br"headline = 'Bring the pieces together'
start = 'milestone'
[tasks.milestone]
executor = 'gathering'
gathers = 'goal'
[tasks.goal]
executor = { agent = 'implementer', model = 'alt', effort = 'high' }
tracked = true
delegates = { child = {} }
[tasks.child]
executor = { agent = 'implementer', model = 'alt', effort = 'low' }
",
    )
    .expect("the way reads");
    let room = Room::new();
    let input = Resolving {
        stock: false,
        charters: &[b"implementer".as_slice().into()],
        ..room.input(&way.name, &WorkValues::EMPTY)
    };
    let work = resolve(&input, &way).expect("the way resolves");
    let fixture = Fixture::with_catalogue(catalogue(), false, FIRST, Some(ALT));
    let charter = fixture.charters.view().get(CHARTER).expect("the charter");
    // The gathering's goal and a goal's delegate are made after the work started, from what the work recorded.
    for (made, expected) in [(&b"goal"[..], pick(ALT, HIGH, None)), (&b"child"[..], pick(ALT, LOW, None))] {
        let recorded = recorded_models(recipe(&work, made));
        let (kept, ignored) = start_recipe_choice(&fixture.catalogue, charter, Allowed::All, recorded, None);
        assert_eq!((kept, ignored.len()), (Some(main_choice(expected)), 0), "{}", String::from_utf8_lossy(made));
    }
    assert_eq!(recorded_models(recipe(&work, b"milestone")), None, "a gathering names no models");
}
