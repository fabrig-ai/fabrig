//! One scripted host workspace without forge metadata (smith/docs/design/domain/run.md, section 12). The fake checkout owns bytes and
//! process scripts; neither this fixture nor the agent contacts a filesystem.

use skein_fake_checkout::{Checkout, Exit, Program};

/// The activation instruction expected by independent resumed-history oracles.
pub const RESUME: &[u8] = b"A new activation starts with the fresh bounded turns and wall time in ## Budget. Earlier exhaustion and finish-now instructions are superseded for this activation. Continue the saved work; spending remains bounded by the task's remaining funds.";

pub(crate) const CHECKS: &[u8] = b".temper/hooks/deliver";

pub(crate) const CODE: &[u8] = b"src/lib.rs";

pub(crate) const INITIAL: &[u8] = b"pub fn answer() -> u32 { 42 }\n";

pub(crate) fn seed(disk: &mut Checkout) -> u64 {
    disk.mkdir(b"work");
    for (path, bytes) in [
        (CODE, INITIAL),
        (b"README.md", b"smith: the copied agent\n"),
        (b"AGENTS.md", b"The answer is in src/lib.rs; the checks want it to be 43.\n"),
        (CHECKS, b"#!checks\nsrc/lib.rs 43\n"),
    ] {
        disk.write(&[b"work/", path].concat(), bytes);
    }
    for (command, millis, output, code) in [
        (&b"cargo test"[..], 200, &b"test result: ok. 1 passed\n"[..], 0),
        (b"ls", 10, b"AGENTS.md README.md src\n", 0),
        (b"sleep", 3_600_000, b"", 0),
    ] {
        disk.program(
            command,
            Program {
                duration: std::time::Duration::from_millis(millis),
                output: output.to_vec(),
                exit: Exit::Code(code),
                changes: Vec::new(),
            },
        );
    }
    disk.link(b"work/.temper/hooks/finish", b"deliver");
    disk.root(b"work")
}

// Fake check files have a shebang instead of mode bits. Real sibling-link and
// file classification is exercised by the machine world.
pub(crate) fn hooks(disk: &Checkout, at: &smith_domain::run::Place) -> Option<smith_domain::run::Hooks> {
    use smith_domain::run::{Hook, Hooks};

    disk.scan(at.root.raw(), &at.path, 0).ok()?;
    let hook = |leaf| {
        let path = [&*at.path, b"/", leaf].concat();
        if disk.load(at.root.raw(), &path, 4096).is_ok_and(|(text, _)| text.starts_with(b"#!")) {
            Hook::Executable
        } else {
            Hook::Missing
        }
    };
    Some(Hooks { deliver: hook(b"deliver".as_slice()), finish: hook(b"finish") })
}

pub(crate) fn check(disk: &Checkout, root: u64) -> (bool, Vec<u8>) {
    let passed =
        disk.load(root, CODE, u64::MAX).is_ok_and(|(content, _)| skein_lib::bytes::find(&content, b"43").is_some());
    let output = if passed { b"ok: src/lib.rs\n".as_slice() } else { b"FAILED: src/lib.rs does not hold 43\n" };
    (passed, output.to_vec())
}

/// Scripted provider turns shared with the session world.
pub use smith_session_world::fixture::{calls, says};

/// A fresh scripted activation whose grant follows the host's credential renewal policy.
#[must_use]
pub fn start(charter: smith_domain::run::Charter, renewable: bool) -> smith_domain::Start {
    smith_domain::Start {
        grants: Box::new([smith_domain::Grant {
            renewable,
            name: smith_domain::GrantName { account: 0, generation: 1 },
            valid: skein_lib::Duration::from_secs(7200),
        }]),
        ..smith_domain_fixtures::start(skein_lib::Token::new(1), charter)
    }
}
