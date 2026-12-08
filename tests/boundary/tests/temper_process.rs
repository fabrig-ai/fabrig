//! Fixture cases for temper's process and file lock boundary.

use std::path::Path;

use fabrig_boundary::temper_process::{forbidden, forbidden_at, tool_crate};

#[test]
fn tools_are_skipped_by_name_not_suffix() {
    assert!(tool_crate(Path::new("temper-client-gallery-tool")));
    assert!(!tool_crate(Path::new("another-tool")));
}

#[test]
fn calls_through_the_process_boundary_do_not_exempt_direct_operations() {
    for (source, expected) in [
        ("use std::{fs}; temper_forge_setup_shell :: process :: child()", false),
        ("use std::{fs}; temper_forge_setup_shell::process::child(); std::process::Command", true),
        ("use std::{fs, process::Child}; temper_forge_setup_shell::process::child()", true),
        ("use std::{fs}; temper_forge_setup_shell::process::child(); file.lock()", true),
        ("use std::{fs}; temper_forge_setup_shell::process::child(); file.try_lock()", true),
        ("use std::{fs}; temper_forge_setup_shell::process::child(); file.lock_shared()", true),
        ("use std::{fs}; temper_forge_setup_shell::process::child(); CommandExt", true),
    ] {
        assert_eq!(forbidden(source), expected, "{source}");
    }
}
#[test]
fn binary_exit_codes_do_not_exempt_processes_or_file_locks() {
    for path in [
        "temper-box-shell/src/binary.rs",
        "temper-client-shell/src/lib.rs",
        "temper-engine/main.rs",
        "temper-engine-shell/src/binary.rs",
        "temper-agent/main.rs",
        "temper-agent-shell/src/entry.rs",
        "temper-worker-shell/src/binary.rs",
        "temper-client-walk-tool/src/cli.rs",
    ] {
        for (source, expected) in [
            ("use std::process::ExitCode;", false),
            ("use std::{process::ExitCode};", false),
            ("std::process::Command", true),
            ("std::process::Child", true),
            ("std::process::exit(1)", true),
            ("try_lock", true),
            ("file.lock()", true),
            ("use std::process::ExitCode; std::process::Command", true),
            ("use std::process::ExitCode; file.lock()", true),
        ] {
            assert_eq!(forbidden_at(Path::new(path), source), expected, "{path}: {source}");
        }
    }
}
#[test]
fn walk_checkout_import_does_not_exempt_file_locks_or_other_processes() {
    let path = Path::new("temper-client-walk-tool/src/cli.rs");
    let source = "use std::{\n    process::{Command as Child, ExitCode, Stdio},\n};";
    assert!(!forbidden_at(path, source), "checkout lookup import");
    for forbidden_form in
        ["file.lock()", "file.try_lock()", "file.lock_shared()", "std::process::exit(1)", "CommandExt"]
    {
        assert!(forbidden_at(path, &format!("{source}\n{forbidden_form}")), "{forbidden_form}");
    }
    assert!(forbidden_at(path, "use std::process::{Command as Child, ExitCode, Stdio};"));
    assert!(forbidden_at(Path::new("temper-client-walk-tool/src/lib.rs"), source));
}
#[test]
fn serve_stdin_guard_does_not_exempt_file_locks_or_processes() {
    let path = Path::new("temper-box-shell/src/serve.rs");
    for (source, expected) in [
        ("std::io::stdin().lock()", false),
        ("file.lock()", true),
        ("file.try_lock()", true),
        ("std::process::Command", true),
        ("std::io::stdin().lock(); file.lock()", true),
        ("std::io::stdin().lock(); std::process::Command", true),
    ] {
        assert_eq!(forbidden_at(path, source), expected, "{source}");
    }
}
#[test]
fn bound_directory_admission_declares_only_its_file_lock() {
    let disk = Path::new("temper/crates/temper-client-shell-cli/src/bound/disk.rs");
    let site = "pub(super) fn try_acquire(file: &File) -> Result<bool, String> {\n    match file.try_lock() {";
    assert!(!forbidden_at(disk, site));
    assert!(forbidden_at(Path::new("temper/crates/temper-client-shell-cli/src/box_session/call.rs"), site));
    for other in [
        "other.try_lock()",
        "match file.try_lock() {",
        "file.lock()",
        "file.lock_shared()",
        "std::process::Command",
        "CommandExt",
        site,
    ] {
        assert!(forbidden_at(disk, &format!("{site}\n{other}")), "{other}");
    }
}

#[test]
fn the_scan_catches_each_form_and_passes_other_process_modules() {
    const BOX_LOGIN: &str = "temper-box-shell/src/program_login.rs";
    for (path, source, expected) in [
        ("other.rs", "use std::{fs, process::Child};", true),
        ("other.rs", "std::process::exit(1)", true),
        ("temper-box-shell/src/lib.rs", "std::io::stdin().lock()", true),
        ("temper-service-shell/src/host.rs", "std::io::stdin().lock()", true),
        ("temper-service-shell/src/lib.rs", "std::io::stdin().lock()", true),
        ("other.rs", "CommandExt", true),
        ("other.rs", "try_lock", true),
        ("other.rs", "smith::process::Event", false),
        ("temper-worker-shell/src/program_login.rs", "std::process::Command", false),
        ("temper-worker-shell/src/program_login.rs", "use std::os::unix::process::CommandExt;", false),
        ("temper-worker-shell/src/program_login.rs", "std::process::Child", true),
        ("temper-worker-shell/src/program_login.rs", "std::process::exit(1)", true),
        ("temper-worker-shell/src/program_login.rs", "try_lock", true),
        (BOX_LOGIN, "use std::{path::Path, process :: Command,}; fn prepare() -> Result<Command, String> {}", false),
        (BOX_LOGIN, "use std::{process::Command};", false),
        (BOX_LOGIN, "Result<std::process::Command, String>", false),
        (BOX_LOGIN, "std::process::Child", true),
        (BOX_LOGIN, "std::process::exit(1)", true),
        (BOX_LOGIN, "CommandExt", true),
        (BOX_LOGIN, "file.lock()", true),
        (BOX_LOGIN, "try_lock", true),
        (BOX_LOGIN, "use std::{path::Path, process::Command,}; std::process::Child", true),
        (BOX_LOGIN, "use std::{process::Command, process::Child};", true),
        (BOX_LOGIN, "use std::{process::Command}; Command::new(program)", true),
        (BOX_LOGIN, "use std::{process::Command}; command.spawn()", true),
        (BOX_LOGIN, "use std::{process::Command}; command.status()", true),
        (BOX_LOGIN, "use std::{process::Command}; command.output()", true),
        (BOX_LOGIN, "use std::{process::Command}; command.exec()", true),
        ("temper-engine-shell/src/upgrade/scratch.rs", "file.try_lock()", false),
        ("temper-engine-shell/src/upgrade/scratch.rs", "file.lock()", true),
        ("temper-engine-shell/src/upgrade/scratch.rs", "std::process::Command", true),
        ("temper-fetch-shell/src/fetch.rs", "file.lock()", false),
        ("temper-fetch-shell/src/fetch.rs", "try_lock", true),
        ("temper-fetch-shell/src/fetch.rs", "std::process::Command", true),
        ("temper-fetch-shell/src/box_binary.rs", "use std::process::{Command, Stdio};", false),
        ("temper-fetch-shell/src/box_binary.rs", "file.lock()", false),
        ("temper-fetch-shell/src/box_binary.rs", "std::process::exit(1)", true),
        ("temper-fetch-shell/src/box_binary.rs", "use std::{process::Child};", true),
        ("temper-fetch-shell/src/box_binary.rs", "CommandExt", true),
        ("temper-fetch-shell/src/box_binary.rs", "try_lock", true),
        ("temper-launcher/src/lib.rs", "std::process::Command", false),
        ("temper-launcher/src/lib.rs", "use std::os::unix::process::CommandExt;", false),
        ("temper-launcher/src/lib.rs", "std::process::current_exe()", false),
        ("temper-launcher/src/lib.rs", "std::process::id()", false),
        ("temper-launcher/src/lib.rs", "std::process::Child", true),
        ("temper-launcher/src/lib.rs", "std::process::exit(1)", true),
        ("temper-launcher/src/lib.rs", "file.lock()", true),
        ("other.rs", "file.lock()", true),
        ("temper-box-shell/src/host.rs", "std::process::abort()", true),
        ("temper-box-shell/src/restart_fault.rs", "std::process::abort()", true),
        ("temper-service-shell/src/restart_fault.rs", "std::process::abort()", false),
        ("temper-service-shell/src/restart_fault.rs", "std::process::Command", true),
        ("temper-service-shell/src/restart_fault.rs", "try_lock", true),
        ("temper-service-shell/src/restart_fault.rs", "file.lock()", true),
        ("temper-client-journeys-tool/src/run.rs", "std::process::Command; std::process::exit(2)", false),
        ("temper-client-journeys-tool/src/run.rs", "std::process::Child", true),
        ("temper-client-journeys-tool/src/run.rs", "std::process::Command; file.lock()", true),
        ("other.rs", "std::process::Command", true),
    ] {
        assert_eq!(forbidden_at(Path::new(path), source), expected, "{path}: {source}");
    }
}
