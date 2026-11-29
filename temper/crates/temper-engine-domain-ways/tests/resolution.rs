//! Work recipe resolution (temper/docs/design/domain/ways/README.md, 3–6).
#![cfg(test)]
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "ordinary test code builds named fixtures and checks records"
)]

#[path = "resolution/fuzzy.rs"]
mod fuzzy;
#[path = "resolution/landing.rs"]
mod landing;

use jig_domain_core_vocabulary::{GATHERING, RECURRING, settings::templates::Template};
use jig_domain_tasks::{
    Closer, Contract, EndedBy, Flags, Parameter, PersonAddress, RecipeCharter, RecipeExecutor, ResultsWake, Symbol,
    TemplateBudget, TemplateDeadline, WakePolicy, WakeRule, recipes::Edge,
};
use skein_lib::Duration;
use temper_engine_domain_ways::{
    RECIPE_CHANGE, RECIPE_OFFERS, Resolved, Resolving, Unresolved, WORK_CLASSES, WORK_LANDING, WorkDeadline,
    WorkValues, resolve,
};
use temper_protocol_reaches::{Class, Classes, Kind, Subject, Way as ReachWay};
use temper_protocol_temper_dir::{
    Approval, CharterScope, Freshness, GateCharter, GateFrom, Into, Name, Questions, ResolvedLanding, Way, WayChange,
    WayGate, read_change, read_classes, read_way, read_ways_toml, stock_ways, write_classes,
};

const FORGE: u16 = 27;
const REQUESTER: PersonAddress = PersonAddress::Person(830);
const RECIPE_TEXT_BYTES: u32 = 160_000;
const IMPLEMENTER: u32 = 21;
const REVIEWER: u32 = 35;
const GOAL: u32 = 13;
const PAIR: u32 = 17;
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
    classes: Classes,
}

impl Room {
    fn new() -> Self {
        let goal = Template {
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
            label: 101,
            grace: Some(Duration::from_secs(5)),
            flags: Flags { ended_by: EndedBy::Requester, conversation: true, ..Flags::PLAIN },
            resources: Box::new([Symbol { connector: 48, symbol: 5 }]),
            ..goal.clone()
        };
        let milestone = Template {
            number: 8,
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
                (name(b"pair"), PAIR),
            ],
            classes: Classes::stock(ReachWay::AgentsReview),
        }
    }

    fn input<'a>(&'a self, way: &'a Way, values: &'a WorkValues) -> Resolving<'a> {
        Resolving {
            way,
            ways: None,
            stock: true,
            name: way.name.clone(),
            source: name(b"stock at temper-engine VERSION"),
            revision: 0,
            questions: Questions::Up,
            classes: &self.classes,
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
fn stock_ways_resolve_their_procedures_and_deployment_charters() {
    let room = Room::new();
    let hand = stock(b"hand-it-over");
    let values = WorkValues { ci: Some(true), approvals: Some(Box::new([])), ..WorkValues::EMPTY };
    let work = resolve(&room.input(&hand, &values)).unwrap();
    assert_eq!(work.start.as_ref(), b"change");
    assert_eq!(work.recipes.name.as_ref(), b"hand-it-over");
    assert_eq!(work.recipes.source.as_ref(), b"stock at temper-engine VERSION");
    assert_eq!(work.recipes.revision, 0);
    assert_eq!(work.recipes.recipes.len(), 3);
    for row in &work.recipes.recipes {
        assert!(row.delegates.is_empty());
        assert!(row.gathers.is_none());
    }
    assert_eq!(recipe(&work, b"change").template.executor, RecipeExecutor::Procedure { connector: FORGE, code: 2 });
    assert_eq!(
        change(&work, b"change"),
        WayChange {
            handed: false,
            into: Into::Base,
            producer: Some(charter(b"implementer", CharterScope::Deployment)),
            questions: Questions::Up,
            landing: ResolvedLanding { ci: true, up_to_date: true, approvals: Box::default() },
            gates: Box::new([WayGate {
                from: GateFrom::Way,
                name: name(b"review"),
                charter: charter(b"reviewer", CharterScope::Deployment),
                path_only: false,
            }]),
            rules: Box::default(),
        }
    );
    for (agent, number) in [(b"build".as_slice(), IMPLEMENTER), (b"review", REVIEWER)] {
        assert_eq!(recipe(&work, agent).template.executor, RecipeExecutor::Agent(RecipeCharter::Deployment(number)));
        assert!(recipe(&work, agent).parameters.is_empty());
    }
    assert_eq!(text(&work.recipes.parameters, WORK_CLASSES), write_classes(&room.classes).as_ref());
    assert_eq!(text(&work.recipes.parameters, WORK_LANDING), b"[landing]\nci = true\napprovals = []\n");

    let milestone = stock(b"milestone");
    let work = resolve(&room.input(&milestone, &WorkValues::EMPTY)).unwrap();
    assert_eq!(work.recipes.recipes.len(), 4);
    let gathering = recipe(&work, b"milestone");
    assert_eq!(gathering.template.executor, RecipeExecutor::Procedure { connector: RECURRING, code: GATHERING });
    assert_eq!(gathering.template.flags.ended_by, EndedBy::Requester);
    assert_eq!(gathering.template.label, 108);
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
    assert!(goal.landing.ci && goal.landing.up_to_date);
    assert!(goal.gates.is_empty());
    let held = change(&work, b"change");
    assert_eq!(held.into, Into::Parent);
    assert!(!held.landing.ci && !held.landing.up_to_date);
    assert!(held.gates.is_empty());
    assert_eq!(
        recipe(&work, b"build").template.executor,
        RecipeExecutor::Agent(RecipeCharter::Deployment(IMPLEMENTER))
    );
}

#[test]
fn named_pair_chat_resolves_a_non_delegating_copy_and_its_handed_change() {
    use jig_domain_tasks as tasks;
    use temper_engine_domain_forge_vocabulary::COPY_SYMBOL;
    use temper_engine_domain_ways::work::{
        Refusal, budget,
        offers::{Catalog, offerings, select},
    };
    use temper_protocol_temper_dir::Command;
    let ways = offerings(Ok(Catalog::Stock), None, 480);
    let pair = ways.offered.iter().find(|way| way.name.as_ref() == b"pair").expect("Pair is offered");
    assert_eq!(pair.command, Some(Command::Chat));
    assert!(!pair.default);
    assert!(matches!(select(b"test", &Catalog::Stock, None, Command::Chat), Err(Refusal::NotOffered(_))));
    for command in [Command::Goal, Command::Change] {
        assert!(matches!(select(b"test", &Catalog::Stock, Some(b"pair"), command), Err(Refusal::NotFitting(_))));
    }
    let way = select(b"test", &Catalog::Stock, Some(b"pair"), Command::Chat).expect("Pair fits a named chat");
    let room = Room::new();
    let work = resolve(&room.input(&way, &WorkValues::EMPTY)).unwrap();
    assert_eq!(work.start.as_ref(), b"pair");
    let copy = recipe(&work, b"pair");
    assert_eq!(copy.template.executor, RecipeExecutor::Agent(RecipeCharter::Deployment(PAIR)));
    assert_eq!(copy.template.flags.ended_by, EndedBy::Result);
    assert!(copy.template.flags.conversation && copy.template.flags.listed);
    assert_eq!(copy.template.tracked, None);
    assert_eq!(copy.template.resources.as_ref(), [Symbol { connector: FORGE, symbol: COPY_SYMBOL }]);
    assert_eq!(copy.template.contract, Contract::Report { words: RESULT_BYTES });
    assert_eq!(text(&copy.parameters, RECIPE_OFFERS), b"land");
    let mut authority = tasks::Authority {
        tools: tasks::Tools(514),
        models: tasks::Models::ALL,
        grants: Box::default(),
        delegation: tasks::Delegation {
            kinds: Box::new([tasks::AuthorityExecutor::Charter(PAIR)]),
            tasks: 20,
            depth: u32::MAX,
        },
        budget: tasks::Budget { spend: 1234, deadline: None },
        notes: tasks::Scopes(0),
        note_resources: Box::default(),
    };
    let _budget = budget(&mut authority, copy, None);
    assert_eq!(authority.delegation.depth, 0, "even a leaf needs one level");
    let land = recipe(&work, b"land");
    assert_eq!(land.template.executor, RecipeExecutor::Procedure { connector: FORGE, code: 2 });
    assert_eq!(
        change(&work, b"land"),
        WayChange {
            into: Into::Base,
            handed: true,
            producer: None,
            questions: Questions::Up,
            landing: ResolvedLanding { ci: true, up_to_date: true, approvals: Box::default() },
            gates: Box::default(),
            rules: Box::default(),
        }
    );
}

#[test]
fn classes_follow_way_then_defaults_then_kind_eight_without_the_floor() {
    use temper_protocol_reaches::{Item, PathSet};
    let room = Room::new();
    let input_classes = Classes {
        items: Box::new([
            Item { subject: Subject::Kind(Kind::Wording), words: name(b""), class: Class::Decide },
            Item { subject: Subject::Set(1), words: name(b"docs / conventions"), class: Class::Ask },
        ]),
        sets: Box::new([PathSet { number: 1, name: name(b"docs"), patterns: Box::new([name(b"docs/**")]) }]),
    };
    let defaults = read_ways_toml(b"offer = [\"release\"]\n[defaults.reaches]\nwording = \"ask\"\n").unwrap();
    let charter_names = project_charters();
    let composed_keys = composed();
    for (way_classes, use_defaults, expected) in [
        ("", false, Class::Decide),
        ("", true, Class::Ask),
        ("[reaches]\n", true, Class::AskAway),
        ("[reaches]\nwording = \"decide\"\n", true, Class::Decide),
    ] {
        let way = read_way(b"release", [PROJECT, way_classes].concat().as_bytes()).unwrap();
        let work = resolve(&Resolving {
            ways: use_defaults.then_some(&defaults),
            stock: false,
            classes: &input_classes,
            charters: &charter_names,
            composed: &composed_keys,
            ..room.input(&way, &WorkValues::EMPTY)
        })
        .unwrap();
        let classes = read_classes(text(&work.recipes.parameters, WORK_CLASSES)).unwrap();
        assert_eq!(classes.class_of(Subject::Kind(Kind::Wording)), expected, "{way_classes:?}, {use_defaults}");
        assert!(classes.sets.is_empty());
        assert_eq!(classes.items.len(), 7);
    }
}

#[test]
fn sparse_kind_eight_preserves_twenty_narrows_only_in_work_records() {
    use temper_protocol_reaches::{ITEMS, Item};
    let room = Room::new();
    let way = read_way(b"release", PROJECT.as_bytes()).unwrap();
    let charters = project_charters();
    let keys = composed();
    let classes = Classes {
        items: (0..ITEMS)
            .map(|index| Item {
                subject: Subject::Kind(Kind::Findings),
                class: Class::Decide,
                words: format!("routine red {index}").into_bytes().into(),
            })
            .collect(),
        sets: Box::default(),
    };
    let work = resolve(&Resolving {
        stock: false,
        classes: &classes,
        charters: &charters,
        composed: &keys,
        ..room.input(&way, &WorkValues::EMPTY)
    })
    .unwrap();
    let text = text(&work.recipes.parameters, WORK_CLASSES);
    let resolved = read_classes(text).unwrap();
    let (kinds, narrows) = resolved.items.split_at(7);
    assert!(kinds.iter().all(|kind| kind.words.is_empty() && kind.class == Class::AskAway));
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
        let work = resolve(&Resolving { stock: false, charters: &charters, ..room.input(&way, values) }).unwrap();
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
        assert_eq!(plain.deadline, TemplateDeadline::Given);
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
    let mut input = Resolving { stock: false, ..room.input(&way, &WorkValues::EMPTY) };
    assert_eq!(resolve(&input), Err(Unresolved::NoCharter(name(b"draft"))));
    let charters = project_charters();
    input.charters = &charters;
    assert_eq!(resolve(&input), Err(Unresolved::NoCharter(name(b"build"))));
    let composed_keys = composed();
    input.composed = &composed_keys;
    let work = resolve(&input).unwrap();
    // Additional patterns make a change text larger than either work text.
    let defaults = read_ways_toml(landing::DEFAULTS.as_bytes()).unwrap();
    input.ways = Some(&defaults);
    let with_rules = resolve(&input).unwrap();
    let size = [b"goal".as_slice(), b"change"]
        .iter()
        .map(|row| text(&recipe(&with_rules, row).parameters, RECIPE_CHANGE).len())
        .max()
        .unwrap();
    assert!(size > text(&work.recipes.parameters, WORK_CLASSES).len());
    input.text_bytes = u32::try_from(size).unwrap();
    assert_eq!(resolve(&input), Ok(with_rules));
    input.text_bytes = input.text_bytes.saturating_sub(1);
    assert_eq!(resolve(&input), Err(Unresolved::TooLarge));
}
