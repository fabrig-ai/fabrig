use super::ENGINE;

#[test]
fn arguments_document_is_the_engine_table() {
    let overview = ENGINE.help();
    let (_, commands) = overview.split_once("\ncommands:\n").expect("commands section");
    let commands = commands.split("\n\n").next().expect("command lines");
    let entries: Vec<_> = commands
        .lines()
        .filter_map(|line| line.strip_prefix("  "))
        .filter(|line| !line.starts_with(' '))
        .filter_map(|line| line.split_whitespace().next())
        .collect();
    assert_eq!(
        entries,
        [
            "serve",
            "config",
            "versions",
            "upgrade",
            "upgrade",
            "upgrade",
            "checkpoint",
            "checkpoint",
            "checkpoint",
            "restore",
            "help"
        ]
    );
    let words = commands.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(words.contains("upgrade --workers"), "{words}");
    assert!(words.contains("Judges the workers alone over links and small copies; switches nothing."), "{words}");

    let write = temper_test_env::rewrite();
    let directory = skein_scratch::paths::package().join("reference");
    for (name, rendered) in [
        ("temper-engine-args.md", ENGINE.arguments_document()),
        ("temper-engine-env.md", ENGINE.environment_document(&[&ENGINE])),
    ] {
        let path = directory.join(name);
        if write {
            std::fs::write(path, rendered).expect("write table document");
        } else {
            assert_eq!(
                std::fs::read_to_string(path).expect("table document"),
                rendered,
                "{name}: regenerate with SKEIN_CODEGEN_WRITE=1 and this test"
            );
        }
    }
}
