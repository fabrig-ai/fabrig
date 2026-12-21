//! The result kind chooses the pull or branch route when a recipe is admitted.
use crate::change_plan::recipe_change_result_kind;
use jig_domain_core_vocabulary::tasks;
use skein_lib::{Env, Queue, Time, Wall};
use temper_engine_domain_forge as forge;
use temper_engine_forge_world::{LIMITS, REPO};

const PROJECT: u32 = 1;
const GOAL: &[u8] = b"temper/1/g1";
const MAIN: &[u8] = b"main";
const PULL: u16 = 1;
const BRANCH: u16 = 2;

fn recipe() -> tasks::Recipe {
    tasks::Recipe {
        name: b"change".as_slice().into(),
        template: tasks::RecipeTemplate {
            executor: tasks::RecipeExecutor::Procedure { connector: 1, code: crate::CHANGE_CODE },
            contract: tasks::Contract::Change { connector: 1, kind: PULL, words: 256, choices: Box::new([]) },
            shallower: 0,
            budget: tasks::TemplateBudget::Amount(1),
            deadline: tasks::TemplateDeadline::None,
            tracked: None,
            flags: tasks::Flags::PLAIN,
            label: 0,
            grace: None,
            llm: None,
            resources: Box::new([]),
            wake: None,
        },
        delegates: Box::new([]),
        gathers: None,
        kinds: Box::new([]),
        parameters: Box::new([]),
    }
}

fn forge() -> forge::Domain {
    let config = forge::Config { namespace: b"test".as_slice().into(), writers: Box::new([]), push: None };
    let mut forge = forge::Domain::new(&LIMITS, 1, config, &[], &[], false).expect("bounded forge");
    let repository = forge::Repository {
        project: PROJECT,
        contexts: Box::new([]),
        home: true,
        provider: REPO,
        host: b"forge.example".as_slice().into(),
        owner: b"org".as_slice().into(),
        name: b"repo".as_slice().into(),
        prefix: b"temper/".as_slice().into(),
        role: forge::Role::Owned,
        ci: true,
        checks: Box::new([]),
        kinds: forge::Kinds {
            read: true,
            push: true,
            open: true,
            land: true,
            review: true,
            status: true,
            comment: true,
            issue: true,
            branch: true,
        },
        protection: forge::Protection::Absent,
        settings: skein_forge::api::Settings { default_branch: MAIN.into(), merge: true, squash: true, rebase: false },
        landing: MAIN.into(),
        workflows: Box::new([]),
        refusals: Box::new([]),
    };
    let env = Env { limits: LIMITS, now: Time::ZERO, wall: Wall::EPOCH };
    forge.restore_begin(env.wall);
    forge::step(
        &mut forge,
        &env,
        forge::Event::Restore { record: forge::Stored::Repository(repository) },
        &mut Queue::uncapped(),
    );
    forge
}

#[test]
fn a_recipe_selects_its_landing_route_at_admission() {
    struct Case {
        name: &'static str,
        kinds: &'static [u16],
        base: &'static [u8],
        way: Option<&'static [u8]>,
        kind: u16,
    }

    const WAY: &[u8] = b"into = 'base'\nquestions = 'none'\ngates = []\nrules = []\n\
        [landing]\nci = false\nup_to_date = false\napprovals = []\n";
    const CI: &[u8] = b"into = 'base'\nquestions = 'none'\ngates = []\nrules = []\n\
        [landing]\nci = true\nup_to_date = false\napprovals = []\n";
    const PATH_FRESHNESS: &[u8] = b"into = 'base'\nquestions = 'none'\ngates = []\n\
        [landing]\nci = false\nup_to_date = false\napprovals = []\n\
        [[rules]]\npatterns = ['docs/**']\nci = false\nup_to_date = true\napprovals = []\ngates = []\n";
    for way in [WAY, CI, PATH_FRESHNESS] {
        assert!(temper_protocol_ways::read_change(way).is_ok(), "valid way fixture");
    }

    let forge = forge();
    let direct = Case {
        name: "goal branch permits direct landing",
        kinds: &[PULL, BRANCH],
        base: GOAL,
        way: None,
        kind: BRANCH,
    };
    let cases = [
        Case { name: "legacy recipe stays on the pull route", kinds: &[], kind: PULL, ..direct },
        Case { name: "pull-only recipe stays on the pull route", kinds: &[PULL], kind: PULL, ..direct },
        Case { name: "main requires a pull", base: MAIN, kind: PULL, ..direct },
        Case { name: "way needs neither CI nor freshness", way: Some(WAY), ..direct },
        Case { name: "way needs CI", way: Some(CI), kind: PULL, ..direct },
        Case { name: "a path may need freshness", way: Some(PATH_FRESHNESS), kind: PULL, ..direct },
        Case { name: "unreadable way stays on the pull route", way: Some(b"not a way"), kind: PULL, ..direct },
        direct,
    ];
    let mut recipe = recipe();
    for case in cases {
        recipe.kinds = case.kinds.into();
        let [repository, base] = forge::routing::change_parameters(1, REPO, case.base.into());
        let parameters: Box<[_]> = if let Some(way) = case.way {
            Box::new([repository, base, tasks::Parameter::Bytes { name: forge::WAY_CHANGE, value: way.into() }])
        } else {
            Box::new([repository, base])
        };
        let spec = tasks::Spec { job: None, asks: false, words: Box::new([]), parameters, inputs: Box::new([]) };
        assert_eq!(recipe_change_result_kind(&forge, PROJECT, &spec, &recipe), Some(case.kind), "{}", case.name);
    }
}
