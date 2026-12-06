//! A long start step's observations, independent of admission (protocol/service-process.md, 1.3;
//! domain/root-restart.md, 1.1). The forge supplies its own restart terms.
use crate::{Domain, Fact, Limits};
use alloc::boxed::Box;
use jig_domain_core::start::Phase;
use skein_lib::Env;

pub(crate) fn report(domain: &mut Domain, env: &Env<Limits>) {
    if domain.start_stop().is_some() || domain.journal.stopped() || domain.stopping || domain.settling.active() {
        domain.start_report = None;
        return;
    }
    let Some(step) = domain.start_phase() else {
        domain.start_report = None;
        return;
    };
    let Some(clock) = &mut domain.start_report else { return };
    let Some(age) = clock.due(env.now) else { return };
    let fact = Fact::StartWaiting { step, age, waits: words(domain, step) };
    if domain.facts.try_push(fact).is_err() {
        domain.facts_lost = domain.facts_lost.saturating_add(1);
    }
}

fn words(domain: &Domain, step: Phase) -> Box<[u8]> {
    temper_engine_domain_reporting::start_wait::words(
        step,
        domain.start_page,
        domain.oldest_commit_in_flight(),
        domain.commits_in_flight(),
        domain.start_pending && domain.rehearsal.is_none(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loads::Kind;
    use crate::tests::resume_fixture;
    use temper_engine_domain_forge::wait_kind;

    #[test]
    fn store_kinds_include_only_waiters_and_cut_commits_at_the_oldest_three() {
        let limits = resume_fixture::limits();
        let mut domain = Domain::new(resume_fixture::config(7), &limits).unwrap();
        assert_eq!(words(&domain, Phase::Link).as_ref(), b"nothing named");
        for (kind, step, expected) in [
            (Kind::Deployment, Phase::LoadCore, "1 store page (the core's records)"),
            (Kind::Census, Phase::LoadInbox, "1 store page (the inbox)"),
            (Kind::Forge, Phase::RestoreConnector { connector: 0 }, "1 store page (the forge's records)"),
            (Kind::People, Phase::Sweep, "1 store page (the sweep's rows)"),
        ] {
            domain.start_page = Some(kind);
            assert_eq!(words(&domain, step).as_ref(), expected.as_bytes());
        }
        domain.start_page = None;
        assert_eq!(
            words(&domain, Phase::Sweep).as_ref(),
            b"nothing named",
            "the sweep's answered page is not owed again"
        );

        assert_eq!(
            wait_kind(
                2,
                b"store page",
                b"store pages",
                &[b"the core's records".as_slice().into(), b"the inbox".as_slice().into(),]
            )
            .as_ref(),
            b"2 store pages (the core's records, the inbox)"
        );
        domain.start_page = None;
        domain.durable_commit = 9;
        domain.sent_commit = 10;
        assert_eq!(words(&domain, Phase::Wires).as_ref(), b"1 commit in flight (commit 10)");
        domain.sent_commit = 13;
        assert_eq!(words(&domain, Phase::Wires).as_ref(), b"4 commits in flight (commit 10, commit 11, commit 12)");
        domain.durable_commit = 13;
        domain.start_pending = true;
        assert_eq!(words(&domain, Phase::Switch).as_ref(), b"1 store switch");
        domain.start_pending = false;
        assert_eq!(words(&domain, Phase::Switch).as_ref(), b"nothing named");
    }
}
