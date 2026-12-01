//! Each binary's normal dependency closure (temper/docs/design/protocol/binaries.md, 4).

use std::path::Path;
use std::process::{Command, Stdio};

use fabrig_boundary::binaries::{Finding, Row, Rule, closure, closures, findings};

const ROWS: &[Row] = &[
    Row {
        package: "temper",
        rules: &[
            (
                "temper",
                Rule::Only(&[
                    "temper",
                    "temper-client-shell",
                    "temper-client-domain",
                    "temper-client-domain-forge",
                    "temper-client-domain-pages",
                    "temper-client-protocol-wire",
                    "temper-client-shell-cli",
                    "temper-client-shell-terminal",
                    "temper-client-shell-tui",
                    "temper-client-redaction",
                    "temper-client-tools",
                    "temper-client-tools-attention",
                    "temper-client-tools-history",
                    "temper-client-tools-jig",
                    "temper-charter-set",
                    "temper-client-tui",
                    "temper-client-view",
                    "temper-client-view-words",
                    "temper-client-view-parts",
                    "temper-client-view-work",
                    "temper-client-view-setup",
                    "temper-fetch",
                    "temper-fetch-shell",
                    "temper-shell",
                    "temper-docs",
                    "temper-version",
                ]),
            ),
            (
                "jig",
                Rule::Only(&[
                    "jig-client",
                    "jig-client-domain",
                    "jig-client-protocol-http",
                    "jig-client-protocol-link",
                    "jig-client-protocol-wire",
                    "jig-client-shell-native",
                    "jig-client-view",
                    "jig-client-view-words",
                    "jig-client-view-codec",
                ]),
            ),
            ("smith", Rule::Only(&[])),
        ],
        exceptions: &[
            (
                "temper-settings-form",
                "The no_std settings form and its words are rendered by ctl's tools and decoded by the engine.",
            ),
            (
                "temper-protocol-records",
                "The pasted forge bundle's codec is encoded by the client and decoded by the engine, without its forge feature.",
            ),
            (
                "temper-protocol-reaches",
                "The no_std subjects of what reaches a person are shared by the client's forge pages, the way reader, and the engine.",
            ),
            ("temper-protocol-ways", "Ctl uses the engine's sans-io way reader to read offers and copy stock ways."),
            (
                "jig-domain-people",
                "The way reader checks names with the shared settings name rule; extracting it would remove no io or process.",
            ),
            (
                "jig-domain-tasks",
                "The way reader uses the shared charter reason names and bits; extracting them would remove no io or process.",
            ),
            (
                "jig-domain-contract",
                "The shared settings names and charter reasons used by the way reader are defined in this sans-io vocabulary.",
            ),
            (
                "jig-domain-link",
                "The way reader's shared contract vocabulary carries the membership problem; extracting it would remove no io or process.",
            ),
            (
                "jig-protocol-transcript",
                "Jig's bounded translation of smith's turns into client vocabulary is read by jig-client-protocol-link; cutting it is jig's change.",
            ),
            (
                "smith-transcript",
                "The sans-io turns beneath jig-protocol-transcript are shared vocabulary; cutting them removes no io or process from the client.",
            ),
        ],
    },
    Row {
        package: "temper-engine",
        rules: &[
            ("temper", Rule::Not(&["temper-worker-", "temper-service"])),
            ("jig", Rule::Not(&["jig-protocol-worker-agents", "jig-protocol-worker-link"])),
            (
                "smith",
                Rule::Not(&[
                    "smith-host-",
                    "smith-agent-",
                    "smith-local-",
                    "smith-inline-agent",
                    "smith-domain",
                    "smith-domain-",
                    "smith-protocol-channel",
                    "smith-protocol-events",
                    "smith-protocol-llm",
                    "smith-protocol-machine",
                    "smith-protocol-program",
                    "smith-events",
                ]),
            ),
        ],
        exceptions: &[
            (
                "smith-domain",
                "Jig's charter and the engine's translation speak smith's sans-io agent vocabulary; extracting it would remove no io or process.",
            ),
            (
                "smith-domain-run",
                "The charter's run is shared sans-io vocabulary; extracting it would remove no io or process.",
            ),
            (
                "smith-domain-session",
                "Start, Event and Transcript are shared sans-io vocabulary; extracting them would remove no io or process.",
            ),
            (
                "smith-domain-tools",
                "Smith's agent tools are shared sans-io vocabulary; extracting them would remove no io or process.",
            ),
        ],
    },
    Row {
        package: "temper-worker",
        rules: &[
            (
                "temper",
                Rule::Not(&[
                    "temper-engine-",
                    "temper-box-",
                    "temper-fake",
                    "temper-fake-",
                    "temper-init",
                    "temper-client-bundle",
                    "temper-client-shell-web",
                    "temper-forge-setup",
                    "temper-forge-setup-shell",
                    "temper-protocol-records-forge",
                    "temper-service",
                    "temper-agent-shell",
                ]),
            ),
            ("smith", Rule::Not(&["smith-agent-shell", "smith-agent-service", "smith-local-", "smith-inline-agent"])),
        ],
        exceptions: &[],
    },
    Row {
        package: "temper-agent",
        rules: &[
            (
                "temper",
                Rule::Only(&[
                    "temper-agent",
                    "temper-agent-shell",
                    "temper-shell",
                    "temper-docs",
                    "temper-launcher",
                    "temper-fetch",
                    "temper-fetch-shell",
                    "temper-version",
                ]),
            ),
            ("jig", Rule::Only(&[])),
        ],
        exceptions: &[],
    },
];

fn cargo_tree(root: &Path, packages: &[&str], inverse: Option<&str>) -> Result<String, String> {
    let mut command = Command::new("cargo");
    command.args(["tree", "--locked", "--offline", "-e", "normal"]);
    for package in packages {
        command.args(["-p", package]);
    }
    if let Some(name) = inverse {
        command.args(["-i", name]);
    } else if packages.len() == 1 {
        command.args(["--prefix", "none", "--format", "{p}"]);
    } else {
        command.args(["--prefix", "depth", "--format", "{p}|{f}"]);
    }
    command.current_dir(root).stdin(Stdio::null());
    let output = command.output().map_err(|why| format!("{command:?}: {why}"))?;
    if !output.status.success() || output.stdout.trim_ascii().is_empty() {
        return Err(format!(
            "{command:?}: {} (nonempty output required)\n{}\n{}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        ));
    }
    String::from_utf8(output.stdout).map_err(|why| format!("{command:?}: output is not UTF-8: {why}"))
}

#[test]
fn deployment_binaries_hold_their_closures() {
    let root = skein_scratch::paths::workspace();
    let packages: Vec<_> = ROWS.iter().map(|row| row.package).collect();
    let output = cargo_tree(&root, &packages, None).expect("deployment dependency trees read");
    let closures = closures(&root, &output);
    let mut failures = Vec::new();
    for row in ROWS {
        let separate;
        let closure = if let Ok(closures) = &closures {
            closures.get(row.package).expect("cargo tree holds each selected root")
        } else {
            let output = cargo_tree(&root, &[row.package], None).expect("standalone dependency tree reads");
            separate = self::closure(&root, &output);
            &separate
        };
        println!("{}: {} crates, {} exceptions", row.package, closure.len(), row.exceptions.len());
        for finding in findings(row, closure) {
            let detail = match finding {
                Finding::Empty => "empty closure".to_owned(),
                Finding::LacksPackage => "closure lacks its own package".to_owned(),
                Finding::Excluded(name) => {
                    let path = cargo_tree(&root, &[row.package], Some(name)).unwrap_or_else(|why| why);
                    format!("excluded crate {name}\n{path}")
                }
                Finding::MissingException(name) => format!("{name}: an exception the closure no longer holds: drop it"),
                Finding::NeedlessException(name) => format!("{name}: an exception no rule excludes: drop it"),
            };
            failures.push(format!("{}: {detail}", row.package));
        }
    }
    assert!(
        failures.is_empty(),
        "Deployment binaries' dependency boundaries (temper/docs/design/protocol/binaries.md, 4):\n{}",
        failures.join("\n"),
    );
}
