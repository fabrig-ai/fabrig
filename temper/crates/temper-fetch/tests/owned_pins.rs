//! The owned setup's Claude Code and ripgrep pins (tools/repository-step/design.md, 3).
#![cfg(test)]

use skein_forge::forgejo::pin::Platform;
use temper_fetch::{
    claude_code::{self, Libc},
    fetch, ripgrep,
};

/// The committed pin table: each binary's version, then its builds' platforms, digests and sizes.
#[expect(clippy::disallowed_macros, reason = "the test compares the code's pins with the committed pin table")]
const PINS: &str = include_str!("owned_pins.txt");

/// A binary's pinned version and each of its builds' platform, hex digest and size, as the pin table lists them.
#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the test parses the committed pin table into a list of rows"
)]
fn pins(binary: &str) -> (&'static str, Vec<(&'static str, &'static str, u64)>) {
    let mut version = None;
    let mut builds = Vec::new();
    let mut within = false;
    for line in PINS.lines().filter(|line| !line.is_empty() && !line.starts_with('#')) {
        match *line.split(' ').collect::<Vec<_>>() {
            [name, pinned] => {
                within = name == binary;
                assert!(!within || version.replace(pinned).is_none(), "{binary} is pinned twice");
            }
            [platform, digest, bytes] if within => {
                builds.push((platform, digest, bytes.parse::<u64>().expect("byte count")));
            }
            [_, _, _] => {}
            _ => unreachable!("a pin line is a binary and its version, or a build's platform, digest and size: {line}"),
        }
    }
    (version.unwrap_or_else(|| unreachable!("{binary} has no pin line")), builds)
}

#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the test finds and compares each platform's row in the committed pin table"
)]
#[test]
fn every_build_is_pinned_to_the_pin_table() {
    let (version, rows) = pins("claude-code");
    assert_eq!(claude_code::VERSION, version, "Claude Code's version");
    let mut named = Vec::new();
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
        let (_, digest, bytes) = rows.iter().find(|(row, _, _)| *row == name).expect(name);
        assert_eq!(fetch::hex(&build.digest).as_ref(), digest.as_bytes(), "{name} digest");
        assert_eq!(build.bytes, *bytes, "{name} size");
        named.push(name);
    }
    for (row, _, _) in &rows {
        assert!(named.contains(row), "{row} is pinned but no build selects it");
    }
}

#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the test finds and compares each platform's row in the committed pin table"
)]
#[test]
fn every_ripgrep_build_matches_its_pin_row() {
    let (version, rows) = pins("ripgrep");
    assert_eq!(ripgrep::VERSION, version, "ripgrep's version");
    let mut named = Vec::new();
    for (platform, arch, name) in [
        (Platform::Linux, "x86_64", "linux-amd64"),
        (Platform::Linux, "aarch64", "linux-arm64"),
        (Platform::Macos, "aarch64", "darwin-arm64"),
    ] {
        let build = ripgrep::build(platform, arch).expect("supported ripgrep build");
        let (_, digest, bytes) = rows.iter().find(|(row, _, _)| *row == name).expect(name);
        assert_eq!(fetch::hex(&build.digest).as_ref(), digest.as_bytes(), "{name} digest");
        assert_eq!(build.bytes, *bytes, "{name} size");
        named.push(name);
    }
    for (row, _, _) in &rows {
        assert!(named.contains(row), "{row} is pinned but no build selects it");
    }
}
