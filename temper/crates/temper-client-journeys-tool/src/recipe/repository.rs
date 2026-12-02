//! Checks of the committed QA setups (tools/repository-step/design.md, 3).

use super::{Chain, Kind, Reader, RecipeFiles, SETUPS, WalkLine, command};
use crate::{
    drive,
    line::{Line, Record, Web},
};
use std::{
    ffi::{OsStr, OsString},
    path::Path,
};

/// The landed QA catalogue reads the kept recipes (temper/docs/design/client/recipe.md, 2–3, 5.1).
pub fn committed_qa_recipes_read_chain_and_end_on_their_own_checks(root: &Path) {
    let setups = root.join(SETUPS);
    let mut names = vec![];
    for entry in std::fs::read_dir(&setups).expect("committed QA setups") {
        let entry = entry.expect("setup entry");
        if !entry.file_type().expect("setup file type").is_dir() {
            continue;
        }
        let name = entry.file_name().into_string().expect("ASCII recipe name");
        let chain = Chain::read(&setups, &name).unwrap_or_else(|why| panic!("{name}: {why}"));
        let recipe = chain.recipes.last().expect("recipe itself");
        let check: Vec<_> = recipe.check.iter().map(|line| recipe.walk_line(line)).collect();
        assert!(!check.is_empty(), "{name} has a closing check");
        assert!(chain.lines(None).expect("fresh walk").ends_with(&check), "{name} ends on its own check");
        assert_ne!(chain.hash(), [0; 32], "{name} has a chain hash");
        names.push(name);
    }
    let listed = command::catalogue(&Reader::Directory(&setups), names.clone());
    for name in names {
        assert!(
            listed.iter().any(|line| line.starts_with(&format!("{name} ")) || line.starts_with(&format!("{name}:")))
        );
    }
    assert!(
        listed.iter().all(|line| !line.contains(": refused:")),
        "recipe list reads every committed setup: {listed:?}"
    );

    let turn = Chain::read(&setups, "turn-landing").expect("turn-landing chain");
    assert_eq!(turn.kind(), Kind::Deployment);
    assert_eq!(turn.names().collect::<Vec<_>>(), ["turn-landing"]);
    let recipe = turn.recipes.first().expect("deployment root");
    assert_eq!(recipe.config.len(), crate::drive::deployment::inputs().len());
    assert_eq!(
        recipe.check.iter().map(|line| line.line.print()).collect::<Vec<_>>(),
        [b"ctl project show Hello".as_slice(), b"ctl forge list --until connected:1", b"ctl forge repositories 1"]
    );

    let chain = Chain::read(&setups, "project-landing").expect("project-landing chain");
    assert_eq!(chain.names().collect::<Vec<_>>(), ["welcome", "project-landing"]);
    let welcome = chain.recipes.first().expect("welcome");
    assert!(welcome.steps.is_empty(), "welcome is already reached on a fresh box");

    let project = chain.recipes.iter().find(|recipe| recipe.name == "project-landing").expect("project-landing");
    assert!(
        project.steps.iter().any(|line| line.line.print() == b"ctl forge connect forgejo-admin {forgejo.admin} --first work/hello --project Hello --api {forgejo.api} --git {forgejo.git} --git-program {git} --key qa-hello"),
        "project-landing connects the fake Forgejo as its admin through the box's values"
    );
    assert!(
        project.steps.iter().any(|line| line.line.print() == br#"web see "work/hello is in Hello""#),
        "Hello's home is waited on before the walk resets to the root"
    );
    assert_eq!(
        project.check.iter().map(|line| line.line.print()).collect::<Vec<_>>(),
        [br#"web see "Hello is ready.""#.as_slice()],
        "project-landing checks Hello's Home at the root"
    );
}

/// The same setup reaches the same state at both kinds of place (temper/docs/design/testing/qa/setups.md, 5.2, 7).
pub fn stock_landing_keeps_ctl_hellos_recipe_and_scripts_byte_for_byte(root: &Path) {
    let setups = root.join(SETUPS);
    for file in ["recipe", "scripts.json"] {
        assert_eq!(
            std::fs::read(setups.join("stock-landing").join(file)).expect("stock-landing file"),
            std::fs::read(setups.join("ctl-hello").join(file)).expect("ctl-hello file"),
            "{file} is shared by the two kinds of place"
        );
    }
}

/// Stock landing starts the same deployment processes (temper/docs/design/testing/qa/setups.md, 5.2, 6).
pub fn stock_landing_keeps_turn_landings_configuration_file_for_file(root: &Path) {
    let setups = root.join(SETUPS);
    let stock = Chain::read(&setups, "stock-landing").expect("stock-landing chain");
    let turn = Chain::read(&setups, "turn-landing").expect("turn-landing chain");
    let stock = &stock.recipes.first().expect("stock root").config;
    let turn = &turn.recipes.first().expect("turn root").config;
    assert_eq!(stock.keys().collect::<Vec<_>>(), turn.keys().collect::<Vec<_>>());
    for (name, bytes) in stock {
        assert_eq!(Some(bytes), turn.get(name), "{} is shared", String::from_utf8_lossy(name));
    }
}

/// Ctl alone reaches Hello at a fresh deployment's place (temper/docs/design/testing/qa/setups.md, 5.2, 6).
pub fn stock_landing_plans_its_steps_then_check_in_a_deployment_ctl_session(root: &Path) {
    let setups = root.join(SETUPS);
    let chain = Chain::read(&setups, "stock-landing").expect("stock-landing chain");
    assert_eq!(chain.kind(), Kind::Deployment);
    assert_eq!(chain.names().collect::<Vec<_>>(), ["stock-landing"]);
    assert!(chain.ctl_only());
    assert_ne!(chain.hash(), [0; 32]);
    let ports = "1,2,3,4,5,6,7,8,9";
    let options = command::session_options(
        &chain,
        &setups,
        &args(&["--bin", "/build", "--scratch", "/scratch", "--ports", ports, "--bundle", "/bundle"]),
    )
    .expect("deployment ctl session");
    assert!(options.ctl);
    assert_eq!(options.deployment, Some(setups.join("stock-landing/config")));
    assert_eq!(options.ports.as_deref(), Some(ports));
    assert_eq!(options.bundle.as_deref(), Some(Path::new("/bundle")));
    assert_eq!(options.scripts, vec![setups.join("stock-landing/scripts.json")]);
    assert_eq!(
        shown(chain.lines(None).expect("fresh deployment ctl walk")),
        [
            "stock-landing:2 ctl project make Hello --key qa-hello-project",
            "stock-landing:3 ctl forge connect forgejo-admin {forgejo.admin} --first work/hello --project Hello --api {forgejo.api} --git {forgejo.git} --git-program {git} --key qa-hello",
            "stock-landing:4 ctl forge list --until made:1",
            "stock-landing:5 ctl account add-key 1 {model.key} --key qa-model",
            "stock-landing:6 ctl account list --until usable",
            "stock-landing:8 ctl project show Hello",
            "stock-landing:9 ctl account list --until usable",
        ]
    );
    assert_eq!(
        command::catalogue(&Reader::Directory(&setups), vec!["stock-landing".into()]),
        ["stock-landing: Hello lands by the stock rule on the deployment's fake Forgejo."]
    );
}

/// Both clients see Hello on the deployment's engine (temper/docs/design/testing/qa/setups.md, 5.1, 6).
pub fn turn_landing_clients_plans_a_full_deployment_walk_from_the_turn_landing_copy(root: &Path) {
    let setups = root.join(SETUPS);
    let chain = Chain::read(&setups, "turn-landing-clients").expect("deployment clients chain");
    assert_eq!(chain.kind(), Kind::Deployment);
    assert_eq!(chain.names().collect::<Vec<_>>(), ["turn-landing", "turn-landing-clients"]);
    assert!(!chain.ctl_only());
    let recipe = chain.recipes.last().expect("clients recipe");
    assert_eq!(recipe.check.iter().map(|line| line.number).collect::<Vec<_>>(), [7, 8, 9]);
    assert!(recipe.scripts.is_none());
    assert!(recipe.files.is_empty());
    assert!(recipe.config.is_empty());
    let turn = Chain::read(&setups, "turn-landing").expect("turn-landing chain");
    assert_ne!(chain.hash(), turn.hash());
    assert_ne!(chain.hash(), [0; 32]);

    let ports = "1,2,3,4,5,6,7,8,9";
    let mut arguments = args(&["--bin", "/build", "--scratch", "/scratch", "--ports", ports]);
    assert!(command::session_options(&chain, &setups, &arguments).expect_err("bundle required").contains("--bundle"));
    arguments.extend(args(&["--bundle", "/bundle"]));
    let options = command::session_options(&chain, &setups, &arguments).expect("full deployment session");
    assert!(!options.ctl);
    assert_eq!(options.deployment, Some(setups.join("turn-landing/config")));
    assert_eq!(options.ports.as_deref(), Some(ports));
    assert_eq!(options.bundle.as_deref(), Some(Path::new("/bundle")));
    assert_eq!(options.scripts, vec![setups.join("turn-landing/scripts.json")]);
    assert_eq!(
        shown(chain.lines(Some("turn-landing")).expect("from turn-landing copy")),
        [
            "turn-landing:9 ctl project show Hello",
            "turn-landing:10 ctl forge list --until connected:1",
            "turn-landing:11 ctl forge repositories 1",
            "turn-landing-clients:3 web reload \"/projects/1\"",
            "turn-landing-clients:4 web see \"work/hello is in Hello\"",
            "turn-landing-clients:5 tui see \"Ask temper\"",
            "walk: web reload \"/\"",
            "walk: tui stop",
            "turn-landing-clients:7 ctl project show Hello",
            "turn-landing-clients:8 web see \"Nothing needs you.\"",
            "turn-landing-clients:9 tui see \"Ask temper\"",
        ]
    );
    assert_eq!(
        command::catalogue(&Reader::Directory(&setups), vec!["turn-landing-clients".into()]),
        [
            "turn-landing-clients (after turn-landing): Hello landing by turn, as turn-landing leaves it, is seen through the web client and the TUI on the deployment's engine."
        ]
    );
}

/// Ctl alone reaches Hello and the person's model account (temper/docs/design/testing/qa/setups.md, 2, 6).
pub fn ctl_hello_reads_hashes_and_walks_its_steps_and_checks_in_a_ctl_session(root: &Path) {
    let setups = root.join(SETUPS);
    let chain = Chain::read(&setups, "ctl-hello").expect("ctl-hello chain");
    assert_eq!(chain.names().collect::<Vec<_>>(), ["ctl-hello"]);
    assert_ne!(chain.hash(), [0; 32]);
    let listed = command::catalogue(&Reader::Directory(&setups), vec!["ctl-hello".into()]);
    assert!(
        matches!(listed.as_slice(), [line] if line.starts_with("ctl-hello: ") && !line.contains(": refused:")),
        "{listed:?}"
    );
    let design = std::fs::read_to_string(root.join("temper/docs/design/testing/qa/setups.md")).expect("setups design");
    assert_eq!(
        std::str::from_utf8(&chain.recipes[0].bytes).expect("ASCII recipe"),
        documented_recipe(&design),
        "recipe bytes are the design's block"
    );
    assert_eq!(chain.recipes[0].steps.len(), 5);
    assert_eq!(chain.recipes[0].check.len(), 2);
    let lines = chain.lines(None).expect("fresh ctl walk");
    assert_eq!(
        shown(lines.clone()),
        [
            "ctl-hello:2 ctl project make Hello --key qa-hello-project",
            "ctl-hello:3 ctl forge connect forgejo-admin {forgejo.admin} --first work/hello --project Hello --api {forgejo.api} --git {forgejo.git} --git-program {git} --key qa-hello",
            "ctl-hello:4 ctl forge list --until made:1",
            "ctl-hello:5 ctl account add-key 1 {model.key} --key qa-model",
            "ctl-hello:6 ctl account list --until usable",
            "ctl-hello:8 ctl project show Hello",
            "ctl-hello:9 ctl account list --until usable",
        ]
    );
    let options = command::session_options(
        &chain,
        &setups,
        &args(&["--bin", "/build", "--bundle", "/bundle", "--scratch", "/scratch"]),
    )
    .expect("options");
    run_box_ctl(options, lines);
}

/// The box's copy chat offers its work before the person accepts it (temper/docs/design/testing/qa/setups.md, 2, 6).
pub fn chat_landed_reads_hashes_and_walks_its_steps_and_checks_in_a_ctl_session(root: &Path) {
    let setups = root.join(SETUPS);
    let chain = Chain::read(&setups, "chat-landed").expect("chat-landed chain");
    assert_eq!(chain.kind(), Kind::Box);
    assert_eq!(chain.names().collect::<Vec<_>>(), ["hello-made", "chat-landed"]);
    assert_ne!(chain.hash(), [0; 32]);
    assert!(chain.recipes.iter().all(|recipe| recipe.scripts.is_none()), "use the box's generated scripts");

    let design = std::fs::read_to_string(root.join("temper/docs/design/testing/qa/setups.md")).expect("setups design");
    let section = design.split_once("## 2. The first recipes\n").expect("section 2").1;
    let section = section.split_once("\n## 3.").expect("section 2 end").0;
    let description = section.split_once("- **`chat-landed`, a chat's offer landed**").expect("chat-landed design").1;
    let documented = documented_recipe(description);
    let recipe = chain.recipes.last().expect("chat-landed itself");
    assert_eq!(
        std::str::from_utf8(&recipe.bytes).expect("ASCII recipe"),
        documented,
        "recipe bytes are the design's block"
    );
    assert!(
        documented.contains(
            "\nctl task show 1 --until offered --timeout 300\nctl task accept 1 1 --as-allowed --key qa-copy-accept\n"
        ),
        "wait until the offer is kept before accepting it"
    );

    let lines = chain.lines(None).expect("fresh ctl walk");
    let mut expected = vec![
        "hello-made:2 ctl project make Hello --key qa-hello-project".into(),
        "hello-made:4 ctl project show Hello".into(),
    ];
    expected.extend(
        documented
            .lines()
            .enumerate()
            .skip(2)
            .filter(|(_, line)| *line != "check")
            .map(|(index, line)| format!("chat-landed:{} {line}", index + 1)),
    );
    assert_eq!(shown(lines.clone()), expected, "the parent then chat-landed, each with its steps and check only");

    let options = command::session_options(
        &chain,
        &setups,
        &args(&["--bin", "/build", "--bundle", "/bundle", "--scratch", "/scratch", "--strict"]),
    )
    .expect("options");
    assert!(options.strict);
    assert_eq!(options.scripts, [] as [std::path::PathBuf; 0]);
    run_box_ctl(options, lines);
}

fn documented_recipe(design: &str) -> String {
    let block = design.split_once("  ```text\n").expect("recipe block").1;
    let block = block.split_once("  ```\n").expect("block end").0;
    block.split_inclusive('\n').map(|line| line.strip_prefix("  ").expect("indented block")).collect()
}

fn run_box_ctl(options: drive::Options, lines: Vec<WalkLine>) {
    use drive::{Action, Event, Input, Machine, Output, Plan, Process};
    use skein_lib::Time;

    let scratch = options.scratch.clone();
    let log = b"box: effective data /box/data\nbox: fake forgejo http://127.0.0.1:4321\nbox: Forgejo elsewhere admin token file /box/admin.token\nbox: model key /box/model.key\n";
    assert!(options.ctl);
    let plan = Plan::new(options, std::path::PathBuf::new(), OsStr::new("/bin"), drive::testing::SESSION_PID);
    let (mut machine, _) = Machine::start(plan, Time::ZERO);
    machine.step(
        Event::BoxLine { output: Output::Stdout, line: b"http://127.0.0.1:9/link?secret=first".as_slice().into() },
        Time::ZERO,
    );
    let actions = machine.step(
        Event::Exited { process: Process::SignIn, code: 0, stdout: Box::new([]), stderr: Box::new([]) },
        Time::ZERO,
    );
    assert!(matches!(actions.as_slice(), [Action::RemoveLink, Action::Ready]));
    for line in lines {
        let mut actions = machine.step(Event::Line(line.line.clone()), Time::ZERO);
        if let [Action::ReadBoxLog { path }] = actions.as_slice() {
            assert_eq!(path, &scratch.join("session/box.log"));
            actions = machine.step(Event::BoxLog(Ok(log.as_slice().into())), Time::ZERO);
        }
        let [Action::Start { process: Process::Ctl, program }] = actions.as_slice() else {
            panic!("{} must start ctl, not refuse a surface: {actions:?}", line.source)
        };
        let parsed = Line::parse(&line.line).expect("ctl line reads");
        let Record::Ctl(args) = parsed.record() else { panic!("{} must be a ctl line", line.source) };
        let mut expected: Vec<OsString> = vec!["ctl".into(), scratch.join("session/ctl").into()];
        expected.extend(args.iter().map(|arg| {
            OsString::from(match std::str::from_utf8(arg).expect("ASCII arg") {
                "{forgejo.admin}" => "/box/admin.token",
                "{forgejo.api}" => "127.0.0.1:4321",
                "{forgejo.git}" => "http://127.0.0.1:4321",
                "{git}" => "/box/data/demo/bin/git",
                "{model.key}" => "/box/model.key",
                arg => arg,
            })
        }));
        if line.line.starts_with(b"ctl chat start ") {
            assert_eq!(program.args.last().map(OsString::as_os_str), Some(OsStr::new("Add a copy note to hello.")));
        }
        assert_eq!(program.args, expected, "{}", line.source);
        assert_eq!(program.program, Path::new("/build/temper"));
        assert_eq!(program.input, Input::Null);
        let actions = machine.step(
            Event::Exited { process: Process::Ctl, code: 0, stdout: Box::new([]), stderr: Box::new([]) },
            Time::ZERO,
        );
        assert!(
            matches!(actions.as_slice(), [Action::Keep(kept), Action::Answer(answer)]
            if kept == &line.line && answer.failed.is_none()),
            "{}: {actions:?}",
            line.source
        );
        assert!(machine.ready());
    }
}

/// QA uses the fake Forgejo elsewhere, never the owned one (temper/docs/design/testing/qa/setups.md, 2, 5).
pub fn committed_qa_recipes_never_set_up_the_owned_forge(root: &Path) {
    let setups = root.join(SETUPS);
    for entry in std::fs::read_dir(&setups).expect("committed QA setups") {
        let entry = entry.expect("setup entry");
        if !entry.file_type().expect("setup file type").is_dir() {
            continue;
        }
        let name = entry.file_name().into_string().expect("ASCII recipe name");
        let chain = Chain::read(&setups, &name).expect("QA chain");
        let recipe = chain.recipes.last().expect("recipe itself");
        for line in recipe.steps.iter().chain(&recipe.check) {
            if let Record::Ctl(args) = line.line.record() {
                assert_ne!(
                    args.iter().take(2).map(AsRef::as_ref).collect::<Vec<_>>(),
                    [b"forge".as_slice(), b"setup"],
                    "{} sets up the owned Forgejo",
                    recipe.walk_line(line).source
                );
            }
            if let Record::Web(Web::Act { name, act: skein_ui::Act::Press, .. }) = line.line.record() {
                assert_ne!(
                    name.as_ref(),
                    b"Run on this machine",
                    "{} presses the owned setup",
                    recipe.walk_line(line).source
                );
            }
        }
    }
}

/// Widget starts with the twin's B0 tree on the fake Forgejo (temper/docs/design/testing/qa/setups.md, 4.3, 5).
pub fn widget_commits_the_b0_tree_before_waiting_on_checks(root: &Path, forge_fixture: &[u8]) {
    use crate::line::Forge;
    use serde_json::Value;

    let chain = Chain::read(&root.join(SETUPS), "widget").expect("widget chain");
    let recipe = chain.recipes.last().expect("widget");
    let fixture: Value = serde_json::from_slice(forge_fixture).expect("B0 forge JSON");
    let tree = fixture["repositories"]
        .as_array()
        .expect("repositories")
        .iter()
        .find(|repository| repository["name"] == "widget")
        .expect("widget")["tree"]
        .as_array()
        .expect("widget tree");
    let expected: RecipeFiles = tree
        .iter()
        .map(|entry| {
            (
                entry["path"].as_str().expect("tree path").as_bytes().into(),
                entry["content"].as_str().expect("tree content").as_bytes().into(),
            )
        })
        .collect();
    assert_eq!(recipe.files, expected, "widget files equal the complete B0 tree byte for byte");
    let forge: Vec<_> = recipe
        .steps
        .iter()
        .filter_map(|line| if let Record::Forge(record) = line.line.record() { Some(record) } else { None })
        .collect();
    assert!(
        matches!(forge.as_slice(), [Forge::Commit { repository, paths, .. }, Forge::Checks { repository: checked }]
            if repository.as_ref() == b"playground/widget"
                && checked == repository
                && paths.iter().map(AsRef::as_ref).collect::<Vec<_>>() == [b"README.md".as_slice(), b"src/main.rs", b".forgejo/workflows/check.yml"]),
        "widget commits the three B0 files once, then waits on playground/widget's checks: {forge:?}"
    );
}

/// B1's gate is the one its twin met, not today's acceptance text (temper/docs/design/testing/qa/setups.md, 4.4–5).
pub fn b1_plan_commits_exactly_the_twins_gate_before_waiting_on_checks(root: &Path, forge_fixture: &[u8]) {
    use crate::line::Forge;
    use serde_json::Value;

    let chain = Chain::read(&root.join(SETUPS), "b1-plan").expect("B1 plan chain");
    let recipe = chain.recipes.last().expect("B1 plan");
    assert_eq!(recipe.after.as_deref(), Some("widget"));
    let mut steps = recipe.steps.iter();
    let Record::Forge(Forge::Commit { repository, message, paths, .. }) =
        steps.next().expect("gate is the first step").line.record()
    else {
        panic!("B1 starts by committing its gate");
    };
    assert_eq!(repository.as_ref(), b"playground/widget");
    assert_eq!(message.as_ref(), b"CI: each pull request adds changes/<its number>.md");
    let fixture: Value = serde_json::from_slice(forge_fixture).expect("B1 forge JSON");
    let tree = fixture["repositories"]
        .as_array()
        .expect("repositories")
        .iter()
        .find(|repository| repository["name"] == "widget")
        .expect("widget")["tree"]
        .as_array()
        .expect("widget tree");
    assert_eq!(
        paths.iter().map(AsRef::as_ref).collect::<Vec<_>>(),
        [b".forgejo/workflows/ci.yml".as_slice(), b"CONTRIBUTING.md", b".fake-forge/ci"]
    );
    assert_eq!(recipe.files.len(), 3);
    assert_eq!(
        recipe.files.get(b".fake-forge/ci".as_slice()).expect("CI declaration"),
        b"pull-file changes/{pull}.md\n"
    );
    for path in [".forgejo/workflows/ci.yml", "CONTRIBUTING.md"] {
        let entry = tree.iter().find(|entry| entry["path"] == path).expect("gate file in fixture");
        let content = recipe.files.get(path.as_bytes()).expect("gate file in recipe");
        assert_eq!(
            content.as_slice(),
            entry["content"].as_str().expect("gate content").as_bytes(),
            "{path} equals the twin's tree"
        );
    }
    assert_eq!(
        steps.next().expect("wait on the gate's checks before requesting work").line.record(),
        &Record::Forge(Forge::Checks { repository: b"playground/widget".as_slice().into() })
    );
}

pub fn tui_chat_waits_for_the_answer_but_checks_the_fresh_launchpad(root: &Path) {
    let setups = root.join(SETUPS);
    let chain = Chain::read(&setups, "tui-chat").expect("tui-chat chain");
    assert_eq!(chain.names().collect::<Vec<_>>(), ["welcome", "project-landing", "tui-chat"]);
    let recipe = chain.recipes.last().expect("tui-chat");
    assert_eq!(
        recipe.steps.iter().rev().take(2).map(|line| line.line.print()).collect::<Vec<_>>(),
        [br#"web reload "/""#.as_slice(), br#"tui see "Hello from the local fake model.""#.as_slice()]
    );
    assert_eq!(
        recipe.check.iter().map(|line| line.line.print()).collect::<Vec<_>>(),
        [br#"tui see "Where you left off""#.as_slice()]
    );
    assert_ne!(chain.hash(), [0; 32]);
    assert!(!setups.join("tui-chat/scripts.json").exists());
}

pub fn tui_call_held_waits_for_the_live_call_and_reply_before_checking_the_launchpad(root: &Path) {
    let chain = Chain::read(&root.join(SETUPS), "tui-call-held").expect("tui-call-held chain");
    assert_eq!(chain.names().collect::<Vec<_>>(), ["welcome", "project-landing", "tui-call-held"]);
    let recipe = chain.recipes.last().expect("tui-call-held");
    assert_eq!(
        recipe.steps.iter().map(|line| line.line.print()).collect::<Vec<_>>(),
        [
            br#"forge push forgejo work/hello qa-held "Hold held.txt's read for 7 s" ".fake-forge/reads" "held.txt""#
                .as_slice(),
            br#"web reload "/projects/1""#,
            br#"tui see "Ask temper""#,
            br#"tui key paste "What does held.txt on qa-held say?""#,
            b"tui key enter",
            br#"tui see "\xe2\x94\x94  file work/hello held.txt qa-held""#,
            br#"tui see "was read after its hold""#,
        ]
    );
    assert_eq!(
        recipe.check.iter().map(|line| line.line.print()).collect::<Vec<_>>(),
        [br#"tui see "Where you left off""#.as_slice()]
    );
    assert!(recipe.scripts.is_some());
    assert!(recipe.files.contains_key(b"held.txt".as_slice()));
    assert_eq!(recipe.files.get(b".fake-forge/reads".as_slice()).expect("held read cue"), b"7s held.txt\n");
}

pub(crate) fn shown(lines: Vec<WalkLine>) -> Vec<String> {
    lines.into_iter().map(|line| format!("{} {}", line.source, String::from_utf8_lossy(&line.line))).collect()
}

pub(crate) fn args(words: &[&str]) -> Vec<Box<[u8]>> {
    words.iter().map(|word| word.as_bytes().into()).collect()
}
