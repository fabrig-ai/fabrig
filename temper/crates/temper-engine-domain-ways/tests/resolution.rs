//! Work recipe resolution.
#![cfg(test)]
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "ordinary test code builds named fixtures and checks records"
)]

#[path = "resolution/derivation.rs"]
mod derivation;
#[path = "resolution/fuzzy.rs"]
mod fuzzy;
#[path = "resolution/landing.rs"]
mod landing;
#[path = "resolution/recipe_choice.rs"]
mod recipe_choice;
#[path = "resolution/tool_recipes.rs"]
mod tool_recipes;
#[path = "resolution/ways_preview.rs"]
mod ways_preview;

use jig_domain_contract::settings::Budgets;
use jig_domain_core_vocabulary::{GATHERING, RECURRING, settings::templates::Template};
use jig_domain_tasks::{
    Closer, Contract, EndedBy, Flags, Parameter, PersonAddress, RecipeCharter, RecipeExecutor, ResultsWake, Symbol,
    TemplateBudget, TemplateDeadline, WakePolicy, WakeRule, recipes::Edge,
};
use skein_lib::Duration;
use temper_engine_domain_forge_vocabulary::GOAL_BRANCH_SYMBOL;
use temper_engine_domain_ways::{
    RECIPE_CHANGE, RECIPE_DOING, RECIPE_LLM, Resolved, Resolving, Unresolved, WORK_CLASSES, WORK_LANDING, WorkDeadline,
    WorkValues, loosens, resolve,
};
use temper_protocol_reaches::{Class, Classes, Kind, Subject};
use temper_protocol_temper_dir::{
    Approval, CatchUp, CharterScope, Freshness, GateCharter, GateFrom, Into, Name, Questions, ResolvedLanding, Way,
    WayChange, WayGate, read_change, read_classes, read_doing, read_llm, read_way, read_ways_toml, stock_ways,
    write_classes, write_llm,
};

use temper_protocol_ways::{Combine, Share, read_grant};

const FORGE: u16 = 27;
const REQUESTER: PersonAddress = PersonAddress::Person(830);
const RECIPE_TEXT_BYTES: u32 = 160_000;
const IMPLEMENTER: u32 = 21;
const REVIEWER: u32 = 35;
const GOAL: u32 = 13;
const CHAT: u32 = 17;
const GOAL_LABEL: u32 = 102;
const RESULT_BYTES: u32 = 987;
const OWNER: Approval = Approval { role: 0, people: 1, freshness: Freshness::Clean };

const PROJECT: &str = r#"headline = "A release"
start = "goal"
[tasks.goal]
executor = { agent = "draft" }
holds = ["branch"]
delegates = { change = { at_most = 2 } }
[tasks.change]
executor = "change"
into = "parent"
producer = "build"
[tasks.build]
executor = { agent = { instructions = ["draft"] } }
contract = "change"
[tasks.way-review]
executor = { agent = "project-reviewer" }
contract = "verdict"
"#;

struct Room {
    shapes: [Template; 3],
    deployment: [(Name, u32); 4],
}

impl Room {
    fn new() -> Self {
        let goal = Template {
            cadence: None,
            name: None,
            number: 2,
            shown: Box::default(),
            executor: jig_domain_people::TemplateExecutor::Chosen,
            contract: Contract::Report { words: RESULT_BYTES },
            shallower: 3,
            budget: TemplateBudget::Amount(60),
            deadline: TemplateDeadline::Span(Duration::from_secs(420)),
            tracked: Some(7),
            flags: Flags { listed: true, ..Flags::PLAIN },
            label: GOAL_LABEL,
            grace: None,
            llm: None,
            resources: Box::default(),
        };
        let chat = Template {
            number: 1,
            deadline: TemplateDeadline::Given,
            tracked: None,
            label: 101,
            grace: Some(Duration::from_secs(5)),
            flags: Flags { ended_by: EndedBy::Requester, conversation: true, ..Flags::PLAIN },
            resources: Box::new([Symbol { connector: 48, symbol: 5 }]),
            ..goal.clone()
        };
        let milestone = Template {
            number: 8,
            deadline: TemplateDeadline::None,
            tracked: Some(4),
            label: 108,
            flags: Flags { ended_by: EndedBy::Requester, ..goal.flags },
            ..goal.clone()
        };
        Self {
            shapes: [milestone, chat, goal],
            deployment: [
                (name(b"implementer"), IMPLEMENTER),
                (name(b"reviewer"), REVIEWER),
                (name(b"goal"), GOAL),
                (name(b"chat"), CHAT),
            ],
        }
    }

    fn input<'a>(&'a self, record: &[u8], values: &'a WorkValues) -> Resolving<'a> {
        Resolving {
            ways: None,
            stock: true,
            name: name(record),
            source: name(b"stock at temper-engine VERSION"),
            revision: 0,
            values,
            charters: &[],
            composed: &[],
            deployment: &self.deployment,
            shapes: &self.shapes,
            text_bytes: RECIPE_TEXT_BYTES,
            requester: REQUESTER,
            forge: FORGE,
        }
    }
}

fn name(bytes: &[u8]) -> Name {
    bytes.into()
}

fn project_charters() -> [Name; 2] {
    [name(b"draft"), name(b"project-reviewer")]
}

fn composed() -> [(Name, Name); 1] {
    [(name(b"release"), name(b"build"))]
}

fn text(parameters: &[Parameter], number: u32) -> &[u8] {
    parameters
        .iter()
        .find_map(|parameter| match parameter {
            Parameter::Bytes { name, value } if *name == number => Some(value.as_ref()),
            Parameter::Bytes { .. } | Parameter::Number { .. } | Parameter::Resource { .. } => None,
        })
        .expect("record contains this text parameter")
}

fn recipe<'a>(work: &'a Resolved, name: &[u8]) -> &'a jig_domain_tasks::Recipe {
    work.recipes.named(name).expect("recipe named in the way")
}

fn change(work: &Resolved, name: &[u8]) -> WayChange {
    read_change(text(&recipe(work, name).parameters, RECIPE_CHANGE)).expect("change text reads")
}

fn charter(name_: &[u8], scope: CharterScope) -> GateCharter {
    GateCharter { name: name(name_), scope }
}

fn approval(role: u32) -> Approval {
    Approval { role, ..OWNER }
}

fn stock(name: &[u8]) -> Way {
    let file = stock_ways().iter().find(|file| file.name == name).expect("built-in way");
    read_way(file.name, file.text).expect("stock way reads")
}

#[test]
fn agent_recipes_keep_bounded_models_text_off_the_template() {
    let room = Room::new();
    let file = format!(
        r#"headline = "Choose the models"
start = "goal"
[tasks.goal]
executor = {{ agent = "draft", model = "model-m", effort = "high", speed = "fast", sub_agents = [{{ model = "{}" }}, {{ model = "{}" }}, {{ model = "{}" }}] }}
delegates = {{ plain = {{}} }}
[tasks.plain]
executor = {{ agent = "draft" }}
"#,
        "a".repeat(128),
        "b".repeat(128),
        "c".repeat(128),
    );
    let way = read_way(b"modeled", file.as_bytes()).expect("the way reads");
    let mut input =
        Resolving { stock: false, charters: &[name(b"draft")], ..room.input(&way.name, &WorkValues::EMPTY) };
    let resolved = resolve(&input, &way).unwrap();
    let goal = recipe(&resolved, b"goal");
    assert_eq!(goal.template.llm, None);
    assert!(recipe(&resolved, b"plain").parameters.is_empty());
    assert_eq!(RECIPE_LLM, 2);
    let models = text(&goal.parameters, RECIPE_LLM);
    let named = read_llm(models).expect("the models text reads");
    assert_eq!(named.model.as_deref(), Some(b"model-m".as_slice()));
    assert_eq!(named.effort.as_deref(), Some(b"high".as_slice()));
    assert_eq!(named.speed.as_deref(), Some(b"fast".as_slice()));
    assert_eq!(named.sub_agents.as_ref().unwrap().len(), 3);
    assert_eq!(models, write_llm(&named).as_ref());

    let bound = u32::try_from(models.len()).unwrap();
    // The models text is the largest, the stock classes' included.
    assert!(models.len() > text(&resolved.recipes.parameters, WORK_CLASSES).len());
    input.text_bytes = bound;
    assert_eq!(resolve(&input, &way), Ok(resolved));
    input.text_bytes = bound - 1;
    assert_eq!(resolve(&input, &way), Err(Unresolved::TooLarge));
}

#[test]
fn agent_and_person_recipes_keep_their_word_in_a_separate_parameter() {
    let room = Room::new();
    let way = read_way(
        b"translate",
        br"headline = 'Translate'
start = 'translate'
[tasks.translate]
executor = { agent = 'draft', model = 'model-m' }
doing = 'translating'
delegates = { person = {}, plain = {} }
[tasks.person]
executor = 'person'
doing = 'proofreading'
[tasks.plain]
executor = { agent = 'draft' }
",
    )
    .unwrap();
    let input = Resolving { stock: false, charters: &[name(b"draft")], ..room.input(&way.name, &WorkValues::EMPTY) };
    let work = resolve(&input, &way).unwrap();
    assert_eq!(RECIPE_DOING, 4);
    for (name, word) in [(b"translate".as_slice(), b"translating".as_slice()), (b"person", b"proofreading")] {
        assert_eq!(read_doing(text(&recipe(&work, name).parameters, RECIPE_DOING)).as_deref(), Some(word));
    }
    let agent = recipe(&work, b"translate");
    assert_eq!(read_llm(text(&agent.parameters, RECIPE_LLM)).unwrap().model.as_deref(), Some(b"model-m".as_slice()));
    assert!(recipe(&work, b"plain").parameters.is_empty());
}

#[test]
fn delegate_prompts_choose_the_resolved_base_landing_and_start_budget() {
    use temper_engine_domain_ways::capture_delegate_exit;
    const START_BUDGET: u64 = 10_005; // `tasks.first` in `no_change`.
    let room = Room::new();
    let no_change = br"headline = 'Plain'
start = 'first'
takes = ['words']
[tasks.first]
executor = { agent = 'implementer' }
budget = 100.05";
    let delegates = br"headline = 'Build'
start = 'first'
takes = ['words', 'documents']
[tasks.first]
executor = { agent = 'implementer' }
delegates = { build = {} }
[tasks.build]
executor = 'change'
into = 'base'
producer = 'implement'
gates = []
landing = { ci = false, up_to_date = true }
[tasks.implement]
executor = { agent = 'implementer' }
contract = 'change'";
    for (file, budgets, spend, prompt) in [
        (
            no_change.as_slice(),
            Budgets::On,
            Some(START_BUDGET),
            b"It lands nothing by itself. It may spend up to 100.05.".as_slice(),
        ),
        (no_change.as_slice(), Budgets::Off, Some(START_BUDGET), b"It lands nothing by itself."),
        (delegates.as_slice(), Budgets::On, None, b"Its changes land once up to date."),
    ] {
        let way = read_way(b"fast", file).unwrap();
        let work = resolve(&room.input(&way.name, &WorkValues::EMPTY), &way).unwrap();
        let offer = capture_delegate_exit(&way, &work, Box::default(), None, budgets, false).unwrap();
        assert_eq!((offer.spend, offer.prompt.as_ref()), (spend, prompt));
        assert!(offer.recipe.is_empty() && offer.recipe_digest.is_some());
    }
}

#[test]
fn a_landings_reservation_is_its_recipes_own_budget_or_nothing_where_the_recipe_names_none() {
    use jig_domain_core_vocabulary::{people, tasks};
    use temper_engine_domain_ways::work::budget;

    const GOAL_ASKED: u64 = 700;
    let at_once = |budget: &str| {
        format!(
            "headline = 'Land it'\nstart = 'accept'\ntakes = ['diff']\n[tasks.accept]\nexecutor = 'change'\nproducer = 'handed'\ninto = 'base'\n{budget}gates = []\nlanding = {{ ci = false, up_to_date = false }}\n"
        )
    };
    let given = Some(TemplateBudget::Amount(0));
    let room = Room::new();
    // A preliminary landing is accepted with a zero amount; the work after it is accepted with the person's.
    for (budgeted, asked, expected) in [
        ("budget = 1.05\n", given, (people::Budget::Named, 105)),
        ("", given, (people::Budget::Named, 0)),
        ("budget = 1.05\n", Some(TemplateBudget::Amount(GOAL_ASKED)), (people::Budget::Named, 105)),
        ("", Some(TemplateBudget::Amount(GOAL_ASKED)), (people::Budget::Named, GOAL_ASKED)),
        ("", None, (people::Budget::AsAllowed { cap: None }, 100)),
    ] {
        let way = read_way(b"land", at_once(budgeted).as_bytes()).unwrap();
        let work = resolve(&room.input(&way.name, &WorkValues::EMPTY), &way).unwrap();
        let recipe = work.recipes.named(&work.start).expect("the resolution includes its start");
        let mut authority = tasks::Authority {
            tools: tasks::Tools(0),
            models: tasks::Models::All,
            grants: Box::new([]),
            delegation: tasks::Delegation { kinds: Box::new([]), tasks: 16, depth: 4 },
            budget: tasks::Budget { spend: 100, deadline: None },
            notes: tasks::Scopes(0),
            note_resources: Box::new([]),
        };
        let kind = budget(&mut authority, recipe, asked);
        assert_eq!((kind, authority.budget.spend), expected, "recipe `{budgeted}` asked {asked:?}");
    }
}

fn stock_landing_offer(room: &Room) -> temper_engine_domain_forge_vocabulary::OfferExit {
    use temper_engine_domain_ways::{ChangeResolving, CharterNames, capture_landing_exit};

    let input = room.input(b"land", &WorkValues::EMPTY);
    capture_landing_exit(
        &ChangeResolving {
            ways: input.ways,
            stock: input.stock,
            values: input.values,
            charters: CharterNames { project: input.charters, composed: input.composed, deployment: input.deployment },
        },
        &stock(b"land"),
        input.revision,
        input.text_bytes,
        Budgets::On,
        false,
    )
    .unwrap()
}

#[test]
fn offer_prompts_for_each_kind_open_without_a_question() {
    use temper_engine_domain_forge_vocabulary::OfferGoal;
    use temper_engine_domain_ways::capture_delegate_exit;

    let room = Room::new();
    let land = stock_landing_offer(&room);
    let hand = stock(b"change");
    let hand_work = resolve(&room.input(&hand.name, &WorkValues::EMPTY), &hand).unwrap();
    let hand = capture_delegate_exit(&hand, &hand_work, Box::default(), None, Budgets::On, false).unwrap();
    let milestone = stock(b"milestone");
    let milestone_work = resolve(&room.input(&milestone.name, &WorkValues::EMPTY), &milestone).unwrap();
    let goals = Box::new([OfferGoal {
        name: name(b"shape"),
        title: name(b"Shape the store"),
        after: Box::default(),
        budget: 2_005,
        budget_line: Some(4),
        words: name(b"Reshape the store."),
    }]);
    let milestone = capture_delegate_exit(&milestone, &milestone_work, goals, None, Budgets::On, false).unwrap();

    for (offer, expected) in [
        (land, "It lands after CI, once up to date."),
        (hand, "It lands after CI, once up to date, after its review."),
        (milestone, "Its goals: shape. Each goal lands after CI, once up to date. It may spend up to 20.05."),
    ] {
        let prompt = core::str::from_utf8(&offer.prompt).unwrap();
        for question in ["Land this?", "Hand this over?", "Start this milestone?"] {
            assert!(!prompt.starts_with(question), "prompt begins with a question: {prompt}");
        }
        assert_eq!(prompt, expected);
    }
}

#[test]
fn milestone_prompts_keep_landing_waits_and_only_show_spend_while_on() {
    use temper_engine_domain_forge_vocabulary::{OfferGoal, OfferLanding};
    use temper_engine_domain_ways::capture_delegate_exit;

    const LAND_BUDGET: u64 = 500;
    const GOAL_BUDGET: u64 = 2_000;
    const GOALS_TOTAL: u64 = 6_000; // Three goals at 20 each.
    let room = Room::new();
    let land = stock_landing_offer(&room);
    let stock_landing = OfferLanding { way: land.way, recipe: land.recipe, spend: Some(LAND_BUDGET) };
    let mut at_once = read_change(&stock_landing.recipe).unwrap();
    at_once.landing.ci = false;
    at_once.landing.up_to_date = false;
    let at_once = OfferLanding { recipe: temper_protocol_temper_dir::write_change(&at_once), ..stock_landing.clone() };

    let milestone = stock(b"milestone");
    let work = resolve(&room.input(&milestone.name, &WorkValues::EMPTY), &milestone).unwrap();
    let order: [(&[u8], &[&[u8]]); 3] = [(b"shape", &[]), (b"reads", &[b"shape"]), (b"pages", &[b"shape", b"reads"])];
    let work_prompt = "Its goals: shape; reads, after shape; pages, after shape and reads. Each goal lands after CI, once up to date.";
    let landing_opening = "First this lands after CI, once up to date; then the work starts. ";
    let spend_sentence = " It may spend up to 60.";
    for (budgets, landing, opening, goal_budget, budget_line, total, spend) in [
        (Budgets::On, Some(&stock_landing), landing_opening, GOAL_BUDGET, Some(4), GOALS_TOTAL, spend_sentence),
        (
            Budgets::On,
            Some(&at_once),
            "First this lands at once; then the work starts. ",
            GOAL_BUDGET,
            Some(4),
            GOALS_TOTAL,
            spend_sentence,
        ),
        (Budgets::On, None, "", GOAL_BUDGET, Some(4), GOALS_TOTAL, spend_sentence),
        (Budgets::Off, Some(&stock_landing), landing_opening, GOAL_BUDGET, Some(4), GOALS_TOTAL, ""),
        (Budgets::Off, None, "", GOAL_BUDGET, Some(4), GOALS_TOTAL, ""),
        (Budgets::Off, None, "", 0, None, 0, ""),
    ] {
        let goals: Box<[OfferGoal]> = order
            .into_iter()
            .map(|(goal, after)| OfferGoal {
                name: name(goal),
                title: name(goal),
                after: after.iter().copied().map(name).collect(),
                budget: goal_budget,
                budget_line,
                words: name(goal),
            })
            .collect();
        let offer = capture_delegate_exit(&milestone, &work, goals.clone(), landing.cloned(), budgets, false).unwrap();
        assert_eq!(offer.prompt.as_ref(), format!("{opening}{work_prompt}{spend}").as_bytes());
        assert_eq!(offer.spend, Some(total));
        assert_eq!(offer.landing.as_ref(), landing);
        assert_eq!(offer.goals, goals);
    }
}

#[test]
fn a_delegate_digest_pins_resolved_recipe_changes_not_the_catalogue_location() {
    use temper_engine_domain_ways::capture_delegate_exit;
    let room = Room::new();
    let way = stock(b"change");
    let mut inputs = room.input(&way.name, &WorkValues::EMPTY);
    let captured = |inputs: &Resolving<'_>| {
        capture_delegate_exit(&way, &resolve(inputs, &way).unwrap(), Box::default(), None, Budgets::On, false).unwrap()
    };
    let before = captured(&inputs);
    assert!(before.recipe_digest.is_some());
    inputs.revision = 14;
    inputs.source = b"A new commit".as_slice().into();
    let moved = captured(&inputs);
    assert_eq!(before.recipe_digest, moved.recipe_digest);
    assert_eq!(moved.revision, 14);
    let values = WorkValues { priority: Some(0), ..WorkValues::EMPTY };
    inputs.values = &values;
    let changed = captured(&inputs);
    assert_eq!(changed.prompt, before.prompt, "priority is not part of the prompt");
    assert_ne!(changed.recipe_digest, before.recipe_digest);
}

#[test]
fn only_change_executors_resolve_with_an_alternate_result_kind() {
    use temper_protocol_temper_dir::Executor;

    let room = Room::new();
    let check = |input: &Resolving<'_>, way: &Way| {
        let work = resolve(input, way).unwrap();
        for source in &way.tasks {
            let resolved = recipe(&work, &source.name);
            if source.executor == Executor::Change {
                assert_eq!(resolved.kinds.as_ref(), [2]);
                assert_eq!(
                    resolved.template.contract,
                    Contract::Change { connector: FORGE, kind: 1, words: RESULT_BYTES, choices: Box::default() }
                );
            } else {
                assert!(resolved.kinds.is_empty(), "{:?}", source.executor);
            }
        }
        work
    };
    for file in stock_ways() {
        let way = read_way(file.name, file.text).unwrap();
        check(&room.input(&way.name, &WorkValues::EMPTY), &way);
    }
    let way = read_way(b"release", PROJECT.as_bytes()).unwrap();
    let input = Resolving {
        stock: false,
        charters: &project_charters(),
        composed: &composed(),
        ..room.input(&way.name, &WorkValues::EMPTY)
    };
    let work = check(&input, &way);
    // An agent's change contract does not make it a change executor.
    assert_eq!(
        recipe(&work, b"build").template.contract,
        Contract::Change { connector: FORGE, kind: 2, words: RESULT_BYTES, choices: Box::default() }
    );
}

#[test]
fn stock_change_resolves_its_procedure_and_capped_reviewer() {
    let room = Room::new();
    let hand = stock(b"change");
    let values = WorkValues { ci: Some(true), approvals: Some(Box::new([])), ..WorkValues::EMPTY };
    let work = resolve(&room.input(&hand.name, &values), &hand).unwrap();
    assert_eq!(work.start.as_ref(), b"change");
    assert_eq!(work.recipes.name.as_ref(), b"change");
    assert_eq!(work.recipes.source.as_ref(), b"stock at temper-engine VERSION");
    assert_eq!(work.recipes.revision, 0);
    assert_eq!(work.recipes.recipes.len(), 3);
    for row in &work.recipes.recipes {
        assert!(row.delegates.is_empty());
        assert!(row.gathers.is_none());
    }
    assert_eq!(recipe(&work, b"change").template.executor, RecipeExecutor::Procedure { connector: FORGE, code: 2 });
    assert_eq!(
        text(&recipe(&work, b"change").parameters, RECIPE_CHANGE),
        br#"into = "base"
questions = "up"
rules = []

[producer]
charter = "implementer"
scope = "deployment"
recipe = "build"
doing = "implementing"

[landing]
ci = true
up_to_date = true
approvals = []

[[gates]]
from = "way"
name = "review"
charter = "reviewer"
scope = "deployment"
freshness = "clean"
max_verdicts = 1
doing = "in review"
"#,
    );
    assert_eq!(
        change(&work, b"change"),
        WayChange {
            handed: false,
            into: Into::Base,
            producer: Some(charter(b"implementer", CharterScope::Deployment)),
            producer_recipe: Some(name(b"build")),
            producer_llm: None,
            producer_doing: Some(name(b"implementing")),
            questions: Questions::Up,
            landing: ResolvedLanding { ci: true, up_to_date: true, approvals: Box::default() },
            gates: Box::new([WayGate {
                from: GateFrom::Way,
                name: name(b"review"),
                charter: charter(b"reviewer", CharterScope::Deployment),
                path_only: false,
                llm: None,
                doing: Some(name(b"in review")),
                advisory: false,
                freshness: Freshness::Clean,
                lens: None,
                max_verdicts: Some(1),
            }]),
            rules: Box::default(),
            priority: None,
            share: None,
            catch_up: CatchUp::WhenNeeded,
        }
    );
    for (agent, number, word) in
        [(b"build".as_slice(), IMPLEMENTER, b"implementing".as_slice()), (b"review", REVIEWER, b"in review")]
    {
        assert_eq!(recipe(&work, agent).template.executor, RecipeExecutor::Agent(RecipeCharter::Deployment(number)));
        assert_eq!(read_doing(text(&recipe(&work, agent).parameters, RECIPE_DOING)).as_deref(), Some(word));
    }
    assert_eq!(text(&work.recipes.parameters, WORK_CLASSES), write_classes(&Classes::stock()).as_ref());
    assert_eq!(text(&work.recipes.parameters, WORK_LANDING), b"[landing]\nci = true\napprovals = []\n");
}

#[test]
fn stock_milestone_resolves_its_procedures_and_deployment_charters() {
    let room = Room::new();
    let milestone = stock(b"milestone");
    let work = resolve(&room.input(&milestone.name, &WorkValues::EMPTY), &milestone).unwrap();
    assert_eq!(work.recipes.recipes.len(), 4);
    let gathering = recipe(&work, b"milestone");
    assert_eq!(gathering.template.executor, RecipeExecutor::Procedure { connector: RECURRING, code: GATHERING });
    assert_eq!(gathering.template.flags.ended_by, EndedBy::Requester);
    assert_eq!(gathering.template.label, 108);
    assert_eq!(gathering.template.tracked, Some(4));
    assert_eq!(gathering.template.deadline, TemplateDeadline::None);
    assert_eq!(gathering.gathers.as_deref(), Some(b"goal".as_slice()));
    let goal = recipe(&work, b"goal");
    assert_eq!(goal.template.label, GOAL_LABEL);
    assert_eq!(goal.template.tracked, Some(7));
    assert_eq!(goal.template.flags.ended_by, EndedBy::Closer(Closer { connector: FORGE, code: 6 }));
    assert_eq!(goal.template.resources.as_ref(), [Symbol { connector: FORGE, symbol: 1 }]);
    assert_eq!(goal.delegates.as_ref(), [Edge { recipe: name(b"change"), at_most: None }]);
    assert_eq!(goal.template.executor, RecipeExecutor::Agent(RecipeCharter::Deployment(GOAL)));
    let goal = change(&work, b"goal");
    assert_eq!(goal.into, Into::Base);
    assert_eq!(goal.producer, None);
    assert_eq!(goal.producer_llm, None);
    assert!(goal.landing.ci && goal.landing.up_to_date);
    assert!(goal.gates.is_empty());
    let held = change(&work, b"change");
    assert_eq!(held.into, Into::Parent);
    assert_eq!(held.producer_llm, None);
    assert!(!held.landing.ci && !held.landing.up_to_date);
    assert!(held.gates.is_empty());
    assert_eq!(
        recipe(&work, b"build").template.executor,
        RecipeExecutor::Agent(RecipeCharter::Deployment(IMPLEMENTER))
    );
}

#[test]
fn stock_land_and_goal_resolve_without_review_gates() {
    let room = Room::new();
    for (name, landing_recipes) in
        [(b"land".as_slice(), [b"land".as_slice()].as_slice()), (b"goal", &[b"goal", b"change"])]
    {
        let way = stock(name);
        let work = resolve(&room.input(&way.name, &WorkValues::EMPTY), &way).unwrap();
        for recipe in landing_recipes {
            assert!(change(&work, recipe).gates.is_empty(), "{recipe:?}");
        }
    }
}

#[test]
fn gathering_branch_uses_the_milestone_shape_and_landing_recipe() {
    let room = Room::new();
    for (members, destination) in [
        ("", "base"),
        (
            "holds = ['branch']\nlands = 'whole'\ninto = 'base'\ngates = ['way-review']\n\
             landing = { ci = false, up_to_date = true }\nshare = { alone = true }\ncatch_up = 'after-each-landing'\n",
            "parent",
        ),
    ] {
        let file = PROJECT.replace(
            "start = \"goal\"",
            &format!("start = 'milestone'\n[tasks.milestone]\nexecutor = 'gathering'\ngathers = 'goal'\n{members}"),
        );
        let file = file.replace("holds = [\"branch\"]", &format!("holds = ['branch']\ninto = '{destination}'"));
        let way = read_way(b"release", file.as_bytes()).expect("milestone way reads");
        let work = resolve(
            &Resolving {
                stock: false,
                charters: &project_charters(),
                composed: &composed(),
                ..room.input(&way.name, &WorkValues::EMPTY)
            },
            &way,
        )
        .expect("milestone way resolves");
        let gathering = recipe(&work, b"milestone");
        let template = &gathering.template;
        assert_eq!(template.executor, RecipeExecutor::Procedure { connector: RECURRING, code: GATHERING });
        assert_eq!(template.label, room.shapes[0].label);
        assert_eq!(template.tracked, room.shapes[0].tracked);
        assert_eq!(template.deadline, room.shapes[0].deadline);
        assert_eq!(template.contract, room.shapes[0].contract);
        assert_eq!(gathering.gathers.as_deref(), Some(b"goal".as_slice()));
        if members.is_empty() {
            assert_eq!(template.flags, room.shapes[0].flags);
            assert!(template.resources.is_empty());
            assert!(gathering.parameters.is_empty());
        } else {
            assert_eq!(template.flags.ended_by, EndedBy::Closer(Closer { connector: FORGE, code: 6 }));
            assert_eq!(template.resources.as_ref(), [Symbol { connector: FORGE, symbol: GOAL_BRANCH_SYMBOL }]);
            let branch = change(&work, b"milestone");
            assert_eq!(branch.into, Into::Base);
            assert_eq!(branch.producer, None);
            assert!(!branch.landing.ci && branch.landing.up_to_date);
            assert_eq!(branch.gates[0].name.as_ref(), b"way-review");
            assert_eq!(branch.share, Some(Share { alone: true, with: None, at_most: None, combine: None }));
            assert_eq!(branch.catch_up, CatchUp::AfterEachLanding);
        }
    }
}

#[test]
fn branch_recipe_records_catch_up_without_changing_its_child() {
    let room = Room::new();
    let charters = project_charters();
    let composed = composed();
    for (member, expected) in [
        ("catch_up = 'after-each-landing'\n", CatchUp::AfterEachLanding),
        ("catch_up = 'when-needed'\n", CatchUp::WhenNeeded),
        ("", CatchUp::WhenNeeded),
    ] {
        let file = PROJECT.replace("[tasks.goal]\n", &format!("[tasks.goal]\n{member}"));
        let way = read_way(b"release", file.as_bytes()).expect("way with a branch holder");
        let work = resolve(
            &Resolving {
                stock: false,
                charters: &charters,
                composed: &composed,
                ..room.input(&way.name, &WorkValues::EMPTY)
            },
            &way,
        )
        .expect("resolved way");
        assert_eq!(
            (change(&work, b"goal").catch_up, change(&work, b"change").catch_up),
            (expected, CatchUp::WhenNeeded)
        );
    }
}

#[test]
fn change_text_records_only_the_recipe_share_and_own_priority() {
    let room = Room::new();
    let charters = project_charters();
    let composed = composed();
    let with_policy = PROJECT.replace("[tasks.goal]", "[tasks.goal]\npriority = 11\nshare = { alone = true }").replace(
        "[tasks.change]",
        "[tasks.change]\npriority = 3\nshare = { with = ['release'], at_most = 2, combine = 'squash' }",
    );
    let root_change =
        with_policy.replace("start = \"goal\"", "start = \"change\"").replace("into = \"parent\"", "into = \"base\"");
    let share = Share {
        alone: false,
        with: Some(Box::new([name(b"release")])),
        at_most: Some(2),
        combine: Some(Combine::Squash),
    };
    let branch_share = Share { alone: true, with: None, at_most: None, combine: None };
    // A requested priority tracks a tracked start and is recorded by a change; it never tracks a change.
    for (file, row, asked, priority, share, tracked) in [
        (with_policy.as_str(), b"change".as_slice(), Some(7), Some(3), Some(share.clone()), None),
        (root_change.as_str(), b"change", Some(7), Some(7), Some(share), None),
        (with_policy.as_str(), b"goal", Some(7), None, Some(branch_share), Some(7)),
        (PROJECT, b"change", None, None, None, None),
    ] {
        let way = read_way(b"release", file.as_bytes()).expect("way with a landing recipe");
        let values = WorkValues { priority: asked, ..WorkValues::EMPTY };
        let work = resolve(
            &Resolving { stock: false, charters: &charters, composed: &composed, ..room.input(&way.name, &values) },
            &way,
        )
        .expect("resolved recipe");
        let recorded = change(&work, row);
        assert_eq!((recorded.priority, recorded.share), (priority, share), "{row:?}, requested {asked:?}");
        assert_eq!(recipe(&work, row).template.tracked, tracked, "{row:?}, requested {asked:?}");
    }
}

#[test]
fn stock_chat_resolves_a_non_delegating_copy_and_its_handed_change() {
    use jig_domain_tasks as tasks;
    use temper_engine_domain_forge_vocabulary::COPY_SYMBOL;
    use temper_engine_domain_ways::{
        ChangeResolving, CharterNames, capture_landing_exit, resolve_chat,
        work::{
            budget,
            offers::{Catalog, select_chat},
        },
    };
    let catalog = Catalog::Stock;
    let chat = select_chat(b"test", &catalog).expect("the stock chat is available");
    let origin = catalog.origin();
    let room = Room::new();
    let input = Resolving {
        source: origin.source.clone(),
        revision: origin.revision,
        ..room.input(b"chat", &WorkValues::EMPTY)
    };
    let work = resolve_chat(&input, &chat).unwrap();
    assert_eq!(work.start.as_ref(), b"chat");
    assert_eq!(work.recipes.name, work.start);
    assert_eq!(work.recipes.source, origin.source);
    assert_eq!(work.recipes.revision, 0);
    let classes = text(&work.recipes.parameters, WORK_CLASSES);
    let empty = Classes { items: Box::default(), sets: Box::default() };
    assert_eq!(classes, write_classes(&empty).as_ref());
    assert!(
        read_classes(classes).unwrap().items.iter().all(|item| item.class == Class::MustAsk && item.words.is_empty())
    );
    let copy = recipe(&work, b"chat");
    assert_eq!(copy.template.executor, RecipeExecutor::Agent(RecipeCharter::Deployment(CHAT)));
    assert!(copy.delegates.is_empty() && copy.gathers.is_none());
    assert!(copy.kinds.is_empty());
    assert_eq!(copy.template.flags.ended_by, EndedBy::Result);
    assert!(copy.template.flags.conversation && copy.template.flags.listed);
    assert_eq!(copy.template.tracked, None);
    assert_eq!(copy.template.resources.as_ref(), [Symbol { connector: FORGE, symbol: COPY_SYMBOL }]);
    assert_eq!(copy.template.contract, Contract::Report { words: RESULT_BYTES });
    assert_eq!(work.recipes.recipes.len(), 1);
    assert!(copy.parameters.is_empty());
    let mut authority = tasks::Authority {
        tools: tasks::Tools(514),
        models: tasks::Models::ALL,
        grants: Box::default(),
        delegation: tasks::Delegation {
            kinds: Box::new([tasks::AuthorityExecutor::Charter(CHAT)]),
            tasks: 20,
            depth: u32::MAX,
        },
        budget: tasks::Budget { spend: 1234, deadline: None },
        notes: tasks::Scopes(0),
        note_resources: Box::default(),
    };
    let _budget = budget(&mut authority, copy, None);
    assert_eq!(authority.delegation.depth, 0, "even a leaf needs one level");
    let land = capture_landing_exit(
        &ChangeResolving {
            ways: None,
            stock: true,
            values: &WorkValues::EMPTY,
            charters: CharterNames { project: input.charters, composed: input.composed, deployment: input.deployment },
        },
        &stock(b"land"),
        origin.revision,
        input.text_bytes,
        Budgets::On,
        false,
    )
    .expect("stock landing resolves apart from the chat");
    assert_eq!(
        read_change(&land.recipe).expect("kept change reads"),
        WayChange {
            into: Into::Base,
            handed: true,
            producer_recipe: None,
            producer_llm: None,
            producer_doing: None,
            producer: None,
            questions: Questions::Up,
            landing: ResolvedLanding { ci: true, up_to_date: true, approvals: Box::default() },
            gates: Box::default(),
            rules: Box::default(),
            priority: None,
            share: None,
            catch_up: CatchUp::WhenNeeded,
        }
    );
}

#[test]
fn a_projects_chat_recipe_is_the_chat_alone_by_the_charter_it_names_and_wakes_only_as_written() {
    const WRITTEN: &[u8] = b"offer = ['deliver']\n[chat]\nexecutor = { agent = 'guide' }\nholds = ['copy']\nconversation = true\nwakes = ['words']\n";
    let room = Room::new();
    for (text, charter, wakes) in [(WRITTEN, b"guide".as_slice(), true), (b"offer = ['deliver']\n", b"chat", false)] {
        let ways = read_ways_toml(text).expect("a catalogue");
        let input = Resolving {
            stock: false,
            ways: Some(&ways),
            revision: 8,
            charters: &[name(charter)],
            ..room.input(b"chat", &WorkValues::EMPTY)
        };
        let work = temper_engine_domain_ways::resolve_chat(&input, &ways.chat).expect("the chat resolves");
        assert_eq!((work.start.as_ref(), work.recipes.revision), (b"chat".as_slice(), 8));
        assert_eq!(work.recipes.recipes.len(), 1, "no landing exit is recorded: only the chat");
        let chat = recipe(&work, b"chat");
        assert_eq!(chat.template.executor, RecipeExecutor::Agent(RecipeCharter::Project(name(charter))));
        assert!(chat.parameters.is_empty());
        assert_eq!(chat.template.wake.is_some(), wakes, "{text:?}");
    }
}

#[test]
fn a_chat_and_its_same_named_landing_resolve_separately() {
    use temper_engine_domain_ways::{ChangeResolving, capture_landing_exit};
    let room = Room::new();
    let ways = read_ways_toml(b"offer = ['ship']\n").expect("offer ship");
    let landing = read_way(
        b"ship",
        br"headline = 'Ship'
start = 'chat'
takes = ['diff']
[tasks.chat]
executor = 'change'
into = 'base'
producer = 'handed'
gates = ['review']
landing = { ci = false }
[tasks.review]
executor = { agent = { instructions = ['guide'] } }
contract = 'verdict'
",
    )
    .expect("a landing may call its recipe chat");
    let input = Resolving {
        stock: false,
        ways: Some(&ways),
        revision: 8,
        charters: &[name(b"chat")],
        ..room.input(b"chat", &WorkValues::EMPTY)
    };
    let work = temper_engine_domain_ways::resolve_chat(&input, &ways.chat)
        .expect("the unbound review does not stop chat start");
    assert_eq!(work.recipes.revision, 8);
    assert_eq!(work.recipes.recipes.len(), 1);
    let holder = recipe(&work, b"chat");
    assert_eq!(holder.template.executor, RecipeExecutor::Agent(RecipeCharter::Project(name(b"chat"))));
    assert!(holder.parameters.is_empty());
    let offer = capture_landing_exit(
        &ChangeResolving {
            ways: input.ways,
            stock: false,
            values: &WorkValues::EMPTY,
            charters: temper_engine_domain_ways::CharterNames {
                project: input.charters,
                composed: &[(name(b"ship"), name(b"review"))],
                deployment: input.deployment,
            },
        },
        &landing,
        input.revision,
        input.text_bytes,
        Budgets::On,
        false,
    )
    .expect("the exit resolves with its review charter");
    let handed = read_change(&offer.recipe).expect("kept change text reads");
    assert!(handed.handed && !handed.landing.ci);
    assert_eq!(handed.producer_recipe, None);
    assert_eq!(handed.gates[0].charter.scope, CharterScope::Composed);
    assert_eq!(handed.gates[0].charter.name.as_ref(), b"review");
}

#[test]
fn change_text_keeps_the_producer_and_gate_recipes_models_by_name() {
    let room = Room::new();
    let way = PROJECT
        .replace("producer = \"build\"", "producer = \"implement\"\ngates = [\"qualify\"]")
        .replace("[tasks.build]", "[tasks.implement]")
        .replace("[tasks.way-review]", "[tasks.qualify]")
        .replace("agent = { instructions = [\"draft\"] }", "agent = \"implementer\", model = \"builder\", effort = \"high\", speed = \"fast\", sub_agents = [{ model = \"helper\" }]")
        .replace("agent = \"project-reviewer\"", "agent = \"project-reviewer\", model = \"lens\"");
    let way = read_way(b"release", way.as_bytes()).unwrap();
    let defaults = landing::DEFAULTS.replace(
        "[tasks.paths]\nexecutor = { agent = \"project-reviewer\" }",
        "[tasks.paths]\nexecutor = { agent = \"project-reviewer\", model = \"path-lens\", effort = \"low\" }",
    );
    let ways = read_ways_toml(defaults.as_bytes()).unwrap();
    let charters = [name(b"draft"), name(b"project-reviewer"), name(b"implementer")];
    let work = resolve(
        &Resolving {
            stock: false,
            ways: Some(&ways),
            charters: &charters,
            ..room.input(&way.name, &WorkValues::EMPTY)
        },
        &way,
    )
    .unwrap();
    let change = change(&work, b"change");
    assert_eq!(change.producer_recipe.as_deref(), Some(b"implement".as_slice()));
    assert_eq!(change.producer, Some(charter(b"implementer", CharterScope::Project)));
    let models = read_llm;
    assert_eq!(
        change.producer_llm,
        Some(
            models(b"model = 'builder'\neffort = 'high'\nspeed = 'fast'\n[[sub_agents]]\nmodel = 'helper'\n").unwrap()
        )
    );
    assert_eq!(change.gates[0].name.as_ref(), b"qualify");
    assert_eq!(change.gates[0].llm, Some(models(b"model = 'lens'\n").unwrap()));
    assert_eq!(change.gates[1].name.as_ref(), b"review");
    assert_eq!(change.gates[1].llm, None);
    assert_eq!(change.gates[2].name.as_ref(), b"paths");
    assert_eq!(change.gates[2].from, GateFrom::Defaults);
    assert_eq!(change.gates[2].llm, Some(models(b"model = 'path-lens'\neffort = 'low'\n").unwrap()));
}

#[test]
fn change_text_keeps_words_from_the_producer_the_way_and_the_defaults() {
    let room = Room::new();
    let file = PROJECT
        .replace("producer = \"build\"", "producer = \"build\"\ngates = [\"way-review\"]")
        .replace("[tasks.build]\n", "[tasks.build]\ndoing = 'implementing'\n")
        .replace("[tasks.way-review]\n", "[tasks.way-review]\ndoing = 'checking docs'\n");
    let way = read_way(b"release", file.as_bytes()).unwrap();
    let defaults = landing::DEFAULTS.replace("[tasks.paths]\n", "[tasks.paths]\ndoing = 'checking paths'\n");
    let ways = read_ways_toml(defaults.as_bytes()).unwrap();
    let binding = [name(b"draft"), name(b"project-reviewer")];
    let composed = composed();
    let work = resolve(
        &Resolving {
            stock: false,
            ways: Some(&ways),
            charters: &binding,
            composed: &composed,
            ..room.input(&way.name, &WorkValues::EMPTY)
        },
        &way,
    )
    .unwrap();
    let change = change(&work, b"change");
    assert_eq!(change.producer_doing.as_deref(), Some(b"implementing".as_slice()));
    for (from, gate, word) in [
        (GateFrom::Way, b"way-review".as_slice(), b"checking docs".as_slice()),
        (GateFrom::Defaults, b"paths", b"checking paths"),
    ] {
        let gate = change.gates.iter().find(|row| row.from == from && row.name.as_ref() == gate).unwrap();
        assert_eq!(gate.doing.as_deref(), Some(word));
    }
}

#[test]
fn classes_follow_way_then_defaults_then_stock_without_the_floor() {
    let room = Room::new();
    let defaults = read_ways_toml(
        b"offer = ['release']
[defaults.reaches]
wording = 'ask'
[[defaults.sets]]
name = 'docs'
patterns = ['docs/**']
reaches = 'must-ask'
",
    )
    .unwrap();
    let charter_names = project_charters();
    let composed_keys = composed();
    for (way_classes, use_defaults, expected) in [
        ("", false, Class::Decide),
        ("", true, Class::Ask),
        ("[reaches]\n", true, Class::MustAsk),
        ("[reaches]\nwording = \"decide\"\n", true, Class::Decide),
    ] {
        let way = read_way(b"release", [PROJECT, way_classes].concat().as_bytes()).unwrap();
        let work = resolve(
            &Resolving {
                ways: use_defaults.then_some(&defaults),
                stock: false,
                charters: &charter_names,
                composed: &composed_keys,
                ..room.input(&way.name, &WorkValues::EMPTY)
            },
            &way,
        )
        .unwrap();
        let classes = read_classes(text(&work.recipes.parameters, WORK_CLASSES)).unwrap();
        assert_eq!(classes.class_of(Subject::Kind(Kind::Wording)), expected, "{way_classes:?}, {use_defaults}");
        assert!(classes.sets.is_empty());
        assert_eq!(classes.items.len(), if use_defaults { 7 } else { Classes::stock().items.len() });
    }
}

#[test]
fn work_records_keep_twenty_narrows_from_older_starts() {
    use temper_protocol_reaches::{ITEMS, Item};
    let classes = Classes {
        items: (0..ITEMS)
            .map(|index| Item {
                subject: Subject::Kind(Kind::Findings),
                class: Class::Decide,
                words: format!("routine red {index}").into_bytes().into(),
                act: None,
            })
            .collect(),
        sets: Box::default(),
    };
    let bytes = write_classes(&classes);
    let text = bytes.as_ref();
    let resolved = read_classes(text).unwrap();
    let (kinds, narrows) = resolved.items.split_at(7);
    assert!(kinds.iter().all(|kind| kind.words.is_empty() && kind.class == Class::MustAsk));
    assert_eq!(narrows, classes.items.as_ref());
    assert_eq!(write_classes(&resolved).as_ref(), text);

    let extra = b"\n[[reaches.narrow]]\nkind = \"findings\"\nwords = \"one too many\"\nclass = \"ask\"\n";
    let faults = read_classes(&[text, extra].concat()).unwrap_err();
    assert_eq!(faults.first().unwrap().why.as_ref(), b"`narrow`: an array of at most 20 narrow items");
    let faults = read_way(b"release", &[PROJECT.as_bytes(), text].concat()).unwrap_err();
    assert_eq!(faults.first().unwrap().why.as_ref(), b"`narrow`: an array of at most 13 narrow items");
    let defaults = core::str::from_utf8(text).unwrap().replace("[reaches", "[defaults.reaches");
    let faults = read_ways_toml(["offer = [\"release\"]\n", &defaults].concat().as_bytes()).unwrap_err();
    assert_eq!(faults.first().unwrap().why.as_ref(), b"`narrow`: an array of at most 13 narrow items");
}

#[test]
fn a_held_goal_takes_its_project_shape_unless_the_way_sets_values() {
    let mut room = Room::new();
    let week = TemplateDeadline::Span(Duration::from_secs(7 * 24 * 60 * 60));
    let goal = &mut room.shapes[2];
    goal.deadline = week;
    goal.tracked = Some(3);
    let body =
        "headline = 'Release'\nstart = 'goal'\n[tasks.goal]\nexecutor = { agent = 'goal' }\nholds = ['branch']\n";
    for (members, deadline, priority) in
        [("", week, 3), ("deadline = 600\npriority = 9\n", TemplateDeadline::Span(Duration::from_secs(600)), 9)]
    {
        let way = read_way(b"release", [body, members].concat().as_bytes()).unwrap();
        let work = resolve(&room.input(&way.name, &WorkValues::EMPTY), &way).unwrap();
        let template = &recipe(&work, b"goal").template;
        assert_eq!((template.deadline, template.tracked), (deadline, Some(priority)));
    }
}

#[test]
fn a_tracked_conversation_uses_its_shape_deadline_and_the_goal_priority() {
    let mut room = Room::new();
    let way = read_way(
        b"talk",
        b"headline = 'Talk'\nstart = 'chat'\n[tasks.chat]\nexecutor = { agent = 'goal' }\nconversation = true\ntracked = true\n",
    )
    .unwrap();
    for (tracked, expected) in [(Some(7), 7), (None, 1)] {
        room.shapes[2].tracked = tracked;
        let work = resolve(&room.input(&way.name, &WorkValues::EMPTY), &way).unwrap();
        let template = &recipe(&work, b"chat").template;
        assert_eq!((template.deadline, template.tracked), (TemplateDeadline::Given, Some(expected)));
    }
}

#[test]
fn a_starts_deadline_replaces_its_recipes_span_only_as_a_span_and_otherwise_leaves_the_wall_to_the_offer() {
    let room = Room::new();
    let way = read_way(
        b"deliver",
        b"headline = 'Get it done'\nstart = 'goal'\n[tasks.goal]\nexecutor = { agent = 'draft' }\ntracked = true\ndeadline = 60\n",
    )
    .unwrap();
    let charters = project_charters();
    let own = TemplateDeadline::Span(Duration::from_secs(60));
    let thirty = Duration::from_secs(30);
    for (asked, expected) in [
        (None, own),
        (Some(WorkDeadline::Named), TemplateDeadline::Given),
        (Some(WorkDeadline::At(skein_lib::Wall::from_nanos(thirty.as_nanos()))), TemplateDeadline::Given),
        (Some(WorkDeadline::None), TemplateDeadline::Given),
        (Some(WorkDeadline::Span(thirty)), TemplateDeadline::Span(thirty)),
    ] {
        let values = WorkValues { deadline: asked, ..WorkValues::EMPTY };
        let input = Resolving { stock: false, charters: &charters, ..room.input(&way.name, &values) };
        let work = resolve(&input, &way).unwrap();
        assert_eq!(recipe(&work, b"goal").template.deadline, expected, "{asked:?}");
    }
}

#[test]
fn recipes_take_task_values_and_only_the_start_takes_its_overrides() {
    let room = Room::new();
    let text = br#"headline = "A conversation"
start = "chat"
[tasks.chat]
executor = { agent = "draft", settings = "implementer" }
conversation = true
tracked = true
priority = 8
budget = 2.75
deadline = 300
wakes = ["results", "questions", "news", "words", "timers"]
delegates = { person = { at_most = 3 }, plain = {} }
[tasks.person]
executor = "person"
labels = ["red", "amber", "green"]
tracked = true
priority = 12
budget = 1
deadline = 60
[tasks.plain]
executor = { agent = "draft" }
wakes = []
"#;
    let way = read_way(b"talk", text).unwrap();
    let charters = project_charters();
    let explicit = WorkValues {
        budget: Some(TemplateBudget::AsAllowed { cap: Some(500) }),
        deadline: Some(WorkDeadline::Span(Duration::from_secs(600))),
        priority: Some(0),
        ..WorkValues::EMPTY
    };
    for (values, budget, deadline, priority) in [
        (&WorkValues::EMPTY, TemplateBudget::Amount(275), 300, 8),
        (&explicit, TemplateBudget::AsAllowed { cap: Some(500) }, 600, 0),
    ] {
        let work =
            resolve(&Resolving { stock: false, charters: &charters, ..room.input(&way.name, values) }, &way).unwrap();
        let chat = recipe(&work, b"chat");
        assert_eq!(chat.template.executor, RecipeExecutor::Agent(RecipeCharter::Project(name(b"draft"))));
        assert_eq!(chat.template.label, 101);
        assert_eq!(chat.template.shallower, 3);
        assert_eq!(chat.template.grace, Some(Duration::from_secs(5)));
        assert_eq!(chat.template.resources.as_ref(), [Symbol { connector: 48, symbol: 5 }]);
        assert!(chat.template.flags.listed && chat.template.flags.conversation);
        assert_eq!(chat.template.flags.ended_by, EndedBy::Requester);
        assert_eq!(chat.template.budget, budget);
        assert_eq!(chat.template.deadline, TemplateDeadline::Span(Duration::from_secs(deadline)));
        assert_eq!(chat.template.tracked, Some(priority));
        assert_eq!(
            chat.template.wake,
            Some(WakePolicy {
                results: ResultsWake::Each,
                words: WakeRule::Immediate,
                news: WakeRule::Immediate,
                notices: WakeRule::Never,
                questions: true,
                answers: true,
                timers: true,
            })
        );
        assert_eq!(
            chat.delegates.as_ref(),
            [Edge { recipe: name(b"person"), at_most: Some(3) }, Edge { recipe: name(b"plain"), at_most: None },]
        );
        let person = &recipe(&work, b"person").template;
        assert_eq!(person.executor, RecipeExecutor::Person(REQUESTER));
        assert_eq!(person.flags.ended_by, EndedBy::Result);
        assert_eq!(person.budget, TemplateBudget::Amount(100));
        assert_eq!(person.deadline, TemplateDeadline::Span(Duration::from_secs(60)));
        assert_eq!(person.tracked, Some(12));
        assert_eq!(person.wake, None);
        let Contract::Verdict { choices } = &person.contract else { panic!("person's labels make verdict choices") };
        assert_eq!(
            choices.iter().map(|choice| (choice.code, choice.words)).collect::<Box<[_]>>().as_ref(),
            [(1, RESULT_BYTES), (2, RESULT_BYTES), (3, RESULT_BYTES)]
        );
        let plain = &recipe(&work, b"plain").template;
        assert_eq!(plain.budget, TemplateBudget::Given);
        assert_eq!(plain.deadline, TemplateDeadline::Span(Duration::from_secs(420)));
        assert_eq!(plain.tracked, None);
        assert_eq!(
            plain.wake,
            Some(WakePolicy {
                words: WakeRule::Never,
                news: WakeRule::Never,
                notices: WakeRule::Never,
                results: ResultsWake::Never,
                questions: false,
                answers: false,
                timers: false,
            })
        );
    }
}

#[test]
fn missing_charters_and_oversize_change_text_are_refused() {
    let room = Room::new();
    let way = read_way(b"release", PROJECT.as_bytes()).unwrap();
    let mut input = Resolving { stock: false, ..room.input(&way.name, &WorkValues::EMPTY) };
    assert_eq!(resolve(&input, &way), Err(Unresolved::NoCharter(name(b"draft"))));
    let charters = project_charters();
    input.charters = &charters;
    assert_eq!(resolve(&input, &way), Err(Unresolved::NoCharter(name(b"build"))));
    let composed_keys = composed();
    input.composed = &composed_keys;
    let work = resolve(&input, &way).unwrap();
    // Additional patterns make a change text larger than either work text.
    let defaults = read_ways_toml(landing::DEFAULTS.as_bytes()).unwrap();
    input.ways = Some(&defaults);
    let with_rules = resolve(&input, &way).unwrap();
    let size = [b"goal".as_slice(), b"change"]
        .iter()
        .map(|row| text(&recipe(&with_rules, row).parameters, RECIPE_CHANGE).len())
        .max()
        .unwrap();
    assert!(size > text(&work.recipes.parameters, WORK_CLASSES).len());
    input.text_bytes = u32::try_from(size).unwrap();
    assert_eq!(resolve(&input, &way), Ok(with_rules));
    input.text_bytes = input.text_bytes.saturating_sub(1);
    assert_eq!(resolve(&input, &way), Err(Unresolved::TooLarge));
}

#[test]
fn a_roles_grant_may_tighten_a_landing_value_but_never_loosen_it() {
    let room = Room::new();
    let milestone = stock(b"milestone");
    let tighten = |words: &[u8]| read_grant(words).expect("a valid grant").expect("a grant");
    let may_tighten = tighten(b"Watch\n\nWays: milestone\nMay tighten: ci, up_to_date\n");
    let may_set = tighten(b"Watch\n\nWays: milestone\nMay set: ci\n");
    for (what, values, grant, expected) in [
        ("no value names nothing", WorkValues::EMPTY, &may_tighten, None),
        (
            "ci off under a granted tightening",
            WorkValues { ci: Some(false), ..WorkValues::EMPTY },
            &may_tighten,
            Some(b"ci: false would loosen true for base landing of recipe `goal`".as_slice()),
        ),
        (
            "up_to_date off under a granted tightening",
            WorkValues { up_to_date: Some(false), ..WorkValues::EMPTY },
            &may_tighten,
            Some(b"up_to_date: false would loosen true for base landing of recipe `goal`".as_slice()),
        ),
        ("ci on is a tightening", WorkValues { ci: Some(true), ..WorkValues::EMPTY }, &may_tighten, None),
        (
            "a grant that sets the value may loosen it",
            WorkValues { ci: Some(false), ..WorkValues::EMPTY },
            &may_set,
            None,
        ),
    ] {
        let input = room.input(&milestone.name, &values);
        let words = loosens(&input, &milestone, grant);
        assert_eq!(words.as_deref(), expected, "{what}");
    }
}
