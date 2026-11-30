//! The repository step's codecs checks (tools/repository-step/design.md, 2).

use std::process::Command;

use fabrig_boundary::codecs::{Allowance, Exception, Package, VersionAllowance, findings, packages, version_findings};

const ALLOWED: &[Allowance] = &[
    Allowance {
        package: "jig-protocol-worker-wire",
        dependency: "skein-channel",
        reason: "it declares its channel's kinds and schema in skein-channel's vocabulary beside its records, and skein-channel depends on skein-lib alone",
    },
    Allowance { package: "smith-channel", dependency: "skein-channel", reason: "the same, for smith's channel" },
    Allowance {
        package: "jig-protocol-worker-wire",
        dependency: "smith-channel",
        reason: "protocol/channel/wires.md, 2: spoken() states smith's channel identity",
    },
    Allowance {
        package: "jig-protocol-worker-wire",
        dependency: "smith-charter",
        reason: "protocol/channel/wires.md, 2: spoken() states smith's charter identity",
    },
    Allowance {
        package: "jig-protocol-worker-wire",
        dependency: "smith-transcript",
        reason: "protocol/channel/wires.md, 2: spoken() states smith's transcript identity",
    },
    Allowance {
        package: "temper-protocol-worker-wire",
        dependency: "jig-protocol-worker-wire",
        reason: "protocol/wires.md, 6: application() builds jig's Application, Spoken and roots for temper's payloads",
    },
];

const EXCEPTIONS: &[Exception] = &[];

const VERSION_ALLOWED: &[VersionAllowance] = &[VersionAllowance {
    package: "skein-codec-tests",
    reason: "skein's codec fixtures: its every texts compare the old and new generated decoders",
}];

pub(super) fn workspace_packages() -> Vec<Package> {
    let output = Command::new("cargo")
        .args(["metadata", "--no-deps", "--format-version", "1", "--locked"])
        .current_dir(skein_scratch::paths::workspace())
        .output()
        .expect("cargo metadata starts");
    assert!(output.status.success(), "cargo metadata: {}\n{}", output.status, String::from_utf8_lossy(&output.stderr));
    packages(&String::from_utf8(output.stdout).expect("cargo metadata is UTF-8")).expect("workspace metadata reads")
}

#[test]
fn workspace_families_hold_one_version() {
    let packages = workspace_packages();
    for finding in version_findings(&packages, &[]) {
        eprintln!("{finding}");
    }
    let failures = version_findings(&packages, VERSION_ALLOWED);
    assert!(failures.is_empty(), "Version findings:\n{}", failures.join("\n"));
}

#[test]
fn workspace_generated_records_have_only_codec_dependencies() {
    let packages = workspace_packages();
    for finding in findings(&packages, ALLOWED, &[]) {
        eprintln!("{finding}");
    }
    let failures = findings(&packages, ALLOWED, EXCEPTIONS);
    assert!(failures.is_empty(), "Codec findings:\n{}", failures.join("\n"));
}
