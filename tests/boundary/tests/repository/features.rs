//! External entries carry their resolved feature union (tools/crates/design.md, 3.3).
//! Each of the three fixed contexts includes dev-dependencies and every occurrence,
//! including the host's build scripts and procedural macros. Members inherit one
//! request per entry; rustls's two entries are named only on their platforms.
//! Cargo's root settings unify the workspace, including crates below ours.
//! There are no exceptions. Unreadable metadata, tree output, packages or config fail.

use std::path::Path;
use std::process::{Child, Command, Stdio};

use fabrig_boundary::features::{CONTEXTS, Metadata, Occurrence, findings, metadata, occurrences, settings_findings};

use crate::support::snapshot;

#[test]
fn workspace_settings_unify_every_member() {
    let text = snapshot().text(Path::new(".cargo/config.toml")).expect("read workspace .cargo/config.toml");
    let failures = settings_findings(text);
    assert!(failures.is_empty(), "Feature settings findings:\n{}", failures.join("\n"));
}

fn cargo<const N: usize>(args: [&str; N]) -> impl FnOnce() -> Result<String, String> + '_ {
    let child = Command::new("cargo")
        .args(args)
        .current_dir(skein_scratch::paths::workspace())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    move || {
        let output = child.and_then(Child::wait_with_output).map_err(|why| format!("cargo {args:?}: {why}"))?;
        if !output.status.success() {
            return Err(format!("cargo {args:?}: {}\n{}", output.status, String::from_utf8_lossy(&output.stderr)));
        }
        String::from_utf8(output.stdout).map_err(|why| format!("cargo {args:?}: output is not UTF-8: {why}"))
    }
}

struct Reading {
    context: &'static str,
    metadata: Metadata,
    occurrences: Vec<Occurrence>,
}

fn readings() -> Result<Vec<Reading>, String> {
    let children: Vec<_> = CONTEXTS
        .iter()
        .map(|&context| {
            let metadata =
                cargo(["metadata", "--format-version", "1", "--offline", "--locked", "--filter-platform", context]);
            let tree = cargo([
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
            ]);
            (context, metadata, tree)
        })
        .collect();

    // Drain every child before reporting the first failure in context order.
    let outputs: Vec<_> = children.into_iter().map(|(context, metadata, tree)| (context, metadata(), tree())).collect();
    outputs
        .into_iter()
        .map(|(context, output, tree)| {
            let metadata = metadata(&output?)?;
            let occurrences = occurrences(&tree?, &metadata)?;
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
