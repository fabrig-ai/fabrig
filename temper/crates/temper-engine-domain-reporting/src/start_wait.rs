//! The store waits named by a long start step (temper/docs/design/domain/root-restart.md, 1.1).
use alloc::boxed::Box;
use jig_domain_core::start::Phase;
use skein_lib::{Decimal, List, bytes};
use temper_engine_domain_forge::wait_kind;
use temper_engine_domain_store::loads::Kind;

/// Name the store work still owed by a start step, in report order.
#[must_use]
pub fn words(
    step: Phase,
    page: Option<Kind>,
    oldest_commit: Option<u64>,
    commit_count: u64,
    switching: bool,
) -> Box<[u8]> {
    let mut words = Box::default();
    if let Some(kind) = page {
        let name: &[u8] = match kind {
            Kind::People if step == Phase::Sweep => b"the sweep's rows",
            Kind::Deployment
            | Kind::Settings
            | Kind::Accounts
            | Kind::People
            | Kind::Tasks
            | Kind::RunProofs
            | Kind::Calls => b"the core's records",
            Kind::Census => b"the inbox",
            Kind::Forge => b"the forge's records",
            Kind::TaskResult | Kind::RequesterWord | Kind::Turns | Kind::Notes | Kind::History | Kind::HandedPiece => {
                unreachable!("only live pages are owed by the start")
            }
        };
        words = wait_kind(1, b"store page", b"store pages", &[name.into()]);
    }
    if let Some(oldest) = oldest_commit {
        let mut names = List::with_capacity(3);
        for offset in 0..commit_count.min(3) {
            let number = oldest.checked_add(offset).expect("sent commit number");
            names.push(bytes::concat(&[b"commit ", Decimal::of(number).as_bytes()])).expect("three oldest commits");
        }
        append(&mut words, &wait_kind(commit_count, b"commit in flight", b"commits in flight", names.as_slice()));
    }
    match step {
        Phase::Switch if switching => {
            append(&mut words, &wait_kind(1, b"store switch", b"store switch", &[]));
        }
        Phase::LoadCore
        | Phase::LoadInbox
        | Phase::RestoreConnector { .. }
        | Phase::Link
        | Phase::Sweep
        | Phase::Switch
        | Phase::Wires
        | Phase::AdoptRuns
        | Phase::Open => {}
    }
    if words.is_empty() { b"nothing named".as_slice().into() } else { words }
}
fn append(words: &mut Box<[u8]>, kind: &[u8]) {
    if kind.is_empty() {
        return;
    }
    let separator: &[u8] = if words.is_empty() { b"" } else { b", " };
    *words = bytes::concat(&[words, separator, kind]);
}
