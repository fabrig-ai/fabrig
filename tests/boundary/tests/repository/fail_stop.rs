//! Every binary's `main` installs `skein_fail_stop`'s hook before anything else
//! (skein/docs/foundation/programming-model.md, 2): the dev profile unwinds, so a panic aborts
//! a process only once the hook is in. The check asks `cargo metadata` for the workspace's
//! bin targets, wherever cargo finds them, and reads each one's source: in each `fn main()`,
//! only white space, `//` comments, `use` and `const` items and the helper's
//! first-line dispatch may come before `skein_fail_stop::install();`
//! (skein/docs/design/runtime/shell-startup.md, 1.4). The process fixture's one-line
//! wrappers delegate to the shared library's `main`, which is checked in their place.
//! A source with no `fn main()` breaches it. A source it cannot read and metadata it
//! does not read are failures, never skips.

use std::fs;
use std::process::Command;

use fabrig_boundary::fail_stop::{binaries, breaches};

#[test]
fn every_binary_installs_the_hook_first() {
    let root = skein_scratch::paths::workspace();
    let output = Command::new("cargo")
        .args(["metadata", "--no-deps", "--format-version", "1", "--locked"])
        .current_dir(&root)
        .output()
        .expect("cargo metadata starts");
    assert!(output.status.success(), "cargo metadata: {}\n{}", output.status, String::from_utf8_lossy(&output.stderr));
    let metadata = String::from_utf8(output.stdout).expect("cargo metadata is UTF-8");
    let binaries = binaries(&metadata).expect("the workspace's metadata reads");
    for tree in ["skein", "smith", "jig", "temper", "hearth"] {
        assert!(
            binaries.iter().any(|binary| binary.path.starts_with(&format!("{tree}/"))),
            "the check reads {tree}'s binaries"
        );
    }
    let read = |path: &str| fs::read_to_string(root.join(path)).map_err(|why| format!("{path}: {why}"));
    let breaches = breaches(&binaries, |binary| {
        let source = read(&binary.path)?;
        if source.trim() == "#[rustfmt::skip]\nfn main() -> std::process::ExitCode { skein_process_fixture::main() }" {
            read("skein/testing/skein-process-fixture/src/lib.rs")
        } else {
            Ok(source)
        }
    });
    assert!(
        breaches.is_empty(),
        "Each binary's main installs skein_fail_stop's hook first (skein/docs/foundation/programming-model.md, 2):\n{}",
        breaches.join("\n")
    );
}
