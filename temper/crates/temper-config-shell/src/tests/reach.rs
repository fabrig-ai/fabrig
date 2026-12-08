use super::*;

#[test]
fn retired_reach_and_probe_keys_are_unknown() {
    for (shape, prefix) in [(Shape::Standalone, ""), (Shape::WorkerAlone, WORKER_ENGINE)] {
        for (text, key) in [
            ("[reach]\n", "reach"),
            ("[reach]\nunconfined = false\n", "reach"),
            ("[reach]\nscratch = '/scratch'\n", "reach"),
            ("reach.machine = ['/usr']\n", "reach"),
            ("[[reach.toolchains]]\npath = '/toolchain'\n", "reach"),
            ("[[reach.caches]]\nname = 'target'\nway = 'workstream'\n", "reach"),
            ("[test]\nrestrict = 'absent'\n", "test.restrict"),
        ] {
            let error = parse(format!("{prefix}{text}").as_bytes(), shape, &facts()).expect_err("retired key");
            let line = prefix.lines().count() + if key == "test.restrict" { 2 } else { 1 };
            assert_eq!(
                std::str::from_utf8(&error.lines()).expect("UTF-8"),
                format!("temper.toml:{line}: {key}: unknown; {} help config lists the keys\n", binary(shape)),
                "{shape:?}: {text:?}",
            );
        }
    }
}
