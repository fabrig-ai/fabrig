//! A recorded way's path (temper/docs/design/domain/forge/change/branch-path.md, 2.1).
use super::*;
use temper_engine_domain_forge_change::Way as LandingWay;
use temper_engine_domain_forge_vocabulary::{
    GateLast, GatePattern, JudgeFreshness,
    settings::{Held, LandingRule, RuleApproval, RuleGate},
};
use temper_engine_domain_ways::{
    ASKED, Actor, Agent, FACTS, Gathered, Inputs, LABEL, NAME, NESTED_STOPS, NamedModel, OVER, Offer, Opens, Path,
    PathRules, Repository, Role, STOPS, Start, Step, Stop, VALUE, WHO, WORDS, candidate_start, derive, derive_offered,
    offered_stop_count, stop_count, way_start,
};

#[path = "../../src/tests/invariants.rs"]
#[expect(dead_code, reason = "this suite checks paths, not the table of floor rules")]
mod invariants;

const PROJECT_NUMBER: u32 = 7;
const FLOOR_RULE: u32 = 1;
const FLOOR_GATE: u32 = 1;
const FLOOR_REVIEW: Opens = Opens::Gate { number: FLOOR_GATE, charter: REVIEWER };
const FLOOR_OPEN: Opens = Opens::Rule { kind: 2, scope: PROJECT_NUMBER, number: FLOOR_RULE };
const OWNER_ROLE: u32 = 0;
const CHARTERS: [&[u8]; 4] = [b"draft", b"implementer", b"reviewer", b"data-safety-reviewer"];

pub(super) fn floor() -> Inputs {
    Inputs {
        branch: name(b"main"),
        repository: Some(Repository {
            host: name(b"forge"),
            owner: name(b"owner"),
            name: name(b"repository"),
            ci: true,
            checks: Box::default(),
            workflows: Box::default(),
            gates: Box::default(),
            tiers: Box::default(),
        }),
        rules: Box::new([Held {
            scope: PROJECT_NUMBER,
            number: FLOOR_RULE,
            rule: LandingRule {
                sets: Box::default(),
                pattern: GatePattern { segments: Box::new([name(b"branch")]), last: GateLast::Open(Box::default()) },
                enforce: true,
                ci: true,
                up_to_date: true,
                pull_request: true,
                gates: Box::new([RuleGate { number: FLOOR_GATE, blocking: true, freshness: JudgeFreshness::Clean }]),
                approvals: Box::default(),
            },
        }]),
        sets: Box::default(),
        start: Start::Chat,
        producer: IMPLEMENTER,
        reviewer: REVIEWER,
        by: LandingWay::Queue,
        roles: Box::new([Role { number: OWNER_ROLE, name: name(b"owner"), yours: true, holders: 1 }]),
        agents: Box::default(),
        models: Box::default(),
    }
}

pub(super) fn drawn(work: &Resolved, inputs: Inputs) -> Path {
    drawn_with_bound(work, inputs, STOPS)
}

pub(super) fn drawn_with_bound(work: &Resolved, inputs: Inputs, bound: usize) -> Path {
    let path = derive(&path_inputs(work, inputs));
    invariants::bounds_at(&path, bound);
    path
}

fn path_inputs(work: &Resolved, mut inputs: Inputs) -> Inputs {
    let mut reviewer = jig_test_profile::start_values::charter();
    reviewer.name = Some(name(b"reviewer"));
    reviewer.number = inputs.reviewer;
    inputs.start =
        Start::Way(Box::new(way_start(&work.recipes, &work.start, Some(&reviewer), None).expect("work lands")));
    inputs
}

fn stop(path: &Path, step: Step) -> &Stop {
    path.stops.iter().find(|stop| stop.step == step).expect("stop on the path")
}

fn drawn_stop(stop: &Stop) -> (&Actor, &Step, &[u8], bool, &[u8]) {
    (&stop.actor, &stop.step, &stop.words, stop.needed, &stop.over)
}

fn opens(recipe: &[u8]) -> Opens {
    Opens::Recipe(name(recipe))
}

#[test]
fn recorded_stock_ways_follow_the_same_stops_as_templates() {
    let room = Room::new();
    for (way, start, agents, reviews) in [
        (
            b"change".as_slice(),
            Start::Chat,
            &[(Step::Produce, b"change".as_slice()), (Step::Repair, b"change"), (Step::Resolve, b"change")][..],
            Some(opens(b"review")),
        ),
        (
            b"milestone".as_slice(),
            Start::Goal { charter: GOAL, design: false, close_out: false },
            &[(Step::Plan, b"goal".as_slice()), (Step::ProduceMany, b"change")][..],
            None,
        ),
    ] {
        let stock = stock(way);
        let work = resolve(&room.input(&stock.name, &WorkValues::EMPTY), &stock).expect("stock way resolves");
        let mut inputs = floor();
        inputs.rules = Box::new(Held::stock_project(PROJECT_NUMBER));
        let path = drawn(&work, inputs.clone());
        let template = derive(&Inputs { start, ..inputs });
        let ordinary = path.stops.iter().filter(|stop| stop.step != Step::Review);
        assert_eq!(ordinary.clone().count(), template.stops.len(), "{}", str::from_utf8(way).unwrap());
        for (got, template) in ordinary.zip(&template.stops) {
            let mut expected = drawn_stop(template);
            if reviews.is_some() && template.step == Step::Repair {
                expected.4 = b"tests, review";
            }
            assert_eq!(drawn_stop(got), expected, "{}", str::from_utf8(way).unwrap());
        }
        for (step, recipe) in agents {
            assert_eq!(stop(&path, step.clone()).opens, opens(recipe));
        }
        let review_opens = path.stops.iter().filter(|stop| stop.step == Step::Review).map(|stop| &stop.opens);
        assert_eq!(review_opens.collect::<Box<[_]>>().as_ref(), reviews.iter().collect::<Box<[_]>>().as_ref());
    }
}

#[test]
fn the_preview_shows_the_named_review_and_any_explicit_floor_review() {
    let room = Room::new();
    let recipe = stock(b"change");
    let work = resolve(&room.input(&recipe.name, &WorkValues::EMPTY), &recipe).unwrap();
    for (home_review, deployment, check, expected) in [
        (false, false, false, &[opens(b"review")][..]),
        (true, false, false, &[FLOOR_REVIEW, opens(b"review")][..]),
        (false, true, false, &[FLOOR_REVIEW, opens(b"review")][..]),
        (false, false, true, &[opens(b"review")][..]),
    ] {
        let mut inputs = floor();
        let [main, goal] = Held::stock_project(PROJECT_NUMBER);
        if deployment {
            inputs.rules = Box::new([Held { scope: 0, ..inputs.rules[0].clone() }, main, goal]);
        } else if !home_review {
            inputs.rules = Box::new([main, goal]);
        }
        if check {
            let repository = inputs.repository.as_mut().unwrap();
            repository.ci = false;
            repository.checks = Box::new([FLOOR_GATE]);
        }
        let inputs = path_inputs(&work, inputs);
        let path = derive(&inputs);
        invariants::bounds_at(&path, STOPS);
        assert_eq!(stop_count(&inputs), path.stops.len());
        let reviews: Box<[_]> =
            path.stops.iter().filter(|stop| stop.step == Step::Review).map(|stop| stop.opens.clone()).collect();
        assert_eq!(reviews.as_ref(), expected);
        let checks = path
            .stops
            .iter()
            .filter(|stop| {
                stop.step == Step::Check && stop.opens == Opens::Gate { number: FLOOR_GATE, charter: IMPLEMENTER }
            })
            .count();
        assert_eq!(checks, usize::from(check));
    }
}

fn project(room: &Room, change: &str, tasks: &str, defaults: Option<&str>) -> Resolved {
    let text = format!(
        r#"headline = "A change"
start = "change"
[tasks.change]
executor = "change"
into = "base"
producer = "build"
{change}
[tasks.build]
executor = {{ agent = "implementer" }}
contract = "change"
{tasks}"#
    );
    let way = read_way(b"example", text.as_bytes()).expect("project way reads");
    let ways = defaults.map(|text| read_ways_toml(text.as_bytes()).expect("defaults read"));
    resolve(
        &Resolving {
            ways: ways.as_ref(),
            stock: false,
            charters: &CHARTERS.map(name),
            ..room.input(&way.name, &WorkValues::EMPTY)
        },
        &way,
    )
    .expect("project way resolves")
}

#[test]
fn a_lensed_review_follows_the_floor_and_names_its_judge() {
    let room = Room::new();
    for (advisory, who) in
        [(false, "an agent · holds the change until it approves"), (true, "an agent · advises on the change")]
    {
        let work = project(
            &room,
            "gates = [\"safety\"]",
            &format!(
                r#"
[tasks.safety]
executor = {{ agent = "data-safety-reviewer", model = "claude-opus-5-5", effort = "xhigh" }}
contract = "verdict"
lens = "data safety"
advisory = {advisory}
"#
            ),
            None,
        );
        let path = drawn(&work, floor());
        let reviews: Box<[_]> = path.stops.iter().filter(|stop| stop.step == Step::Review).collect();
        let [floor, own] = reviews.as_ref() else { panic!("expected the floor and the lensed review") };
        assert_eq!(floor.opens, FLOOR_REVIEW);
        assert_eq!(own.opens, opens(b"safety"));
        assert_eq!(own.card.name.as_ref(), b"data-safety-reviewer");
        assert_eq!(own.card.who.as_ref(), who.as_bytes());
        let facts: Box<[_]> = own.card.facts.iter().map(|fact| (&*fact.label, &*fact.value)).collect();
        assert_eq!(facts.as_ref(), [(b"Model".as_slice(), "claude-opus-5-5 · xhigh".as_bytes())]);
    }
}

const CARD_WAY: &str = r#"headline = "A change with reviews"
start = "change"
[tasks.change]
executor = "change"
producer = "build"
gates = ["safety", "composed"]
[tasks.build]
executor = { agent = "implementer" }
contract = "change"
[tasks.safety]
executor = { agent = "reviewer" }
contract = "verdict"
[tasks.composed]
executor = { agent = { instructions = ["notes", "reviewer"] } }
contract = "verdict"
"#;

fn card_way_inputs() -> Inputs {
    let way = read_way(b"card-way", CARD_WAY.as_bytes()).expect("way with charter cards");
    let defaults = read_ways_toml(b"offer = ['card-way']\n").expect("catalogue offers the way without extra defaults");
    let charters = [
        (b"implementer".as_slice(), "Build the change. Then check it."),
        (b"reviewer", "Review the boundaries. Then check the checks."),
        (b"notes", "Consult the notes"),
    ]
    .map(|(name, instructions)| temper_protocol_temper_dir::read_project_charter(name, instructions).unwrap());
    let start = candidate_start(&way, &defaults, None, &charters).expect("landing way");
    Inputs { start: Start::Way(Box::new(start)), ..floor() }
}

fn recipe_stop<'a>(path: &'a Path, recipe: &[u8]) -> &'a Stop {
    let opens = opens(recipe);
    path.stops.iter().find(|stop| stop.opens == opens).expect("recipe stop")
}

#[test]
fn stops_explain_the_step_not_the_charter_and_keep_only_the_model() {
    let mut inputs = card_way_inputs();
    inputs.models = Box::new([NamedModel {
        name: name(b"implementer"),
        fact: temper_engine_domain_ways::Fact { label: name(b"Model"), value: name(b"test model") },
    }]);
    let path = derive(&inputs);
    let build = &recipe_stop(&path, b"change").card;
    assert_eq!(build.line.as_deref(), Some(b"It writes the change on its own branch.".as_slice()));
    assert_eq!(build.facts.as_ref(), [inputs.models[0].fact.clone()]);
    let review = &recipe_stop(&path, b"safety").card;
    assert_eq!(review.line.as_deref(), Some(b"It reads the change before it can land.".as_slice()));
}

#[test]
fn a_ways_and_floors_owners_sign_once_at_the_higher_count() {
    let room = Room::new();
    let work = project(&room, "landing = { approvals = [{ role = \"owner\", people = 2 }] }", "", None);
    let owner = RuleApproval { role: OWNER_ROLE, people: 1, freshness: JudgeFreshness::Clean };
    for (floor_asks, opening) in [
        (&[][..], opens(b"change")),
        (&[owner][..], Opens::Rule { kind: 2, scope: PROJECT_NUMBER, number: FLOOR_RULE }),
    ] {
        let mut inputs = floor();
        inputs.rules[0].rule.approvals = floor_asks.into();
        let path = drawn(&work, inputs);
        let approvals: Box<[_]> = path.stops.iter().filter(|stop| stop.step == Step::Approve).collect();
        assert_eq!(approvals.len(), 1);
        assert_eq!(approvals[0].opens, opening);
        assert_eq!(approvals[0].card.name.as_ref(), b"owner");
        assert_eq!(approvals[0].words.as_ref(), "you approve ×2".as_bytes());
    }
}

#[test]
fn ci_unless_only_docs_is_a_check_by_path() {
    let room = Room::new();
    let defaults = r#"offer = ["example"]
[defaults.landing.base]
ci = false
[[defaults.sets]]
name = "docs"
patterns = ["**/*.md", "docs/**"]
[[defaults.rules]]
sets = ["docs"]
unless_only = true
ci = true
"#;
    let work = project(&room, "", "", Some(defaults));
    let mut inputs = floor();
    inputs.rules[0].rule.ci = false;
    let path = drawn(&work, inputs);
    let checks: Box<[_]> = path.stops.iter().filter(|stop| stop.step == Step::Check).collect();
    // The check before the first repair and the check it goes back through.
    assert_eq!(checks.len(), 2);
    for check in checks {
        assert_eq!(check.over.as_ref(), b"by path");
        assert_eq!(check.opens, opens(b"change"));
    }
}

#[test]
fn work_that_lands_nothing_has_no_path() {
    let room = Room::new();
    for entry in ["executor = \"person\"", "executor = { agent = \"implementer\" }"] {
        // The disconnected change does not start just because the work records it.
        let text = format!(
            r#"headline = "A report"
start = "report"
[tasks.change]
executor = "change"
producer = "build"
[tasks.build]
executor = {{ agent = "implementer" }}
contract = "change"
[tasks.report]
{entry}"#
        );
        let way = read_way(b"report", text.as_bytes()).expect("nonlanding way reads");
        let work = resolve(&room.input(&way.name, &WorkValues::EMPTY), &way).expect("nonlanding way resolves");
        assert_eq!(way_start(&work.recipes, &work.start, None, None), None);
    }
}

fn offered_inputs(way: &Way, inputs: Inputs) -> Inputs {
    let ways = read_ways_toml(format!("offer = ['{}']", str::from_utf8(&way.name).unwrap()).as_bytes()).unwrap();
    let start = candidate_start(way, &ways, None, &[]).expect("the offered way lands");
    Inputs { start: Start::Way(Box::new(start)), ..inputs }
}

fn offer(way: &Way) -> Offer<'static> {
    let delegate = temper_protocol_ways::exit_kind(way) == Some(temper_protocol_ways::ExitKind::Delegate);
    Offer { delegate, delivery_hook: false, chat: None, project_chat: None }
}

fn offered_path(way: &Way, inputs: Inputs, bound: usize) -> Path {
    let path = derive_offered(&offered_inputs(way, inputs), offer(way));
    invariants::bounds_at(&path, bound);
    path
}

#[test]
fn a_handed_preview_names_the_chat_and_only_includes_a_listed_delivery_check() {
    let way = read_way(b"land", temper_protocol_ways::STOCK_LAND.text).unwrap();
    let inputs = offered_inputs(&way, floor());
    let chat = Agent {
        charter: GOAL,
        model: Some(name(b"chat model")),
        effort: None,
        usable: true,
        can: name(b"works in the chat's copy"),
        asked: name(b"Work together in the chat's copy."),
    };
    for delivery_hook in [false, true] {
        let path = derive_offered(&inputs, Offer { delivery_hook, chat: Some(&chat), ..offer(&way) });
        assert_eq!(path.stops.len(), offered_stop_count(&inputs, delivery_hook));
        let (prefix, landing) = path.stops.split_at(if delivery_hook { 4 } else { 3 });
        let expected = [
            (Actor::Person, Step::Ask, b"you talk".as_slice(), b"You and the agent work out what to do.".as_slice()),
            (Actor::Agent, Step::Produce, b"it makes", b"The agent makes the change in its own copy."),
            (Actor::Code, Step::Check, b"check", b"It runs when the agent offers the change."),
            (Actor::Person, Step::Approve, b"you accept", b"Nothing lands until you accept it."),
        ];
        let expected = expected.iter().filter(|(actor, _, _, _)| delivery_hook || *actor != Actor::Code);
        for (stop, (actor, step, words, line)) in prefix.iter().zip(expected) {
            assert_eq!(
                (&stop.actor, &stop.step, stop.words.as_ref(), stop.card.line.as_deref()),
                (actor, step, *words, Some(*line))
            );
            assert!(!stop.needed && stop.over.is_empty());
        }
        assert_eq!(prefix[1].opens, Opens::Charter(chat.charter));
        assert_eq!(prefix[1].card.who.as_ref(), "an agent · makes the change with you".as_bytes());
        assert!(prefix.last().unwrap().card.facts.is_empty());
        assert_eq!(prefix.last().unwrap().opens, Opens::Nothing);
        assert_eq!(landing.first().unwrap().words.as_ref(), b"CI");
        assert_eq!(landing.last().unwrap().words.as_ref(), b"main");
    }
    let recorded = derive(&inputs);
    assert_eq!(recorded.stops[0].words.as_ref(), b"you ask");
    assert_eq!(recorded.stops[1].words.as_ref(), b"produce");
    assert_eq!(recorded.stops[2].words.as_ref(), b"check");
}

#[test]
fn a_project_chat_names_its_charter_but_only_shows_its_model_as_a_fact() {
    let way = read_way(b"land", temper_protocol_ways::STOCK_LAND.text).unwrap();
    let defaults = read_ways_toml(
        br"offer = ['land']
[chat]
executor = { agent = 'planner' }
contract = 'report'
holds = ['copy']
conversation = true
",
    )
    .unwrap();
    let start = candidate_start(&way, &defaults, None, &[]).expect("Land starts a change");
    let inputs = Inputs { start: Start::Way(Box::new(start)), ..floor() };
    let chat = Agent {
        charter: GOAL,
        model: Some(name(b"chat model")),
        effort: Some(name(b"high")),
        usable: true,
        can: name(b"works in the chat's copy"),
        asked: name(b"Work together in the chat's copy."),
    };
    let path = derive_offered(&inputs, Offer { chat: Some(&chat), project_chat: Some(&defaults.chat), ..offer(&way) });
    let makes = &path.stops[1];
    assert_eq!(makes.opens, Opens::Charter(GOAL));
    assert_eq!(makes.card.name.as_ref(), b"planner");
    let [model] = makes.card.facts.as_ref() else { panic!("the model is the only fact on this stop") };
    assert_eq!((model.label.as_ref(), model.value.as_ref()), (b"Model".as_slice(), "chat model · high".as_bytes()));
}

#[test]
fn the_preview_renames_ci_but_not_its_review_repair_or_tiers() {
    use temper_engine_domain_forge_vocabulary::Follows;
    let way = stock(b"goal");
    let mut inputs = offered_inputs(&way, floor());
    inputs.repository.as_mut().unwrap().tiers = Box::new([temper_engine_domain_ways::Tier {
        name: name(b"quality"),
        follows: Follows::Goals,
        description: name(b"Run the goal's quality checks"),
    }]);
    let path = derive_offered(&inputs, offer(&way));
    let recorded = derive(&inputs);
    assert_eq!(recorded.stops.len(), path.stops.len());
    assert_eq!(path.stops[0].words.as_ref(), b"you talk");
    assert!(path.stops[0].card.facts.is_empty());
    assert_eq!((&path.stops[1].step, path.stops[1].words.as_ref()), (&Step::Plan, b"plan".as_slice()));
    assert_eq!((&path.stops[2].step, path.stops[2].words.as_ref()), (&Step::ProduceMany, "build ×n".as_bytes()));
    let ci: Box<[_]> = path.stops.iter().enumerate().filter(|(_, stop)| stop.words.as_ref() == b"CI").collect();
    assert!(ci.len() >= 2);
    assert_eq!(path.stops[ci[0].0 + 1].step, Step::Review);
    assert_eq!(path.stops[ci[1].0 - 1].step, Step::Repair);
    for (recorded, shown) in recorded.stops[3..].iter().zip(&path.stops[3..]) {
        if shown.card.name.as_ref() == b"CI" {
            assert_eq!(
                (&shown.actor, &shown.step, shown.words.as_ref()),
                (&Actor::Code, &Step::Check, b"CI".as_slice())
            );
            assert_eq!(recorded.words.as_ref(), b"check");
        } else {
            assert_eq!(shown, recorded);
        }
    }
    assert!(
        path.stops.iter().any(|stop| stop.opens == Opens::Tier(name(b"quality")) && stop.words.as_ref() == b"check")
    );
    assert!(path.stops.iter().any(|stop| stop.words.as_ref() == b"goal branch"));
    assert_eq!(path.stops.last().unwrap().words.as_ref(), b"main");
}

#[test]
fn a_branchless_gathering_repeats_from_plan_to_the_final_bar() {
    let room = Room::new();
    let way = stock(b"milestone");
    let path = offered_path(&way, floor(), STOPS);
    let end = path.stops.len() - 1;
    assert_eq!((&path.stops[0].step, path.stops[0].words.as_ref()), (&Step::Ask, b"you talk".as_slice()));
    assert_eq!(path.stops[1].step, Step::Plan);
    assert_eq!((path.stops[end].step.clone(), path.stops[end].words.as_ref()), (Step::Branch, b"main".as_slice()));
    assert_eq!(path.gathered, Some(Gathered { first: 1, end: u32::try_from(end).unwrap(), recipe: name(b"goal") }));

    let work = resolve(&room.input(&way.name, &WorkValues::EMPTY), &way).expect("stock Milestone resolves");
    assert_eq!(drawn(&work, floor()).gathered, path.gathered);
}

#[test]
fn a_milestone_branch_repeats_through_the_goals_landing_into_it() {
    let way = read_way(b"one-landing-milestone", ONE_LANDING_MILESTONE.as_bytes()).expect("the project's way reads");
    let path = offered_path(&way, floor(), NESTED_STOPS);
    let end = path.stops.iter().position(|stop| stop.step == Step::CatchUp && !stop.needed).unwrap();
    assert_eq!(path.stops[1].step, Step::Plan);
    assert!(path.stops[1..end].iter().any(|stop| stop.step == Step::Branch && stop.words.as_ref() == b"goal branch"));
    assert_eq!(
        (path.stops[end - 1].step.clone(), path.stops[end - 1].over.as_ref()),
        (Step::Merge, b"into milestone".as_slice())
    );
    assert_eq!(path.stops[end + 1].words.as_ref(), b"milestone branch");
    assert_eq!(path.gathered, Some(Gathered { first: 1, end: u32::try_from(end).unwrap(), recipe: name(b"goal") }));
}

#[test]
fn starts_that_are_not_gatherings_have_no_repeated_stops() {
    assert_eq!(offered_path(&stock(b"change"), floor(), STOPS).gathered, None);
    for start in [Start::Chat, Start::Goal { charter: GOAL, design: false, close_out: false }] {
        assert_eq!(derive(&Inputs { start, ..floor() }).gathered, None);
    }
}

// temper/docs/design/draft/ways-gallery.md, 2.6.
const ONE_LANDING_MILESTONE: &str = r#"format = 1
headline = "One big landing: goals gather on the milestone's branch"
start = "milestone"

[tasks.milestone]
executor = "gathering"
gathers = "goal"
holds = ["branch"]
lands = "whole"
into = "base"
gates = []
catch_up = "after-each-landing"
landing = { ci = true, up_to_date = true, approvals = [{ role = "owner", people = 1, freshness = "clean" }] }

[tasks.goal]
executor = { agent = "goal" }
contract = "report"
holds = ["branch"]
lands = "whole"
into = "parent"
gates = ["review"]
landing = { ci = true, up_to_date = true }
delegates = { change = { at_most = 40 } }

[tasks.change]
executor = "change"
into = "parent"
producer = "build"
gates = []
landing = { ci = false, up_to_date = false }

[tasks.build]
executor = { agent = "implementer" }
contract = "change"

[tasks.review]
executor = { agent = "reviewer" }
contract = "verdict"
"#;

fn resolve_path_fixture(room: &Room, word: &[u8], text: &str) -> Resolved {
    let way = read_way(word, text.as_bytes()).expect("path fixture reads");
    resolve(&room.input(&way.name, &WorkValues::EMPTY), &way).expect("path fixture resolves over deployment charters")
}

#[test]
fn one_landing_milestone_draws_its_branch_before_main() {
    use {
        Actor::{Agent, Bar, Code, Person},
        Opens::{Nothing, Queue},
        Step::*,
    };

    let work = resolve_path_fixture(&Room::new(), b"one-landing-milestone", ONE_LANDING_MILESTONE);
    for (yours, sign_off) in [(true, b"you approve".as_slice()), (false, b"an owner approves".as_slice())] {
        let mut inputs = floor();
        inputs.roles[0].yours = yours;
        let path = drawn_with_bound(&work, inputs, NESTED_STOPS);
        let stops: Box<[_]> = path.stops.iter().map(|stop| (drawn_stop(stop), &stop.opens)).collect();
        assert_eq!(
            stops.as_ref(),
            [
                ((&Person, &Draft, b"draft".as_slice(), false, b"".as_slice()), &Nothing),
                ((&Agent, &Plan, b"plan", false, b""), &opens(b"goal")),
                ((&Agent, &ProduceMany, "produce ×n".as_bytes(), false, b""), &opens(b"change")),
                // The change adds nothing to the stock floor, which still applies here.
                ((&Code, &Check, b"check", false, b""), &FLOOR_OPEN),
                ((&Agent, &Review, b"review", false, b""), &FLOOR_REVIEW),
                ((&Agent, &Repair, b"repair", true, b"tests, review"), &opens(b"change")),
                ((&Code, &Check, b"check", false, b""), &FLOOR_OPEN),
                ((&Code, &Conflict, b"conflict", true, b""), &Queue),
                ((&Agent, &Resolve, b"resolve", true, b""), &opens(b"change")),
                ((&Code, &Merge, b"merge", false, b"into goal"), &Queue),
                ((&Code, &CatchUp, b"catch up", true, b""), &Nothing),
                ((&Bar, &Branch, b"goal branch", false, b""), &Nothing),
                ((&Code, &Check, b"check", false, b""), &FLOOR_OPEN),
                // The goal's deployment reviewer is the same floor review, not an extra recipe stop.
                ((&Agent, &Review, b"review", false, b""), &FLOOR_REVIEW),
                ((&Code, &Conflict, b"conflict", true, b""), &Queue),
                ((&Agent, &Resolve, b"resolve", true, b""), &opens(b"goal")),
                ((&Code, &Merge, b"merge", false, b"into milestone"), &Queue),
                ((&Code, &CatchUp, b"catch up", false, b""), &Nothing),
                ((&Bar, &Branch, b"milestone branch", false, b""), &Nothing),
                ((&Code, &Check, b"check", false, b""), &FLOOR_OPEN),
                ((&Agent, &Review, b"review", false, b""), &FLOOR_REVIEW),
                ((&Person, &Approve, sign_off, false, b""), &opens(b"milestone")),
                ((&Code, &Conflict, b"conflict", true, b""), &Queue),
                ((&Agent, &Resolve, b"resolve", true, b""), &opens(b"milestone")),
                ((&Code, &Merge, b"merge", false, b""), &Queue),
                ((&Bar, &Branch, b"main", false, b""), &Nothing),
            ]
        );
        for (needed, expected) in [
            (
                true,
                b"It keeps the goal's branch up to date as the milestone's branch moves; a conflict goes to resolve."
                    .as_slice(),
            ),
            (false, b"It keeps the milestone's branch up to date as main moves; a conflict goes to resolve."),
        ] {
            let catch_up = path.stops.iter().find(|stop| stop.step == CatchUp && stop.needed == needed).unwrap();
            assert_eq!(catch_up.card.line.as_deref(), Some(expected));
            assert!(catch_up.card.facts.is_empty());
        }
    }
}

#[test]
fn when_needed_catch_up_is_drawn_as_needed() {
    let room = Room::new();
    let original = stock(b"milestone");
    let mut explicit = original.clone();
    for row in &mut explicit.tasks {
        if row.holds == Some(temper_protocol_temper_dir::Holding::Branch) {
            row.catch_up = Some(CatchUp::WhenNeeded);
        }
    }
    for way in [original, explicit] {
        let work = resolve(&room.input(&way.name, &WorkValues::EMPTY), &way).expect("the goal resolves");
        let path = drawn(&work, floor());
        let catches: Box<[_]> = path
            .stops
            .iter()
            .filter(|stop| stop.step == Step::CatchUp)
            .map(|stop| (stop.actor.clone(), stop.opens.clone(), stop.needed))
            .collect();
        assert_eq!(catches.as_ref(), &[(Actor::Code, Opens::Nothing, true)]);
    }
}

const GOAL_INTO_GOAL: &str = r#"headline = "A goal into another goal"
start = "parent"

[tasks.parent]
executor = { agent = "goal" }
holds = ["branch"]
delegates = { child = { at_most = 1 } }
gates = []
landing = { ci = false, up_to_date = true }

[tasks.child]
executor = { agent = "goal" }
holds = ["branch"]
into = "parent"
delegates = { change = { at_most = 2 } }
gates = []
landing = { ci = true, approvals = [{ role = "owner", people = 1 }] }

[tasks.change]
executor = "change"
into = "parent"
producer = "build"
gates = []

[tasks.build]
executor = { agent = "implementer" }
contract = "change"
"#;

#[test]
fn an_agents_child_branch_draws_before_the_parents() {
    use {
        Opens::{Nothing, Queue},
        Step::*,
    };

    let work = resolve_path_fixture(&Room::new(), b"goal-into-goal", GOAL_INTO_GOAL);
    let path = drawn_with_bound(&work, Inputs { rules: Box::default(), ..floor() }, NESTED_STOPS);
    let stops: Box<[_]> = path.stops.iter().map(|stop| (&stop.step, stop.words.as_ref(), &stop.opens)).collect();
    assert_eq!(
        stops.as_ref(),
        [
            (&Draft, b"draft".as_slice(), &Nothing),
            (&Plan, b"plan", &opens(b"parent")),
            (&ProduceMany, "produce ×n".as_bytes(), &opens(b"change")),
            (&Merge, b"merge", &Queue),
            (&CatchUp, b"catch up", &Nothing),
            (&Branch, b"goal branch", &Nothing),
            (&Check, b"check", &opens(b"child")),
            (&Repair, b"repair", &opens(b"child")),
            (&Check, b"check", &opens(b"child")),
            (&Approve, b"you approve", &opens(b"child")),
            (&Merge, b"merge", &Queue),
            (&CatchUp, b"catch up", &Nothing),
            (&Branch, b"goal branch", &Nothing),
            (&Conflict, b"conflict", &opens(b"parent")),
            (&Resolve, b"resolve", &opens(b"parent")),
            (&Merge, b"merge", &Queue),
            (&Branch, b"main", &Nothing),
        ]
    );
}

#[test]
fn nested_and_nonnested_paths_keep_their_own_stop_bounds() {
    let room = Room::new();
    let mut inputs = floor();
    // Enough distinct floor gates to fill either path before the final bars.
    let gate_count = u32::try_from(NESTED_STOPS).unwrap();
    inputs.rules[0].rule.gates =
        (0..gate_count).map(|number| RuleGate { number, blocking: true, freshness: JudgeFreshness::Clean }).collect();
    let nested = resolve_path_fixture(&room, b"one-landing-milestone", ONE_LANDING_MILESTONE);
    let milestone = stock(b"milestone");
    let ordinary =
        resolve(&room.input(&milestone.name, &WorkValues::EMPTY), &milestone).expect("stock milestone resolves");
    for (work, bound, bars) in [
        (nested, NESTED_STOPS, &[b"goal branch".as_slice(), b"milestone branch", b"main"][..]),
        (ordinary, STOPS, &[b"main".as_slice()][..]),
    ] {
        let path = drawn_with_bound(&work, inputs.clone(), bound);
        assert_eq!(path.stops.len(), bound);
        let drawn: Box<[_]> =
            path.stops.iter().filter(|stop| stop.step == Step::Branch).map(|stop| stop.words.as_ref()).collect();
        assert_eq!(drawn.as_ref(), bars);
    }
}

#[test]
fn the_nested_stop_count_includes_the_first_undrawn_stop() {
    // The gallery's 26 stops, plus two review gates on all three segments and a main-only sign-off.
    const PATH_STOPS: usize = 33;
    let work = resolve_path_fixture(&Room::new(), b"one-landing-milestone", ONE_LANDING_MILESTONE);
    let mut inputs = path_inputs(&work, floor());
    let extra_review = RuleGate { number: FLOOR_GATE + 1, blocking: false, freshness: JudgeFreshness::Clean };
    inputs.rules[0].rule.gates =
        Box::new([inputs.rules[0].rule.gates[0], extra_review, RuleGate { number: FLOOR_GATE + 2, ..extra_review }]);
    let mut main = inputs.rules[0].clone();
    main.number = FLOOR_RULE + 1;
    main.rule.pattern.last = GateLast::Exact(b"main".as_slice().into());
    main.rule.gates = Box::default();
    main.rule.approvals = [1].map(|role| RuleApproval { role, people: 1, freshness: JudgeFreshness::Clean }).into();
    inputs.rules = Box::new([inputs.rules[0].clone(), main]);
    assert_eq!((stop_count(&inputs), derive(&inputs).stops.len()), (PATH_STOPS, NESTED_STOPS));
}
