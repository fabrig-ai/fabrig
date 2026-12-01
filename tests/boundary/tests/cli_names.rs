//! Fixtures for declared environment names and their rendered documents.

use std::collections::BTreeSet;

use fabrig_boundary::cli_names::{Matcher, Names, TREES, document_entries, named_tree, owner_set};
use skein_shell::{Fallback, Set, Setting, Settings, Table, TestTable, Variable, Way};

#[test]
fn owner_set_constants_are_not_environment_names() {
    let mut names = Names::default();
    names.file(
        "JIG_SET SKEIN_SET SMITH_SET JIG_STORE_SET TEMPER_WORKER_SET HEARTH_BUILDER_SET JIG_SETTING",
        &Matcher::new(TREES, BTreeSet::new()),
    );
    assert_eq!(names.findings(TREES), ["HEARTH_BUILDER_SET", "JIG_SETTING", "TEMPER_WORKER_SET"]);
}

#[test]
fn names_are_judged() {
    let trees = &[("demo", "DEMO"), ("other", "OTHER")];
    for (label, tree, document, files, expected) in [
        ("declared", "demo", "### `DEMO_CONFIG`\n- **Set:** public", "DEMO_CONFIG", vec![]),
        ("undeclared", "demo", "", "DEMO_CONFIG", vec!["DEMO_CONFIG"]),
        (
            "wrong set",
            "demo",
            "### `DEMO_CONFIG`\n- **Set:** internal",
            "DEMO_CONFIG",
            vec!["DEMO_CONFIG: declared internal, named public"],
        ),
        (
            "unread",
            "demo",
            "### `DEMO_CONFIG`\n- **Set:** public",
            "",
            vec!["DEMO_CONFIG: declared, never read or set"],
        ),
        (
            "wrong tree",
            "other",
            "### `DEMO_CONFIG`\n- **Set:** public",
            "DEMO_CONFIG",
            vec!["DEMO_CONFIG: declared under other, named demo"],
        ),
        ("internal", "demo", "### `DEMO_INTERNAL_DUMP`\n- **Set:** internal", "DEMO_INTERNAL_DUMP", vec![]),
        ("test", "demo", "### `DEMO_TEST_RATE`\n- **Set:** test", "DEMO_TEST_RATE", vec![]),
        ("maximal words", "demo", "", "xDEMO_CONFIG DEMO_CONFIGx DEMO_ 1DEMO_CONFIG DEMO_éDEMO_A", vec!["DEMO_A"]),
        ("digits and underscores", "demo", "", "(DEMO_2_X) DEMO__", vec!["DEMO_2_X", "DEMO__"]),
        (
            "first set only",
            "demo",
            "- **Set:** test\n### `DEMO_CONFIG`\ntext\n- **Set:** public\n- **Set:** internal",
            "DEMO_CONFIG",
            vec![],
        ),
        ("host declaration", "demo", "### `HOST_HOME`\n- **Set:** public", "HOST_HOME", vec![]),
        (
            "host unread",
            "demo",
            "### `HOST_HOME`\n- **Set:** public",
            "",
            vec!["HOST_HOME: declared, never read or set"],
        ),
        (
            "host maximal words",
            "demo",
            "### `HOST_HOME`\n- **Set:** public",
            "xHOST_HOME HOST_HOMEx 1HOST_HOME",
            vec!["HOST_HOME: declared, never read or set"],
        ),
        ("host after non-ASCII", "demo", "### `HOST_HOME`\n- **Set:** public", "éHOST_HOME", vec![]),
        ("host at start", "demo", "### `HOST_HOME`\n- **Set:** public", "HOST_HOME rest", vec![]),
        ("host punctuation", "demo", "### `HOST_HOME`\n- **Set:** public", "(HOST_HOME).", vec![]),
        ("duplicate use", "demo", "", "DEMO_CONFIG DEMO_CONFIG", vec!["DEMO_CONFIG"]),
    ] {
        let mut names = Names::default();
        names.document(tree, document).expect("the row's document parses");
        let matcher = Matcher::new(trees, names.declared());
        names.file(files, &matcher);
        assert_eq!(names.findings(trees), expected, "{label}");
    }
}

#[test]
fn one_pass_matches_per_name_search() {
    fn reference_file(names: &mut Names, text: &str, trees: &[(&str, &str)], declared: &BTreeSet<&str>) {
        fn word_byte(byte: u8) -> bool {
            byte.is_ascii_alphanumeric() || byte == b'_'
        }

        fn words_with<'a>(text: &'a str, prefix: &'a str) -> impl Iterator<Item = &'a str> {
            text.match_indices(prefix).filter_map(move |(start, _)| {
                if start > 0 && word_byte(text.as_bytes()[start - 1]) {
                    return None;
                }
                let rest = &text[start..];
                let end = rest.bytes().take_while(|byte| word_byte(*byte)).count();
                Some(&rest[..end])
            })
        }

        for (_, prefix) in trees {
            for word in words_with(text, prefix) {
                if named_tree(word, trees).is_some() && !owner_set(word) {
                    names.tokens.insert(word.to_owned());
                    names.used.insert(word.to_owned());
                }
            }
        }
        for name in declared {
            if words_with(text, name).any(|word| word == *name) {
                names.used.insert((*name).to_owned());
            }
        }
    }

    fn compare(
        text: &str,
        remaining: usize,
        matcher: &Matcher<'_>,
        trees: &[(&str, &str)],
        declared: &BTreeSet<&str>,
    ) -> usize {
        let mut names = Names::default();
        names.file(text, matcher);
        let mut reference = Names::default();
        reference_file(&mut reference, text, trees, declared);
        assert_eq!(names.tokens, reference.tokens, "tokens for {text:?}");
        assert_eq!(names.used, reference.used, "used for {text:?}");

        let mut count = 1;
        if remaining > 0 {
            for fragment in ["DEMO", "_", "DEMO_A", "HOST_HOME", "x", "1", " ", "é", "_STORE_SET", "OTHER_2", "DEMO_"]
            {
                count += compare(&format!("{text}{fragment}"), remaining - 1, matcher, trees, declared);
            }
        }
        count
    }

    let trees = &[("demo", "DEMO"), ("other", "OTHER")];
    let declared = BTreeSet::from(["DEMO_A", "HOST_HOME"]);
    let matcher = Matcher::new(trees, declared.iter().map(|name| (*name).to_owned()).collect());
    let count = compare("", 3, &matcher, trees, &declared);
    eprintln!("Compared {count} texts.");
}

#[test]
fn a_whole_word_wins_over_overlapping_candidates() {
    let trees = &[("demo", "DEMO"), ("other", "DEMO_LONG")];
    let mut names = Names::default();
    names
        .document(
            "demo",
            "### `XDEMO_A_END`\n- **Set:** public\n### `HOST_HOME`\n- **Set:** public\n### `HOST_HOME_ROOT`\n- **Set:** public",
        )
        .expect("overlapping declarations");
    let matcher = Matcher::new(trees, names.declared());
    names.file("XDEMO_A_END HOST_HOME_ROOT xHOST_HOME DEMO_LONG_12 DEMO_12HOST_HOME", &matcher);
    assert_eq!(names.tokens, BTreeSet::from(["DEMO_12HOST_HOME".to_owned(), "DEMO_LONG_12".to_owned()]));
    assert_eq!(
        names.used,
        BTreeSet::from([
            "DEMO_12HOST_HOME".to_owned(),
            "DEMO_LONG_12".to_owned(),
            "HOST_HOME_ROOT".to_owned(),
            "XDEMO_A_END".to_owned(),
        ])
    );
    assert_eq!(named_tree("DEMO_LONG_12", trees), Some("demo"));
}

#[test]
fn names_in_raw_strings_and_comments_are_found() {
    let trees = &[("demo", "DEMO")];
    let matcher = Matcher::new(trees, BTreeSet::new());
    let mut names = Names::default();
    names.file("let s = r#\"DEMO_RAW\"#;\n/* DEMO_BLOCK */\n// DEMO_LINE\n", &matcher);
    assert_eq!(names.findings(trees), ["DEMO_BLOCK", "DEMO_LINE", "DEMO_RAW"]);
}

const DIRECTORIES: Settings = Settings {
    tool: "demo",
    about: "The deployment's directory.",
    table: &[Setting {
        name: "config",
        value: "DIR",
        about: "The configuration directory.",
        fallback: Fallback::Text("config"),
        set: Set::Public,
        twin: Some("DEMO_CONFIG"),
        notes: "",
    }],
};

const JOB: Variable = Variable {
    name: "DEMO_JOB",
    set: Set::Public,
    form: "ID",
    line: "The job passed to child programs.",
    absent: "There is no job.",
    notes: "",
    way: Way::Sets,
};

const DUMP: Variable = Variable { name: "DEMO_INTERNAL_DUMP", set: Set::Internal, way: Way::Reads, ..JOB };
const TEST_RATE: Variable = Variable { name: "DEMO_TEST_RATE", set: Set::Test, way: Way::Reads, ..JOB };

const BOX: Table = Table {
    binary: "demo-box",
    line: "A demonstration box.",
    version: "0.1.0",
    commit: "0123456789ab",
    commands: &[],
    settings: &[&DIRECTORIES],
    variables: &[&JOB, &DUMP],
    more: "",
};
const ENGINE: Table = Table { binary: "demo-engine", variables: &[], ..BOX };
const TESTS: TestTable = TestTable { tree: "demo", variables: &[TEST_RATE] };

#[test]
fn rendered_documents_read_back() {
    let tree = &[&BOX, &ENGINE];
    for (label, document, expected) in [
        ("box", BOX.environment_document(tree), vec![("DEMO_JOB", "public"), ("DEMO_INTERNAL_DUMP", "internal")]),
        ("engine", ENGINE.environment_document(tree), vec![]),
        ("common", Table::common_document("demo", tree), vec![("DEMO_CONFIG", "public")]),
        ("test", TESTS.document(), vec![("DEMO_TEST_RATE", "test")]),
    ] {
        let entries = document_entries(&document).unwrap_or_else(|why| panic!("{label}: {why}"));
        assert_eq!(entries, expected, "{label}: {document}");
    }
}
