//! Commit spelling shared by forge briefs, change results and host answers.
use alloc::boxed::Box;
use skein_lib::List;

/// Render an adapter commit using ctl's existing width rule: a zero tail
/// after byte 20 denotes SHA-1; otherwise use all 32 bytes. Neither the
/// adapter commit nor the adopted repository retains an object format.
#[must_use]
pub fn commit_text(commit: &skein_forge::api::Commit) -> Box<[u8]> {
    let mut out = List::with_capacity(64);
    for byte in commit_bytes(commit) {
        for digit in crate::hex(*byte) {
            out.push(digit).expect("commit digits fit");
        }
    }
    out.into_boxed()
}

pub(crate) fn commit_bytes(commit: &skein_forge::api::Commit) -> &[u8] {
    let (short, tail) = commit.split_at_checked(20).expect("a commit has at least 20 bytes");
    for byte in tail {
        if *byte != 0 {
            return commit;
        }
    }
    short
}
