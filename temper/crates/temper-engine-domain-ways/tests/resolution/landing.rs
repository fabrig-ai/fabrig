use super::*;
use jig_domain_core::test_access;

pub(super) const DEFAULTS: &str = r#"offer = ["release"]
[defaults]
landing = { base = { ci = true, up_to_date = false, approvals = [{ role = 81, people = 1 }] }, held = { ci = true, up_to_date = true, approvals = [{ role = 82, people = 1 }] } }
gates = { base = ["review"], held = [] }
[[defaults.sets]]
name = "docs"
patterns = ["docs/**", "README.md"]
[[defaults.sets]]
name = "crate"
patterns = ["temper/crates/temper-engine-domain-ways/src/**"]
[[defaults.rules]]
sets = ["crate", "docs"]
unless_only = true
ci = true
gates = ["review", "paths"]
approvals = [{ role = 90, people = 1 }]
[[defaults.rules]]
sets = ["docs"]
up_to_date = true
[tasks.review]
executor = { agent = "project-reviewer" }
contract = "verdict"
advisory = true
freshness = "exact"
lens = "State the compatibility risk"
[tasks.paths]
executor = { agent = "project-reviewer" }
contract = "verdict"
advisory = true
freshness = "exact"
lens = "Read every changed path"
"#;

fn change_context(config: &jig_domain_core::Config) -> jig_domain_tasks::RunContext {
    use jig_domain_tasks as tasks;
    let authority = jig_domain_core_vocabulary::translate::task_authority(
        &config.seed_projects[0].policy.policy.roles[0].authority,
    );
    tasks::RunContext {
        session_wake: false,
        session_kinds: tasks::Reasons::EMPTY,
        reasons: tasks::Reasons::FIRST,
        ended_by: EndedBy::Result,
        flags: Flags::PLAIN,
        llm: None,
        effort_names: None,
        payer: tasks::Payer::Party(1),
        task: 1,
        root: 1,
        depth: 0,
        goal: None,
        lineage: Box::new([]),
        served_chat: None,
        tracked: None,
        asked_requester: false,
        label: 0,
        closer: None,
        phase: tasks::Phase::Active(tasks::Active::Due),
        in_grace: false,
        milestone: 0,
        revisions: tasks::Revisions { hold: 0, spec: 0, person: 0 },
        placed: None,
        placed_person: None,
        waiting_for_room: None,
        due_reason: tasks::Why::Made,
        phase_since: skein_lib::Wall::EPOCH,
        held_since: None,
        last_activity: skein_lib::Wall::EPOCH,
        created_at: skein_lib::Wall::EPOCH,
        activity: 0,
        procedure_offered: None,
        procedure_pending: false,
        questions: Box::new([]),
        last_message: 0,
        inbox: Box::new([]),
        delegates: Box::new([]),
        ended_delegates: tasks::Endings::ZERO,
        references: Box::new([]),
        started_from: Box::new([]),
        dependencies: Box::new([]),
        added: Box::new([]),
        pending: Box::new([]),
        saved: Box::new([]),
        previous_attempt: 0,
        ever_turned: false,
        tries: tasks::Tries::NONE,
        invalid_result: None,
        project: 1,
        executor: tasks::Executor::Procedure { connector: FORGE, code: 1 },
        spec: tasks::Spec {
            job: None,
            asks: false,
            words: b"change".as_slice().into(),
            parameters: Box::new([]),
            inputs: Box::new([]),
        },
        recipe: None,
        recipes: None,
        work_root: None,
        work_charters: None,
        work_lineage: Box::new([]),
        contract: Contract::Report { words: RESULT_BYTES },
        requester: tasks::Party::Person(1),
        authority,
        handed_down: None,
        numbers: tasks::Numbers { budget: 20, spent: 0, spent_below: 0, reserved: 0 },
        tasks_left: 0,
        subscriptions: Box::new([]),
    }
}

#[test]
fn a_way_records_only_an_exact_project_copy_as_the_deployments_reviewer() {
    use jig_domain_core::{CharterPart, CoreRecord, ProjectCharter, ProjectCharters, Record, settings};
    use jig_domain_tasks::Reasons;
    use skein_lib::{Env, Time, Wall};
    use temper_engine_domain_forge_vocabulary::change_way::WayCharter;

    let mut config = jig_test_profile::config(1).core;
    let reviewer = &mut config.defaults.charters[0];
    let number = reviewer.number;
    reviewer.name = Some(b"reviewer".as_slice().into());
    reviewer.policy.instructions = b"Judge the change.\nJudge its tests.".as_slice().into();
    reviewer.parts = Box::new([CharterPart { on: Reasons::FIRST, instructions: b"Read the brief.".as_slice().into() }]);
    let context = change_context(&config);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: jig_test_profile::limits().engine };
    let cases = [
        ("identical", "", "reviewer", "Judge the change.\nJudge its tests.", "Read the brief.", "", true),
        ("outer LFs", "\n", "reviewer", "Judge the change.\nJudge its tests.", "Read the brief.", "", true),
        ("one byte", "", "reviewer", "Judge the change.\nJudge its Tests.", "Read the brief.", "", false),
        ("one part", "", "reviewer", "Judge the change.\nJudge its tests.", "Read the Brief.", "", false),
        ("another setting", "", "implementer", "Judge the change.\nJudge its tests.", "Read the brief.", "", false),
        ("trailing space", " \n", "reviewer", "Judge the change.\nJudge its tests.", "Read the brief.", "", false),
        ("carriage return", "\r\n", "reviewer", "Judge the change.\nJudge its tests.", "Read the brief.", "", false),
        ("lens", "", "reviewer", "Judge the change.\nJudge its tests.", "Read the brief.", "lens = 'data'", false),
        (
            "own model",
            "",
            "reviewer",
            "Judge the change.\nJudge its tests.",
            "Read the brief.",
            "model = 'scripted'",
            false,
        ),
    ];
    for (case, ending, settings, instructions, part, extra, shared) in cases {
        let mut config = config.clone();
        let reviewer = &mut config.defaults.charters[0];
        reviewer.policy.instructions = [&*reviewer.policy.instructions, ending.as_bytes()].concat().into();
        if case == "outer LFs" {
            reviewer.parts[0].instructions = b"\nRead the brief.\n".as_slice().into();
        }
        let mut rows = jig_test_profile::fixtures::seeded_project_rows(&config);
        let mut engine = jig_test_profile::new_engine(config, &env.limits).expect("engine with reviewer");
        let set = ProjectCharters {
            project: context.project,
            revision: 1,
            source: Box::new([]),
            charters: Box::new([ProjectCharter {
                runs: None,
                name: b"project-reviewer".as_slice().into(),
                settings: settings.as_bytes().into(),
                instructions: instructions.as_bytes().into(),
                parts: Box::new([CharterPart { on: Reasons::FIRST, instructions: part.as_bytes().into() }]),
            }]),
            composed: Box::new([]),
        };
        rows.push(Record::Core(CoreRecord::Settings(settings::Record::ProjectCharters(set))));
        temper_engine_step_kit::start::start_engine(&mut engine, &env, rows, false);
        assert!(test_access::core(&engine).project_charter_set(context.project, 1).is_some(), "{case}: set kept");
        let text = format!(
            r#"into = "base"
questions = "none"
rules = []
[landing]
ci = false
up_to_date = false
approvals = []
[[gates]]
from = "way"
name = "review"
charter = "project-reviewer"
scope = "project"
{extra}
"#,
        );
        let way = read_policy(test_access::core(&engine), &context, text.as_bytes(), number)
            .expect("recorded change policy")
            .way;
        let expected = if shared {
            WayCharter::Deployment(number)
        } else {
            WayCharter::Project(b"project-reviewer".as_slice().into())
        };
        assert_eq!(way.gates[0].charter, expected, "{case}");
        assert_eq!(way.shared_gate(number), shared.then_some(0), "{case}");
    }
}

#[test]
fn recorded_gate_policy_reaches_the_forge_and_keeps_legacy_defaults() {
    use temper_engine_domain_forge_change::Freshness;
    use temper_engine_domain_forge_vocabulary::change_way::WayCharter;

    let limits = jig_test_profile::limits().engine;
    let config = jig_test_profile::config(1).core;
    let context = change_context(&config);
    let core = jig_test_profile::new_core(config, &limits).expect("core for reading a project charter reference");
    let cases = [
        (
            ("advisory = true\nfreshness = \"clean\"\nlens = \"data safety\"", "unless_only = true"),
            ("recipe = 'implement'", Some(b"implement".as_slice())),
            (false, Freshness::Clean, Some(b"data safety".as_slice()), true),
        ),
        (("", ""), ("", None), (true, Freshness::Exact, None, false)),
    ];
    for ((gate_fields, rule_fields), (producer_field, recipe), expected) in cases {
        let text = format!(
            r#"into = "base"
questions = "none"
[producer]
charter = "implementer"
scope = "project"
{producer_field}
[landing]
ci = false
up_to_date = false
approvals = []
[[gates]]
from = "way"
name = "qualify"
charter = "reviewer"
scope = "project"
{gate_fields}
[[rules]]
patterns = ["docs/**"]
ci = true
up_to_date = false
approvals = []
gates = []
{rule_fields}
"#,
        );
        let way = read_policy(&core, &context, text.as_bytes(), REVIEWER).expect("recorded change policy reads").way;
        assert_eq!(way.producer, Some(WayCharter::Project(b"implementer".as_slice().into())));
        assert_eq!(way.producer_recipe.as_deref(), recipe);
        let [gate] = way.gates.as_ref() else { panic!("one recorded gate") };
        assert_eq!(gate.name.as_ref(), b"qualify");
        let [rule] = way.rules.as_ref() else { panic!("one recorded rule") };
        assert_eq!((gate.blocking, gate.freshness, gate.lens.as_deref(), rule.unless_only), expected);
        assert_eq!(gate.max_verdicts, None);
    }
}

#[test]
fn a_nested_changes_review_limit_survives_resolution_and_reaches_the_forge() {
    let room = Room::new();
    let file = PROJECT
        .replace("producer = \"build\"", "producer = \"build\"\ngates = [\"way-review\"]")
        .replace("contract = \"verdict\"", "contract = \"verdict\"\nmax_verdicts = 2");
    let way = read_way(b"release", file.as_bytes()).expect("way with a capped review");
    let resolved = resolve(
        &Resolving {
            stock: false,
            charters: &project_charters(),
            composed: &composed(),
            ..room.input(&way.name, &WorkValues::EMPTY)
        },
        &way,
    )
    .expect("nested review resolves");
    assert!(change(&resolved, b"goal").gates.iter().all(|gate| gate.max_verdicts.is_none()));
    let recipe = recipe(&resolved, b"change");
    let text = text(&recipe.parameters, RECIPE_CHANGE);
    let policy = read_change(text).expect("resolved text reads");
    assert_eq!(policy.into, Into::Parent);
    let [gate] = policy.gates.as_ref() else { panic!("one named review") };
    assert_eq!((gate.from, gate.name.as_ref(), gate.max_verdicts), (GateFrom::Way, b"way-review".as_slice(), Some(2)));

    let limits = jig_test_profile::limits().engine;
    let config = jig_test_profile::config(1).core;
    let mut context = change_context(&config);
    let core = jig_test_profile::new_core(config, &limits).expect("core for reading the recorded policy");
    context.recipes = Some(Box::new(resolved.recipes.clone()));
    let stored = read_policy(&core, &context, text, REVIEWER).expect("forge policy reads").way;
    let [gate] = stored.gates.as_ref() else { panic!("one forge review") };
    assert_eq!(
        (gate.name.as_ref(), gate.defaults, gate.blocking, gate.max_verdicts),
        (b"way-review".as_slice(), false, true, Some(2))
    );
}

struct Row {
    into: Into,
    layer: &'static str,
    defaults: &'static str,
    way: &'static str,
    work: WorkValues,
    expected: (bool, bool, Option<u32>),
}

const EMPTY: WorkValues = WorkValues::EMPTY;

fn base_landing_rows() -> [Row; 11] {
    [
        Row { into: Into::Base, layer: "stock", defaults: "", way: "", work: EMPTY, expected: (true, true, None) },
        Row {
            into: Into::Base,
            layer: "default CI",
            defaults: "ci = false",
            way: "",
            work: EMPTY,
            expected: (false, true, None),
        },
        Row {
            into: Into::Base,
            layer: "way CI",
            defaults: "ci = false",
            way: "ci = true",
            work: EMPTY,
            expected: (true, true, None),
        },
        Row {
            into: Into::Base,
            layer: "work CI",
            defaults: "ci = false",
            way: "ci = true",
            work: WorkValues { ci: Some(false), ..EMPTY },
            expected: (false, true, None),
        },
        Row {
            into: Into::Base,
            layer: "default freshness",
            defaults: "up_to_date = false",
            way: "",
            work: EMPTY,
            expected: (true, false, None),
        },
        Row {
            into: Into::Base,
            layer: "way freshness",
            defaults: "up_to_date = false",
            way: "up_to_date = true",
            work: EMPTY,
            expected: (true, true, None),
        },
        Row {
            into: Into::Base,
            layer: "work freshness",
            defaults: "up_to_date = false",
            way: "up_to_date = true",
            work: WorkValues { up_to_date: Some(false), ..EMPTY },
            expected: (true, false, None),
        },
        Row {
            into: Into::Base,
            layer: "default approvals",
            defaults: "approvals = [{ role = 7, people = 1 }]",
            way: "",
            work: EMPTY,
            expected: (true, true, Some(7)),
        },
        Row {
            into: Into::Base,
            layer: "way approvals retain default CI",
            defaults: "ci = false, approvals = [{ role = 7, people = 1 }]",
            way: "approvals = [{ role = 8, people = 1 }]",
            work: EMPTY,
            expected: (false, true, Some(8)),
        },
        Row {
            into: Into::Base,
            layer: "work approvals",
            defaults: "approvals = [{ role = 7, people = 1 }]",
            way: "approvals = [{ role = 8, people = 1 }]",
            work: WorkValues { approvals: Some(Box::new([approval(9)])), ..EMPTY },
            expected: (true, true, Some(9)),
        },
        Row {
            into: Into::Base,
            layer: "work clears approvals",
            defaults: "approvals = [{ role = 7, people = 1 }]",
            way: "approvals = [{ role = 8, people = 1 }]",
            work: WorkValues { approvals: Some(Box::new([])), ..EMPTY },
            expected: (true, true, None),
        },
    ]
}

fn held_landing_rows() -> [Row; 8] {
    [
        Row { into: Into::Parent, layer: "stock", defaults: "", way: "", work: EMPTY, expected: (false, false, None) },
        Row {
            into: Into::Parent,
            layer: "default CI",
            defaults: "ci = true",
            way: "",
            work: EMPTY,
            expected: (true, false, None),
        },
        Row {
            into: Into::Parent,
            layer: "way CI",
            defaults: "ci = true",
            way: "ci = false",
            work: EMPTY,
            expected: (false, false, None),
        },
        Row {
            into: Into::Parent,
            layer: "default freshness",
            defaults: "up_to_date = true",
            way: "",
            work: EMPTY,
            expected: (false, true, None),
        },
        Row {
            into: Into::Parent,
            layer: "way freshness",
            defaults: "up_to_date = true",
            way: "up_to_date = false",
            work: EMPTY,
            expected: (false, false, None),
        },
        Row {
            into: Into::Parent,
            layer: "default approvals",
            defaults: "approvals = [{ role = 7, people = 1 }]",
            way: "",
            work: EMPTY,
            expected: (false, false, Some(7)),
        },
        Row {
            into: Into::Parent,
            layer: "way approvals retain default CI",
            defaults: "ci = true, approvals = [{ role = 7, people = 1 }]",
            way: "approvals = [{ role = 8, people = 1 }]",
            work: EMPTY,
            expected: (true, false, Some(8)),
        },
        Row {
            into: Into::Parent,
            layer: "work cannot override held",
            defaults: "ci = true, up_to_date = true, approvals = [{ role = 7, people = 1 }]",
            way: "",
            work: WorkValues { ci: Some(false), up_to_date: Some(false), approvals: Some(Box::new([])), ..EMPTY },
            expected: (true, true, Some(7)),
        },
    ]
}

#[test]
fn landing_members_fall_through_independently_at_base_and_held() {
    let rows = base_landing_rows().into_iter().chain(held_landing_rows());
    let room = Room::new();
    let charter_names = project_charters();
    let composed_keys = composed();
    for row in rows {
        let (destination, section, recipe_name) = match row.into {
            Into::Base => ("base", "[tasks.goal]", b"goal".as_slice()),
            Into::Parent => ("held", "[tasks.change]", b"change".as_slice()),
        };
        // Inline tables keep approval rows intact while varying individual landing members.
        let defaults =
            format!("offer = [\"release\"]\n[defaults]\nlanding = {{ {destination} = {{ {} }} }}\n", row.defaults);
        let defaults = read_ways_toml(defaults.as_bytes()).unwrap();
        let source = PROJECT.replace(section, &format!("{section}\nlanding = {{ {} }}", row.way));
        let way = read_way(b"release", source.as_bytes()).unwrap();
        let input = Resolving {
            ways: Some(&defaults),
            stock: false,
            charters: &charter_names,
            composed: &composed_keys,
            ..room.input(&way.name, &row.work)
        };
        let work = resolve(&input, &way).unwrap();
        let landing = change(&work, recipe_name).landing;
        let expected = row.expected.2.map(approval).into_iter().collect::<Box<[_]>>();
        assert_eq!(
            (landing.ci, landing.up_to_date, landing.approvals.as_ref()),
            (row.expected.0, row.expected.1, expected.as_ref()),
            "{:?}: {}",
            row.into,
            row.layer
        );
    }
}

#[test]
fn change_text_always_writes_the_up_route() {
    let room = Room::new();
    let names = project_charters();
    let composed_keys = composed();
    let defaults = read_ways_toml(DEFAULTS.as_bytes()).unwrap();
    for (ways, member) in [(None, ""), (Some(&defaults), ""), (Some(&defaults), "questions = 'up'\n")] {
        let source = PROJECT.replace("[tasks.change]\n", &format!("[tasks.change]\n{member}"));
        let way = read_way(b"release", source.as_bytes()).unwrap();
        let work = resolve(
            &Resolving {
                ways,
                stock: false,
                charters: &names,
                composed: &composed_keys,
                ..room.input(&way.name, &WorkValues::EMPTY)
            },
            &way,
        )
        .unwrap();
        let recorded = text(&recipe(&work, b"change").parameters, RECIPE_CHANGE);
        assert!(recorded.starts_with(b"into = \"parent\"\nquestions = \"up\"\n"), "{recorded:?}");
    }
}

const WAY_GATE: &str = "gates = [\"way-review\"]";
const WAY_LENS: &str = "Check the data model";

#[test]
fn project_gates_path_rules_and_approvals_keep_their_layers() {
    let room = Room::new();
    let defaults = read_ways_toml(DEFAULTS.as_bytes()).unwrap();
    let held_defaults = read_ways_toml(DEFAULTS.replace("held = []", "held = [\"review\"]").as_bytes()).unwrap();
    let charter_names = project_charters();
    let composed_keys = composed();
    let cases = [
        ("stock fallback", "", "", None, Some(GateFrom::Defaults), None),
        ("project defaults", "", "", Some(&defaults), Some(GateFrom::Defaults), None),
        ("project held defaults", "", "", Some(&held_defaults), Some(GateFrom::Defaults), Some(GateFrom::Defaults)),
        ("way override", WAY_GATE, "", Some(&defaults), Some(GateFrom::Way), None),
        ("way clears unconditional gates", "gates = []", "gates = []", Some(&held_defaults), None, None),
        ("way replaces held gates", "", WAY_GATE, Some(&held_defaults), Some(GateFrom::Defaults), Some(GateFrom::Way)),
    ];
    for (case, goal_override, held_override, ways, base_from, held_from) in cases {
        let own = ways.is_some();
        let mut source = PROJECT
            .replace("[tasks.goal]", &format!("[tasks.goal]\n{goal_override}"))
            .replace("[tasks.change]", &format!("[tasks.change]\n{held_override}"));
        if goal_override == WAY_GATE || held_override == WAY_GATE {
            source = format!("{source}advisory = true\nfreshness = \"exact\"\nlens = \"{WAY_LENS}\"\n");
        }
        let way = read_way(b"release", source.as_bytes()).unwrap();
        let input = Resolving {
            ways,
            stock: false,
            charters: &charter_names,
            composed: &composed_keys,
            revision: 42,
            source: name(b"acme/shop at 1a2b3c4d5e6f"),
            ..room.input(&way.name, &WorkValues::EMPTY)
        };
        let work = resolve(&input, &way).unwrap();
        assert_eq!(work.recipes.revision, 42, "{case}");
        assert_eq!(work.recipes.name.as_ref(), b"release", "{case}");
        assert_eq!(work.recipes.source.as_ref(), b"acme/shop at 1a2b3c4d5e6f");
        assert_eq!(recipe(&work, b"build").template.executor, RecipeExecutor::Agent(RecipeCharter::Composed));
        let held = change(&work, b"change");
        assert_eq!(held.producer, Some(charter(b"build", CharterScope::Composed)));
        let base = change(&work, b"goal");
        for (change, from) in [(&base, base_from), (&held, held_from)] {
            assert_landing_gate(change, from, own, case);
            if own {
                assert_default_rules_and_gates(change, from, case);
            } else {
                assert!(change.rules.is_empty());
            }
        }
        if own {
            assert_eq!(work.approvals.as_ref(), [approval(81), approval(90), approval(82), approval(90)]);
        } else {
            assert!(work.approvals.is_empty());
        }
    }
}

fn assert_landing_gate(change: &WayChange, from: Option<GateFrom>, own: bool, case: &str) {
    let landing_gate = change.gates.iter().find(|gate| !gate.path_only);
    assert_eq!(landing_gate.map(|gate| gate.from), from, "{case}");
    if let Some(gate) = landing_gate {
        let (expected_name, expected_charter) = match gate.from {
            GateFrom::Way => (b"way-review".as_slice(), charter(b"project-reviewer", CharterScope::Project)),
            GateFrom::Defaults if own => (b"review".as_slice(), charter(b"project-reviewer", CharterScope::Project)),
            GateFrom::Defaults => (b"review".as_slice(), charter(b"reviewer", CharterScope::Deployment)),
        };
        assert_eq!(gate.name.as_ref(), expected_name, "{case}");
        assert_eq!(gate.charter, expected_charter, "{case}");
        if gate.from == GateFrom::Way {
            assert_eq!(
                (gate.advisory, gate.freshness, gate.lens.as_deref()),
                (true, Freshness::Exact, Some(WAY_LENS.as_bytes())),
                "{case}"
            );
        } else if !own {
            assert_eq!((gate.advisory, gate.freshness, gate.lens.as_deref()), (false, Freshness::Clean, None));
        }
    }
}

fn assert_default_rules_and_gates(change: &WayChange, from: Option<GateFrom>, case: &str) {
    const DEFAULT_RULES: usize = 2; // DEFAULTS names two rules, one of each coverage form.
    assert_eq!(change.rules.len(), DEFAULT_RULES, "{case}");
    assert!(change.rules[0].unless_only, "{case}");
    assert!(!change.rules[1].unless_only, "{case}");
    assert_eq!(
        change.rules[0].patterns.as_ref(),
        [name(b"temper/crates/temper-engine-domain-ways/src/**"), name(b"docs/**"), name(b"README.md")]
    );
    assert_eq!(change.rules[0].gates.as_ref(), [name(b"review"), name(b"paths")]);
    assert_eq!(change.gates.iter().filter(|gate| gate.from == GateFrom::Defaults).count(), 2);
    for gate in change.gates.iter().filter(|gate| gate.from == GateFrom::Defaults) {
        let paths = gate.name.as_ref() == b"paths";
        assert_eq!(gate.path_only, paths || from != Some(GateFrom::Defaults), "{case}");
        let lens = if paths { "Read every changed path" } else { "State the compatibility risk" };
        assert_eq!(
            (gate.advisory, gate.freshness, gate.lens.as_deref()),
            (true, Freshness::Exact, Some(lens.as_bytes())),
            "{case}"
        );
    }
}

fn read_policy(
    core: &jig_domain_core::Core,
    context: &jig_domain_core::tasks::RunContext,
    text: &[u8],
    reviewer: u32,
) -> Option<temper_engine_domain_ways::work::change::RecordedChange> {
    use temper_engine_domain_ways::work::change::{self, Policy};
    let mut charters = temper_engine_domain_ways::work::models::Offers::new();
    for &number in &core.settings.current().offered_charters() {
        if let Some(offered) = core.charter(number) {
            charters.push(offered);
        }
    }
    let words = core.charter(reviewer).map(|charter| temper_protocol_temper_dir::FloorReviewer {
        name: charter.name.clone(),
        instructions: charter.policy.instructions.clone(),
        parts: charter.parts.clone(),
    });
    let revision = context.work_charters.unwrap_or_else(|| core.project_charters(context.project));
    let set = core.project_charter_set(context.project, revision);
    change::read(
        Policy {
            charters: charters.view(),
            reviewer: words.as_ref(),
            models: &core.settings.configured().models,
            set,
            work: context.recipes.as_ref().map(|work| work.name.as_ref()),
            exit: None,
        },
        context,
        text,
        None,
        reviewer,
    )
}
