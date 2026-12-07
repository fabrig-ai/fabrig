#[path = "fuzzy/path.rs"]
mod path;
#[path = "fuzzy/recipe_choice.rs"]
mod recipe_choice;

use super::*;
use skein_lib::Rng;
use temper_protocol_temper_dir::{CatchUp, WayRule, WaysToml, write_change};

const SEEDS: u64 = 128;

#[test]
fn judged_way_records_resolve_twice_and_round_trip() {
    let room = Room::new();
    let charter_names = project_charters();
    let composed_keys = composed();
    for seed in 0..SEEDS {
        let case = generated_way(seed, false);
        let input = case.input(&room, &charter_names, &composed_keys);
        let work = resolve(&input, &case.way).expect("judged way with its charters resolves");
        assert_eq!(resolve(&input, &case.way), Ok(work.clone()), "seed {seed}");
        let chat =
            temper_engine_domain_ways::resolve_chat(&Resolving { name: name(b"chat"), ..input }, &case.defaults.chat)
                .expect("the project's chat resolves");
        let copy = recipe(&chat, b"chat");
        assert_eq!(copy.template.flags.ended_by, EndedBy::Result, "seed {seed}");
        assert_eq!(chat.recipes.recipes.len(), 1, "seed {seed}");
        assert!(copy.parameters.is_empty(), "seed {seed}");
        if let Some(exit) = &case.exit {
            let offer = temper_engine_domain_ways::capture_landing_exit(
                &temper_engine_domain_ways::ChangeResolving {
                    ways: input.ways,
                    stock: input.stock,
                    questions: input.questions,
                    values: &WorkValues::EMPTY,
                    charters: temper_engine_domain_ways::CharterNames {
                        project: input.charters,
                        composed: input.composed,
                        deployment: input.deployment,
                    },
                },
                exit,
                input.revision,
                input.text_bytes,
                Budgets::On,
            )
            .expect("the exit's recipe resolves independently");
            let handed = read_change(&offer.recipe).unwrap();
            assert!(handed.handed && handed.producer.is_none(), "seed {seed}");
        }
        let goal = case.way.tasks.iter().find(|row| row.name.as_ref() == b"goal").unwrap();
        let temper_protocol_temper_dir::Executor::Agent { llm: Some(expected), .. } = &goal.executor else {
            panic!("seed {seed}: generated goal names models");
        };
        let models = text(&recipe(&work, b"goal").parameters, RECIPE_LLM);
        assert_eq!(read_llm(models).as_ref(), Ok(expected), "seed {seed}");
        assert_eq!(write_llm(expected).as_ref(), models, "seed {seed}");
        assert_eq!(
            recipe(&work, b"goal").template.tracked,
            case.values.priority.or(case.priority).or(room.shapes[2].tracked),
            "seed {seed}"
        );
        let classes = text(&work.recipes.parameters, WORK_CLASSES);
        let expected_classes = case.way.reaches.as_ref().unwrap();
        assert_eq!(read_classes(classes).as_ref(), Ok(expected_classes), "seed {seed}");
        assert_eq!(write_classes(expected_classes).as_ref(), classes, "seed {seed}");
        for (row, expected) in [(b"goal".as_slice(), case.base), (b"change".as_slice(), case.held)] {
            let bytes = text(&recipe(&work, row).parameters, RECIPE_CHANGE);
            assert_eq!(write_change(&expected).as_ref(), bytes, "seed {seed}");
            assert_eq!(read_change(bytes), Ok(expected), "seed {seed}");
        }
    }
}

struct Case {
    way: Way,
    defaults: WaysToml,
    values: WorkValues,
    priority: Option<u32>,
    exit: Option<Way>,
    base: WayChange,
    parent: Option<WayChange>,
    held: WayChange,
}

impl Case {
    fn input<'a>(&'a self, room: &'a Room, charters: &'a [Name], composed: &'a [(Name, Name)]) -> Resolving<'a> {
        Resolving {
            ways: Some(&self.defaults),
            stock: false,
            charters,
            composed,
            ..room.input(&self.way.name, &self.values)
        }
    }
}

fn generated_way(seed: u64, gathering: bool) -> Case {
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
    let unless_only = rng.chance(500);
    let rule_member = if unless_only { "unless_only = true" } else { "" };
    let default_members = rng.chance(500);
    let default_gate = default_members
        .then(|| format!("advisory = true\nfreshness = \"{freshness_word}\"\nlens = \"Default review {seed}\"\n"));
    let default_gate = default_gate.as_deref().unwrap_or_default();
    let way_members = rng.chance(500);
    let mut way_text = PROJECT.replace("[tasks.change]", &format!("[tasks.change]\nquestions = \"{question_word}\""));
    if way_members {
        if !gathering {
            way_text = way_text.replace("[tasks.goal]", "[tasks.goal]\ngates = [\"way-review\"]");
        }
        way_text =
            format!("{way_text}advisory = true\nfreshness = \"{freshness_word}\"\nlens = \"Way review {seed}\"\n");
    }
    let priority = rng.chance(500).then(|| u32::try_from(rng.below(1_u64 << 32)).unwrap());
    if let Some(priority) = priority {
        way_text = way_text.replace("holds = [\"branch\"]", &format!("holds = [\"branch\"]\npriority = {priority}"));
    }
    let change_priority = rng.chance(500).then(|| u32::try_from(rng.below(1_u64 << 32)).unwrap());
    let start_priority = rng.chance(500).then(|| u32::try_from(rng.below(1_u64 << 32)).unwrap());
    let priority_line = change_priority.map(|priority| format!("priority = {priority}\n"));
    let (branch_share_line, branch_share) = generated_share(&mut rng);
    let (change_share_line, change_share) = generated_share(&mut rng);
    let priority_line = priority_line.as_deref().unwrap_or_default();
    let (catch_up_line, branch_catch_up) = generated_catch_up(&mut rng);
    way_text = way_text
        .replace("[tasks.goal]\n", &format!("[tasks.goal]\n{branch_share_line}{catch_up_line}"))
        .replace("[tasks.change]\n", &format!("[tasks.change]\n{change_share_line}{priority_line}"));
    let reaches = format!(
        "[reaches]\nwording = \"{class}\"\n[[reaches.narrow]]\nkind = \"findings\"\nwords = \"repair {seed}\"\nclass = \"decide\"\n"
    );
    let effort = if rng.chance(500) { ", effort = \"high\"" } else { "" };
    let pacing = if rng.chance(500) { ", speed = \"standard\"" } else { "" };
    let subs = if rng.chance(500) { ", sub_agents = [{ model = \"scout\" }]" } else { "" };
    let later = if rng.chance(500) { ", later = { model = \"follow-up\", effort = \"low\" }" } else { "" };
    let executor = format!("executor = {{ agent = \"draft\", model = \"model-{seed}\"{effort}{pacing}{subs}{later} }}");
    let mut way_text = way_text.replace("executor = { agent = \"draft\" }", &executor);
    let exit = rng.chance(500).then(|| stock(b"land"));
    let milestone_catch_up = if gathering {
        let (catch_up, mode) = generated_catch_up(&mut rng);
        let gates = if way_members { "gates = ['way-review']\n" } else { "" };
        way_text = way_text
            .replace("start = \"goal\"", "start = \"milestone\"")
            .replace("[tasks.goal]", "[tasks.goal]\ninto = 'parent'");
        way_text.push_str("[tasks.milestone]\nexecutor = 'gathering'\ngathers = 'goal'\nholds = ['branch']\n");
        way_text.push_str(gates);
        way_text.push_str(catch_up);
        mode
    } else {
        branch_catch_up
    };
    way_text.push_str(&reaches);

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
{rule_member}
ci = {rule_ci}
up_to_date = {rule_up_to_date}
approvals = [{{ role = {role}, people = 1, freshness = "{freshness_word}" }}]
gates = ["review"]
[tasks.review]
executor = {{ agent = "project-reviewer" }}
contract = "verdict"
{default_gate}
[chat]
executor = {{ agent = "draft" }}
holds = ["copy"]
conversation = true
"#
    );
    let defaults = read_ways_toml(defaults.as_bytes()).expect("seed generates judged defaults");
    let values =
        WorkValues { ci: explicit_ci, up_to_date: explicit_up_to_date, priority: start_priority, ..WorkValues::EMPTY };
    let expected = |into, producer: Option<GateCharter>, producer_recipe, priority, share, catch_up| {
        let replaces_default = way_members && into == Into::Base;
        let default = WayGate {
            from: GateFrom::Defaults,
            name: name(b"review"),
            charter: charter(b"project-reviewer", CharterScope::Project),
            path_only: path_only || replaces_default,
            llm: None,
            advisory: default_members,
            freshness: if default_members { freshness } else { Freshness::Clean },
            lens: default_members.then(|| format!("Default review {seed}").into_bytes().into()),
        };
        let gates = if replaces_default {
            vec![
                WayGate {
                    from: GateFrom::Way,
                    name: name(b"way-review"),
                    charter: charter(b"project-reviewer", CharterScope::Project),
                    path_only: false,
                    llm: None,
                    advisory: true,
                    freshness,
                    lens: Some(format!("Way review {seed}").into_bytes().into()),
                },
                default,
            ]
        } else {
            vec![default]
        };
        let questions = if producer.is_some() { questions } else { Questions::Up };
        WayChange {
            into,
            producer,
            handed: false,
            producer_recipe,
            producer_llm: None,
            questions,
            landing: ResolvedLanding {
                ci: into == Into::Base && explicit_ci.unwrap_or(true),
                up_to_date: into == Into::Base && explicit_up_to_date.unwrap_or(true),
                approvals: Box::default(),
            },
            gates: gates.into_boxed_slice(),
            rules: Box::new([WayRule {
                patterns: Box::new([name(pattern.as_bytes())]),
                unless_only,
                ci: rule_ci,
                up_to_date: rule_up_to_date,
                approvals: Box::new([approval]),
                gates: Box::new([name(b"review")]),
            }]),
            priority,
            share,
            catch_up,
        }
    };
    Case {
        way,
        defaults,
        values,
        priority,
        exit,
        base: expected(
            Into::Base,
            None,
            None,
            None,
            if gathering { None } else { branch_share.clone() },
            milestone_catch_up,
        ),
        parent: gathering.then(|| expected(Into::Parent, None, None, None, branch_share, branch_catch_up)),
        held: expected(
            Into::Parent,
            Some(charter(b"build", CharterScope::Composed)),
            Some(name(b"build")),
            change_priority,
            change_share,
            CatchUp::WhenNeeded,
        ),
    }
}

fn generated_catch_up(rng: &mut Rng) -> (&'static str, CatchUp) {
    match rng.below(3) {
        0 => ("", CatchUp::WhenNeeded),
        1 => ("catch_up = 'when-needed'\n", CatchUp::WhenNeeded),
        _ => ("catch_up = 'after-each-landing'\n", CatchUp::AfterEachLanding),
    }
}

fn generated_share(rng: &mut Rng) -> (Box<str>, Option<Share>) {
    match rng.below(3) {
        0 => ("".into(), None),
        1 => {
            ("share = { alone = true }\n".into(), Some(Share { alone: true, with: None, at_most: None, combine: None }))
        }
        _ => {
            let at_most = u16::try_from(rng.below(u64::from(u16::MAX)).saturating_add(1)).unwrap();
            let (word, combine) = if rng.chance(500) { ("merge", Combine::Merge) } else { ("squash", Combine::Squash) };
            (
                format!("share = {{ with = ['release'], at_most = {at_most}, combine = '{word}' }}\n").into_boxed_str(),
                Some(Share {
                    alone: false,
                    with: Some(Box::new([name(b"release")])),
                    at_most: Some(at_most),
                    combine: Some(combine),
                }),
            )
        }
    }
}
