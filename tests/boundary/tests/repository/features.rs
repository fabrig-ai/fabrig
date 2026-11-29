//! External entries carry their resolved feature union (tools/crates/design.md, 3.3).
//! Each of the three fixed contexts includes dev-dependencies and every occurrence,
//! including the host's build scripts and procedural macros. Members inherit one
//! request per entry; rustls's two entries are named only on their platforms.
//! Cargo's root settings unify the workspace, including crates below ours.
//! There are no exceptions. Unreadable metadata, tree output, packages or config fail.

use std::process::{Command, Stdio};

use fabrig_boundary::features::{CONTEXTS, Metadata, Occurrence, findings, metadata, occurrences, settings_findings};

#[test]
fn workspace_settings_unify_every_member() {
    let path = skein_scratch::paths::workspace().join(".cargo/config.toml");
    let text = std::fs::read_to_string(&path).expect("read workspace .cargo/config.toml");
    let failures = settings_findings(&text);
    assert!(failures.is_empty(), "Feature settings findings:\n{}", failures.join("\n"));
}

fn cargo(args: &[&str]) -> Result<String, String> {
    let output = Command::new("cargo")
        .args(args)
        .current_dir(skein_scratch::paths::workspace())
        .stdin(Stdio::null())
        .output()
        .map_err(|why| format!("cargo {args:?}: {why}"))?;
    if !output.status.success() {
        return Err(format!("cargo {args:?}: {}\n{}", output.status, String::from_utf8_lossy(&output.stderr)));
    }
    String::from_utf8(output.stdout).map_err(|why| format!("cargo {args:?}: output is not UTF-8: {why}"))
}

struct Reading {
    context: &'static str,
    metadata: Metadata,
    occurrences: Vec<Occurrence>,
}

fn readings() -> Result<Vec<Reading>, String> {
    CONTEXTS
        .iter()
        .map(|context| {
            let metadata = metadata(&cargo(&[
                "metadata",
                "--format-version",
                "1",
                "--offline",
                "--locked",
                "--filter-platform",
                context,
            ])?)?;
            let tree = cargo(&[
                "tree",
                "--workspace",
                "--offline",
                "--locked",
                "--target",
                context,
                "-e",
                "normal,build,dev",
                "--prefix",
                "none",
                "--format",
                "{p}|{f}",
            ])?;
            let occurrences = occurrences(&tree, &metadata)?;
            Ok(Reading { context, metadata, occurrences })
        })
        .collect()
}

#[test]
fn workspace_entries_carry_every_contexts_union() {
    let failures: Vec<_> = readings()
        .expect("workspace feature readings")
        .iter()
        .flat_map(|reading| findings(reading.context, &reading.metadata, &reading.occurrences))
        .collect();
    assert!(failures.is_empty(), "Feature findings:\n{}", failures.join("\n"));
}
