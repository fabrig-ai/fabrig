//! The reference cases' recipes and explicit review rules live in the fixture's home tree
//! (temper/docs/design/protocol/landing-file.md, 2).
use skein_fake_forge_domain::api;
use std::fmt::Write;

type Way<'a> = (&'a str, &'a str, &'a [(&'a str, &'a str)]);

pub(crate) fn put(setup: &mut api::Setup, ways: &[Way<'_>]) {
    let mut tree = std::mem::take(&mut setup.tree).into_vec();
    let offered: Vec<_> = ways.iter().map(|(way, _, _)| *way).collect();
    file(&mut tree, ".temper/ways.toml", format!("offer = {offered:?}\n"));
    for (way, title, recipes) in ways {
        let mut words = format!("headline = {title:?}\nstart = 'director'\n");
        for (name, recipe) in *recipes {
            writeln!(words, "\n[tasks.{name}]\n{recipe}").expect("way fixture");
        }
        file(&mut tree, &format!(".temper/ways/{way}.toml"), words);
    }
    for (name, settings, brief) in [
        ("director", "implementer", "Direct the case and report its result."),
        ("owner", "goal", "Own your part of the case."),
        ("chat", "chat", "Discuss the case."),
        ("reviewer", "reviewer", "Review and report without writing."),
        ("coder", "chat", "Produce the change described by the task."),
    ] {
        file(
            &mut tree,
            &format!(".temper/charters/{name}.md"),
            format!("+++\nsettings = '{settings}'\n+++\n{brief}\n"),
        );
    }
    setup.tree = tree.into_boxed_slice();
}

fn file(tree: &mut Vec<api::File>, path: &str, content: String) {
    tree.push(api::File { path: path.as_bytes().into(), content: content.into_bytes().into_boxed_slice() });
}

pub(super) fn require_landing_review(setup: &mut api::Setup) {
    let mut tree = std::mem::take(&mut setup.tree).into_vec();
    file(
        &mut tree,
        ".temper/landing.toml",
        r#"format = 1

[[rules]]
pattern = { segments = ["branch"], last = "open", value = "" }
enforce = true
ci = true
up_to_date = true
gates = [{ number = 1, blocking = true, freshness = "clean" }]
"#
        .into(),
    );
    setup.tree = tree.into_boxed_slice();
}

pub(crate) const BUILD: &[(&str, &str)] = &[
    ("change", "executor = 'change'\ninto = 'base'\nproducer = 'write'\ngates = []"),
    ("write", "executor = { agent = 'coder' }\ncontract = 'change'"),
];

pub(super) fn opener(setup: &mut api::Setup) {
    let mut schedule = vec![
        ("director", "executor = { agent = 'director' }\ndelegates = { owner = {} }"),
        ("owner", "executor = { agent = 'owner' }\ndelegates = { change = {} }"),
    ];
    schedule.extend_from_slice(BUILD);
    put(
        setup,
        &[
            ("schedule", "Schedule Export", &schedule),
            (
                "benchmark",
                "Check the benchmark",
                &[
                    ("director", "executor = { agent = 'director' }\ndelegates = { owner = {} }"),
                    ("owner", "executor = { agent = 'director' }\ndelegates = { benchmark = {} }"),
                    ("benchmark", "executor = { agent = 'director' }"),
                ],
            ),
        ],
    );
}

pub(super) fn owner_case(setup: &mut api::Setup, name: &str, title: &str, director: &str, owner: &str) {
    let mut recipes = vec![("director", director), ("owner", owner)];
    if owner.contains("change =") {
        recipes.extend_from_slice(BUILD);
    }
    put(setup, &[(name, title, &recipes)]);
}

pub(super) fn offer(setup: &mut api::Setup, name: &str, title: &str, chat: &str, work: &str) {
    put(setup, &[(name, title, &[("director", work)])]);
    let path = format!(".temper/ways/{name}.toml");
    let way = setup.tree.iter_mut().find(|file| file.path.as_ref() == path.as_bytes()).expect("delegate exit");
    way.content = [b"takes = ['words']\n".as_slice(), &way.content].concat().into_boxed_slice();
    let catalogue =
        setup.tree.iter_mut().find(|file| file.path.as_ref() == b".temper/ways.toml").expect("ways catalogue");
    let chat = format!("\n[chat]\nexecutor = {{ agent = '{chat}' }}\nholds = ['copy']\nconversation = true\n");
    catalogue.content = [catalogue.content.as_ref(), chat.as_bytes()].concat().into_boxed_slice();
}

pub(super) fn pause(setup: &mut api::Setup) {
    owner_case(
        setup,
        "pause",
        "Stop and release a review",
        "executor = { agent = 'director' }\ndelegates = { owner = {} }",
        "executor = { agent = 'owner' }\ndelegates = { change = {} }",
    );
}

pub(super) fn direction(setup: &mut api::Setup) {
    let mut recipes = vec![
        ("director", "executor = { agent = 'owner' }\ndelegates = { owner = {}, overlap = {} }"),
        ("owner", "executor = { agent = 'owner' }\ndelegates = { change = { at_most = 2 } }"),
        // B's tracked plan supplies the landing subscription for its planned change.
        ("overlap", "executor = { agent = 'owner' }\ntracked = true\ndelegates = { change = { at_most = 2 } }"),
    ];
    recipes.extend_from_slice(BUILD);
    put(setup, &[("direction", "Change direction", &recipes)]);
}

pub(super) fn waiting(setup: &mut api::Setup) {
    let mut recipes = vec![("director", "executor = { agent = 'owner' }\ndelegates = { change = { at_most = 2 } }")];
    recipes.extend_from_slice(BUILD);
    put(setup, &[("repin", "Repin after kit lands", &recipes)]);
}

pub(super) fn qa(setup: &mut api::Setup) {
    let mut recipes = vec![
        ("director", "executor = { agent = 'owner' }\ndelegates = { owner = {} }"),
        ("owner", "executor = { agent = 'owner' }\ndelegates = { subowner = {} }"),
        ("subowner", "executor = { agent = 'owner' }\ndelegates = { tester = {}, change = {} }"),
        ("tester", "executor = { agent = 'reviewer' }"),
    ];
    recipes.extend_from_slice(BUILD);
    put(setup, &[("qa", "Land the tester's report", &recipes)]);
}
