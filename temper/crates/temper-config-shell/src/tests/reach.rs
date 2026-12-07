use super::*;
use crate::render::quote;
use std::fmt::Write;

const ALL_KEYS: &str = "\
[reach]
  unconfined = true
  scratch = '/deployment/scratch'
  machine = [
    '/machine/tools',
    '/machine/libs',
  ]
[[reach.toolchains]]
  path = '/toolchains/rust'
  variables = ['RUSTUP_HOME']
[[reach.caches]]
  name = 'registry-v1'
  way = 'read-only'
  path = '/caches/registry'
  variables = ['REGISTRY_DIR']
[[reach.caches]]
  name = 'cargo'
  way = 'workstream'
  variables = ['CARGO_HOME']
[[reach.caches]]
  name = 'sccache'
  way = 'shared'
  path = '/caches/sccache'
";

#[test]
fn reach_is_worker_configuration_and_round_trips_every_key() {
    let expected = Reach {
        present: true,
        unconfined: Some(true),
        scratch: Some("/deployment/scratch".into()),
        machine: Some(vec!["/machine/tools".into(), "/machine/libs".into()]),
        toolchains: vec![ToolchainEntry { path: "/toolchains/rust".into(), variables: vec!["RUSTUP_HOME".into()] }],
        caches: vec![
            CacheEntry {
                name: "registry-v1".into(),
                way: CacheWay::ReadOnly,
                path: Some("/caches/registry".into()),
                variables: vec!["REGISTRY_DIR".into()],
            },
            CacheEntry {
                name: "cargo".into(),
                way: CacheWay::Workstream,
                path: None,
                variables: vec!["CARGO_HOME".into()],
            },
            CacheEntry {
                name: "sccache".into(),
                way: CacheWay::Shared,
                path: Some("/caches/sccache".into()),
                variables: vec![],
            },
        ],
    };
    for (shape, prefix) in [(Shape::Standalone, ""), (Shape::WorkerAlone, WORKER_ENGINE)] {
        let text = format!("{prefix}{ALL_KEYS}");
        let read = parse(text.as_bytes(), shape, &facts()).expect("reach is file-only; paths need not exist to parse");
        assert_eq!(read.file.reach, expected);
        assert_eq!(read.keys.line("reach.machine[1]"), Some(prefix.lines().count() + 6));
        let before_reach = parse(prefix.as_bytes(), shape, &facts()).expect("without a reach table");
        assert_eq!(read.document, before_reach.document, "no new startup document members");
        let written = render(&read.file, shape);
        let reread = parse(&written, shape, &facts()).expect("rendered reach parses");
        assert_eq!(reread.file, read.file);
    }
    let text = format!("workers = '127.0.0.1:7200'\n{ALL_KEYS}");
    let why = parse(text.as_bytes(), Shape::EngineAlone, &facts()).expect_err("engine has no reach");
    assert_eq!(
        why.problems,
        ["temper.toml:2: reach: a key of temper-box's or temper-worker's file, not temper-engine's"]
    );
}

#[test]
fn effective_reach_and_explicit_choice_survive_render() {
    for (text, present, unconfined, confined) in [
        ("", false, None, false),
        ("[reach]\n", true, None, false),
        ("[reach]\nunconfined = true\n", true, Some(true), false),
        ("[reach]\nunconfined = false\n", true, Some(false), true),
        ("[reach]\nmachine = ['/machine']\n", true, None, true),
        ("[reach]\nscratch = '/deployment/scratch'\n", true, None, true),
        ("[[reach.toolchains]]\npath = '/toolchains/rust'\n", true, None, true),
        ("[[reach.caches]]\nname = 'target'\nway = 'workstream'\n", true, None, true),
        ("[reach]\nunconfined = true\nmachine = ['/machine']\n", true, Some(true), false),
    ] {
        let read = parse(text.as_bytes(), Shape::Standalone, &facts()).expect("valid reach presence");
        assert_eq!(read.file.reach.present, present, "{text:?}");
        assert_eq!(read.file.reach.unconfined, unconfined, "{text:?}");
        assert_eq!(read.file.reach.is_confined(), confined, "{text:?}");
        assert_eq!(read.notices, Vec::<String>::new());
        let rendered = render(&read.file, Shape::Standalone);
        let rendered_text = std::str::from_utf8(&rendered).expect("UTF-8");
        assert_eq!(rendered_text.lines().any(|line| line.starts_with("[reach]")), present, "{rendered_text}");
        let reread = parse(&rendered, Shape::Standalone, &facts()).expect("rendered file");
        assert_eq!(reread.file, read.file);
    }
}

fn scratch(path: &str) -> String {
    format!("[reach]\nscratch = {}\n", quote(path))
}

fn machines(count: usize) -> String {
    let paths = (0..count).map(|i| format!("'/machine/{i}'")).collect::<Vec<_>>().join(", ");
    format!("[reach]\nmachine = [{paths}]\n")
}

fn toolchains(count: usize) -> String {
    let mut text = String::new();
    for i in 0..count {
        writeln!(text, "[[reach.toolchains]]\npath = '/toolchains/{i}'").expect("string");
    }
    text
}

fn cache(name: &str, way: &str, rest: &str) -> String {
    format!("[[reach.caches]]\nname = {}\nway = '{way}'\n{rest}", quote(name))
}

fn caches(count: usize) -> String {
    (0..count).map(|i| cache(&format!("cache-{i}"), "workstream", "")).collect()
}

fn variables(count: usize) -> String {
    let names = (0..count).map(|i| format!("'VAR_{i}'")).collect::<Vec<_>>().join(", ");
    cache("cargo", "workstream", &format!("variables = [{names}]\n"))
}

#[test]
fn reach_refusals_name_the_key_and_line_and_admit_the_bounds() {
    type Bound = (fn(usize) -> String, usize, usize, &'static str, &'static str);
    let mut cases = vec![
        ("[reach]\nunconfined = 'yes'\n".into(), Some((2, "reach.unconfined", "a boolean"))),
        (scratch("relative"), Some((2, "reach.scratch", "an absolute path"))),
        ("[reach]\nmachine = [\n  \"/with\\u0000nul\",\n]\n".into(), Some((3, "reach.machine[0]", "no NUL"))),
        ("[reach]\ntoolchains = [42]\n".into(), Some((2, "reach.toolchains[0]", "a table"))),
        ("[[reach.toolchains]]\nvariables = []\n".into(), Some((1, "reach.toolchains[0].path", "required"))),
        (machines(0), Some((2, "reach.machine", "1 to 32"))),
        (cache("cargo", "private", ""), Some((3, "reach.caches[0].way", "read-only"))),
        (cache("cargo", "workstream", "path = '/caches/cargo'\n"), Some((4, "reach.caches[0].path", "not allowed"))),
        (cache("cargo", "read-only", ""), Some((3, "reach.caches[0].path", "required for a read-only cache"))),
        (cache("cargo", "shared", ""), Some((3, "reach.caches[0].path", "required for a shared cache"))),
        (
            [cache("cargo", "workstream", ""), cache("cargo", "workstream", "")].concat(),
            Some((5, "reach.caches[1].name", "already named")),
        ),
        (
            [
                cache("a", "workstream", ""),
                "[[reach.toolchains]]\npath = '/tool'\nvariables = ['DUP']\n".into(),
                cache("b", "workstream", "variables = ['DUP']\n"),
            ]
            .concat(),
            Some((10, "reach.caches[1].variables[0]", "already named")),
        ),
        (
            "[reach]\nunconfined = true\n\n[[reach.caches]]\nname = 'bad.name'\nway = 'workstream'\n".into(),
            Some((5, "reach.caches[0].name", "ASCII letters")),
        ),
        ("[reach]\ntoolchains = []\ncaches = []\n".into(), None),
    ];
    for name in ["", "a/b"] {
        cases.push((cache(name, "workstream", ""), Some((2, "reach.caches[0].name", "ASCII letters"))));
    }
    let reserved = ["SMITH_", "TOOL_NAME"].concat();
    for name in ["", "A=B", "A\0B", "HOME", "TMPDIR", reserved.as_str()] {
        let text = format!("[[reach.toolchains]]\npath = '/tool'\nvariables = [{}]\n", quote(name));
        cases.push((text, Some((3, "reach.toolchains[0].variables[0]", "a nonempty name"))));
    }
    let bounds: [Bound; 6] = [
        (|n| scratch(&format!("/{}", "p".repeat(n - 1))), 4095, 2, "reach.scratch", "at most 4095"),
        (machines, 32, 2, "reach.machine", "1 to 32"),
        (toolchains, 16, 1, "reach.toolchains", "0 to 16"),
        (caches, 16, 1, "reach.caches", "0 to 16"),
        (variables, 8, 4, "reach.caches[0].variables", "0 to 8"),
        (|n| cache(&"a".repeat(n), "workstream", ""), 64, 2, "reach.caches[0].name", "1 to 64"),
    ];
    for (make, bound, line, key, words) in bounds {
        cases.extend([(make(bound), None), (make(bound + 1), Some((line, key, words)))]);
    }
    for (text, problem) in cases {
        let read = parse(text.as_bytes(), Shape::Standalone, &facts());
        if let Some((line, key, words)) = problem {
            let why = read.expect_err(&format!("{key} is refused: {text}"));
            let [problem] = why.problems.as_slice() else { panic!("expected one refusal for {key}: {why}") };
            assert!(problem.starts_with(&format!("{FILE}:{line}: {key}: ")) && problem.contains(words), "{problem}");
        } else {
            assert!(read.is_ok(), "valid edge refused: {read:?}");
        }
    }
}
