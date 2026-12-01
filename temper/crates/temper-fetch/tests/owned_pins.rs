//! The owned setup's Claude Code pins (tools/repository-step/design.md, 3).
#![cfg(test)]

use std::fs;

use skein_forge::forgejo::pin::Platform;
use skein_scratch::paths;
use temper_fetch::{
    claude_code::{self, Libc},
    fetch,
};

#[expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the test finds and parses each platform's row in the committed pin table"
)]
#[test]
fn every_build_is_pinned_to_the_design_table() {
    let root = paths::workspace();
    let design = fs::read_to_string(root.join("temper/docs/design/protocol/setup/owned.md"))
        .expect("read Claude Code pin table");
    assert!(design.contains(&format!("**The pin:** `VERSION` `{}`", claude_code::VERSION)));
    for (platform, arch, libc, name) in [
        (Platform::Linux, "x86_64", Libc::Gnu, "linux-x64"),
        (Platform::Linux, "aarch64", Libc::Gnu, "linux-arm64"),
        (Platform::Linux, "x86_64", Libc::Musl, "linux-x64-musl"),
        (Platform::Linux, "aarch64", Libc::Musl, "linux-arm64-musl"),
        (Platform::Macos, "aarch64", Libc::Gnu, "darwin-arm64"),
        (Platform::Macos, "x86_64", Libc::Gnu, "darwin-x64"),
        (Platform::Macos, "aarch64", Libc::Musl, "darwin-arm64"),
        (Platform::Macos, "x86_64", Libc::Musl, "darwin-x64"),
    ] {
        let build = claude_code::build(platform, arch, libc).expect("supported Claude Code build");
        let row = design.lines().find(|line| line.contains(&format!("| `{name}` |"))).expect(name);
        let columns: Vec<_> = row.split('|').map(str::trim).collect();
        assert_eq!(fetch::hex(&build.digest).as_ref(), columns[2].trim_matches('`').as_bytes(), "{name} digest");
        assert_eq!(build.bytes, columns[3].replace(',', "").parse::<u64>().expect("byte count"), "{name} size");
    }
}
