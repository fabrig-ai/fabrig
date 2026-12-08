//! Temper's process and file lock boundary (tools/repository-step/design.md, 3).

use std::path::Path;

use crate::snapshot::Snapshot;

/// Whether the source uses a process or file lock form.
#[must_use]
pub fn forbidden(source: &str) -> bool {
    let compact: String = source.chars().filter(|c| !c.is_whitespace()).collect();
    // Calls through the setup's process boundary are not std process operations
    // (temper/docs/design/protocol/setup/crate-layout.md, 1).
    let compact = compact.replace("temper_forge_setup_shell::process::", "ForgeProcess::");
    compact.contains("std::process")
        || compact.contains("process::") && compact.contains("usestd::{")
        || ["CommandExt", "try_lock", "lock_shared", ".lock()"].iter().any(|name| compact.contains(name))
}
/// Whether the source uses a form not permitted at this path.
#[must_use]
pub fn forbidden_at(path: &Path, source: &str) -> bool {
    let source = if path.ends_with("temper-box-shell/src/binary.rs")
        || path.ends_with("temper-client-shell/src/lib.rs")
        || path.ends_with("temper-engine/main.rs")
        || path.ends_with("temper-engine-shell/src/binary.rs")
        || path.ends_with("temper-agent/main.rs")
        || path.ends_with("temper-agent-shell/src/entry.rs")
        || path.ends_with("temper-worker-shell/src/binary.rs")
    {
        source.replace("std::process::ExitCode", "ExitCode").replace("process::ExitCode", "ExitCode")
    } else if path.ends_with("temper-client-walk-tool/src/cli.rs") {
        // The walk tool finds the checkout it reads with git rev-parse --show-toplevel
        // (temper/docs/design/client/journey-walks.md, 5). Locks and other process operations stay guarded.
        source
            .replacen("\n    process::{Command as Child, ExitCode, Stdio},\n", "\n    CheckoutProcess,\n", 1)
            .replace("std::process::ExitCode", "ExitCode")
            .replace("process::ExitCode", "ExitCode")
    } else if path.ends_with("temper-client-shell-tui/src/start.rs") {
        // The front prints the box's final diagnostic after leaving the terminal (client/tui/box.md).
        // A stderr guard is not a file lock; all process operations stay guarded.
        source.replace("std::io::stderr().lock()", "FrontDiagnostic")
    } else if path.ends_with("temper-client-shell/src/box_binary.rs") {
        // Without a terminal, the client execs this build's box after the lookup
        // (client/box-binary.md, 5). Stream guards are not file locks.
        source
            .replace("std::process::Command", "BoxExecCommand")
            .replace("process::CommandExt", "BoxExec")
            .replace("io::stdout().lock()", "FetchProgress")
            .replace("io::stderr().lock()", "FetchDiagnostic")
    } else if path.ends_with("temper-box-shell/src/serve.rs") {
        // Boxed serve reads the first link's secret from stdin (protocol/setup/box.md, 1).
        // Its stdin guard is not a file lock; file locks and process operations stay guarded.
        source.replace("std::io::stdin().lock()", "BoxLinkInput")
    } else if path.ends_with("temper-worker-shell/src/program_login.rs") {
        // Terminal sign-in execs smith's command (protocol/credentials-llm-accounts.md, 1).
        // Other process types and every lock operation retain the same guard.
        source.replace("std::process::Command", "TerminalCommand").replace("process::CommandExt", "TerminalExec")
    } else if path.ends_with("temper-box-shell/src/program_login.rs") {
        // The box only names the worker shell's prepared command type.
        // Guard direct construction and execution even when the type is imported.
        let compact: String = source.chars().filter(|c| !c.is_whitespace()).collect();
        if ["Command::", ".spawn(", ".status(", ".output(", ".exec("].iter().any(|name| compact.contains(name)) {
            return true;
        }
        compact
            .replace("Result<std::process::Command,String>", "PreparedLoginCommand")
            .replace("{process::Command,", "{")
            .replace(",process::Command,", ",")
            .replace("{process::Command}", "{}")
            .replace(",process::Command}", "}")
    } else if path == Path::new("temper/crates/temper-client-shell-cli/src/bound/disk.rs") {
        // Bound writers and setup contend on ctl's directory inode (protocol/setup/box-connect.md, 3).
        // Only this nonblocking acquisition is declared; other file locks and processes stay guarded.
        source.replacen(
            "pub(super) fn try_acquire(file: &File) -> Result<bool, String> {\n    match file.try_lock() {",
            "BoundDirectoryAdmission",
            1,
        )
    } else if path.ends_with("temper-engine-shell/src/upgrade/scratch.rs") {
        // Rehearsal scratch uses io's nonblocking exclusive flock (protocol/binaries.md, 2).
        // Blocking locks, shared locks and process operations stay guarded.
        source.replace(".try_lock()", ".scratch_lock()")
    } else if path.ends_with("temper-fetch-shell/src/fetch.rs") {
        // Claude Code's missing build is fetched under an exclusive file lock
        // (protocol/setup/owned.md, 6); process operations stay in process.rs.
        source.replace(".lock()", ".fetch_lock()")
    } else if path.ends_with("temper-fetch-shell/src/box_binary.rs") {
        // Finding this build runs bounded --version candidates and holds the cache lock
        // (client/box-binary.md, 2); other process operations stay guarded.
        source.replace("std::process::{Command, Stdio}", "CandidateProcess").replace(".lock()", ".box_lock()")
    } else if path.ends_with("temper-launcher/src/lib.rs") {
        // The launcher execs the pinned build and links the running executable;
        // its process id names concurrent link replacements (protocol/setup/owned.md, 6).
        source
            .replace("std::process::Command", "LauncherCommand")
            .replace("process::CommandExt", "LauncherExec")
            .replace("std::process::current_exe", "LauncherExecutable")
            .replace("std::process::id", "LauncherId")
    } else if path.ends_with("temper-client-journeys-tool/src/run.rs") {
        // The internal recording tool builds and starts its children and maps its exits
        // (temper/docs/design/testing/tools.md, 3–4). Locks and other process operations stay guarded.
        source
            .replace("std::process::Command", "JourneyCommand")
            .replace("std::process::ExitCode", "JourneyExitCode")
            .replace("std::process::exit", "JourneyExit")
            .replace("std::process::id", "JourneyId")
    } else if path.ends_with("temper-service-shell/src/restart_fault.rs") {
        // The process tier's exact-listener fault aborts its own serve only.
        // Process creation, exec and every lock still belong to their boundaries.
        source.replace("std::process::abort", "RestartFaultAbort")
    } else if path.ends_with("temper-box-shell/src/testing/fake_backend_fixtures.rs")
        || path.ends_with("temper-box-shell/src/testing/init_fixtures.rs")
        || path.ends_with("temper-fetch-shell/src/testing.rs")
    {
        // Fixtures a library's tests share with its real-loop binary name their scratch
        // directories by process id, as those tests did. Every other process operation
        // and every lock still belongs to its boundary.
        source.replace("std::process::id", "FixtureScratchId")
    } else {
        source.into()
    };
    forbidden(&source)
}
// The internal tools spawn builds, browsers and git outside setup's process boundary
// (temper/docs/design/testing/tools.md, 5); every other crate stays scanned.
const TOOL_CRATES: &[&str] = &[
    "temper-client-gallery-tool",
    "temper-client-journeys-tool",
    "temper-git-transcripts-tool",
    "temper-playground-serve-tool",
    "temper-stage-one-tool",
    "temper-twin-tool",
    "temper-qa-tool",
];
/// Whether this crate is skipped by name.
#[must_use]
pub fn tool_crate(path: &Path) -> bool {
    path.file_name().is_some_and(|name| TOOL_CRATES.iter().any(|tool| name == *tool))
}
/// Check temper's crate sources in the snapshot.
///
/// # Panics
/// Panics if a source cannot be read or uses a forbidden process or lock form.
pub fn check(snapshot: &Snapshot) {
    const CRATES: &str = "temper/crates";
    snapshot.check_directory(Path::new(CRATES)).expect("crates");
    for path in snapshot.under(CRATES) {
        let Some((package, within_crate)) = path[CRATES.len() + 1..].split_once('/') else {
            continue;
        };
        let Some(within_source) = within_crate.strip_prefix("src/") else {
            continue;
        };
        let path = Path::new(path);
        if tool_crate(Path::new(package))
            || path.extension().is_none_or(|name| name != "rs")
            || within_source.split('/').any(|name| name == "tests" || name == "tests.rs")
            || path.ends_with("temper-forge-setup-shell/src/process.rs")
        {
            continue;
        }
        let source = snapshot.text(path).expect("Rust source");
        assert!(
            !forbidden_at(path, source),
            "process or lock outside its boundary: {}",
            snapshot.root().join(path).display()
        );
    }
}
