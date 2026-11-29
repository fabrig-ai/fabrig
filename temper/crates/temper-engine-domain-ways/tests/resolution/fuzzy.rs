#[path = "fuzzy/recipe_choice.rs"]
mod recipe_choice;

use super::*;
use skein_lib::Rng;
use temper_protocol_temper_dir::{WayRule, write_change};

const SEEDS: u64 = 128;

#[test]
fn judged_way_records_resolve_twice_and_round_trip() {
    let room = Room::new();
    let charter_names = project_charters();
    let composed_keys = composed();
    for seed in 0..SEEDS {
        let mut rng = Rng::new(seed);
        let explicit_ci = rng.chance(500).then(|| rng.chance(500));
        let explicit_up_to_date = rng.chance(500).then(|| rng.chance(500));
        let rule_ci = rng.chance(500);
        let rule_up_to_date = rng.chance(500);
        let path_only = rng.chance(500);
        let role = u32::try_from(rng.below(100)).unwrap();
        let freshness = if rng.chance(500) { Freshness::Clean } else { Freshness::Exact };
        let freshness_word = if freshness == Freshness::Clean { "clean" } else { "exact" };
        let approval = Approval { role, people: 1, freshness };
        let pattern = if rng.chance(500) { "src/**" } else { "README.md" };
        let questions = if rng.chance(500) { Questions::Up } else { Questions::None };
        let question_word = if questions == Questions::Up { "up" } else { "none" };
        let class = if rng.chance(500) { "ask" } else { "decide" };
        let gates = if path_only { "[]" } else { "[\"review\"]" };
        let priority = rng.chance(500).then(|| u32::try_from(rng.below(1_u64 << 32)).unwrap());
        let mut way_text =
            PROJECT.replace("[tasks.change]", &format!("[tasks.change]\nquestions = \"{question_word}\""));
        if let Some(priority) = priority {
            way_text =
                way_text.replace("holds = [\"branch\"]", &format!("holds = [\"branch\"]\npriority = {priority}"));
        }
        let reaches = format!(
            "[reaches]\nwording = \"{class}\"\n[[reaches.narrow]]\nkind = \"findings\"\nwords = \"repair {seed}\"\nclass = \"decide\"\n"
        );
        let effort = if rng.chance(500) { ", effort = \"high\"" } else { "" };
        let speed = if rng.chance(500) { ", speed = \"standard\"" } else { "" };
        let subs = if rng.chance(500) { ", sub_agents = [{ model = \"scout\" }]" } else { "" };
        let later = if rng.chance(500) { ", later = { model = \"follow-up\", effort = \"low\" }" } else { "" };
        let executor =
            format!("executor = {{ agent = \"draft\", model = \"model-{seed}\"{effort}{speed}{subs}{later} }}");
        let way_text = [way_text.replace("executor = { agent = \"draft\" }", &executor), reaches.clone()].concat();
        let way = read_way(b"release", way_text.as_bytes()).expect("seed generates a judged way");
        let defaults = format!(
            r#"offer = ["release"]
[defaults]
gates = {{ base = {gates}, held = {gates} }}
[[defaults.sets]]
name = "focus"
patterns = ["{pattern}"]
[[defaults.rules]]
sets = ["focus"]
ci = {rule_ci}
up_to_date = {rule_up_to_date}
approvals = [{{ role = {role}, people = 1, freshness = "{freshness_word}" }}]
gates = ["review"]
[tasks.review]
executor = {{ agent = "project-reviewer" }}
contract = "verdict"
"#
        );
        let defaults = read_ways_toml(defaults.as_bytes()).expect("seed generates judged defaults");
        let values = WorkValues { ci: explicit_ci, up_to_date: explicit_up_to_date, ..WorkValues::EMPTY };
        let input = Resolving {
            ways: Some(&defaults),
            stock: false,
            charters: &charter_names,
            composed: &composed_keys,
            ..room.input(&way, &values)
        };
        let work = resolve(&input).expect("judged way with its charters resolves");
        assert_eq!(resolve(&input), Ok(work.clone()), "seed {seed}");
        let goal = way.tasks.iter().find(|row| row.name.as_ref() == b"goal").unwrap();
        let temper_protocol_temper_dir::Executor::Agent { llm: Some(expected), .. } = &goal.executor else {
            panic!("seed {seed}: generated goal names models");
        };
        let models = text(&recipe(&work, b"goal").parameters, RECIPE_LLM);
        assert_eq!(read_llm(models).as_ref(), Ok(expected), "seed {seed}");
        assert_eq!(write_llm(expected).as_ref(), models, "seed {seed}");
        assert_eq!(recipe(&work, b"goal").template.tracked, priority.or(room.shapes[2].tracked), "seed {seed}");
        let classes = text(&work.recipes.parameters, WORK_CLASSES);
        let expected_classes = way.reaches.as_ref().unwrap();
        assert_eq!(read_classes(classes).as_ref(), Ok(expected_classes), "seed {seed}");
        assert_eq!(write_classes(expected_classes).as_ref(), classes, "seed {seed}");
        for (row, into, producer) in [
            (b"goal".as_slice(), Into::Base, None),
            (b"change".as_slice(), Into::Parent, Some(charter(b"build", CharterScope::Composed))),
        ] {
            let bytes = text(&recipe(&work, row).parameters, RECIPE_CHANGE);
            let expected = WayChange {
                into,
                producer,
                producer_llm: None,
                questions: if into == Into::Parent { questions } else { Questions::Up },
                landing: ResolvedLanding {
                    ci: into == Into::Base && explicit_ci.unwrap_or(true),
                    up_to_date: into == Into::Base && explicit_up_to_date.unwrap_or(true),
                    approvals: Box::default(),
                },
                gates: Box::new([WayGate {
                    from: GateFrom::Defaults,
                    name: name(b"review"),
                    charter: charter(b"project-reviewer", CharterScope::Project),
                    path_only,
                    llm: None,
                }]),
                rules: Box::new([WayRule {
                    patterns: Box::new([name(pattern.as_bytes())]),
                    ci: rule_ci,
                    up_to_date: rule_up_to_date,
                    approvals: Box::new([approval]),
                    gates: Box::new([name(b"review")]),
                }]),
            };
            assert_eq!(write_change(&expected).as_ref(), bytes, "seed {seed}");
            assert_eq!(read_change(bytes), Ok(expected), "seed {seed}");
        }
    }
}
