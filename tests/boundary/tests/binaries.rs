//! Fixtures for the deployment binaries' dependency closure rules.

use std::path::Path;

use fabrig_boundary::binaries::{Finding, Row, Rule, closures, findings};

#[test]
fn shared_subtrees_keep_each_roots_feature_context() {
    let trees = "0one v0.0.0 (/workspace/temper/one)|default\n1shared v1.0.0|host (*)\n\n0two v0.0.0 (/workspace/temper/two)|\n1shared v1.0.0|target\n2target-only v1.0.0|\n1shared v1.0.0|host\n2host-only v1.0.0|\n";
    let closures = closures(Path::new("/workspace"), trees).expect("fixture trees");
    assert_eq!(
        closures["one"],
        [("host-only".to_owned(), None), ("one".to_owned(), Some("temper".to_owned())), ("shared".to_owned(), None)]
    );
    assert_eq!(
        closures["two"],
        [
            ("host-only".to_owned(), None),
            ("shared".to_owned(), None),
            ("target-only".to_owned(), None),
            ("two".to_owned(), Some("temper".to_owned()))
        ]
    );
}

#[test]
fn unreadable_trees_cannot_hide_a_dependency_closure() {
    for tree in [
        "",
        "0",
        "package v1.0.0|",
        "1package v1.0.0|",
        "0package v1.0.0",
        "0package|",
        "0package v1.0.0|\n2dependency v1.0.0|",
        "0package v1.0.0|\n0package v1.0.0|",
        "0one v0.0.0|\n1shared v1.0.0|\n2target-only v1.0.0|\n0two v0.0.0|\n1shared v1.0.0|",
        "0one v0.0.0|\n1shared v1.0.0|\n0two v0.0.0|\n1shared v1.0.0|\n2host-only v1.0.0|",
    ] {
        assert!(closures(Path::new("/workspace"), tree).is_err(), "{tree:?}");
    }
}

#[test]
fn closure_matching() {
    use Finding::{Empty, Excluded, LacksPackage, MissingException, NeedlessException};

    struct Case {
        label: &'static str,
        rules: &'static [(&'static str, Rule)],
        exceptions: &'static [(&'static str, &'static str)],
        closure: &'static [(&'static str, Option<&'static str>)],
        expected: &'static [Finding<'static>],
    }

    for case in [
        Case {
            label: "only names; external crates are never excluded",
            rules: &[("temper", Rule::Only(&["temper-agent", "temper-shell"]))],
            exceptions: &[],
            closure: &[
                ("temper-agent", Some("temper")),
                ("temper-shell", Some("temper")),
                ("temper-service", Some("temper")),
                ("serde", None),
                ("temper-outside", None),
            ],
            expected: &[Excluded("temper-service")],
        },
        Case {
            label: "not a prefix; unruled trees are held whole",
            rules: &[("smith", Rule::Not(&["smith-agent-"]))],
            exceptions: &[],
            closure: &[
                ("temper-agent", Some("temper")),
                ("smith-agent-shell", Some("smith")),
                ("smith-agents", Some("smith")),
                ("smith-agent-outside", None),
            ],
            expected: &[Excluded("smith-agent-shell")],
        },
        Case {
            label: "not a name is not a prefix",
            rules: &[("smith", Rule::Not(&["smith-domain"]))],
            exceptions: &[],
            closure: &[
                ("temper-agent", Some("temper")),
                ("smith-domain", Some("smith")),
                ("smith-domain-run", Some("smith")),
            ],
            expected: &[Excluded("smith-domain")],
        },
        Case {
            label: "only a prefix does not admit a similar name",
            rules: &[("temper", Rule::Only(&["temper-agent-"]))],
            exceptions: &[],
            closure: &[("temper-agent", Some("temper")), ("temper-agent-shell", Some("temper"))],
            expected: &[Excluded("temper-agent")],
        },
        Case {
            label: "only none excludes the named tree alone",
            rules: &[("jig", Rule::Only(&[]))],
            exceptions: &[],
            closure: &[("temper-agent", Some("temper")), ("jig-client", Some("jig")), ("jig-external", None)],
            expected: &[Excluded("jig-client")],
        },
        Case {
            label: "exceptions are exact, held and excluded",
            rules: &[("smith", Rule::Not(&["smith-domain-"]))],
            exceptions: &[("smith-domain-run", "shared vocabulary")],
            closure: &[
                ("temper-agent", Some("temper")),
                ("smith-domain-run", Some("smith")),
                ("smith-domain-run-extra", Some("smith")),
            ],
            expected: &[Excluded("smith-domain-run-extra")],
        },
        Case {
            label: "missing exception",
            rules: &[("smith", Rule::Not(&["smith-domain-"]))],
            exceptions: &[("smith-domain-run", "shared vocabulary")],
            closure: &[("temper-agent", Some("temper"))],
            expected: &[MissingException("smith-domain-run")],
        },
        Case {
            label: "needless exception",
            rules: &[("smith", Rule::Not(&["smith-agent-"]))],
            exceptions: &[("smith-domain-run", "shared vocabulary")],
            closure: &[("temper-agent", Some("temper")), ("smith-domain-run", Some("smith"))],
            expected: &[NeedlessException("smith-domain-run")],
        },
        Case { label: "empty closure", rules: &[], exceptions: &[], closure: &[], expected: &[Empty, LacksPackage] },
        Case {
            label: "lacks its own package",
            rules: &[],
            exceptions: &[],
            closure: &[("serde", None)],
            expected: &[LacksPackage],
        },
    ] {
        let row = Row { package: "temper-agent", rules: case.rules, exceptions: case.exceptions };
        let closure: Vec<_> =
            case.closure.iter().map(|(name, tree)| ((*name).to_owned(), tree.map(str::to_owned))).collect();
        assert_eq!(findings(&row, &closure), case.expected, "{}: {row:?}, {closure:?}", case.label);
    }
}
